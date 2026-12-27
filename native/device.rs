// Linux/x86-64, Blackhole. ioctl ABI from tt-kmd ioctl.h (see ../tt-lab/src).
use crate::{Error, Result};
use alloc::format;
use core::{arch::x86_64::_mm_mfence, time::Duration};
use rustix::{
    fd::OwnedFd as File,
    fs::{FlockOperation, Mode, OFlags, flock, open},
    ioctl::{Updater, ioctl},
    mm::{MapFlags, ProtFlags, mmap, munmap},
    thread::nanosleep,
    time::{ClockId, Timespec, clock_gettime},
};

#[derive(Clone, Copy)]
pub(crate) struct Instant(Duration);
impl Instant {
    pub(crate) fn now() -> Self {
        let t = clock_gettime(ClockId::Monotonic);
        Self(Duration::new(t.tv_sec as u64, t.tv_nsec as u32))
    }
    pub(crate) fn duration_since(self, other: Self) -> Duration {
        self.0 - other.0
    }
    pub(crate) fn elapsed(self) -> Duration {
        Self::now().duration_since(self)
    }
}
fn avx2() -> bool {
    use core::arch::x86_64::{__cpuid, __cpuid_count, _xgetbv};
    let flags = __cpuid(1).ecx;
    flags & (3 << 27) == 3 << 27
        && unsafe { _xgetbv(0) } & 6 == 6
        && __cpuid_count(7, 0).ebx & 32 != 0
}
const SIZE: usize = 2 << 20;
const LARGE: usize = 1 << 32;
const BAR0_COUNT: usize = 202;
const BAR4_COUNT: usize = 8;
const FREE_SLOTS: usize = BAR0_COUNT - 1 - 2; // KMD and two shared apertures
// KMD map_tlb_window permits a prefix of the requested TLB. This covers
// the standard image, mailbox, and worker queues, saving page table setup.
const LAUNCH_BYTES: usize = 64 << 10;
const RESET: usize = 0xffb121b0;
const STOP: u32 = 0x47800;
pub const TILES: usize = 120;
fn tile_index((x, y): Coord) -> Option<usize> {
    if !(2..12).contains(&y) {
        return None;
    }
    let col = match x {
        1..=7 => x - 1,
        10..=14 => x - 3,
        _ => return None,
    };
    Some((y - 2) * 12 + col)
}
/// KMD per-file-descriptor AI clock request. An active client's request
/// for Maximum takes precedence over another client's Minimum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AiClock {
    Minimum,
    #[default]
    Maximum,
}
type Coord = (usize, usize);
fn tile(i: usize) -> Coord {
    let x = i % 12;
    (x + if x < 7 { 1 } else { 3 }, i / 12 + 2)
}
// Only padding-free numeric types that can hold arbitrary bit patterns.
pub(crate) trait PlainWord: Copy {}
impl PlainWord for f64 {}
impl PlainWord for u32 {}
impl PlainWord for u64 {}
impl PlainWord for u8 {}
struct Map(*mut u8, usize);
impl Map {
    fn new(fd: &File, len: usize, offset: u64) -> Result<Self> {
        let p = unsafe {
            mmap(
                core::ptr::null_mut(),
                len,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                fd,
                offset,
            )?
        };
        Ok(Self(p.cast(), len))
    }
    fn word(&self, offset: usize) -> *mut u32 {
        assert!(offset <= self.1 - 4 && offset.is_multiple_of(4));
        unsafe { self.0.add(offset).cast() }
    }
}
impl Drop for Map {
    fn drop(&mut self) {
        unsafe {
            let _ = munmap(self.0.cast(), self.1);
        }
    }
}

// Separate PCIe windows prevent an uncached alias of the WC mapping.
struct Window {
    map: Map,
    id: u64,
    page: Option<(Coord, usize)>,
}
impl Window {
    fn allocate(fd: &File, wc: bool) -> Result<Self> {
        Self::try_allocate(fd, wc, SIZE)?.ok_or_else(|| Error::other("no free 2 MiB PCIe window"))
    }
    fn free_id(fd: &File, mut id: u32) -> Result<()> {
        unsafe {
            ioctl(fd, Updater::<0xfa0c, _>::new(&mut id))?;
        }
        Ok(())
    }
    fn free(self, fd: &File) -> Result<()> {
        let id = self.id as u32;
        drop(self); // KMD rejects FREE_TLB while a mapping exists.
        Self::free_id(fd, id)
    }
    fn request(fd: &File, size: usize) -> rustix::io::Result<Option<[u64; 6]>> {
        let mut args = [size as u64, 0, 0, 0, 0, 0];
        // KMD ioctl.h: ALLOCATE_TLB (16-byte input, 32-byte output).
        match unsafe { ioctl(fd, Updater::<0xfa0b, _>::new(&mut args)) } {
            Ok(_) => Ok(Some(args)),
            Err(rustix::io::Errno::NOMEM) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn try_allocate(fd: &File, wc: bool, bytes: usize) -> Result<Option<Self>> {
        let Some(args) = Self::request(fd, SIZE)? else {
            return Ok(None);
        };
        Self::map_window(fd, wc, bytes, args).map(Some)
    }
    // A BAR4 TLB maps an entire 4 GiB, but only the short L1 prefix
    // is made accessible here. Never use these for MMIO or multicast.
    fn try_mailbox_bar4(fd: &File) -> Result<Option<Self>> {
        match Self::request(fd, LARGE) {
            Ok(Some(args)) => Self::map_window(fd, true, LAUNCH_BYTES, args).map(Some),
            Ok(None) | Err(rustix::io::Errno::INVAL) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    // For disjoint WC ranges on fixed windows. The caller must issue
    // a fence and a unicast readback before any release or retargeting.
    fn stage(&self, addr: usize, data: &[u8]) {
        assert!(addr <= self.map.1 && data.len() <= self.map.1 - addr);
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), self.map.0.add(addr), data.len());
        }
    }
    fn bar4(&self) -> bool {
        self.id >= BAR0_COUNT as u64
    }
    fn map_window(fd: &File, wc: bool, bytes: usize, args: [u64; 6]) -> Result<Self> {
        let id = args[2] as u32;
        let map = match Map::new(fd, bytes, args[if wc { 4 } else { 3 }]) {
            Ok(m) => m,
            Err(e) => {
                Self::free_id(fd, id)?;
                return Err(e);
            }
        };
        Ok(Self {
            map,
            id: id.into(),
            page: None,
        })
    }
    fn select(&mut self, fd: &File, xy: Coord, addr: usize) -> Result<usize> {
        debug_assert!(!self.bar4() || addr == 0 && self.page.is_none());
        let page = addr & !(SIZE - 1);
        if self.page != Some((xy, page)) {
            self.page = None;
            let mut config = [self.id, page as u64, (xy.0 | xy.1 << 16) as u64, 0, 0, 0];
            unsafe { ioctl(fd, Updater::<0xfa0d, _>::new(&mut config))? };
            self.page = Some((xy, page));
        }
        Ok(addr - page)
    }
}

/// Logical indices in the translated 10 by 12 grid. Iteration is row-major.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiles(u128);
impl Tiles {
    pub const ALL: Self = Self((1 << TILES) - 1);
    pub fn new(indices: impl IntoIterator<Item = usize>) -> Result<Self> {
        let mut bits = 0u128;
        for i in indices {
            if i >= TILES || bits & (1 << i) != 0 {
                return Err(Error::other("duplicate or invalid tile"));
            }
            bits |= 1 << i;
        }
        if bits == 0 {
            return Err(Error::other("empty selection"));
        }
        Ok(Self(bits))
    }
    fn last(self) -> Self {
        Self(1 << (127 - self.0.leading_zeros()))
    }
    pub fn indices(self) -> impl Iterator<Item = usize> {
        let mut bits = self.0;
        core::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            Some(i)
        })
    }
    pub fn coords(self) -> impl Iterator<Item = (usize, usize)> {
        self.indices().map(tile)
    }
}
/// Host-side payload accounting, excluding MMIO protocol overhead and read fences.
#[derive(Default, Debug, Clone, Copy)]
pub struct Traffic {
    /// Number of one-shot BRISC route checks, separate from user launches.
    pub probes: usize,
    /// Bytes of code for route checks, already included in code.
    pub probe_code: usize,
    pub code: usize,
    pub arguments: usize,
    pub status: usize,
    pub upload: usize,
    pub download: usize,
    pub upload_time: Duration,
    pub download_time: Duration,
}
#[derive(Default, Debug, Clone, Copy)]
pub struct LaunchStats {
    /// Staging and argument publication, including windows, routing and code.
    pub setup: Duration,
    /// Acquiring unicast control and mailbox windows.
    pub windows: Duration,
    /// Verifying multicast recipients and selecting multicast windows.
    pub routing: Duration,
    /// DMA return buffer allocation and descriptors. Part of arguments.
    pub completion: Duration,
    pub release: Duration,
    pub signal: Duration,
    pub wait: Duration,
    pub counters: Duration,
    pub reset: Duration,
    pub code: Duration,
    pub arguments: Duration,
}
mod clean;
mod gddr;
mod peer;
mod probe;
mod rows;
pub use peer::PeerWindows;
mod storage;
pub use storage::{FileExtent, FileReport, FileSchedule};
mod host_dma;
pub use host_dma::HostDma;
mod prepared;
pub use gddr::{GddrCopy, PreparedGddrCopy};
pub use prepared::PreparedKernel;
mod sequence;
pub use sequence::SequenceReport;
mod pci;
pub use pci::PciState;

/// Space out the start signals of a single image without inserting extra
/// launches. The gap before each group is included in elapsed time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchPacing {
    group: usize,
    gap: Duration,
}
impl LaunchPacing {
    pub const IMMEDIATE: Self = Self {
        group: TILES,
        gap: Duration::ZERO,
    };
    pub fn new(group: usize, gap: Duration) -> Result<Self> {
        if !(1..=TILES).contains(&group) {
            return Err(Error::other("launch group requires 1..=120 tiles"));
        }
        Ok(Self { group, gap })
    }
    pub fn group_size(self) -> usize {
        self.group
    }
    pub fn gap(self) -> Duration {
        self.gap
    }
}
mod broadcast;
mod completion;
pub use completion::CompletionMode;
mod windows;
use windows::Pinned;

// Work on an independent region while a staged kernel is running.
// Passed by value for one launch only. An earlier error never leaves a
// sleep or a callback installed on later launches.
struct During<'a> {
    park: Duration,
    task: Option<&'a mut dyn FnMut()>,
}
impl During<'_> {
    const IDLE: Self = Self {
        park: Duration::ZERO,
        task: None,
    };
}

pub struct Device {
    pacing: Option<LaunchPacing>,
    poll_delay: Duration,
    uc: Window,
    wc: Window,
    mailboxes: Pinned,
    controls: Pinned,
    broadcast: broadcast::Broadcast,
    completions: completion::Completions,
    dma: Option<host_dma::Buffer>,
    fd: File,
    running: Option<Tiles>,
    failed: bool,
    x280_busy: bool,
    #[cfg(feature = "x280")]
    idle: Option<x280::Idle>,
    table: Option<telemetry::Table>,
    sampling: Option<telemetry::Sampling>,
    traffic: Traffic,
    stats: LaunchStats,
    pub(crate) avx2: bool,
    interval: Option<(Instant, Instant)>,
    sequences: alloc::vec::Vec<sequence::Sequence>,
    translation: topology::Translation,
    bank_paths: Option<[GddrPath; 8]>,
    reuse_generated: bool,
    // The last successful reset launch also validates the per-worker
    // residency map. A raw launch, control write or L1 write revokes it.
    retained: Option<(prepared::RetainedImage, Tiles)>,
    residency: prepared::Residency,
    return_rows: alloc::vec::Vec<[u32; 16]>,
}
impl Device {
    pub fn traffic(&self) -> Traffic {
        self.traffic
    }
    /// Override per-image defaults on subsequent direct launches. None
    /// restores the default, which depends on the selected workload.
    pub fn set_launch_pacing(&mut self, policy: Option<LaunchPacing>) {
        self.pacing = policy;
    }
    /// Delay the first completion read after signalling the last tile.
    /// Useful to isolate short NoC counter windows from host polling.
    /// Included in wait and elapsed time. Zero (the default) polls immediately.
    /// No running ARC samples are taken while spinning.
    pub fn set_poll_delay(&mut self, delay: Duration) {
        self.poll_delay = delay;
    }
    pub fn last_launch(&self) -> LaunchStats {
        self.stats
    }
    pub(crate) fn healthy(&self) -> Result<()> {
        if self.x280_busy {
            Err(Error::other(
                "outstanding or unknown X280 monitor, attach and recover before Tensix use",
            ))
        } else if self.failed {
            Err(Error::other("previous device execution failed"))
        } else {
            Ok(())
        }
    }

    /// Host time since the first start signal of the last successful
    /// Tensix launch, for timing follow-up work on the same device.
    pub fn since_last_signal(&self) -> Option<Duration> {
        self.interval.map(|(start, _)| start.elapsed())
    }
    pub(crate) fn interval(&self) -> (Instant, Instant) {
        self.interval.unwrap()
    }
    /// Takes exclusive use of the translated 10x12 grid on card 0.
    pub fn open() -> Result<Self> {
        Self::open_with_clock(AiClock::Maximum)
    }
    /// Keep Tensix, PHY and L2CPU enabled. Only the AI clock request
    /// changes. Verify actual frequency with telemetry().
    pub fn open_with_clock(clock: AiClock) -> Result<Self> {
        Self::open_inner(clock, true)
    }
    #[cfg(test)]
    pub(super) fn open_uncleaned() -> Result<Self> {
        Self::open_inner(AiClock::Maximum, false)
    }
    fn open_inner(clock: AiClock, clean: bool) -> Result<Self> {
        if let Some(pci) = PciState::lost() {
            return Err(Error::other(pci.describe()));
        }
        let info = open(
            "/sys/class/tenstorrent/tenstorrent!0/tt_card_type",
            OFlags::RDONLY,
            Mode::empty(),
        )?;
        let mut name = [0u8; 16];
        let n = rustix::io::read(&info, &mut name[..])?;
        if name[..n].trim_ascii() != b"p150a" {
            return Err(Error::other("expected P150a"));
        }
        let fd = open(
            "/dev/tenstorrent/0",
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::APPEND,
            Mode::empty(),
        )?;
        flock(&fd, FlockOperation::NonBlockingLockExclusive)?;
        let power = match clock {
            AiClock::Minimum => 0x000e0400,
            AiClock::Maximum => 0x000f0400,
        };
        let mut state = [40u64, power, 0, 0, 0];
        unsafe { ioctl(&fd, Updater::<0xfa0f, _>::new(&mut state))? };
        // KMD waits for the Blackhole ARC power-setting reply. Check the
        // translation and all soft resets immediately after the ioctl.
        // Actual clocks may still change and are reported by telemetry.
        // Same translation test as tt-kmd/test/tlbs.cpp.
        let bar = Map::new(&fd, 1 << 29, 0)?;
        let niu = unsafe { bar.word(0x1fd04100).read_volatile() };
        if niu == u32::MAX || niu & (1 << 14) == 0 {
            return Err(Error::other("NoC translation unavailable"));
        }
        let translation = topology::Translation::host(&bar)?;
        drop(bar);
        let mut card = Self {
            pacing: None,
            poll_delay: Duration::ZERO,
            uc: Window::allocate(&fd, false)?,
            wc: Window::allocate(&fd, true)?,
            mailboxes: Pinned::new(TILES),
            // Leave room for 120 mailbox TLBs and the shared apertures
            // even if preparation first targets a smaller set of workers.
            controls: Pinned::new(64),
            broadcast: broadcast::Broadcast::automatic(),
            completions: completion::Completions::default(),
            dma: None,
            fd,
            running: None,
            failed: false,
            x280_busy: false,
            #[cfg(feature = "x280")]
            idle: None,
            table: None,
            sampling: None,
            traffic: Traffic::default(),
            stats: LaunchStats::default(),
            avx2: avx2(),
            interval: None,
            sequences: alloc::vec::Vec::new(),
            translation,
            bank_paths: None,
            retained: None,
            residency: prepared::Residency::default(),
            return_rows: alloc::vec::Vec::new(),
            reuse_generated: true,
        };
        for i in 0..TILES {
            if card.read(tile(i), RESET)? != STOP {
                return Err(Error::other(format!("worker {i} is not idle")));
            }
        }
        card.x280_busy = card.x280_active()?;
        if clean {
            card.clean_all()?;
        }
        Ok(card)
    }
    fn mailbox_word(&mut self, index: usize, addr: usize) -> Result<*mut u32> {
        if addr <= LAUNCH_BYTES - 4
            && let Some(w) = self.mailboxes.get(index)
        {
            debug_assert_eq!(w.page, Some((tile(index), 0)));
            return Ok(w.map.word(addr));
        }
        let off = self.uc.select(&self.fd, tile(index), addr)?;
        Ok(self.uc.map.word(off))
    }
    fn read(&mut self, xy: Coord, addr: usize) -> Result<u32> {
        Ok(unsafe { self.mmio_word(xy, addr)?.read_volatile() })
    }
    fn write(&mut self, xy: Coord, addr: usize, v: u32) -> Result<()> {
        self.retained = None;
        unsafe { self.mmio_word(xy, addr)?.write_volatile(v) };
        Ok(())
    }
    // The pinned WC aperture only ever maps the worker's L1. All MMIO
    // registers stay on the UC aperture. The two aliases have separate
    // PCIe TLB IDs and never share a CPU physical address.
    fn bulk(&mut self, xy: Coord, addr: usize, len: usize) -> Result<(&Map, usize)> {
        if addr < LAUNCH_BYTES
            && len <= LAUNCH_BYTES - addr
            && let Some(index) = tile_index(xy)
            && let Some(w) = self.mailboxes.get(index)
        {
            debug_assert_eq!(w.page, Some((xy, 0)));
            return Ok((&w.map, addr));
        }
        let off = self.wc.select(&self.fd, xy, addr)?;
        Ok((&self.wc.map, off))
    }
    fn put(&mut self, xy: Coord, mut addr: usize, mut data: &[u8]) -> Result<()> {
        assert!(data.len().is_multiple_of(4));
        if self.retained.is_some() && tile_index(xy).is_some() {
            self.retained = None;
        }
        while !data.is_empty() {
            let (map, off) = self.bulk(xy, addr, data.len())?;
            let n = data.len().min(map.1 - off);
            // Drain the write-combining mapping before retargeting the TLB.
            unsafe {
                core::ptr::copy_nonoverlapping(data.as_ptr(), map.0.add(off), n);
                _mm_mfence();
                let last = map.word(off + n - 4).read_volatile();
                if last.to_le_bytes() != data[n - 4..n] {
                    return Err(self.transport_failure(Error::other("device write mismatch")));
                }
            }
            addr += n;
            data = &data[n..];
        }
        Ok(())
    }
    pub(crate) fn store<T: PlainWord>(
        &mut self,
        bank: usize,
        addr: usize,
        values: &[T],
    ) -> Result<()> {
        self.healthy()?;
        let start = Instant::now();
        self.put(bank_xy(bank), addr, bytes(values))?;
        self.traffic.upload_time += start.elapsed();
        self.traffic.upload += core::mem::size_of_val(values);
        Ok(())
    }
    pub(crate) fn load<T: PlainWord>(
        &mut self,
        bank: usize,
        mut addr: usize,
        mut values: &mut [T],
    ) -> Result<()> {
        let unit = core::mem::size_of::<T>();
        self.healthy()?;
        let start = Instant::now();
        let len = core::mem::size_of_val(values);
        while !values.is_empty() {
            let off = self.wc.select(&self.fd, bank_xy(bank), addr)?;
            let count = values.len().min((SIZE - off) / unit);
            assert!(count > 0 && off.is_multiple_of(unit));
            unsafe {
                _mm_mfence();
                let src = self.wc.map.0.add(off);
                let dst = values.as_mut_ptr().cast();
                if self.avx2 && off.is_multiple_of(64) && (count * unit).is_multiple_of(64) {
                    stream_read(dst, src, count * unit);
                } else {
                    core::ptr::copy_nonoverlapping(src, dst, count * unit);
                }
                _mm_mfence();
            }
            addr += count * unit;
            values = &mut values[count..];
        }
        self.traffic.download_time += start.elapsed();
        self.traffic.download += len;
        Ok(())
    }
    // Caller observes the writer's completion separately on its mailbox.
    fn burst<T: PlainWord>(&mut self, xy: Coord, addr: usize, words: &mut [T]) -> Result<()> {
        let fast = self.avx2;
        let len = core::mem::size_of_val(words);
        let (map, off) = self.bulk(xy, addr, len)?;
        if len > map.1 - off {
            return Err(Error::other("read crosses the PCIe aperture"));
        }
        let dst = words.as_mut_ptr().cast::<u8>();
        unsafe {
            _mm_mfence();
            let src = map.0.add(off);

            let bulk = if fast && off.is_multiple_of(64) {
                len / 64 * 64
            } else {
                0
            };
            if bulk > 0 {
                stream_read(dst, src, bulk);
            }
            core::ptr::copy_nonoverlapping(src.add(bulk), dst.add(bulk), len - bulk);
            _mm_mfence();
        }
        Ok(())
    }
    /// Explicitly check every selected worker's soft reset register.
    /// Also check the PCI configuration before probing the BAR.
    pub fn verify_idle(&mut self, tiles: Tiles) -> Result<()> {
        self.healthy()?;
        if self.running.is_some() {
            return Err(Error::other("program still active"));
        }
        let state = PciState::read()?;
        if !state.memory_enabled() {
            self.failed = true;
            return Err(Error::other(state.describe()));
        }
        for i in tiles.indices() {
            self.verify_reset(i)
                .map_err(|e| self.transport_failure(e))?;
        }
        Ok(())
    }
    /// Return reads received, responses sent, nonposted writes received,
    /// ACKs sent and nonposted writes started at one GDDR6 NIU.
    /// Sequential diagnostic reads. Counters can wrap independently.
    pub fn gddr_niu_snapshot(
        &mut self,
        bank: usize,
        port: usize,
        noc: crate::dataflow::Noc,
    ) -> Result<[u32; 5]> {
        if bank >= 8 || port >= 3 {
            return Err(Error::other("invalid GDDR6 endpoint"));
        }
        self.healthy()?;
        let pci = PciState::read()?;
        if !pci.memory_enabled() {
            return Err(Error::other(pci.describe()));
        }
        let (x, y) = bank_xy(bank);
        let mut out = [0; 5];
        for (v, k) in out.iter_mut().zip([53, 50, 58, 49, 60]) {
            *v = self.read((x, y + port), 0xffb20200 + ((noc as usize) << 16) + k * 4)?;
        }
        Ok(out)
    }
    /// Read-only diagnostic of one idle worker's NoC interface. Returns
    /// [started reads, sent reads, responses, started writes, sent writes,
    /// ACKs, outstanding, outgoing writes] for nonposted traffic. Only
    /// the final two counters are specific to the supplied transaction ID.
    /// Reads are sequential, not an atomic snapshot.
    pub fn niu_snapshot(
        &mut self,
        i: usize,
        noc: crate::dataflow::Noc,
        id: usize,
    ) -> Result<[u32; 8]> {
        if i >= TILES || id >= 16 {
            return Err(Error::other("invalid tile or transaction ID"));
        }
        self.verify_idle(Tiles::new([i])?)?;
        let base = 0xffb20200 + ((noc as usize) << 16);
        let mut out = [0; 8];
        for (v, k) in out.iter_mut().zip([14, 5, 2, 12, 10, 1, 16 + id, 32 + id]) {
            *v = self.read(tile(i), base + 4 * k)?;
        }
        if out[6] > 255 || out[7] > 255 {
            return Err(Error::other("NIU counters unavailable"));
        }
        Ok(out)
    }
    fn verify_reset(&mut self, i: usize) -> Result<()> {
        if self.read(tile(i), RESET)? != STOP {
            return Err(Error::other(format!(
                "tile {i} soft reset not acknowledged"
            )));
        }
        Ok(())
    }
    // Keep ordinary cached stores outside the loop of volatile UC writes.
    // In particular, retire the image once for the entire reset group.
    #[inline]
    fn reset_word(&mut self, i: usize, value: u32) -> Result<()> {
        if let Some(w) = self.controls.get(i) {
            unsafe {
                w.map.word(RESET % SIZE).write_volatile(value);
            }
            Ok(())
        } else {
            self.write(tile(i), RESET, value)
        }
    }
    fn stop(&mut self) -> Result<()> {
        let Some(tiles) = self.running else {
            return Err(Error::other("no live reset target"));
        };
        self.retained = None;
        if self.broadcast.controls(tiles) {
            self.broadcast.control(RESET, STOP);
        }
        let mut result = Ok(());
        for i in Tiles(self.broadcast.unicast(tiles)).indices() {
            if let Err(e) = self.reset_word(i, STOP) {
                result = Err(self.transport_failure(e));
                if self.running.is_none() {
                    break;
                }
            }
        }
        if result.is_ok() {
            // Even the shared UC aperture may be reused without a TLB
            // ioctl (notably a one-tile sequence). Drain the last posted
            // reset before callers can reuse L1 or release the aperture.
            unsafe { _mm_mfence() };
            let last = 127 - tiles.0.leading_zeros() as usize;
            self.verify_reset(last)
                .map_err(|e| self.transport_failure(e))?;
            self.running = None;
        }
        result
    }
    /// Load an application and its per-tile mailbox, release all five harts,
    /// signal start, and poll completion. No dispatcher is installed.
    ///
    /// # Safety
    /// The caller must own the entire card and trust the image and arguments.
    /// Device code has unrestricted NoC access.
    pub unsafe fn launch<const N: usize>(
        &mut self,
        code: &[u8],
        ctrl: usize,
        args: &mut [[u32; N]],
        timeout: Duration,
    ) -> Result<Duration> {
        unsafe { self.launch_on(Tiles::ALL, code, ctrl, args, timeout) }
    }
    /// Start only selected tiles. Mailboxes use global tile indices.
    /// # Safety
    /// Same as launch. The supplied program must support this tile set.
    pub unsafe fn launch_on<const N: usize>(
        &mut self,
        tiles: Tiles,
        code: &[u8],
        ctrl: usize,
        args: &mut [[u32; N]],
        timeout: Duration,
    ) -> Result<Duration> {
        unsafe { self.launch_paced(tiles, code, ctrl, args, timeout, LaunchPacing::IMMEDIATE) }
    }
    /// # Safety
    /// Same as launch_on. Every tile must tolerate the start skew.
    pub(crate) unsafe fn launch_paced<const N: usize>(
        &mut self,
        tiles: Tiles,
        code: &[u8],
        ctrl: usize,
        args: &mut [[u32; N]],
        timeout: Duration,
        default: LaunchPacing,
    ) -> Result<Duration> {
        self.stage(tiles, code, ctrl, args)?;
        self.run_staged(tiles, ctrl, args, timeout, default, During::IDLE)
    }
    fn run_staged<const N: usize>(
        &mut self,
        tiles: Tiles,
        ctrl: usize,
        args: &mut [[u32; N]],
        timeout: Duration,
        default: LaunchPacing,
        during: During<'_>,
    ) -> Result<Duration> {
        self.running = Some(tiles);
        let result = self.execute(
            tiles,
            ctrl,
            args,
            timeout,
            self.pacing.unwrap_or(default),
            during,
        );
        let result = result.map_err(|e| self.transport_failure(e));
        if self.running.is_none() {
            return result;
        }
        let reset = Instant::now();
        self.failed = true;
        self.stop()?;
        self.failed = result.is_err();
        self.stats.reset = reset.elapsed();
        if !self.sequences.is_empty() && result.is_ok() {
            let (start, end) = self.interval.unwrap();
            for span in &mut self.sequences {
                span.record(start, end, &self.stats);
            }
        }
        result
    }
    fn stage<const N: usize>(
        &mut self,
        tiles: Tiles,
        code: &[u8],
        ctrl: usize,
        args: &[[u32; N]],
    ) -> Result<()> {
        self.stage_image(tiles, code, ctrl, args, None)
    }
    fn stage_image<const N: usize>(
        &mut self,
        tiles: Tiles,
        code: &[u8],
        ctrl: usize,
        args: &[[u32; N]],
        prepared: Option<bool>,
    ) -> Result<()> {
        self.healthy()?;
        if self.running.is_some()
            || args.len() != TILES
            || N < 2
            || !ctrl.is_multiple_of(4)
            || !(0x410..=0x180000).contains(&ctrl)
            || N > (0x180000 - ctrl) / 4
            || !(0x410..=0x180000).contains(&code.len())
            || !code.len().is_multiple_of(4)
            || code[16..32].iter().any(|&x| x != 0)
            || code.iter().skip(ctrl).take(4 * N).any(|&x| x != 0)
            || tiles.indices().any(|i| args[i][0] != 0 || args[i][1] != 0)
        {
            return Err(Error::other("invalid launch"));
        }
        self.retained = None;
        self.completions.disarm();
        self.stats = LaunchStats::default();
        let setup = Instant::now();
        let defer_args = prepared.is_some();
        let dma = if let Some(capable) = prepared {
            let selected = self.select_completion(tiles, capable, false)?;
            self.stats.completion = setup.elapsed();
            selected
        } else {
            false
        };
        let plan = Instant::now();
        self.plan_broadcast(
            tiles,
            if prepared == Some(true) {
                code.len()
            } else {
                0
            },
            dma,
        )?;
        self.stats.routing = plan.elapsed();
        let windows = Instant::now();
        // The packed DMA path drains through the last unicast address.
        // The setup probe checks every other worker's program and descriptor.
        let compact = dma && self.use_argument_table(tiles);
        let fixed = if compact && self.broadcast.scan {
            tiles.last()
        } else if compact {
            Tiles(self.broadcast.tails())
        } else {
            tiles
        };
        self.reserve_launch_windows(fixed)?;
        self.stats.windows = windows.elapsed();
        if defer_args && tiles.0.count_ones() > 1 && !self.broadcast.controls(tiles) {
            let control = Instant::now();
            self.pin_reset_targets(tiles)?;
            self.stats.windows += control.elapsed();
        }
        const BOOT: [(usize, u32); 6] = [
            (0x78, 0x200),
            (0x7c, 0x300),
            (0x80, 0x400),
            (0x84, 7),
            (0x88, 0x100),
            (0x8c, 1),
        ];
        if self.broadcast.controls(tiles) {
            for (off, value) in BOOT {
                self.broadcast.control(RESET + off, value);
            }
            unsafe { _mm_mfence() };
        }
        // Boot while all targets are held in reset. Keep UC stores
        // together, separate from WC image upload and verification.
        for i in Tiles(self.broadcast.unicast(tiles)).indices() {
            if let Some(w) = self.controls.get(i) {
                for (off, value) in BOOT {
                    unsafe { w.map.word((RESET + off) % SIZE).write_volatile(value) };
                }
            } else {
                for (off, value) in BOOT {
                    self.write(tile(i), RESET + off, value)?;
                }
            }
        }
        unsafe { _mm_mfence() };
        let shared = self.broadcast.matches(tiles) && code.len() <= LAUNCH_BYTES;
        let scattered = !shared
            && dma
            && code.len() <= LAUNCH_BYTES
            && tiles.0.count_ones() >= 8
            && tiles.indices().all(|i| self.mailboxes.get(i).is_some());
        if shared {
            let t = Instant::now();
            self.broadcast.payload(0, &code[..16]);
            self.broadcast.payload(32, &code[32..]);
            self.traffic.code += self.launch_rectangles() * (code.len() - 16);
            self.stats.code += t.elapsed();
        }
        if scattered {
            self.check_scattered(tiles, code.len())?;
            let start = Instant::now();
            for i in tiles.indices() {
                let w = self.mailboxes.get(i).unwrap();
                w.stage(0, &code[..16]);
                w.stage(32, &code[32..]);
            }
            unsafe { _mm_mfence() };
            self.traffic.code += tiles.0.count_ones() as usize * (code.len() - 16);
            self.stats.code += start.elapsed();
        }
        let gathered = dma && (shared || scattered) && self.probe_setup(tiles, code)?;
        if !gathered {
            for i in tiles.indices() {
                let words = &args[i];
                let begin = Instant::now();
                let xy = tile(i);
                if shared || scattered {
                    self.check_program_ends(i, code)?;
                } else {
                    self.put(xy, 0, &code[..16])?;
                    self.put(xy, 32, &code[32..])?;
                    self.traffic.code += code.len() - 16;
                }
                self.stats.code += begin.elapsed();
                if dma {
                    let begin = Instant::now();
                    self.install_descriptor(i)?;
                    self.stats.completion += begin.elapsed();
                }
                if !defer_args {
                    let mid = Instant::now();
                    self.put(xy, ctrl, bytes(words))?;
                    self.stats.arguments += mid.elapsed();
                    self.traffic.arguments += 4 * N;
                }
                if !defer_args && unsafe { self.mailbox_word(i, ctrl + 4)?.read_volatile() } != 0 {
                    return Err(self.transport_failure(Error::other("stale completion")));
                }
            }
        }
        if dma {
            self.arm_completion();
        }
        self.stats.arguments += self.stats.completion;
        self.stats.setup = setup.elapsed();
        Ok(())
    }
    fn execute<const N: usize>(
        &mut self,
        tiles: Tiles,
        ctrl: usize,
        args: &mut [[u32; N]],
        timeout: Duration,
        pacing: LaunchPacing,
        during: During<'_>,
    ) -> Result<Duration> {
        let ticket = self.completions.ticket();
        if ticket != 1 && (ctrl != 0xb000 || N != 16) {
            return Err(Error::other("invalid ticketed ABI"));
        }
        self.sample_phase(Phase::Before)?;
        let release = Instant::now();
        self.retained = None;
        if self.broadcast.controls(tiles) {
            self.broadcast.control(RESET, 0);
        }
        for i in Tiles(self.broadcast.unicast(tiles)).indices() {
            self.reset_word(i, 0)?;
        }
        unsafe { _mm_mfence() };
        let start = Instant::now();
        self.stats.release = start.duration_since(release);
        if self.broadcast.matches(tiles)
            && ctrl <= LAUNCH_BYTES - 4
            && (pacing.group == TILES || pacing.gap.is_zero())
        {
            self.broadcast.signal(ctrl, ticket);
        } else if pacing.group == TILES || pacing.gap.is_zero() {
            for i in tiles.indices() {
                unsafe { self.mailbox_word(i, ctrl)?.write_volatile(ticket) }
            }
        } else {
            for (rank, i) in tiles.indices().enumerate() {
                if rank != 0 && rank.is_multiple_of(pacing.group) {
                    unsafe { _mm_mfence() };
                    let since = Instant::now();
                    while since.elapsed() < pacing.gap {
                        core::hint::spin_loop();
                    }
                }
                unsafe { self.mailbox_word(i, ctrl)?.write_volatile(ticket) }
            }
        }
        // Flush start signals on every WC aperture before polling L1.
        unsafe { _mm_mfence() };
        let wait = Instant::now();
        self.stats.signal = wait.duration_since(start);
        if let Some(task) = during.task {
            // Also fail closed on unwinding through an external Rust caller.
            // The DMA area must remain inaccessible until completion.
            self.failed = true;
            task();
            self.failed = false;
        }
        if !during.park.is_zero() {
            let park = during
                .park
                .saturating_sub(wait.elapsed())
                .min(timeout.saturating_sub(start.elapsed()));
            let request = Timespec {
                tv_sec: park.as_secs() as i64,
                tv_nsec: park.subsec_nanos() as i64,
            };
            // An interruption is a reason to start polling early. Even on
            // sleep failure we still need to drain the in-flight transfer.
            let _ = nanosleep(&request);
        }
        if !self.poll_delay.is_zero() {
            let delay = self
                .poll_delay
                .min(timeout.saturating_sub(self.stats.signal));
            while wait.elapsed() < delay {
                core::hint::spin_loop()
            }
        }
        if ticket != 1 {
            self.wait_dma(tiles, start, timeout)?;
        } else {
            for i in tiles.indices() {
                loop {
                    match unsafe { self.mailbox_word(i, ctrl + 4)?.read_volatile() } {
                        1 => break,
                        0 if start.elapsed() < timeout => {
                            if self.sampling.is_some() {
                                self.sample_phase(Phase::Running)?;
                            }
                        }
                        status => {
                            return Err(Error::other(format!(
                                "tile {i} timeout or fault, status {status:#x}"
                            )));
                        }
                    }
                }
            }
            unsafe { _mm_mfence() };
        }
        let end = Instant::now();
        self.stats.wait = end.duration_since(wait);
        self.interval = Some((start, end));
        self.sample_phase(Phase::After)?;
        let elapsed = end.duration_since(start);
        for i in tiles.indices() {
            let words = &mut args[i];
            self.traffic.status += 4 * N.min(119);
            // Status was acknowledged separately. Read the contiguous
            // mailbox payload in bursts using the separate WC TLB.
            let n = N.min(119);
            if ticket != 1 {
                self.completions.read(i, words);
            } else {
                self.burst(tile(i), ctrl, &mut words[..n])?;
            }
        }
        self.stats.counters = end.elapsed();
        Ok(elapsed)
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        if self.running.is_some() {
            let _ = self.stop();
        }
        // All mappings drop before fd. KMD releases the TLB on close.
    }
}
fn bank_xy(b: usize) -> Coord {
    assert!(b < 8);
    (17 + b / 4, 12 + 3 * (b % 4))
}
fn bytes<T: Copy>(data: &[T]) -> &[u8] {
    // All caller types are numeric words or arrays of those words, with no padding.
    unsafe { core::slice::from_raw_parts(data.as_ptr().cast(), core::mem::size_of_val(data)) }
}

// Aligned source on WC memory. Read a full cache line at a time. The host
// destination is only guaranteed to be aligned for f64.
#[target_feature(enable = "avx2")]
unsafe fn stream_read(dst: *mut u8, src: *const u8, bytes: usize) {
    use core::arch::x86_64::{_mm256_storeu_si256, _mm256_stream_load_si256};
    for i in (0..bytes).step_by(64) {
        unsafe {
            let lo = _mm256_stream_load_si256(src.add(i).cast());
            let hi = _mm256_stream_load_si256(src.add(i + 32).cast());
            _mm256_storeu_si256(dst.add(i).cast(), lo);
            _mm256_storeu_si256(dst.add(i + 32).cast(), hi);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[test]
    fn coordinates() {
        for i in 0..TILES {
            assert_eq!(tile_index(tile(i)), Some(i));
        }
        for b in 0..8 {
            assert!(tile_index(bank_xy(b)).is_none());
        }
        for xy in [
            (8, 2),
            (9, 4),
            (0, 3),
            (1, 1),
            (3, 12),
            (usize::MAX, usize::MAX),
        ] {
            assert!(tile_index(xy).is_none());
        }
        assert_eq!(
            Tiles::new([119, 6, 7, 0])
                .unwrap()
                .coords()
                .collect::<alloc::vec::Vec<_>>(),
            [(1, 2), (7, 2), (10, 2), (14, 11)]
        );
    }
    // The raw ABI can place the start and status words anywhere in L1.
    // A 64 KiB WC mapping cannot be used beyond its last word, even
    // when the same rectangle can multicast boot and reset registers.
    fn raw_mailboxes() -> Result<()> {
        let mut d = Device::open()?;
        let selected = Tiles::new(0..8)?;
        let start = d.traffic();
        for (ctrl, len) in [
            (LAUNCH_BYTES - 4, 0x410),
            (LAUNCH_BYTES, 0x410),
            (0x180000 - 64, LAUNCH_BYTES + 64),
        ] {
            let mut code = alloc::vec![0u32;len/4];
            // BRISC echoes go to status. Never touch 0x10..0x1f.
            let base = ((ctrl + 0x800) & !0xfff) as u32;
            code[..3].copy_from_slice(&[
                base | 0x2b7,                    // lui t0,hi(ctrl)
                ((ctrl as u32) << 20) | 0x28293, // addi t0,t0,lo(ctrl)
                0x0180_006f,                     // j 32
            ]);
            code[8..13].copy_from_slice(&[
                0x0330_000f, // fence rw,rw
                0x0002_a303, // lw t1,0(t0)
                0xfe03_0ce3, // beq t1,zero,-8
                0x0062_a223, // sw t1,4(t0)
                0x0000_006f, // j .
            ]);
            for hart in 1..5 {
                code[hart * 64] = 0x6f; // j .
            }
            *code.last_mut().unwrap() = 0xaaf3_55da;
            let mut rows = [[0x1248_ffff; 16]; TILES];
            for (i, row) in rows.iter_mut().enumerate() {
                row[..3].copy_from_slice(&[0, 0, i as u32]);
            }
            unsafe {
                d.launch_on(
                    selected,
                    bytes(&code),
                    ctrl,
                    &mut rows,
                    Duration::from_secs(1),
                )?;
            }
            assert_eq!(d.launch_bulk_rectangles(), 1);
            for (i, row) in rows.iter().enumerate() {
                let expected = u32::from(i < 8);
                assert_eq!(row[..3], [expected, expected, i as u32]);
                assert_eq!(row[3..], [0x1248_ffff; 13]);
            }
            d.verify_idle(Tiles::ALL)?;
        }
        assert_eq!(d.traffic().probes, start.probes);
        Ok(())
    }

    pub(crate) fn selection() {
        raw_mailboxes().unwrap();
        broadcast::mixed_windows().unwrap();
        prepared::table::check_columns().unwrap();
        probe::hardware().unwrap();
        completion::rollover();
        prepared::table::reject_corrupt_extension();
        let mut dev = Device::open().unwrap();
        assert!(dev.set_launch_window_limit(121).is_err());
        dev.set_launch_window_limit(1).unwrap();
        assert_eq!(dev.reserve_launch_windows(Tiles::ALL).unwrap(), 1);
        let mut data = [0u32; 32];
        // Span the end of the partial WC mapping in one request.
        for i in [0, 119] {
            let values = core::array::from_fn::<_, 32, _>(|x| ((i as u32) << 16) + x as u32);
            dev.put(tile(i), LAUNCH_BYTES - 64, bytes(&values)).unwrap();
            dev.burst(tile(i), LAUNCH_BYTES - 64, &mut data).unwrap();
            assert_eq!(values, data);
        }
        let untouched = [1, 11, 12, 118];
        // Sentinel values at a mailbox word and the first entry point.
        for i in untouched {
            dev.write(tile(i), 0xb008, 0xabc000 + i as u32).unwrap();
            dev.write(tile(i), 0, 0x110000 + i as u32).unwrap();
        }
        let result = crate::scale_on(&mut dev, Tiles::new([0, 119]).unwrap(), &[1; TILES]).unwrap();
        assert_eq!(dev.launch_windows(), 1);
        dev.set_launch_window_limit(0).unwrap();
        assert_eq!(dev.launch_windows(), 0);
        assert_eq!(result[119], [120, 240, 360, 480, 600]);
        for i in untouched {
            assert_eq!(result[i], [0; 5]);
            assert_eq!(dev.read(tile(i), RESET).unwrap(), STOP);
            assert_eq!(dev.read(tile(i), 0xb008).unwrap(), 0xabc000 + i as u32);
            assert_eq!(dev.read(tile(i), 0).unwrap(), 0x110000 + i as u32);
        }
    }
}

mod telemetry;
mod x280;
pub use telemetry::{ClockDecision, ClockLimit, Phase, Sample, Telemetry, Trace};
pub use x280::X280Status;
#[cfg(feature = "x280")]
pub use x280::{
    X280, X280Address, X280Config, X280CopyMethod, X280CopyPlan, X280CopyReport, X280CopyTicket,
    X280Job, X280Prefetch, X280Target, X280Ticket, X280Trap, X280Window,
};

mod raw;
pub use raw::Memory;

mod worker;
#[cfg(feature = "x280")]
pub use worker::Delegated;
pub use worker::graph::{
    CommandGraph, CommandQueue, Completion, Controller, Event, GraphRun, GraphTiming, JobInput,
    Until,
};
pub use worker::{Publication, Worker, WorkerImage, WorkerMode};

mod topology;
pub use topology::{GddrPath, LinkLoad, Node, Routes, Topology};
