//! A KMD-allocated, coherent DMA buffer associated with this open file.
//! Only the NoC mapping returned by ALLOCATE_DMA_BUF is usable by BRISC.
use super::*;
use crate::dataflow::{Dram, Noc};
use prepared::RetainedImage;
mod batch;

pub(super) fn transfer_image() -> crate::Kernel {
    host_copy_image()
}

const PAGE: usize = 4096;
const MAX_BYTES: usize = 256 << 20;
const NOC_DMA: u64 = 2;
const IATU: u64 = 4; // Blackhole non-relaxed, snooping PCIe translation

pub(super) struct Buffer {
    pub(super) map: Map,
    pub(super) noc: u64,
}

fn check_mapping(noc: u64, size: usize) -> Result<()> {
    if noc >> 58 != IATU
        || !noc.is_multiple_of(PAGE as u64)
        || size == 0
        || size > MAX_BYTES
        || !size.is_multiple_of(PAGE)
        || (noc + size as u64 - 1) >> 58 != IATU
    {
        return Err(Error::other("invalid Blackhole KMD DMA mapping"));
    }
    Ok(())
}
fn unavailable(e: rustix::io::Errno) -> bool {
    use rustix::io::Errno;
    matches!(
        e,
        Errno::NOTTY
            | Errno::INVAL
            | Errno::OPNOTSUPP
            | Errno::NOMEM
            | Errno::NOSPC
            | Errno::ACCESS
            | Errno::PERM
    )
}

impl Device {
    /// Size of the coherent allocation retained for this open handle.
    pub fn host_dma_capacity(&self) -> Option<usize> {
        self.dma.as_ref().map(|b| b.map.1)
    }
    /// Optional allocation only. Never convert a transfer fault, lost
    /// PCIe state or descriptor mismatch into an automatic PIO retry.
    pub(crate) fn try_host_dma(&mut self, bytes: usize) -> Result<Option<usize>> {
        if let Some(cap) = self.host_dma_capacity() {
            return Ok(Some(cap));
        }
        self.allocate_dma(bytes, true)
    }
    /// Allocate a coherent host buffer with the driver's NoC translation.
    /// Size is rounded up to 4 KiB. The buffer is retained until this handle
    /// closes. Subsequent requests at or below its capacity reuse it.
    pub fn reserve_host_dma(&mut self, bytes: usize) -> Result<usize> {
        self.allocate_dma(bytes, false)?
            .ok_or_else(|| Error::other("KMD DMA is unavailable"))
    }
    fn allocate_dma(&mut self, bytes: usize, optional: bool) -> Result<Option<usize>> {
        self.healthy()?;
        if self.running.is_some() || bytes == 0 || bytes > MAX_BYTES {
            return Err(Error::other(
                "DMA allocation requires idle harts and 1..=256 MiB of storage",
            ));
        }
        if let Some(buf) = &self.dma {
            if bytes > buf.map.1 {
                return Err(Error::other("request exceeds this handle's DMA allocation"));
            }
            return Ok(Some(buf.map.1));
        }
        if let Some(buffer) = self.allocate_coherent(bytes, optional, 0)? {
            let size = buffer.map.1;
            self.dma = Some(buffer);
            Ok(Some(size))
        } else {
            Ok(None)
        }
    }
    pub(super) fn allocate_coherent(
        &mut self,
        bytes: usize,
        optional: bool,
        index: u8,
    ) -> Result<Option<Buffer>> {
        self.healthy()?;
        if self.running.is_some() || bytes == 0 || bytes > MAX_BYTES {
            return Err(Error::other("invalid coherent buffer allocation"));
        }
        let state = PciState::read()?;
        if !state.memory_enabled() {
            return Err(self.transport_failure(Error::other(state.describe())));
        }
        if !state.bus_master() {
            if optional {
                return Ok(None);
            }
            return Err(Error::other("DMA requires PCI bus mastering enabled"));
        }
        // KMD ioctl.h: 24-byte input (explicit index, mapping requested),
        // 40-byte output. The host physical address/IOVA is never used.
        let size = bytes.next_multiple_of(PAGE);
        let mut args = [0u64; 8];
        args[0] = size as u64 | (u64::from(index) << 32) | (NOC_DMA << 40);
        if let Err(e) = unsafe { ioctl(&self.fd, Updater::<0xfa03, _>::new(&mut args)) } {
            if unavailable(e) && PciState::read().is_ok_and(PciState::memory_enabled) {
                return if optional { Ok(None) } else { Err(e.into()) };
            }
            return Err(self.transport_failure(e.into()));
        }
        if args[5] != size as u64 || args[4] == 0 || !args[4].is_multiple_of(PAGE as u64) {
            return Err(Error::other("unexpected DMA allocation result"));
        }
        let noc = args[6];
        // Drivers predating the NoC flag may ignore it.
        if optional && noc == 0 {
            return Ok(None);
        }
        check_mapping(noc, size)?;
        let map = Map::new(&self.fd, size, args[4])?;
        // Fully initialize the region before either agent can read it.
        unsafe {
            core::ptr::write_bytes(map.0, 0, size);
            _mm_mfence();
        }
        Ok(Some(Buffer { map, noc }))
    }
}
#[cfg(test)]
#[test]
fn dma_mapping_bounds() {
    let a = IATU << 58;
    let end = (IATU + 1) << 58;
    assert!(check_mapping(a, 4096).is_ok());
    assert!(check_mapping(end - 4096, 4096).is_ok());
    for (addr, size) in [
        (0, 4096),
        (a, 0),
        (a, 4095),
        (a + 64, 4096),
        (end, 4096),
        (end - 4096, 8192),
        (u64::MAX, 4096),
        (a, MAX_BYTES + 1),
    ] {
        assert!(check_mapping(addr, size).is_err());
    }
}

#[tt_bare_macros::kernel(zba_zbb, module = "device/host_port.rs")]
fn host_copy(tile: u32, hart: u32, job: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    use tt::{Dram, Local, Noc};
    let a = unsafe { (0xb038 as *const u32).read_volatile() };
    let b = unsafe { (0xb03c as *const u32).read_volatile() };
    let bytes = b & !63;
    let packet = 1 << (a & 31);
    let vc1 = a & 32 != 0;
    let size = 1 << ((b >> 1) & 31);
    let (gddr, pcie) = if b & 1 == 0 {
        (Noc::Zero, Noc::One)
    } else {
        (Noc::One, Noc::Zero)
    };
    let bank = job & 7;
    let port = job >> 3 & 3;
    let upload = job & 32 != 0;
    let addr = job & !63;
    assert!((1024..=131072).contains(&size));
    let host = host_port::HostPort::new(tile, pcie, a & !63, bytes, packet);
    // Three valid ports leave code 3 for a list of explicit bank spans.
    if port == 3 {
        unsafe { host.copy_list(tile, gddr, upload, job >> 6, size, vc1) }
        return bytes;
    }
    Dram::via(bank, port, addr, bytes).unwrap();
    unsafe {
        tt::transfers_on(tile, gddr, |q| {
            if vc1 {
                q.set_gddr_vc(tt::GddrVc::UNICAST_VC1);
            }
            let chunk = |i: u32| {
                let off = i * size;
                let n = size.min(bytes - off);
                let buf = Local::new(0x20000 + ((i & 1) << 17), n).unwrap();
                let dev = Dram::via(bank, port, addr + off, n).unwrap();
                (off, buf, dev)
            };
            let count = bytes.div_ceil(size);
            if upload {
                // Keep PCIe reads in flight on two independent IDs. Before
                // refilling the older buffer, drain its GDDR6 write.
                let mut pending = None;
                for i in 0..=count {
                    if let Some(e) = pending.take() {
                        q.wait(e).unwrap();
                    }
                    if i < count {
                        let (off, buf, _) = chunk(i);
                        host.issue(i & 1, false, off, buf);
                    }
                    if i != 0 {
                        let (_, buf, dev) = chunk(i - 1);
                        host.wait((i - 1) & 1);
                        pending = Some(q.write(gddr, buf, dev).unwrap());
                    }
                }
                if let Some(e) = pending {
                    q.wait(e).unwrap();
                }
            } else {
                for i in 0..count {
                    let (off, buf, dev) = chunk(i);
                    if i >= 2 {
                        host.wait(i & 1);
                    }
                    let ready = q.read(gddr, dev, buf).unwrap();
                    q.wait(ready).unwrap();
                    host.issue(i & 1, true, off, buf);
                    if i + 1 == count {
                        host.finish_writes(buf);
                    }
                }
            }
            assert_eq!(q.counters().waited, bytes.div_ceil(size));
            bytes
        })
    }
}

/// Own the staging area and one prepared BRISC kernel for synchronous
/// transfers. Safe slices cannot overlap a live transfer.
pub struct HostDma<'a> {
    kernel: PreparedKernel<'a>,
    worker: usize,
    size: u32,
    packet: u32,
    park: Duration,
    gddr_vc1: bool,
}
fn disjoint(
    dma: core::ops::Range<usize>,
    local: &core::ops::Range<usize>,
    capacity: usize,
) -> Result<()> {
    if dma.start >= dma.end
        || dma.end > capacity
        || local.start >= local.end
        || local.end > capacity
        || (local.start < dma.end && dma.start < local.end)
    {
        return Err(Error::other("invalid or overlapping DMA subrange"));
    }
    Ok(())
}
fn dma_range(offset: u32, bytes: u32, capacity: usize) -> Result<()> {
    if (offset | bytes) & 63 != 0
        || bytes == 0
        || offset as usize >= capacity
        || bytes as usize > capacity - offset as usize
    {
        return Err(Error::other(
            "DMA range must be 64-byte aligned and inside the allocation",
        ));
    }
    Ok(())
}
impl Device {
    /// Stage an image for copies between this buffer and one or more
    /// GDDR6 banks. The worker uses L1 from 0x10000 through 0x5ffff.
    pub fn prepare_host_dma(&mut self, worker: usize, bytes: usize) -> Result<HostDma<'_>> {
        let tiles = Tiles::new([worker])?;
        let capacity = self.reserve_host_dma(bytes)?;
        // Only consecutive calls on this worker can keep the host DMA
        // descriptor. Another kernel may use 0x10000 as local or peer
        // scratch even when it leaves this worker's image intact.
        let consecutive = self.retained == Some((RetainedImage::Host, tiles));
        let (mut kernel, _) = self.prepare_retained(tiles, RetainedImage::Host)?;
        if !consecutive {
            let begin = Instant::now();
            let d = &mut *kernel.device;
            let base = d.dma.as_ref().unwrap().noc;
            let (lo, hi, len) = (base as u32, (base >> 32) as u32, capacity as u32);
            let descriptor = [lo, hi, len, !lo, !hi, !len];
            d.put(tile(worker), 0x10000, super::bytes(&descriptor))?;
            let mut check = [0u32; 6];
            d.burst(tile(worker), 0x10000, &mut check)?;
            if check != descriptor {
                return Err(d.transport_failure(Error::other("DMA descriptor mismatch")));
            }
            d.traffic.arguments += core::mem::size_of_val(&descriptor);
            kernel.extra_arguments += begin.elapsed();
        }
        Ok(HostDma {
            kernel,
            worker,
            size: 32768,
            packet: 16384,
            park: Duration::ZERO,
            gddr_vc1: false,
        })
    }
}

impl HostDma<'_> {
    /// Pin the GDDR6 side of subsequent transfers to request VC 1.
    /// PCIe keeps its own fixed VC on the opposite NoC.
    pub fn set_gddr_vc1(&mut self, enabled: bool) {
        self.gddr_vc1 = enabled;
    }
    pub fn last_launch(&self) -> LaunchStats {
        self.kernel.last_launch()
    }
    pub fn traffic(&self) -> Traffic {
        self.kernel.traffic()
    }
    pub fn buffer(&mut self) -> Result<&mut [u8]> {
        let d = &mut self.kernel.device;
        d.healthy()?;
        let mem = &mut d.dma.as_mut().unwrap().map;
        // The kernel has stopped, all posted writes have been flushed, the
        // region was initialized on allocation and this borrow is exclusive.
        Ok(unsafe { core::slice::from_raw_parts_mut(mem.0, mem.1) })
    }
    /// Chunk per L1 buffer and maximum packet payload on the PCIe leg.
    pub fn set_sizes(&mut self, chunk: u32, packet: u32) -> Result<()> {
        if !chunk.is_power_of_two()
            || !(1024..=131072).contains(&chunk)
            || !packet.is_power_of_two()
            || !(1024..=16384).contains(&packet)
        {
            return Err(Error::other("invalid DMA chunk or packet size"));
        }
        self.size = chunk;
        self.packet = packet;
        Ok(())
    }
    /// Optionally give the CPU back to the scheduler before polling.
    /// Included in wall time. Oversleep can increase tail latency. The
    /// default is zero (busy poll) and affects no other device operation.
    pub fn set_sleep_before_poll(&mut self, duration: Duration) {
        self.park = duration;
    }
    /// Stage a slice at the beginning of the DMA allocation and upload it.
    ///
    /// # Safety
    /// As for upload, own the destination and exclude other accesses.
    pub unsafe fn upload_from(&mut self, data: &[u8], dst: Dram, noc: Noc) -> Result<()> {
        let buf = self.buffer()?;
        if data.len() != dst.bytes() as usize || data.len() > buf.len() {
            return Err(Error::other(
                "upload slice length mismatch or insufficient DMA space",
            ));
        }
        buf[..data.len()].copy_from_slice(data);
        unsafe { self.upload(0, dst, noc) }
    }
    /// Download and copy from the beginning of the allocation to a slice.
    ///
    /// # Safety
    /// As for download, own the source and complete all prior writes.
    pub unsafe fn download_into(&mut self, src: Dram, data: &mut [u8], noc: Noc) -> Result<()> {
        if data.len() != src.bytes() as usize {
            return Err(Error::other("download slice length mismatch"));
        }
        unsafe {
            self.download(src, 0, noc)?;
        }
        data.copy_from_slice(&self.buffer()?[..data.len()]);
        Ok(())
    }
    /// Copy from the host buffer to GDDR6. Select the NoC for GDDR6.
    ///
    /// # Safety
    /// The caller owns dst and must exclude all other accesses to it.
    pub unsafe fn upload(&mut self, offset: u32, dst: Dram, noc: Noc) -> Result<()> {
        self.transfer(true, offset, &[dst], noc, None)
    }
    /// Copy from GDDR6 to the host buffer, including the PCIe read fence.
    ///
    /// # Safety
    /// The caller owns src and must complete all writes before this call.
    pub unsafe fn download(&mut self, src: Dram, offset: u32, noc: Noc) -> Result<()> {
        self.transfer(false, offset, &[src], noc, None)
    }
    // Only expose a disjoint subrange to the host. Its borrow ends
    // before we can reuse it. Same safety contract as upload/download.
    pub(crate) unsafe fn transfer_while(
        &mut self,
        upload: bool,
        offset: u32,
        span: Dram,
        noc: Noc,
        local: core::ops::Range<usize>,
        task: impl FnMut(&mut [u8]),
    ) -> Result<()> {
        unsafe { self.transfer_batch_while(upload, offset, &[span], noc, local, task) }
    }

    fn transfer(
        &mut self,
        upload: bool,
        offset: u32,
        spans: &[Dram],
        noc: Noc,
        task: Option<&mut dyn FnMut()>,
    ) -> Result<()> {
        let begin = Instant::now();
        self.kernel.device.healthy()?;
        let n = batch::total(spans)?;
        dma_range(offset, n, self.kernel.device.dma.as_ref().unwrap().map.1)?;
        let job = if let [span] = spans {
            batch::encode(*span)
        } else {
            self.stage_list(spans)?;
            ((spans.len() as u32) << 6) | (3 << 3)
        };
        let args = [
            job | (u32::from(upload) << 5),
            offset | (u32::from(self.gddr_vc1) << 5) | self.packet.ilog2(),
            n | (self.size.ilog2() << 1) | noc as u32,
        ];
        unsafe { _mm_mfence() };
        let out = self.kernel.run_during(
            |_| args,
            During {
                park: self.park,
                task,
            },
            Duration::from_secs(3),
        )?;
        unsafe { _mm_mfence() };
        if out[self.worker] != [n, 0, 0, 0, 0] {
            return Err(self
                .kernel
                .device
                .transport_failure(Error::other("DMA completion mismatch")));
        }
        self.kernel.retain_image(RetainedImage::Host);
        let t = &mut self.kernel.device.traffic;
        if upload {
            t.upload += n as usize;
            t.upload_time += begin.elapsed();
        } else {
            t.download += n as usize;
            t.download_time += begin.elapsed();
        }
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn rejects_invalid_host_spans() {
    assert!(dma_range(0, 4096, 4096).is_ok());
    assert!(dma_range(4032, 64, 4096).is_ok());
    for (off, n) in [
        (16, 64),
        (0, 63),
        (64, 0),
        (4096, 64),
        (128, 4032),
        (u32::MAX - 63, 64),
        (128, u32::MAX - 63),
    ] {
        assert!(dma_range(off, n, 4096).is_err());
    }
}

#[cfg(test)]
#[test]
fn separate_cpu_and_dma_regions() {
    for good in [0..64, 256..512] {
        assert!(disjoint(64..256, &good, 512).is_ok());
    }
    for bad in [0..65, 0..512, 64..256, 128..192, 255..260, 0..0, 256..513] {
        assert!(disjoint(64..256, &bad, 512).is_err());
    }
    assert!(disjoint(64..1024, &(0..64), 512).is_err());
}

#[cfg(test)]
#[test]
fn only_allocation_or_support_errors_allow_fallback() {
    use rustix::io::Errno;
    for err in [
        Errno::NOMEM,
        Errno::NOSPC,
        Errno::INVAL,
        Errno::NOTTY,
        Errno::OPNOTSUPP,
    ] {
        assert!(unavailable(err));
    }
    for err in [Errno::IO, Errno::FAULT, Errno::NODEV, Errno::TIMEDOUT] {
        assert!(!unavailable(err));
    }
}
