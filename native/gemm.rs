// P150a FP64 storage and launch ABI shared with torus_ii/layout.py.
use crate::{Device, TILES};
use crate::{Error, Result, device::Instant};
use alloc::{vec, vec::Vec};
use core::time::Duration;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Guarded,
    Fast,
    Accu,
    Exact,
}
#[derive(Debug)]
pub struct Report {
    /// First required conversion or GEMM start to final output completion.
    /// Includes intermediate host work, synchronization and launches.
    pub elapsed: Duration,
    /// Duration of the GEMM image(s) including inter-window host work.
    pub gemm: Duration,
    /// Individual device intervals. Zero indicates an input reused as-is.
    pub repack: [Duration; 2],
    /// Explicit view transformations before operand packing.
    pub materialize: [Duration; 2],
    pub tflops: f64,
    /// Number of GEMM launches. See total_launches() for all stages.
    pub launches: usize,
    pub corrections: u64,
    /// Numbers of 128-row and 128-column panels that did not need
    /// re-encoding, summed over all GEMM windows.
    pub reused_panels: [usize; 2],
    /// Counted payload and operations for the Ozaki schedule, if used.
    pub work: Option<GemmWork>,
    pub profile: GemmProfile,
}

impl Report {
    pub fn total_launches(&self) -> usize {
        self.launches
            + self
                .repack
                .iter()
                .chain(&self.materialize)
                .filter(|d| !d.is_zero())
                .count()
    }
}
mod archive;
mod roofline;
use archive::Archive;
pub use roofline::{GemmCost, GemmLimit, GemmWork, TileCycles};
mod profile;
pub use profile::{GemmCounters, GemmProfile};
mod host_layout;
pub(crate) mod resident;
pub use resident::{Layout, Prepared, Schedule, Session, Tensor};
const TILE: usize = 128 * 128 * 8;
const WAVE: usize = 15 * TILE;
const BANKS: [usize; 8] = [1, 1, 3, 3, 2, 2, 0, 0];
const COLS: [usize; 12] = [0, 1, 2, 3, 8, 9, 4, 5, 6, 7, 10, 11];
const ROWS: [usize; 10] = [0, 1, 8, 2, 3, 9, 4, 5, 6, 7];
const LIMIT: usize = 4_000_000_000;
#[derive(Clone, Copy)]
struct Plan {
    m: usize,
    n: usize,
    k: usize,
    mode: Mode,
    sections: usize,
    mw: usize,
    nw: usize,
    rows: usize,
    matrix_profile: bool,
    rust_ozaki: bool,
    reuse: bool,
    staged_b: Option<usize>,
    raw: [usize; 2],
    encoded: [usize; 2],
    scales: usize,
    out: usize,
    steps: usize,
    side: usize,
    height: usize,
    width: usize,
}
fn invalid() -> Error {
    Error::other("invalid matrix shape or insufficient GDDR6")
}
impl Plan {
    fn new(m: usize, k: usize, n: usize, mode: Mode) -> Result<Self> {
        Self::with_workspace(m, k, n, mode, usize::MAX)
    }
    fn with_workspace(m: usize, k: usize, n: usize, mode: Mode, capacity: usize) -> Result<Self> {
        if m == 0 || n == 0 || m > 4_000_000 || n > 4_000_000 || !(1..=32768).contains(&k) {
            return Err(invalid());
        }
        let (mw, nw, sections) = (m.div_ceil(1280), n.div_ceil(1536), k.div_ceil(1024));
        let mut rows = if mode != Mode::Exact && mw.is_multiple_of(3) {
            192
        } else {
            128
        };
        let raw = [0x4000000, 0x4000000 + mw * 10 * sections * TILE];
        let base = raw[1] + nw * 12 * sections * TILE;
        let result = mw * nw * WAVE;
        if base + result > LIMIT {
            return Err(invalid());
        }
        let mut metadata = (mw * 10 + nw * 12).div_ceil(8) * 1024;
        let mut steps = 21 * sections + sections.div_ceil(8);
        let budget = capacity.min(LIMIT - base - result);
        let limit = budget.saturating_sub(metadata) / (2 * steps * 16384);
        let (mut height, mut width) = (mw, nw);
        let mut levels = 1;
        let mut side = 0;
        if mode == Mode::Exact {
            if m * n < 32768 || limit < 22 {
                side = match m * n {
                    0..1920 => 2,
                    1920..7680 => 4,
                    7680..61440 => 8,
                    _ => 16,
                };
                metadata = 0;
                steps = 0;
            } else {
                levels = 2;
                // Recycle the same two residue archives across rectangular windows.
                let mut best = (usize::MAX, usize::MAX);
                for h in 1..=mw.min((limit - 12) / 10) {
                    let w = nw.min((limit - h * 10) / 12);
                    let score = (mw.div_ceil(h) * nw.div_ceil(w), h * 10 + w * 12);
                    if score < best {
                        best = score;
                        height = h;
                        width = w;
                    }
                }
            }
        } else {
            // The ordinary images assume a full-width output stride. Each
            // launch covers complete rows of output waves, preserving K and
            // using the same mode and precision tests for every window.
            let capacity = budget.saturating_sub(metadata) / (steps * 16384);
            let fit = capacity.saturating_sub(nw * 12) / 10;
            if fit < mw && fit > 0 {
                height = fit;
                if rows == 192 {
                    if fit >= 3 {
                        height = fit / 3 * 3;
                    } else {
                        rows = 128;
                    }
                }
            }
        }
        let per_panel = steps * 16384 * levels;
        let encoded = [base, base + height * 10 * per_panel];
        let scales = encoded[1] + width * 12 * per_panel;
        let out = scales + metadata;
        if out - base > budget {
            return Err(Error::other(alloc::format!(
                "GEMM needs {} contiguous scratch bytes per bank, {budget} available",
                out - base
            )));
        }
        Ok(Self {
            m,
            n,
            k,
            mode,
            sections,
            mw,
            nw,
            rows,
            matrix_profile: false,
            rust_ozaki: false,
            reuse: true,
            staged_b: None,
            raw,
            encoded,
            scales,
            out,
            steps,
            side,
            height,
            width,
        })
    }
    fn profile(mut self, enabled: bool) -> Result<Self> {
        if enabled && (self.mode != Mode::Guarded || !cfg!(feature = "profile")) {
            return Err(Error::other(
                "Matrix profiling requires Guarded and the profile feature",
            ));
        }
        self.matrix_profile = enabled;
        Ok(self)
    }
    fn image(&self) -> &'static [u8] {
        self.image_for(false)
    }
    fn image_for(&self, reuse: bool) -> &'static [u8] {
        if self.rust_ozaki {
            return if self.rows == 192 {
                include_bytes!(concat!(env!("OUT_DIR"), "/ozaki-192.bin"))
            } else {
                include_bytes!(concat!(env!("OUT_DIR"), "/ozaki-128.bin"))
            };
        }
        macro_rules! binary {
            ($name:literal $(, $suffix:literal)?) => {
                if reuse {
                    include_bytes!(concat!(env!("OUT_DIR"), "/", $name, "-reuse", $($suffix,)? ".bin"))
                } else {
                    include_bytes!(concat!(env!("OUT_DIR"), "/", $name, $($suffix,)? ".bin"))
                }
            };
        }
        if self.staged_b.is_some() && self.mode == Mode::Guarded {
            #[cfg(feature = "profile")]
            if self.matrix_profile {
                return if self.rows == 128 {
                    binary!("0-128-profile", "-staged")
                } else {
                    binary!("0-192-profile", "-staged")
                };
            }
            return if self.rows == 128 {
                binary!("0-128", "-staged")
            } else {
                binary!("0-192", "-staged")
            };
        }
        #[cfg(feature = "profile")]
        if self.matrix_profile {
            return if self.rows == 128 {
                binary!("0-128-profile")
            } else {
                binary!("0-192-profile")
            };
        }
        match (self.mode, self.rows) {
            (Mode::Guarded, 128) => binary!("0-128"),
            (Mode::Guarded, _) => binary!("0-192"),
            (Mode::Fast, 128) => binary!("1-128"),
            (Mode::Fast, _) => binary!("1-192"),
            (Mode::Accu, 128) => binary!("2-128"),
            (Mode::Accu, _) => binary!("2-192"),
            (Mode::Exact, _) if self.side > 0 => {
                include_bytes!(concat!(env!("OUT_DIR"), "/direct.bin"))
            }
            (Mode::Exact, _) => binary!("3-128"),
        }
    }
    fn config(&self, i: usize, j: usize) -> Vec<[u32; 1024]> {
        let mut boxes = vec![[0; 1024]; TILES];
        for (idx, words) in boxes.iter_mut().enumerate() {
            let (r, c) = (idx / 12, idx % 12);
            let (a, b) = (COLS[c], ROWS[r]);
            let mut args = [0usize; 117];
            args[2..12].copy_from_slice(&[
                self.sections,
                21,
                r,
                c,
                a,
                b,
                if a < 8 { a } else { 0 } + 8 * (r % 3),
                c / 6 * 4 + BANKS.get(b).copied().unwrap_or(0) + 8 * ((2 * c) % 3),
                self.encoded[0],
                self.encoded[1],
            ]);
            args[23] = self.out + if self.rows == 128 { idx / 8 * TILE } else { 0 };
            args[50..59].copy_from_slice(&[
                self.steps,
                self.mw,
                self.nw,
                idx % 8,
                idx,
                0,
                self.raw[0],
                self.raw[1],
                self.scales,
            ]);
            if self.side > 0 {
                args[3] = 0;
                args[23] = self.out;
                args[59..63].copy_from_slice(&[self.m, self.n, self.k, self.side]);
            } else if self.mode == Mode::Exact || self.height < self.mw {
                debug_assert!(self.mode == Mode::Exact || (j == 0 && self.width == self.nw));
                args[23] += (i * self.nw + j) * WAVE;
                args[51] = self.height.min(self.mw - i);
                args[52] = self.width.min(self.nw - j);
                args[56] += i * 10 * self.sections * TILE;
                args[57] += j * 12 * self.sections * TILE;
                if self.mode == Mode::Exact {
                    args[116] = self.nw;
                }
            }
            if let Some(base) = self.staged_b {
                // The new Guarded image uses these only in the repair code.
                words[120..123].copy_from_slice(&[base as u32, self.k as u32, self.n as u32]);
            }
            for (dest, v) in words.iter_mut().zip(args) {
                *dest = u32::try_from(v).unwrap();
            }
        }
        boxes
    }
    fn verify(&self, stats: &[[u32; 1024]]) -> Result<u64> {
        let err = || Error::other("incomplete GEMM or invalid counters");
        if self.side > 0 {
            let tiles = self.m.div_ceil(self.side) * self.n.div_ceil(self.side);
            for (i, s) in stats.iter().enumerate() {
                let jobs = tiles.saturating_sub(i).div_ceil(TILES);
                if s[72] as usize != jobs
                    || s[64..71]
                        .iter()
                        .any(|&n| n as usize != jobs * self.k.div_ceil(4096))
                {
                    return Err(err());
                }
            }
            if stats.iter().map(|s| s[73] as usize).sum::<usize>() != self.m * self.n {
                return Err(err());
            }
            return Ok(0);
        }
        let n = &stats[0];
        let guard = matches!(self.mode, Mode::Guarded | Mode::Exact);
        if !(20..=21).contains(&n[97])
            || !(n[97]..=21).contains(&n[3])
            || n[99] != n[3] - n[97]
            || (self.mode != Mode::Fast && n[97] != 21)
            || guard != (n[104] != 0)
            || n[111] > 1
            || (guard && (!(1..=3).contains(&n[109]) || n[111] >= n[109]))
            || stats.iter().map(|s| s[110]).max() != Some(n[111])
        {
            return Err(err());
        }
        let waves = n[51] * n[52] * 128 / self.rows as u32
            * if self.mode == Mode::Exact { 2 } else { 1 }
            + n[99];
        let tiles = self.rows as u32 / 32;
        let steps = waves * self.steps as u32 - (21 - n[3]) * self.sections as u32;
        let chunks = waves * tiles * 8;
        for s in stats {
            if [3, 97, 99, 104, 109, 111, 115]
                .iter()
                .any(|&i| s[i] != n[i])
                || s[108] != 0
                || s[69] != 1 + n[111]
                || s[12..16] != [steps; 4]
                || s[16..18] != [steps * tiles; 2]
                || s[18..22] != [waves; 4]
                || [70, 86, 102].iter().any(|&i| s[i] != waves)
                || s[22] != chunks
                || s[38..42] != [chunks; 4]
            {
                return Err(err());
            }
        }
        let repairs = stats.iter().map(|s| s[93] as u64).sum::<u64>();
        if repairs != stats.iter().map(|s| s[103] as u64).sum::<u64>() || (!guard && repairs != 0) {
            return Err(err());
        }
        Ok(repairs)
    }
}

/// Row-major `A[m,k]` and `B[k,n]`. Requires the entire P150a, including GDDR6.
pub fn matmul(
    a: &[f64],
    b: &[f64],
    m: usize,
    k: usize,
    n: usize,
    mode: Mode,
) -> Result<(Vec<f64>, Report)> {
    let plan = checked_plan(a, b, m, k, n, mode)?;
    let mut d = Device::open()?;
    let report = compute_host(&mut d, &plan, a, b)?;
    // No more work on this handle. The readback worker can take over L1
    // and reserve a DMA buffer without affecting a caller's next launch.
    Ok((resident::download_output(d, &plan)?, report))
}
fn checked_plan(a: &[f64], b: &[f64], m: usize, k: usize, n: usize, mode: Mode) -> Result<Plan> {
    let plan = Plan::new(m, k, n, mode)?;
    if a.len() != m * k || b.len() != k * n || a.iter().chain(b).any(|x| !x.is_finite()) {
        return Err(invalid());
    }
    Ok(plan)
}

impl Device {
    /// Guarded with the separate instrumented TRISC1 image.
    #[cfg(feature = "profile")]
    pub fn profile_matmul(
        &mut self,
        a: &[f64],
        b: &[f64],
        [m, k, n]: [usize; 3],
    ) -> Result<(Vec<f64>, Report)> {
        run_host(
            self,
            checked_plan(a, b, m, k, n, Mode::Guarded)?.profile(true)?,
            a,
            b,
        )
    }
    /// Guarded DGEMM using the Rust BFP8 and SFPU device kernels.
    pub fn matmul_rust_ozaki(
        &mut self,
        a: &[f64],
        b: &[f64],
        m: usize,
        k: usize,
        n: usize,
    ) -> Result<(Vec<f64>, Report)> {
        let mut plan = checked_plan(a, b, m, k, n, Mode::Guarded)?;
        plan.rust_ozaki = true;
        plan.reuse = false;
        run_host(self, plan, a, b)
    }
    /// Synchronous slice interface that keeps the card open between operations.
    pub fn matmul(
        &mut self,
        a: &[f64],
        b: &[f64],
        m: usize,
        k: usize,
        n: usize,
        mode: Mode,
    ) -> Result<(Vec<f64>, Report)> {
        let plan = checked_plan(a, b, m, k, n, mode)?;
        run_host(self, plan, a, b)
    }
}
fn panels(side: usize, outer: usize) -> usize {
    if side == 0 {
        outer.div_ceil(1280) * 10
    } else {
        outer.div_ceil(1536) * 12
    }
}
fn upload(
    d: &mut Device,
    base: usize,
    side: usize,
    outer: usize,
    k_len: usize,
    data: &[f64],
) -> Result<()> {
    let sections = k_len.div_ceil(1024);
    let mut buf = vec![0.; sections * 128 * 128];
    let count = panels(side, outer);
    for p in 0..count {
        for (owner, &bank) in BANKS.iter().enumerate() {
            let x = p * 128;
            let h = outer.saturating_sub(x).min(128);
            for (group, block) in buf
                .as_chunks_mut::<{ 128 * 128 }>()
                .0
                .iter_mut()
                .enumerate()
            {
                let k = group * 1024 + owner * 128;
                let w = k_len.saturating_sub(k).min(128);
                if w != 128 || h != 128 {
                    block.fill(0.);
                }
                if w == 0 || h == 0 {
                    continue;
                }
                if side == 0 {
                    for i in 0..h {
                        let a = (x + i) * k_len + k;
                        block[i * 128..i * 128 + w].copy_from_slice(&data[a..a + w]);
                    }
                } else {
                    host_layout::transpose(block, 128, &data[k * outer + x..], outer, h, w, d.avx2);
                }
            }
            let (bank, slot) = if side == 0 {
                (owner, p)
            } else {
                (p % 12 / 6 * 4 + bank, p / 12 * 12 + p % 6 * 2 + owner % 2)
            };
            d.store(bank, base + slot * sections * TILE, &buf)?;
        }
    }
    Ok(())
}
fn readback(d: &mut Device, base: usize, m: usize, n: usize) -> Result<Vec<f64>> {
    let mut out = vec![f64::NAN; m * n];
    let mut buf = vec![0.; 128 * 128];
    for wave in 0..m.div_ceil(1280) * n.div_ceil(1536) {
        for idx in 0..TILES {
            let r = (wave / n.div_ceil(1536) * 10 + idx / 12) * 128;
            let c = (wave % n.div_ceil(1536) * 12 + idx % 12) * 128;
            if r >= m || c >= n {
                continue;
            }
            d.load(idx % 8, base + wave * WAVE + idx / 8 * TILE, &mut buf)?;
            let len = 128.min(n - c);
            for i in 0..128.min(m - r) {
                let start = (r + i) * n + c;
                out[start..start + len].copy_from_slice(&buf[128 * i..128 * i + len]);
            }
        }
    }
    if out.iter().any(|x| x.is_nan()) {
        return Err(Error::other("invalid or missing output"));
    }
    Ok(out)
}

fn poison(d: &mut Device, base: usize, waves: usize) -> Result<()> {
    let poison = vec![f64::NAN; WAVE / 8];
    for bank in 0..8 {
        for wave in 0..waves {
            d.store(bank, base + wave * WAVE, &poison)?;
        }
    }
    Ok(())
}
fn run_host(d: &mut Device, plan: Plan, a: &[f64], b: &[f64]) -> Result<(Vec<f64>, Report)> {
    let report = compute_host(d, &plan, a, b)?;
    Ok((readback(d, plan.out, plan.m, plan.n)?, report))
}
fn compute_host(d: &mut Device, plan: &Plan, a: &[f64], b: &[f64]) -> Result<Report> {
    upload(d, plan.raw[0], 0, plan.m, plan.k, a)?;
    upload(d, plan.raw[1], 1, plan.n, plan.k, b)?;
    poison(d, plan.out, plan.mw * plan.nw)?;
    execute(d, plan)
}
fn execute(d: &mut Device, plan: &Plan) -> Result<Report> {
    execute_reusing(d, plan, Archive::default())
}
fn execute_reusing(d: &mut Device, plan: &Plan, mut archive: Archive) -> Result<Report> {
    let mut reused_panels = [0usize; 2];
    let mut work = GemmWork::default();
    let (m, k, n) = (plan.m, plan.k, plan.n);
    let mut launches = 0;
    let mut corrections = 0;
    let mut profile = GemmProfile::default();
    let mut start: Option<Instant> = None;
    let mut elapsed = Duration::ZERO;
    let timeout = Duration::from_secs(20 + (m * k * n / 1_000_000_000) as u64);
    for i in (0..plan.mw).step_by(plan.height) {
        for j in (0..plan.nw).step_by(plan.width) {
            let mut boxes = plan.config(i, j);
            archive.configure(plan, &mut boxes);
            // Plan and embedded image share the checked fixed-address mailbox ABI.
            let duration = unsafe {
                d.launch(
                    plan.image_for(archive.active()),
                    0xb000,
                    &mut boxes,
                    timeout,
                )?
            };
            let (begin, end) = d.interval();
            elapsed = if let Some(t) = start {
                end.duration_since(t)
            } else {
                start = Some(begin);
                duration
            };
            launches += 1;
            let fixed = plan.verify(&boxes)?;
            corrections += fixed;
            let kept = archive.verify(&boxes)?;
            work.window(plan, &boxes, kept, fixed);
            for i in 0..2 {
                reused_panels[i] += kept[i];
            }
            profile.collect(launches, plan, duration, &boxes);
            if plan.side == 0 && plan.reuse {
                // Subsequent column windows keep A. The next row window
                // can keep B only when its scale table stays at the same
                // offset (same row count and no column wrap).
                let same = if j + plan.width < plan.nw {
                    [true, false]
                } else {
                    [false, j == 0 && i + 2 * plan.height <= plan.mw]
                };
                archive = Archive::from_tile(plan, same, profile.tiles().last().unwrap());
            }
        }
    }
    Ok(Report {
        elapsed,
        gemm: elapsed,
        repack: [Duration::ZERO; 2],
        materialize: [Duration::ZERO; 2],
        tflops: 2.0 * (m * k * n) as f64 / elapsed.as_secs_f64() / 1e12,
        launches,
        corrections,
        reused_panels,
        work: (plan.side == 0).then_some(work),
        profile,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rust_ozaki_images() {
        for (m, rows) in [(17, 128), (23040, 192)] {
            let mut plan = Plan::new(m, 19456, 23040, Mode::Guarded).unwrap();
            assert_eq!(plan.rows, rows);
            let reference = plan.image();
            plan.rust_ozaki = true;
            let image = plan.image();
            assert_ne!(image, reference);
            assert!((0xd001..=0x19000).contains(&image.len()));
            assert!(image[0xb000..0xd000].iter().all(|&v| v == 0));
            for i in 0..5 {
                assert_eq!(image[i * 256..i * 256 + 4], image[..4]);
            }
        }
    }
    #[test]
    fn layout_and_images() {
        for mode in [Mode::Guarded, Mode::Fast, Mode::Accu, Mode::Exact] {
            for (m, k, n) in [(17, 129, 13), (23040, 19456, 23040)] {
                let plan = Plan::new(m, k, n, mode).unwrap();
                let image = plan.image();
                assert!(image.len() <= 0x19000);
                assert!(image[16..32].iter().all(|&x| x == 0));
                assert!(image.iter().skip(0xb000).take(8192).all(|&x| x == 0));
                if m == 23040 && mode != Mode::Exact {
                    assert_eq!(plan.rows, 192);
                    assert_eq!(plan.out + plan.mw * plan.nw * WAVE, 3865621504);
                }
                if m == 23040 && mode == Mode::Exact {
                    assert_eq!(plan.side, 0);
                    assert!(plan.height < plan.mw || plan.width < plan.nw);
                    let mut area = 0;
                    for i in (0..plan.mw).step_by(plan.height) {
                        for j in (0..plan.nw).step_by(plan.width) {
                            let args = plan.config(i, j);
                            let row = &args[0];
                            assert_eq!(row[23] as usize, plan.out + (i * plan.nw + j) * WAVE);
                            assert_eq!(row[116] as usize, plan.nw);
                            area += row[51] * row[52];
                        }
                    }
                    assert_eq!(area, 270);
                }
            }
        }
    }
}
