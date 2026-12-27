//! Optional, explicit X280 refinement of selected completed GEMM outputs.
use super::*;
use crate::{X280, X280Target, X280Window};

/// Cache policy for optional selected-output refinement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefineCache {
    /// Use only the monitor's uncached 16 KiB slice per hart.
    Lim,
    /// Give each hart a separate, page-aligned direct GDDR6 cache allocation.
    Work,
    /// Also read the inputs through cacheable NoC windows and flush each
    /// touched 4 KiB page before releasing it, including prefetch lines.
    Inputs,
}
const PER_HART: usize = 0x4000;
const JOBS: usize = 1024;
const WINDOW: u64 = 0x080430000000;
const _: () = assert!(128 + JOBS * 8 <= 0x3000 && 0x3000 + 2048 <= PER_HART);

#[derive(Debug, Default, Clone, Copy)]
pub struct RefineReport {
    /// From validation of the coordinates to final completion. Includes
    /// monitor attachment, TLB setup, all uploads and inter-batch handling.
    pub elapsed: Duration,
    pub setup: Duration,
    pub upload: Duration,
    pub dispatch: Duration,
    pub results: usize,
    pub harts: usize,
    pub batches: usize,
    /// Max of the per-hart totals, summed over batches. These timings
    /// overlap between harts and should not be added to host durations.
    pub read: Duration,
    pub flush: Duration,
    pub compute: Duration,
    pub write: Duration,
}

#[crate::x280]
fn selected_dot(arg: u64) -> u64 {
    let ctx = arg as *mut u64;
    let word = |i| unsafe { ctx.add(i).read_volatile() };
    let clock = || unsafe { (0x0200bff8 as *const u64).read_volatile() };
    let fence = || unsafe { core::arch::asm!("fence iorw,iorw", options(nostack)) };
    let address = |bank: usize, addr: usize| 0x080430000000usize + (bank << 37) + addr;
    let a = word(0) as usize;
    let b = word(1) as usize;
    let out = word(2) as usize;
    let m = word(3) as usize;
    let k = word(4) as usize;
    let n = word(5) as usize;
    let count = word(6) as usize;
    let cookie = word(7);
    if count == 0 || count > 1024 || k == 0 || k > 32768 {
        return 0;
    }
    let sections = k.div_ceil(1024);
    let mut fetch = 0;
    let mut compute = 0;
    let mut write = 0;
    let scratch = word(13);
    let cached = word(14) != 0;
    let mut flushed = 0u64;
    let buffer = if scratch != 0 { scratch } else { arg + 0x3000 } as *mut u64;
    fn flush(page: u64) {
        unsafe {
            core::arch::asm!("fence iorw,iorw", options(nostack));
            for i in 0..64 {
                (0x02010200 as *mut u64).write_volatile((page & !4095) + i * 64);
            }
            core::arch::asm!("fence iorw,iorw", options(nostack));
        }
    }
    struct Work(u64);
    impl Drop for Work {
        fn drop(&mut self) {
            if self.0 != 0 {
                flush(self.0);
            }
        }
    }
    let _work = Work(scratch);
    let alias = if cached { 1usize << 46 } else { 0 };
    // Use two 512-byte RVV loads per stripe. The supported VLEN is 512.
    #[inline(always)]
    unsafe fn stripe(src: usize, dst: *mut u64) {
        unsafe {
            core::arch::asm!(
                "vsetvli {vl},zero,e64,m8,ta,ma",
                "vle64.v v8,({src})",
                "vle64.v v16,({src2})",
                "vse64.v v8,({dst})",
                "vse64.v v16,({dst2})",
                vl=out(reg)_,src=in(reg)src,src2=in(reg)src+512,
                dst=in(reg)dst,dst2=in(reg)dst.add(64),
                out("v8") _,out("v9") _,out("v10") _,out("v11") _,
                out("v12") _,out("v13") _,out("v14") _,out("v15") _,
                out("v16") _,out("v17") _,out("v18") _,out("v19") _,
                out("v20") _,out("v21") _,out("v22") _,out("v23") _,
                options(nostack)
            );
        }
    }
    for q in 0..count {
        let code = word(16 + q);
        let r = (code >> 32) as usize;
        let c = code as u32 as usize;
        if r >= m || c >= n {
            return 0;
        }
        let (row, col) = (r / 128, c / 128);
        let dot = unsafe {
            let p = buffer.add(256) as *mut tt::ExactDot;
            p.write(tt::ExactDot::ZERO);
            &mut *p
        };
        let mut first = 0;
        while first < k {
            let bank = first / 128 % 8;
            let section = first / 1024;
            let left = address(
                bank,
                a + (row * sections + section) * 131072 + (r % 128) * 1024,
            );
            let slot = col / 12 * 12 + col % 6 * 2 + bank % 2;
            let bank = col % 12 / 6 * 4 + [1, 1, 3, 3, 2, 2, 0, 0][bank];
            let right = address(
                bank,
                b + (slot * sections + section) * 131072 + (c % 128) * 1024,
            );
            let t = clock();
            unsafe {
                stripe(left | alias, buffer);
                stripe(right | alias, buffer.add(128));
            }
            fence();
            let loaded = clock();
            fetch += loaded.wrapping_sub(t);
            if cached {
                flush((left | alias) as u64);
                flush((right | alias) as u64);
                flushed += clock().wrapping_sub(loaded);
            }
            let calculating = clock();
            for j in 0..(k - first).min(128) {
                let (x, y) = unsafe { (buffer.add(j).read(), buffer.add(128 + j).read()) };
                if !dot.product(x, y) {
                    return 0;
                }
            }
            compute += clock().wrapping_sub(calculating);
            first += 128;
        }
        let t = clock();
        let bits = dot.finish_in_place();
        let tile = row % 10 * 12 + col % 12;
        let wave = row / 10 * n.div_ceil(1536) + col / 12;
        let off = (wave * 15 + tile / 8) * 131072 + (r % 128 * 128 + c % 128) * 8;
        let p = address(tile % 8, out + off) as *mut u64;
        let start = clock();
        compute += start.wrapping_sub(t);
        unsafe {
            p.write_volatile(bits);
        }
        fence();
        if unsafe { p.read_volatile() } != bits {
            return 0;
        }
        fence();
        write += clock().wrapping_sub(start);
    }
    for (i, v) in [fetch, compute, write, cookie, count as u64, flushed]
        .into_iter()
        .enumerate()
    {
        unsafe {
            ctx.add(8 + i).write_volatile(v);
        }
    }
    fence();
    cookie
}

fn checked_keys(coords: &[[usize; 2]], m: usize, n: usize) -> Result<Vec<u64>> {
    if coords.is_empty() || coords.len() > m * n {
        return Err(Error::other("expected a nonempty list of output positions"));
    }
    let mut keys = Vec::with_capacity(coords.len());
    for &[r, c] in coords {
        if r >= m || c >= n {
            return Err(Error::other("correction outside the output shape"));
        }
        keys.push((r as u64) << 32 | c as u64);
    }
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    if sorted.windows(2).any(|w| w[0] == w[1]) {
        return Err(Error::other("duplicate correction target"));
    }
    Ok(keys)
}
fn ticks(t: u64) -> Duration {
    Duration::from_nanos(t * 20)
}
impl Tensor<'_> {
    /// Recompute the selected entries of an existing output. All other
    /// entries are preserved. Requires prepared Left and Right inputs.
    /// This does not change the default Guarded correction strategy.
    ///
    /// # Safety
    /// The caller owns the selected X280 clusters, including their 64 KiB
    /// LIM data areas and large windows 0..7. All cached aliases must be
    /// flushed and other traffic (including DMA) drained before the call.
    pub unsafe fn refine_x280(
        &mut self,
        a: &Tensor<'_>,
        b: &Tensor<'_>,
        coords: &[[usize; 2]],
        harts: usize,
    ) -> Result<RefineReport> {
        unsafe { self.refine_with_cache(a, b, coords, harts, RefineCache::Lim) }
    }

    /// As `refine_x280`, with explicit control of the work allocation and
    /// input read path. Results are always written with uncached stores.
    ///
    /// # Safety
    /// The ownership and cache requirements of `refine_x280` apply, including
    /// exclusive use of local GDDR6 cached aliases to the work reservation.
    pub unsafe fn refine_with_cache(
        &mut self,
        a: &Tensor<'_>,
        b: &Tensor<'_>,
        coords: &[[usize; 2]],
        harts: usize,
        cache: RefineCache,
    ) -> Result<RefineReport> {
        let start = Instant::now();
        let [m, n] = self.shape;
        let k = a.shape[1];
        let s = self.session;
        a.check(s, [m, k], Layout::Left)?;
        b.check(s, [k, n], Layout::Right)?;
        self.check(s, [m, n], Layout::Output)?;
        if !self.valid || !(1..=16).contains(&harts) {
            return Err(Error::other(
                "requires completed GEMM output and 1..=16 X280 harts",
            ));
        }
        let keys = checked_keys(coords, m, n)?;
        // Different clusters can have the same direct bank. Assign each
        // global hart its own page, even when clusters share that bank.
        let scratch = if cache == RefineCache::Lim {
            None
        } else {
            Some(s.arena.reserve(17 * 4096)?)
        };
        let mut card = s.device.borrow_mut();
        let mut x = card.attach_x280()?;
        let active: Vec<_> = x.harts().take(harts).collect();
        if x.pending() != 0 || active.len() != harts {
            return Err(Error::other("insufficient idle X280 harts"));
        }
        let active = &active[..harts.min(keys.len())];
        let job = selected_dot();
        let mut rep = RefineReport {
            results: keys.len(),
            harts: active.len(),
            ..RefineReport::default()
        };
        for &h in active.iter().step_by(4) {
            let cluster = h / 4;
            for bank in 0..8 {
                let mapped = unsafe {
                    x.map_window(
                        cluster,
                        X280Window::Large(bank as u8),
                        X280Target::Gddr(bank),
                        0,
                    )?
                };
                if mapped != WINDOW + ((bank as u64) << 37) {
                    return Err(Error::other("unexpected GDDR6 window"));
                }
            }
            x.load(cluster, job)?;
        }
        rep.setup = start.elapsed();
        for (batch, slice) in keys.chunks(JOBS * active.len()).enumerate() {
            rep.batches += 1;
            let st = Instant::now();
            let mut tickets = Vec::new();
            let mut descriptors = Vec::new();
            for (rank, &h) in active.iter().enumerate().take(slice.len()) {
                let count = (slice.len() - rank).div_ceil(active.len());
                let cookie = 0x5844525400000000 | (batch as u64) << 8 | h as u64;
                let mut descriptor = vec![0u8; 128 + count * 8];
                let header = [
                    a.memory.base,
                    b.memory.base,
                    self.memory.base,
                    m,
                    k,
                    n,
                    count,
                ];
                for (i, w) in header
                    .into_iter()
                    .map(|v| v as u64)
                    .chain([cookie])
                    .enumerate()
                {
                    descriptor[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
                }
                for (i, &key) in slice[rank..].iter().step_by(active.len()).enumerate() {
                    descriptor[128 + i * 8..136 + i * 8].copy_from_slice(&key.to_le_bytes());
                }
                let work = scratch.as_ref().map_or(0, |p| {
                    0x400030000000u64 + p.base.next_multiple_of(4096) as u64 + h as u64 * 4096
                });
                descriptor[104..112].copy_from_slice(&work.to_le_bytes());
                descriptor[112..120]
                    .copy_from_slice(&u64::from(cache == RefineCache::Inputs).to_le_bytes());
                let off = h % 4 * PER_HART;
                x.write_data(h / 4, off, &descriptor)?;
                descriptors.push((h, off, cookie, count));
            }
            rep.upload += st.elapsed();
            self.valid = false;
            let st = Instant::now();
            for &(h, off, cookie, _) in &descriptors {
                tickets.push((
                    unsafe { x.submit(h, job, X280::DATA + off as u64)? },
                    cookie,
                ));
            }
            let mut ok = true;
            for (t, cookie) in tickets {
                ok &= x.wait(t, Duration::from_secs(60))? == cookie;
            }
            rep.dispatch += st.elapsed();
            if !ok {
                return Err(Error::other("selected FP64 product failed on X280"));
            }
            let mut maxima = [0; 4];
            for &(h, off, cookie, count) in &descriptors {
                let mut counters = [0u8; 48];
                x.read_data(h / 4, off + 64, &mut counters)?;
                let w = counters.as_chunks::<8>().0;
                if u64::from_le_bytes(w[3]) != cookie || u64::from_le_bytes(w[4]) != count as u64 {
                    return Err(Error::other("incomplete X280 correction descriptor"));
                }
                maxima[3] = maxima[3].max(u64::from_le_bytes(w[5]));
                for i in 0..3 {
                    maxima[i] = maxima[i].max(u64::from_le_bytes(w[i]));
                }
            }
            rep.read += ticks(maxima[0]);
            rep.compute += ticks(maxima[1]);
            rep.write += ticks(maxima[2]);
            rep.flush += ticks(maxima[3]);
        }
        rep.elapsed = start.elapsed();
        self.valid = true;
        Ok(rep)
    }
}

impl crate::offload::X280DispatchPolicy {
    /// H01 is advisory. No change to Guarded or Exact, and no implicit
    /// replacement of a correctly rounded dot by ordinary FP64 accumulation.
    /// reuse means both encodings are valid under the current plan.
    pub fn h1(
        k: usize,
        repairs: usize,
        reuse: bool,
        mask: u16,
        measured: crate::offload::H1Measurements,
    ) -> (crate::offload::H1Choice, &'static str) {
        use crate::offload::H1Choice::*;
        if mask == 0 || k == 0 || k > 32768 {
            return (Tensix, "no reserved hart or outside selected-dot K range");
        }
        let faster = |t: &u64| *t > 0 && *t < measured.tensix_ns;
        let encoding = measured.encode_ns.filter(|t| !reuse && faster(t));
        let exact = measured.exact_ns.filter(|t| repairs != 0 && faster(t));
        if exact.is_some_and(|t| encoding.is_none_or(|e| t <= e)) {
            (
                ExactDots,
                "verified exact chain beats Tensix including detection and writeback",
            )
        } else if encoding.is_some() {
            (
                Encode,
                "verified encoding chain beats fresh Tensix encoding",
            )
        } else if reuse {
            (
                Tensix,
                "H01 reuse both valid encodings; no measured exact win",
            )
        } else if repairs == 0 {
            (Tensix, "no corrections and no verified encoding speedup")
        } else if repairs == 1 && k == 19456 {
            (Tensix, "H01 K=19456 one dot: 48.512 vs Guarded 48.340 ms")
        } else if repairs >= 32 {
            (
                Tensix,
                "H01 many dots: even 32 at K=1024 took 5.182 vs 3.843 ms",
            )
        } else {
            (
                Tensix,
                "H01 no verified win; one dot at K=1024 took 4.527 vs 3.873 ms",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unique_positions() {
        assert!(checked_keys(&[], 5, 3).is_err());
        assert!(checked_keys(&[[4, 2], [1, 2], [4, 2]], 5, 3).is_err());
        assert!(checked_keys(&[[5, 2]], 5, 3).is_err());
        assert!(checked_keys(&[[4, 3]], 5, 3).is_err());
        assert_eq!(
            checked_keys(&[[4, 2], [0, 0]], 5, 3).unwrap(),
            [(4u64 << 32) | 2, 0]
        );
    }
}
