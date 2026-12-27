//! Model the P150a archive + ring + Matrix + CRT schedules. Count
//! payload once per transaction, not once per physical link hop.
//! See benches/ROOFLINE.md for derivation, assumptions and exclusions.
use super::*;
use alloc::string::String;
use core::fmt::Write;

const WORKERS: u64 = TILES as u64;
const SHARD: u64 = 16_384;
const RAW: u64 = 128 * 1024 * 8;
const PANEL64: u64 = 64 * 1024;
const MVMUL_OPS: u64 = 8 * 16 * 16 * 2;
const MVMUL_PER_PRODUCT: u64 = 64 * 64 * 1024 * 2 / MVMUL_OPS;

/// Counts implied by the verified schedule. Includes padding, both Exact
/// levels, the base-97 auxiliary plane, extra passes, and corrections.
/// No transaction headers, credits, retransmissions or host traffic.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct GemmCost {
    pub repack_read: u64,
    pub repack_write: u64,
    pub encode_read: u64,
    pub encode_write: u64,
    pub stream_read: u64,
    pub scales_read: u64,
    pub output_write: u64,
    pub correction_read: u64,
    pub correction_write: u64,
    /// Aggregate payload between Tensix tiles for distributing A and B.
    pub relay_bytes: u64,
    /// Per worker, all waves included. One cycle issues one LoFi MVMUL.
    pub matrix_cycles: u64,
}
impl GemmCost {
    pub fn lofi_ops(&self) -> u64 {
        self.matrix_cycles * MVMUL_OPS * WORKERS
    }
    pub fn gddr_read(&self) -> u64 {
        self.repack_read
            + self.encode_read
            + self.stream_read
            + self.scales_read
            + self.correction_read
    }
    pub fn gddr_write(&self) -> u64 {
        self.repack_write + self.encode_write + self.output_write + self.correction_write
    }
    pub fn gddr_bytes(&self) -> u64 {
        self.gddr_read() + self.gddr_write()
    }
    fn pre_stream_bytes(&self) -> u64 {
        self.repack_read + self.repack_write + self.encode_read + self.encode_write
    }
    /// A lower bound in ns at the specified ceilings. Repacks and
    /// archive construction precede the first multiply of each window.
    /// The remaining GDDR6 work may overlap the matrix instructions.
    pub fn limit(&self, clock_mhz: f64, gddr_gbs: f64) -> Result<GemmLimit> {
        if !clock_mhz.is_finite()
            || !gddr_gbs.is_finite()
            || clock_mhz <= 0.
            || gddr_gbs <= 0.
            || self.matrix_cycles == 0
        {
            return Err(Error::other(
                "expected a matrix schedule and positive, finite ceilings",
            ));
        }
        let matrix_ns = self.matrix_cycles as f64 * 1000. / clock_mhz;
        let gddr_ns = self.gddr_bytes() as f64 / gddr_gbs;
        let pre_stream_ns = self.pre_stream_bytes() as f64 / gddr_gbs;
        let bound_ns = pre_stream_ns + matrix_ns.max(gddr_ns - pre_stream_ns);
        if !bound_ns.is_finite() || bound_ns <= 0. {
            return Err(Error::other("invalid GEMM bound"));
        }
        Ok(GemmLimit {
            matrix_ns,
            gddr_ns,
            pre_stream_ns,
            bound_ns,
        })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct GemmLimit {
    pub matrix_ns: f64,
    pub gddr_ns: f64,
    pub pre_stream_ns: f64,
    pub bound_ns: f64,
}
/// The old Fast mailbox does not record which wave first needed the
/// 21st plane. A staged correction need not visit padded columns. Keep
/// distinct lower and upper counts rather than guessing in either case.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GemmWork {
    pub useful_flops: u64,
    pub minimum: GemmCost,
    pub maximum: GemmCost,
}
impl GemmWork {
    pub(super) fn window(
        &mut self,
        p: &Plan,
        boxes: &[[u32; 1024]],
        kept: [usize; 2],
        repairs: u64,
    ) {
        if p.side != 0 {
            return;
        }
        self.useful_flops = 2 * (p.m * p.k * p.n) as u64;
        let b = &boxes[0];
        let sections = p.sections as u64;
        let waves = u64::from(b[70]);
        let levels = if p.mode == Mode::Exact { 2 } else { 1 };
        let rows = p.rows as u64;
        let ap = u64::from(b[51]) * 10;
        let bp = u64::from(b[52]) * 12;
        let fresh = ap + bp - (kept[0] + kept[1]) as u64;
        let passes = u64::from(b[111]) + 1;
        let retries = boxes.iter().map(|s| u64::from(s[114])).sum::<u64>();
        let probe = if matches!(p.mode, Mode::Guarded | Mode::Exact) && fresh != 0 {
            2 * 16 * sections * 1024 * 8
        } else {
            0
        };
        let [least, most] = match (b[97], b[3]) {
            (20, 20) => [waves, waves],
            (20, 21) => [1, waves - 1],
            _ => [0, 0],
        };
        for (cost, short, upper) in [
            (&mut self.minimum, most, false),
            (&mut self.maximum, least, true),
        ] {
            // Counter 16 is the final token, not a count if Fast skips
            // planes. Apply the actual number of short waves instead.
            let steps = waves * p.steps as u64 - short * sections;
            cost.matrix_cycles += steps * (rows / 64) * 2 * MVMUL_PER_PRODUCT;
            cost.encode_read += probe + ((1 + levels) * fresh * passes + retries) * sections * RAW;
            cost.encode_write += fresh * passes * (levels * p.steps as u64 * 8 * SHARD + 1024);
            let a = steps * 10 * (rows / 64) * PANEL64;
            let b = steps * 12 * 2 * PANEL64;
            cost.stream_read += a + b;
            cost.relay_bytes += 11 * a + 9 * b;
            cost.scales_read += waves * WORKERS * if rows == 192 { 3072 } else { 2048 };
            cost.output_write += waves / levels * WORKERS * rows * 128 * 8;
            let a_read = sections * 1024 * 8;
            let b_read = if p.staged_b.is_none() {
                a_read
            } else if upper || p.n.is_multiple_of(1536) {
                p.k.div_ceil(128) as u64 * 128 * 64
            } else {
                0
            };
            cost.correction_read += repairs * (a_read + b_read);
            cost.correction_write += repairs * 8;
        }
    }
    pub(super) fn repack(&mut self, shape: [usize; 2], layout: Layout, side: usize) {
        let [m, n] = shape;
        let (outer, k) = if side == 0 { (m, n) } else { (n, m) };
        let reads =
            m.div_ceil(128) * n.div_ceil(128) * if layout == Layout::Vector { 1024 } else { TILE };
        let writes = panels(side, outer) * k.div_ceil(1024) * 8 * TILE;
        for cost in [&mut self.minimum, &mut self.maximum] {
            cost.repack_read += reads as u64;
            cost.repack_write += writes as u64;
        }
    }
}

/// Inclusive per-tile cycle distribution for one launch. The median
/// averages the two center samples. Peaks of parallel stages do not add.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileCycles {
    pub min: u32,
    pub median: f64,
    pub max: u32,
}
impl GemmProfile {
    /// Returns None on a missing launch or possible 32-bit rollover.
    /// Launch numbers start at one. Matrix counter fields are valid only
    /// for a profiled image (see GemmCounters::matrix_profile).
    pub fn cycles(
        &self,
        launch: usize,
        counter: impl Fn(&GemmCounters) -> u32,
    ) -> Option<TileCycles> {
        let start = launch.checked_sub(1)?.checked_mul(TILES)?;
        let tiles = self.tiles().get(start..)?.get(..TILES)?;
        if tiles.iter().any(|t| t.may_wrap || t.launch != launch) {
            return None;
        }
        let mut a = core::array::from_fn::<_, TILES, _>(|i| counter(&tiles[i]));
        a.sort_unstable();
        Some(TileCycles {
            min: a[0],
            median: (f64::from(a[(TILES - 1) / 2]) + f64::from(a[TILES / 2])) * 0.5,
            max: a[TILES - 1],
        })
    }
}

impl Report {
    /// Machine-readable counts and analytic ceilings for standard FP64
    /// inputs. Costs of earlier view materialization and typed casts are
    /// not modeled. Their time is always included in elapsed and throughput.
    pub fn roofline_csv(&self, clock_mhz: f64, gddr_gbs: f64) -> Result<String> {
        let work = self
            .work
            .ok_or_else(|| Error::other("no Matrix Engine work for direct Exact"))?;
        let mut out = String::from(
            "range,clock_mhz,gddr_gbs,useful_flops,lofi_ops,matrix_cycles_per_tile,repack_read,repack_write,encode_read,encode_write,stream_read,scales_read,output_write,correction_read,correction_write,relay_bytes,gddr_bytes,flops_per_byte,matrix_min_ns,gddr_min_ns,pre_stream_min_ns,lower_bound_ns,upper_tflops,matrix_fraction,gddr_fraction,combined_fraction,elapsed_ns,tflops,earlier_materialization\n",
        );
        for (range, c) in [("min", work.minimum), ("max", work.maximum)] {
            let l = c.limit(clock_mhz, gddr_gbs)?;
            let bytes = c.gddr_bytes();
            let dt = self.elapsed.as_secs_f64() * 1e9;
            let ops = work.useful_flops;
            writeln!(out,"{range},{clock_mhz},{gddr_gbs},{ops},{},{},{},{},{},{},{},{},{},{},{},{},{bytes},{},{},{},{},{},{},{},{},{},{},{},{}",
                c.lofi_ops(),c.matrix_cycles,c.repack_read,c.repack_write,c.encode_read,c.encode_write,c.stream_read,c.scales_read,c.output_write,c.correction_read,c.correction_write,c.relay_bytes,
                ops as f64/bytes as f64,l.matrix_ns,l.gddr_ns,l.pre_stream_ns,l.bound_ns,ops as f64/l.bound_ns/1e3,l.matrix_ns/dt,l.gddr_ns/dt,l.bound_ns/dt,self.elapsed.as_nanos(),self.tflops,
                self.materialize.iter().any(|v|!v.is_zero())).unwrap();
        }
        Ok(out)
    }
}

use crate::{
    Bottleneck, ComputeEngine, HardwareCeilings, RooflineBound, RooflineModel, RooflineReport,
    RooflineWork,
};

fn positive(n: f64) -> bool {
    n.is_finite() && n > 0.
}
impl HardwareCeilings {
    pub const GDDR_GBS: f64 = 512.;
    pub const LINK_GBS: f64 = 86.4;
    pub const PAYLOAD_GBS: f64 = Self::LINK_GBS * 256. / 257.;
    /// Ideal issue model. One MVMUL phase or 32-lane MAD per tile,
    /// one scalar instruction per Baby hart, or one scalar / 256-bit
    /// vector FMA per X280 hart per cycle. Supply the engine clock,
    /// independent of the nominal 1350 MHz directed NoC link.
    pub fn p150a(engine: ComputeEngine, units: usize, mhz: f64) -> Result<Self> {
        use ComputeEngine::*;
        let (max, ops) = match engine {
            Matrix(fmt, f) if fmt.supports(f) => (TILES, MVMUL_OPS as f64 / f.phases() as f64),
            Matrix(..) => return Err(Error::other("unsupported matrix format and fidelity")),
            SfpuMad => (TILES, 64.),
            BabyRiscV => (5 * TILES, 1.),
            X280ScalarFma => (16, 2.),
            X280RvvF64 => (16, 8.),
            X280RvvF32 => (16, 16.),
        };
        let compute_gops = ops * units as f64 * mhz / 1000.;
        if units > max || !positive(compute_gops) {
            return Err(Error::other("invalid engine count or clock"));
        }
        Ok(Self {
            compute_gops,
            gddr_gbs: Self::GDDR_GBS,
            noc_payload_gbs: Self::PAYLOAD_GBS,
        })
    }
    fn bound(self, w: RooflineWork, elapsed: f64) -> Result<RooflineBound> {
        if ![self.compute_gops, self.gddr_gbs, self.noc_payload_gbs]
            .into_iter()
            .all(positive)
        {
            return Err(Error::other("expected finite positive ceilings"));
        }
        let mut ns = w.executed_ops as f64 / self.compute_gops;
        let mut limit = Bottleneck::Compute;
        for (time, b) in [
            (w.gddr_bytes as f64 / self.gddr_gbs, Bottleneck::Gddr),
            (w.noc_bytes as f64 / self.noc_payload_gbs, Bottleneck::Noc),
        ] {
            if time > ns {
                ns = time;
                limit = b
            }
        }
        let percent = ns / elapsed * 100.;
        if !positive(percent) {
            return Err(Error::other("empty work or invalid bound"));
        }
        Ok(RooflineBound { limit, ns, percent })
    }
}
impl RooflineWork {
    /// Choose minimum or maximum explicitly. Aggregate relay traffic
    /// requires a matching aggregate NoC ceiling.
    pub fn ozaki(work: &GemmWork, upper: bool) -> Self {
        let cost = if upper { work.maximum } else { work.minimum };
        Self {
            useful_flops: work.useful_flops,
            executed_ops: cost.lofi_ops(),
            gddr_bytes: cost.gddr_bytes(),
            noc_bytes: cost.relay_bytes,
        }
    }
}
impl RooflineModel {
    /// Fully overlapped lower bound. Use GemmCost::limit for serialized
    /// repacking and encoding. Percentages above 100 are left visible.
    pub fn analyze(
        self,
        w: RooflineWork,
        elapsed_ns: f64,
        clock_mhz: f64,
        watts: f64,
    ) -> Result<RooflineReport> {
        if ![elapsed_ns, clock_mhz, watts].into_iter().all(positive) {
            return Err(Error::other("invalid elapsed time, clock or power"));
        }
        let intensity = |bytes: u64| (bytes != 0).then(|| w.useful_flops as f64 / bytes as f64);
        let useful_gflops = w.useful_flops as f64 / elapsed_ns;
        let gddr_gbs = w.gddr_bytes as f64 / elapsed_ns;
        let noc_gbs = w.noc_bytes as f64 / elapsed_ns;
        Ok(RooflineReport {
            work: w,
            theoretical: self.theoretical.bound(w, elapsed_ns)?,
            measured: self.measured.map(|c| c.bound(w, elapsed_ns)).transpose()?,
            clock_mhz,
            watts,
            elapsed_ns,
            gddr_flops_per_byte: intensity(w.gddr_bytes),
            noc_flops_per_byte: intensity(w.noc_bytes),
            useful_gflops,
            executed_gops: w.executed_ops as f64 / elapsed_ns,
            gddr_gbs,
            noc_gbs,
            gflops_per_w: useful_gflops / watts,
            gddr_gbs_per_w: gddr_gbs / watts,
            noc_gbs_per_w: noc_gbs / watts,
        })
    }
}
impl core::fmt::Display for RooflineReport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "{:.1} ns @ {:.1} MHz {:.2} W | useful {} FLOP {:.3} GFLOP/s {:.3} GFLOP/s/W | executed {} ops {:.3} GOP/s",
            self.elapsed_ns,
            self.clock_mhz,
            self.watts,
            self.work.useful_flops,
            self.useful_gflops,
            self.gflops_per_w,
            self.work.executed_ops,
            self.executed_gops
        )?;
        for (label, ai, rate, eff) in [
            (
                "GDDR",
                self.gddr_flops_per_byte,
                self.gddr_gbs,
                self.gddr_gbs_per_w,
            ),
            (
                "NoC",
                self.noc_flops_per_byte,
                self.noc_gbs,
                self.noc_gbs_per_w,
            ),
        ] {
            write!(f, " | {label} {rate:.3} GB/s {eff:.3} GB/s/W")?;
            if let Some(v) = ai {
                write!(f, " {v:.3} FLOP/B")?
            }
        }
        for (name, b) in [
            ("theory", Some(self.theoretical)),
            ("measured", self.measured),
        ] {
            if let Some(b) = b {
                write!(
                    f,
                    " | {name} {:?} {:.2}% ({:.1} ns)",
                    b.limit, b.percent, b.ns
                )?
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn window(
        mode: Mode,
        m: usize,
        k: usize,
        n: usize,
        planes: [u32; 2],
        kept: [usize; 2],
    ) -> GemmWork {
        let p = Plan::new(m, k, n, mode).unwrap();
        let mut data = p.config(0, 0);
        for b in &mut data {
            b[97] = planes[0];
            b[3] = planes[1];
            b[70] = b[51] * b[52] * 128 / p.rows as u32 * if mode == Mode::Exact { 2 } else { 1 }
                + planes[1]
                - planes[0];
        }
        let mut w = GemmWork::default();
        w.window(&p, &data, kept, 0);
        w
    }
    #[test]
    fn aligned_schedule_counts() {
        let w = window(Mode::Guarded, 23040, 19456, 23040, [21; 2], [0, 0]);
        let c = w.minimum;
        assert_eq!(c, w.maximum);
        assert_eq!(w.useful_flops, 20_656_108_339_200);
        assert_eq!(c.matrix_cycles, 180 * 402 * 6 * 2048);
        assert_eq!(c.lofi_ops(), 2 * 23040 * 23040 * 402 * 1024);
        assert_eq!(c.output_write, 23040 * 23040 * 8);
        assert_eq!(c.encode_write, 360 * (402 * 8 * 16384 + 1024));
        assert_eq!(c.encode_read, (2 * 360 * 128 + 2 * 16) * 19456 * 8);
        assert_eq!(c.stream_read, 180 * 402 * 54 * 65536);
        assert_eq!(c.stream_read + c.relay_bytes, 180 * 402 * 120 * 5 * 65536);
        let limit = c.limit(1350., 512.).unwrap();
        assert!(limit.bound_ns > limit.matrix_ns && limit.bound_ns > limit.gddr_ns);
        assert!(c.limit(f64::NAN, 512.).is_err() && c.limit(1350., 0.).is_err());
    }
    #[test]
    fn actual_short_passes_and_cache() {
        let full = window(Mode::Accu, 1280, 1024, 4608, [21; 2], [0, 0]);
        let short = window(Mode::Fast, 1280, 1024, 4608, [20; 2], [0, 0]);
        let retry = window(Mode::Fast, 1280, 1024, 4608, [20, 21], [0, 0]);
        let factor = 4 * 2048;
        assert_eq!(short.minimum.matrix_cycles, 3 * 21 * factor);
        assert_eq!(short.minimum, short.maximum);
        assert_eq!(full.minimum.matrix_cycles, 3 * 22 * factor);
        assert_eq!(retry.minimum.matrix_cycles, (4 * 22 - 3) * factor);
        assert_eq!(retry.maximum.matrix_cycles, (4 * 22 - 1) * factor);
        let x = window(Mode::Exact, 1280, 1024, 4608, [21; 2], [10, 36]);
        assert_eq!(x.minimum.matrix_cycles, 2 * full.minimum.matrix_cycles);
        assert_eq!(x.minimum.output_write, full.minimum.output_write);
        assert_eq!(x.minimum.encode_write + x.minimum.encode_read, 0);
    }
    #[test]
    fn distribution_handles_wrap_and_invalid_indices() {
        let p = Plan::new(1280, 1024, 1536, Mode::Guarded).unwrap();
        let mut data = p.config(0, 0);
        for (i, b) in data.iter_mut().enumerate() {
            b[55] = (TILES - i) as u32;
        }
        let mut prof = GemmProfile::default();
        prof.collect(1, &p, Duration::ZERO, &data);
        prof.collect(2, &p, Duration::from_secs(3), &data);
        let f = |t: &GemmCounters| t.encode;
        assert_eq!(
            prof.cycles(1, f),
            Some(TileCycles {
                min: 1,
                median: 60.5,
                max: 120
            })
        );
        for launch in [0, 2, 3, usize::MAX] {
            assert_eq!(prof.cycles(launch, f), None);
        }
    }
    #[test]
    fn engine_limits() {
        use crate::matrix::{Fidelity::*, Format::*};
        use ComputeEngine::*;
        let peak = |e| HardwareCeilings::p150a(e, 1, 1000.).unwrap().compute_gops;
        for (fmt, f, n) in [
            (Bfp4, LoFi, 1),
            (Bfp8, HiFi2, 2),
            (Bf16, HiFi3, 3),
            (F16, HiFi4, 4),
            (I8, HiFi4, 4),
            (Fp8, LoFi, 1),
        ] {
            assert_eq!(peak(Matrix(fmt, f)), 4096. / n as f64);
        }
        assert!(HardwareCeilings::p150a(Matrix(I8, LoFi), 1, 1350.).is_err());
        assert_eq!(
            [SfpuMad, BabyRiscV, X280ScalarFma, X280RvvF64, X280RvvF32].map(peak),
            [64., 1., 2., 8., 16.]
        );
        assert!((HardwareCeilings::PAYLOAD_GBS - 86.06).abs() < 0.01);
    }
    #[test]
    fn generic_bounds() {
        let theory = HardwareCeilings::p150a(ComputeEngine::SfpuMad, 1, 1000.).unwrap();
        let model = RooflineModel {
            theoretical: theory,
            measured: Some(HardwareCeilings {
                gddr_gbs: 128.,
                ..theory
            }),
        };
        let mut w = RooflineWork {
            useful_flops: 512,
            executed_ops: 640,
            gddr_bytes: 2048,
            noc_bytes: 0,
        };
        let r = model.analyze(w, 20., 1300., 4.).unwrap();
        assert_eq!(r.theoretical.limit, Bottleneck::Compute);
        assert_eq!(r.theoretical.percent, 50.);
        assert_eq!(r.measured.unwrap().limit, Bottleneck::Gddr);
        assert_eq!(r.measured.unwrap().percent, 80.);
        assert_eq!(r.gddr_flops_per_byte, Some(0.25));
        assert_eq!(r.noc_flops_per_byte, None);
        assert_eq!(r.gflops_per_w, 6.4);
        assert_eq!(r.gddr_gbs_per_w, 25.6);
        assert!(alloc::format!("{r}").contains("executed 640"));
        w.noc_bytes = 4096;
        assert_eq!(
            model
                .analyze(w, 100., 1200., 20.)
                .unwrap()
                .theoretical
                .limit,
            Bottleneck::Noc
        );
        assert!(model.analyze(w, 1., 1., f64::NAN).is_err());
        assert!(model.analyze(Default::default(), 1., 1., 1.).is_err());
        let gemm = window(Mode::Fast, 1280, 1024, 4608, [20, 21], [0, 0]);
        let a = RooflineWork::ozaki(&gemm, false);
        let b = RooflineWork::ozaki(&gemm, true);
        assert_eq!(a.useful_flops, b.useful_flops);
        assert!(a.executed_ops < b.executed_ops);
    }
}
