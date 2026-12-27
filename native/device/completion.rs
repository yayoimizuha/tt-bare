//! Synchronous, per-worker DMA completion for generated kernels.
//! Two disjoint cache lines per tile. The BRISC acknowledges the payload
//! packet before writing a separate ticket on the ordered host route.
use super::*;

const STRIDE: usize = 512;
pub(super) mod command {
    include!("../../device/command.rs");
}
pub(super) use command::guard;
use command::{BATCH, DESCRIPTOR as DESC, PACKED};
pub(super) const BATCH_COUNT: usize = 16;
const DONE: usize = 68;
const CAPACITY: usize = STRIDE * TILES;
const FIRST: u32 = 0x8000_0001;
const LAST: u32 = 0x81ff_ff00;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompletionMode {
    /// Read status and return words from each tile's L1.
    Mailbox,
    /// Require a KMD coherent return buffer and a supporting kernel.
    Dma,
    /// Select using the kernel ABI, launch geometry and KMD availability.
    #[default]
    Auto,
}

#[derive(Default)]
pub(super) struct Completions {
    policy: CompletionMode,
    buffer: Option<host_dma::Buffer>,
    unavailable: bool,
    active: bool,
    ticket: u32,
    pub(super) tag: u32,
}
impl Completions {
    pub(super) fn disarm(&mut self) {
        self.active = false;
    }
    pub(super) fn ticket(&self) -> u32 {
        if self.active { self.ticket } else { 1 }
    }
    pub(super) fn next(&mut self, batch: bool, packed: bool, kind: u32) -> u32 {
        if !self.active {
            return 1;
        }
        debug_assert!(!batch || !packed && kind == 0);
        debug_assert!(kind <= command::REDUCTION);
        self.ticket &= command::MASK;
        if self.ticket == LAST {
            // No outstanding transactions. Skip any ticket that could
            // make the command guard look like a fault or a ready bit.
            let m = &self.buffer.as_ref().unwrap().map;
            for i in 0..TILES {
                unsafe { m.word(i * STRIDE + DONE).write_volatile(0) }
            }
            unsafe { _mm_mfence() };
            self.ticket = 0;
        }
        self.ticket = if self.ticket == 0 {
            FIRST
        } else {
            self.ticket + 1
        };
        self.ticket |= kind << command::EXTRA_SHIFT;
        if batch {
            self.ticket |= BATCH
        } else if packed {
            self.ticket |= PACKED;
        }
        self.ticket
    }
    pub(super) fn read_batch(&self, i: usize, rows: &mut [[[u32; 5]; TILES]]) {
        assert!(rows.len() <= BATCH_COUNT);
        let m = &self.buffer.as_ref().unwrap().map;
        let p = m.word(i * STRIDE + 128);
        for (j, out) in rows.iter_mut().enumerate() {
            unsafe { core::ptr::copy_nonoverlapping(p.add(j * 5), out[i].as_mut_ptr(), 5) }
        }
    }
    pub(super) fn read(&self, i: usize, words: &mut [u32]) {
        debug_assert!(words.len() == 16);
        let m = &self.buffer.as_ref().unwrap().map;
        // All tickets have been acquired and ordered by the caller.
        unsafe { core::ptr::copy_nonoverlapping(m.word(i * STRIDE), words.as_mut_ptr(), 16) }
    }
}
fn descriptor(base: u64, tile: usize) -> [u32; 16] {
    let addr = base + (tile * STRIDE) as u64;
    let lo = addr as u32;
    let hi = (addr >> 32) as u32;
    let mut row = [0; 16];
    row[..6].copy_from_slice(&[lo, hi, !lo, !hi, tile as u32, !(tile as u32)]);
    row
}
impl Device {
    /// Applies to subsequent prepared kernels. Direct raw images always
    /// use their original mailbox protocol. An allocated buffer stays
    /// separate from HostDma until the device handle closes.
    pub fn set_completion_mode(&mut self, mode: CompletionMode) -> Result<()> {
        if self.running.is_some() {
            return Err(Error::other("program still active"));
        }
        self.retained = None;
        self.completions.policy = mode;
        self.completions.disarm();
        Ok(())
    }
    /// Protocol selected by the most recent preparation.
    pub fn dma_completion(&self) -> bool {
        self.completions.active
    }
    pub(super) fn force_legacy(&self) -> bool {
        self.completions.policy == CompletionMode::Mailbox
    }
    pub(super) fn select_completion(
        &mut self,
        tiles: Tiles,
        capable: bool,
        batch: bool,
    ) -> Result<bool> {
        let policy = self.completions.policy;
        match policy {
            CompletionMode::Mailbox => return Ok(false),
            CompletionMode::Dma if !capable => {
                return Err(Error::other("kernel lacks the DMA completion ABI"));
            }
            CompletionMode::Auto
                if !capable
                    || (!batch
                        && tiles.0.count_ones() < 4
                        && self.completions.buffer.is_none())
                    || self.completions.unavailable =>
            {
                return Ok(false);
            }
            _ => (),
        }
        if self.completions.buffer.is_none() {
            let Some(buffer) =
                self.allocate_coherent(CAPACITY, policy == CompletionMode::Auto, 1)?
            else {
                self.completions.unavailable = true;
                return Ok(false);
            };
            self.completions.buffer = Some(buffer);
        }
        Ok(true)
    }
    pub(super) fn completion_descriptor(&self, i: usize) -> [u32; 16] {
        descriptor(self.completions.buffer.as_ref().unwrap().noc, i)
    }
    // Read all 64 bytes back through the same unicast window. A dense
    // launch can check code and descriptor with a single TLB selection.
    pub(super) fn install_descriptor(&mut self, i: usize) -> Result<()> {
        let desc = self.completion_descriptor(i);
        let (map, off) = self.bulk(tile(i), DESC, 64)?;
        unsafe {
            core::ptr::copy_nonoverlapping(desc.as_ptr(), map.word(off), 16);
        }
        self.traffic.arguments += 64;
        let mut actual = [0u32; 16];
        self.burst(tile(i), DESC, &mut actual)?;
        if actual != desc {
            return Err(self.transport_failure(Error::other(format!(
                "tile {i} completion descriptor mismatch"
            ))));
        }
        Ok(())
    }
    pub(super) fn arm_completion(&mut self) {
        self.completions.active = true;
    }
    pub(super) fn prepare_batch_completion(&mut self, tiles: Tiles) -> Result<()> {
        if self.select_completion(tiles, true, true)? {
            for i in tiles.indices() {
                self.install_descriptor(i)?;
            }
            self.arm_completion();
        }
        Ok(())
    }
    pub(super) fn wait_dma(
        &mut self,
        tiles: Tiles,
        start: Instant,
        timeout: Duration,
    ) -> Result<()> {
        let ticket = self.completions.ticket();
        let mut next_check = Duration::from_millis(1);
        for i in tiles.indices() {
            let flag = self
                .completions
                .buffer
                .as_ref()
                .unwrap()
                .map
                .word(i * STRIDE + DONE);
            while unsafe { flag.read_volatile() } != ticket {
                let elapsed = start.elapsed();
                if elapsed >= timeout {
                    return Err(Error::other(format!(
                        "tile {i} timeout waiting for DMA completion {ticket:#x}"
                    )));
                }
                if elapsed >= next_check {
                    // A panic may precede the epilogue. A lost device must
                    // not be probed via MMIO just to diagnose that failure.
                    let pci = PciState::read()?;
                    if !pci.memory_enabled() {
                        return Err(Error::other(pci.describe()));
                    }
                    if unsafe { self.mailbox_word(i, 0xb004)?.read_volatile() } == 2 {
                        return Err(Error::other(format!(
                            "tile {i} kernel fault before DMA completion"
                        )));
                    }
                    next_check = elapsed + Duration::from_millis(1);
                }
                if self.sampling.is_some() {
                    self.sample_phase(Phase::Running)?;
                }
                core::hint::spin_loop();
            }
        }
        unsafe { _mm_mfence() };
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn separated_tickets() {
    let base = 4u64 << 58 | 0xffff_f000;
    for i in 0..TILES {
        let [lo, hi, a, b, t, u, ..] = descriptor(base, i);
        assert_eq!(lo, !a);
        assert_eq!(hi, !b);
        assert_eq!(t, !u);
        let addr = u64::from(lo) | (u64::from(hi) << 32);
        assert_eq!(addr, base + (i * STRIDE) as u64);
        assert!(i * STRIDE + DONE + 4 <= CAPACITY);
        assert!(i * STRIDE + 128 + BATCH_COUNT * 20 <= CAPACITY);
        assert_ne!(guard(FIRST, i, [1, 2, 3]), guard(FIRST + 1, i, [1, 2, 3]));
    }
}

#[cfg(test)]
#[test]
fn descriptor_signatures() {
    let row = core::array::from_fn::<_, 240, _>(|i| i as u32);
    for kind in 1..=command::REDUCTION {
        let base = command::signature(kind, |i| row[i]);
        for word in 0..row.len() {
            let covered = if kind == command::REDUCTION {
                (16..32).contains(&word) || (88..96).contains(&word)
            } else {
                (16..16 + kind as usize * 16).contains(&word)
            };
            let altered = command::signature(kind, |i| row[i] ^ u32::from(i == word));
            assert_eq!(base != altered, covered, "kind {kind} word {word}");
        }
    }
    const {
        assert!(command::TABLE + TILES * 16 <= DESC);
    }
}
#[cfg(test)]
pub(super) fn rollover() {
    let mut d = Device::open().unwrap();
    d.set_completion_mode(CompletionMode::Dma).unwrap();
    let all = Tiles::ALL;
    let first = crate::scale_on(&mut d, all, &[1; TILES]).unwrap();
    assert_eq!(first[119][4], 600);
    // Force the counter to the end while actual committed FIRST results
    // are still present. The wrap must erase inactive workers too.
    d.completions.ticket = (LAST - 1) | BATCH;
    let few = Tiles::new(0..8).unwrap();
    let second = crate::scale_on(&mut d, few, &[2; TILES]).unwrap();
    assert_eq!(second[7][4], 45);
    assert_eq!(d.completions.ticket(), LAST | PACKED);
    let third = crate::scale_on(&mut d, few, &[3; TILES]).unwrap();
    assert_eq!(third[7][4], 50);
    assert_eq!(d.completions.ticket(), FIRST | PACKED);
    let m = &d.completions.buffer.as_ref().unwrap().map;
    for i in 8..TILES {
        assert_eq!(unsafe { m.word(i * STRIDE + DONE).read_volatile() }, 0);
    }
    let last = crate::scale_on(&mut d, all, &[4; TILES]).unwrap();
    assert_eq!(last[119][4], 615);
    d.verify_idle(all).unwrap();
}
