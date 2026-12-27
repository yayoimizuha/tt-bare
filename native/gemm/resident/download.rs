//! Adaptive synchronous DMA readback. Group adjacent pages per bank, then
//! scatter directly from the coherent buffer into the user's output layout.
use super::*;
use crate::dataflow::{Dram, Noc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Policy {
    Auto,
    Windows,
    Reserved(usize),
}
// Cold reads include KMD allocation. Once reserved, reuse the buffer
// even for smaller reads, unless the page itself does not fit.
const DEFAULT_DMA: usize = 1 << 20;
// A one-page window read can beat even a warm launch. For short
// automatic reads above this floor, give DMA a chance after 128 KiB
// of such traffic. A single small request never pays the setup cost.
const WARM: usize = 8 << 10;
const REPEATED: usize = 128 << 10;
fn choose(
    policy: Policy,
    allocated: Option<usize>,
    bytes: usize,
    page: usize,
    prior: usize,
) -> Policy {
    let cold = if page <= 1024 { 64 << 10 } else { 96 << 10 };
    match (policy, allocated) {
        (Policy::Auto, _) if bytes < WARM => Policy::Windows,
        (Policy::Auto, None) if bytes < cold && prior < REPEATED => Policy::Windows,
        (Policy::Auto, Some(cap)) | (Policy::Reserved(cap), _) if cap >= page => {
            Policy::Reserved(cap)
        }
        (Policy::Auto, None) => Policy::Auto,
        _ => Policy::Windows,
    }
}

// Only use complete huge pages strictly inside a freshly allocated output.
// A failed hint leaves the allocation and its contents unchanged.
pub(super) fn hint_pages<T>(out: &mut [T]) {
    use rustix::mm::{Advice, madvise};
    const HUGE: usize = 2 << 20;
    let len = core::mem::size_of_val(out);
    if len < 4 * HUGE {
        return;
    }
    let ptr = out.as_mut_ptr().cast::<u8>();
    let skip = ptr.addr().wrapping_neg() & (HUGE - 1);
    let whole = (len - skip) & !(HUGE - 1);
    unsafe {
        let _ = madvise(ptr.add(skip).cast(), whole, Advice::LinuxHugepage);
    }
}

impl Session {
    /// Explicitly reserve a KMD buffer for Tensor::copy_to, to_vec and
    /// TypedTensor::packed_bytes. Use DMA even for small reads if a page fits.
    /// None selects window reads. The buffer
    /// stays allocated and cannot grow until the device handle closes.
    pub fn set_dma_readback(&self, capacity: Option<usize>) -> Result<()> {
        let policy = match capacity {
            Some(bytes) => Policy::Reserved(self.device.borrow_mut().reserve_host_dma(bytes)?),
            None => Policy::Windows,
        };
        self.download.set(policy);
        Ok(())
    }
    /// Restore the default automatic choice, including after disabling DMA.
    pub fn auto_readback(&self) {
        self.download.set(Policy::Auto);
    }
    pub fn host_dma_capacity(&self) -> Option<usize> {
        self.device.borrow().host_dma_capacity()
    }

    // Return false for PIO. Avoid staging an image just for a few KiB.
    pub(super) fn read_pages(
        &self,
        pages: usize,
        size: usize,
        address: impl Fn(usize) -> (usize, usize),
        mut consume: impl FnMut(usize, &[u8]),
    ) -> Result<bool> {
        let mut d = self.device.borrow_mut();
        let bytes = pages * size;
        let policy = self.download.get();
        let prior = self.small_reads.get();
        let allocated = d.host_dma_capacity();
        let capacity = match choose(policy, allocated, bytes, size, prior) {
            Policy::Windows => {
                if policy == Policy::Auto && allocated.is_none() && bytes >= WARM {
                    self.small_reads.set((prior + bytes).min(REPEATED));
                }
                return Ok(false);
            }
            Policy::Reserved(cap) => cap,
            Policy::Auto => match d.try_host_dma(DEFAULT_DMA)? {
                Some(cap) => cap,
                None => {
                    // Allocation was unavailable. Avoid repeated probes.
                    self.download.set(Policy::Windows);
                    return Ok(false);
                }
            },
        };
        let mut indices: [Vec<(u32, u32)>; 8] = core::array::from_fn(|_| Vec::new());
        for page in 0..pages {
            let (bank, addr) = address(page);
            indices[bank].push((addr as u32, page as u32));
        }
        // One worker saturates the host link. Avoid discovering the
        // whole 120-tile topology for the first ordinary readback.
        // Place it opposite the default low-index compute workers. A
        // readback between two operations can then leave their images in L1.
        let mut q = d.prepare_host_dma(crate::TILES - 1, capacity)?;
        // Split the allocation only on page boundaries. While BRISC
        // fills one side, the host unpacks the last completed side.
        let half = capacity / (2 * size) * size;
        let limit = if half == 0 { size } else { half };
        let mut offset = 0;
        let mut previous = None;
        for order in &mut indices {
            order.sort_unstable();
        }
        let mut tails = indices.each_ref().map(Vec::as_slice);
        // Concatenate the live runs from several banks in this half.
        // Keep the previous order while the next DMA runs. No padding
        // pages or gaps between separate allocations enter a command.
        let mut spans = Vec::with_capacity(8);
        let mut current = Vec::with_capacity(8);
        let mut last = Vec::with_capacity(8);
        let mut scatter = |runs: &[&[(u32, u32)]], bytes: &[u8]| {
            let pages = runs.iter().flat_map(|run| run.iter());
            for ((_, page), block) in pages.zip(bytes.chunks_exact(size)) {
                consume(*page as usize, block);
            }
        };
        loop {
            spans.clear();
            current.clear();
            let mut used = 0;
            for (b, order) in tails.iter_mut().enumerate() {
                while !order.is_empty() && used < limit && spans.len() < crate::HostDma::MAX_BATCH {
                    let count = run_size(order, size, limit - used);
                    let (batch, rest) = order.split_at(count);
                    let span = Dram::via(b as u32, 0, batch[0].0, (count * size) as u32)
                        .map_err(|_| Error::other("invalid DMA tensor range"))?;
                    spans.push(span);
                    current.push(batch);
                    used += count * size;
                    *order = rest;
                }
            }
            if spans.is_empty() {
                break;
            }
            // Every source is part of this live tensor's lease. The CPU
            // only sees bytes from a previously completed, disjoint half.
            unsafe {
                if let Some(prior) = previous.take() {
                    q.transfer_batch_while(
                        false,
                        offset as u32,
                        &spans,
                        Noc::Zero,
                        prior,
                        |buf| scatter(&last, buf),
                    )?;
                } else {
                    q.download_batch(&spans, offset as u32, Noc::Zero)?;
                }
            }
            let range = offset..offset + used;
            if half == 0 {
                scatter(&current, &q.buffer()?[range]);
            } else {
                previous = Some(range);
                core::mem::swap(&mut last, &mut current);
                offset = half - offset;
            }
        }
        if let Some(prior) = previous {
            scatter(&last, &q.buffer()?[prior]);
        }
        Ok(true)
    }
}

// Every span must be contiguous. In particular, skip holes in a padded
// panel instead of reading uninitialized pages or the next allocation.
fn run_size(order: &[(u32, u32)], size: usize, capacity: usize) -> usize {
    let limit = order.len().min(capacity / size);
    let mut count = 1;
    while count < limit && order[count].0 as usize == order[0].0 as usize + size * count {
        count += 1;
    }
    count
}

impl Tensor<'_> {
    /// Download into an existing row-major output. On an I/O error the
    /// destination can be partially filled. Shape and readiness checks
    /// run before the first transfer.
    pub fn copy_to(&self, out: &mut [f64]) -> Result<()> {
        let [m, n] = self.shape;
        if !self.valid || out.len() != m * n {
            return Err(Error::other(
                "readback requires a completed tensor and exact output size",
            ));
        }
        let avx2 = self.session.device.borrow().avx2;
        let vector = self.layout == Layout::Vector;
        let cols = n.div_ceil(128);
        let pages = m.div_ceil(128) * cols;
        let size = if vector { 1024 } else { TILE };
        let address = |i: usize| self.block(i / cols, i % cols);
        let mut scatter = |i: usize, block: &[f64]| {
            if vector {
                let off = i * 128;
                let width = 128.min(out.len() - off);
                out[off..off + width].copy_from_slice(&block[..width]);
                return;
            }
            let r = i / cols * 128;
            let c = i % cols * 128;
            let w = 128.min(n - c);
            let h = 128.min(m - r);
            if self.layout == Layout::Right {
                host_layout::transpose(&mut out[r * n + c..], n, block, 128, h, w, avx2);
            } else {
                for row in 0..h {
                    let dst = (r + row) * n + c;
                    out[dst..dst + w].copy_from_slice(&block[128 * row..128 * row + w]);
                }
            }
        };
        let done = self.session.read_pages(pages, size, address, |i, bytes| {
            // The KMD allocation and the block strides are multiples of 8.
            // All binary64 bit patterns are valid. This reference ends
            // before the next DMA operation.
            let (first, words, last) = unsafe { bytes.align_to::<f64>() };
            assert!(first.is_empty() && last.is_empty());
            scatter(i, words)
        })?;
        if !done {
            let mut d = self.session.device.borrow_mut();
            let mut block = vec![0.; size / 8];
            for i in 0..pages {
                let (bank, addr) = address(i);
                d.load(bank, addr, &mut block)?;
                scatter(i, &block);
            }
        }
        if self.layout == Layout::Output && out.iter().any(|x| x.is_nan()) {
            return Err(Error::other("invalid or missing output"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn adjacent_only() {
    let pages = [(0, 0), (64, 2), (128, 3), (256, 1)];
    assert_eq!(run_size(&pages, 64, 1024), 3);
    assert_eq!(run_size(&pages, 64, 128), 2);
    assert_eq!(run_size(&pages, 64, 127), 1);
    assert_eq!(run_size(&pages[2..], 64, 256), 1);
}

#[cfg(test)]
#[test]
fn transpose_partial_guards_and_bits() {
    let input: Vec<_> = (0..128u64 * 128)
        .map(|i| f64::from_bits(i.wrapping_mul(0x9E37_79B9_7F4A_7C15)))
        .collect();
    for h in [1, 3, 4, 5, 10, 127, 128] {
        for w in [1, 2, 4, 7, 8, 17, 121, 128] {
            let stride = w + 1;
            let mut expected = vec![0u64; 1 + h * stride];
            for i in 0..h {
                for j in 0..w {
                    expected[1 + i * stride + j] = input[128 * j + i].to_bits();
                }
            }
            for avx2 in [false, std::is_x86_feature_detected!("avx2")] {
                let mut out = vec![0.; expected.len()];
                host_layout::transpose(&mut out[1..], stride, &input, 128, h, w, avx2);
                assert!(
                    out.iter()
                        .zip(&expected)
                        .all(|(v, &bits)| v.to_bits() == bits)
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
fn choice_respects_setup_cost_and_explicit_selection() {
    use Policy::*;
    for bytes in [
        64,
        1024,
        8191,
        8192,
        65535,
        65536,
        98303,
        98304,
        131072,
        1024 * 1024,
    ] {
        let active = if bytes >= 8192 {
            Reserved(8192)
        } else {
            Windows
        };
        for (page, threshold) in [(1024, 65536), (2048, 98304), (4096, 98304), (8192, 98304)] {
            assert_eq!(
                choose(Auto, None, bytes, page, REPEATED - 1),
                if bytes < threshold { Windows } else { Auto }
            );
            assert_eq!(
                choose(Auto, None, bytes, page, REPEATED),
                if bytes < WARM { Windows } else { Auto }
            );
            assert_eq!(choose(Auto, Some(8192), bytes, page, 0), active);
            assert_eq!(
                choose(Reserved(8192), Some(8192), bytes, page, 0),
                Reserved(8192)
            );
            assert_eq!(choose(Windows, Some(8192), bytes, page, REPEATED), Windows);
        }
        assert_eq!(choose(Auto, Some(4096), bytes, 8192, REPEATED), Windows);
        assert_eq!(
            choose(Reserved(4096), Some(4096), bytes, 8192, REPEATED),
            Windows
        );
    }
}
