//! Host-contiguous transfers to scattered banks. List entries contain
//! only checked GDDR6 coordinates, addresses and lengths.
use super::*;

const MAX: usize = 256;
const LIST: usize = 0x10040;
const _: () = assert!(LIST + MAX * 8 <= 0x11000);

pub(super) fn encode(span: Dram) -> u32 {
    span.address() | span.bank() | (span.port() << 3)
}

pub(super) fn total(spans: &[Dram]) -> Result<u32> {
    if !(1..=MAX).contains(&spans.len()) {
        return Err(Error::other("expected 1..=256 DMA spans"));
    }
    spans.iter().try_fold(0u32, |sum, s| {
        sum.checked_add(s.bytes())
            .ok_or_else(|| Error::other("DMA list too large"))
    })
}

impl HostDma<'_> {
    /// Maximum number of spans accepted by upload_batch and download_batch.
    pub const MAX_BATCH: usize = MAX;

    /// Scatter a contiguous part of the host buffer into GDDR6 in list
    /// order. Overlapping destination bytes take the last value written.
    /// Validate the full list before submission. One span uses upload.
    ///
    /// # Safety
    /// Own every destination and exclude competing accesses until return.
    pub unsafe fn upload_batch(&mut self, offset: u32, dst: &[Dram], noc: Noc) -> Result<()> {
        self.transfer(true, offset, dst, noc, None)
    }

    /// Concatenate GDDR6 spans into the host buffer starting at offset.
    /// One span uses download. Offsets and lengths are in bytes.
    ///
    /// # Safety
    /// Own all sources and complete prior writes before submission.
    pub unsafe fn download_batch(&mut self, src: &[Dram], offset: u32, noc: Noc) -> Result<()> {
        self.transfer(false, offset, src, noc, None)
    }

    pub(super) fn stage_list(&mut self, spans: &[Dram]) -> Result<()> {
        let begin = Instant::now();
        let mut words = [[0u32; 2]; MAX];
        let data = &mut words[..spans.len()];
        for (row, &span) in data.iter_mut().zip(spans) {
            *row = [encode(span), span.bytes()];
        }
        let d = &mut *self.kernel.device;
        let xy = tile(self.worker);
        d.put(xy, LIST, bytes(data))?;
        let mut readback = [[0u32; 2]; MAX];
        d.burst(xy, LIST, readback[..data.len()].as_flattened_mut())?;
        if readback[..data.len()] != *data {
            return Err(d.transport_failure(Error::other("invalid host DMA list")));
        }
        d.traffic.arguments += core::mem::size_of_val(data);
        self.kernel.extra_arguments += begin.elapsed();
        Ok(())
    }

    // Same safety requirements as the public transfers. The callback
    // borrows only bytes disjoint from the *entire* in-flight transfer.
    pub(crate) unsafe fn transfer_batch_while(
        &mut self,
        upload: bool,
        offset: u32,
        spans: &[Dram],
        noc: Noc,
        local: core::ops::Range<usize>,
        mut task: impl FnMut(&mut [u8]),
    ) -> Result<()> {
        self.kernel.device.healthy()?;
        let map = &self.kernel.device.dma.as_ref().unwrap().map;
        let start = offset as usize;
        let n = total(spans)?;
        dma_range(offset, n, map.1)?;
        disjoint(start..start + n as usize, &local, map.1)?;
        let bytes = unsafe { core::slice::from_raw_parts_mut(map.0.add(local.start), local.len()) };
        self.transfer(upload, offset, spans, noc, Some(&mut || task(bytes)))
    }
}

#[cfg(test)]
#[test]
fn bounds_and_port_encoding() {
    let min = Dram::new(0, 64 << 20, 64).unwrap();
    assert!(total(&[]).is_err());
    assert_eq!(total(&[min; MAX]).unwrap(), 64 * MAX as u32);
    assert!(total(&[min; MAX + 1]).is_err());
    let big = Dram::new(1, 64 << 20, 1 << 30).unwrap();
    assert!(total(&[big; 4]).is_err());
    for bank in 0..8 {
        for port in 0..3 {
            assert_eq!(
                encode(Dram::via(bank, port, 64 << 20, 64).unwrap()),
                (64 << 20) | bank | port << 3
            );
        }
    }
}
