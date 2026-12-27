//! Optional FP64 jobs with no monitor boot or reset in the normal path.
use super::*;
use crate::{X280, X280Job};

#[crate::x280(
    no_jump_tables,
    module = "device/blocks.rs",
    module = "device/math.rs",
    module = "device/statistics.rs",
    module = "device/pointwise_ops.rs",
    module = "device/x280_math.rs",
    module = "device/x280_tensor.rs"
)]
fn tensor_job(arg: u64) -> u64 {
    x280_tensor::run(arg)
}

const PER_HART: usize = 16384;
const _: () = assert!(4 * PER_HART == 65536);

/// Each cacheable page is owned by a single hart until the final flush.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub enum X280TensorCache {
    #[default]
    Lim,
    /// Local GDDR6, 16 KiB per hart, cacheable and isolated from tensors.
    Work,
    /// Cache input pages too. Requires a 4 KiB-aligned matrix input.
    Inputs,
    /// Cache full matrix output pages and write them back explicitly.
    InputsAndOutput,
}

/// An explicit reservation of the resident monitor's large TLB slots 0..8
/// and job/data areas. Hart bits are hardware IDs, not ranks.
pub struct X280TensorEngine<'s> {
    session: &'s Session,
    mask: u16,
    job: X280Job,
    split: Split,
    profile: bool,
    vectorized: bool,
    cache: X280TensorCache,
    explicit_cache: Option<X280TensorCache>,
    prefetch: Option<X280Prefetch>,
    setup: Duration,
    reused: bool,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct X280TensorReport {
    pub shape: [usize; 2],
    /// Entire operation including layout conversion, mailbox revalidation,
    /// job dispatch, and data completion. Excludes prior engine preparation.
    pub elapsed: Duration,
    pub materialize: [Duration; 2],
    pub prepare: Duration,
    pub dispatch: Duration,
    pub collect: Duration,
    pub mask: u16,
    /// Jobs executed by X280 only. Each cached matrix job owns four rows.
    pub jobs: usize,
    /// Consecutive leading rows written by Tensix, after any axis change.
    pub tensix_rows: usize,
    pub tensix_workers: usize,
    /// Includes Tensix image staging, run, completion checks and reset.
    /// It overlaps X280 work and is already included in dispatch.
    pub tensix: Duration,
    pub tensix_active: Duration,
    pub reused: bool,
    pub profiled: bool,
    pub vectorized: bool,
    pub cache: X280TensorCache,
    /// Maxima over selected harts, sampled by CLINT. Overlap across cores.
    pub read: Duration,
    pub compute: Duration,
    pub write: Duration,
}

impl Session {
    /// Attach to previously booted tt-bare monitors. Does not change PLLs or
    /// release a core from reset. A zero mask is an error.
    ///
    /// # Safety
    /// The caller must own the chosen clusters' job and LIM data regions,
    /// and large TLB entries 0..8. Drain outstanding NoC and DMA accesses
    /// and flush any cached aliases before giving them to the engine.
    /// No external agent may use those resources until the engine is dropped.
    pub unsafe fn x280_tensors(&self, mask: u16) -> Result<X280TensorEngine<'_>> {
        let begin = Instant::now();
        let job = tensor_job();
        let reused = {
            let mut card = self.device.borrow_mut();
            let (x, cached) = card.tensor_monitors(mask, job)?;
            drop(x);
            cached
        };
        Ok(X280TensorEngine {
            session: self,
            mask,
            job,
            split: Split::Solo,
            profile: false,
            vectorized: true,
            cache: X280TensorCache::Lim,
            explicit_cache: None,
            prefetch: None,
            setup: begin.elapsed(),
            reused,
        })
    }
}

impl<'s> X280TensorEngine<'s> {
    pub fn mask(&self) -> u16 {
        self.mask
    }
    pub fn setup_time(&self) -> Duration {
        self.setup
    }
    pub fn reused(&self) -> bool {
        self.reused
    }
    pub fn code_bytes(&self) -> usize {
        self.job.bytes().len()
    }
    pub fn set_cache(&mut self, cache: X280TensorCache) {
        self.cache = cache;
        self.explicit_cache = Some(cache);
    }
    /// Use RVV for eligible FP64 chunks. Out-of-range lanes use scalar math.
    pub fn set_vectorized(&mut self, enabled: bool) {
        self.vectorized = enabled;
    }
    /// Offload the first rows of each matrix to Tensix while X280 runs
    /// the rest. Choose a multiple of 128 smaller than the row count, or
    /// zero for X280 alone. For normalization over axis 0 this means
    /// columns in the original matrix. The schedule applies to Tensix.
    pub fn set_tensix_rows(&mut self, rows: usize, schedule: Schedule) {
        self.split = if rows == 0 {
            Split::ExplicitSolo
        } else {
            Split::Fixed(rows, schedule)
        };
    }
    /// Choose a row boundary without running trials. Calibrated for
    /// 16 X280 harts, Inputs cache and RVV on P150a. Other configurations
    /// retain X280-only execution. A subsequent set_tensix_rows overrides it.
    pub fn set_auto_split(&mut self) {
        self.split = Split::Auto;
    }
    pub fn set_profiling(&mut self, enabled: bool) {
        self.profile = enabled;
    }
    pub fn unary<'t>(
        &self,
        input: impl Into<View<'t, 's>>,
        op: Unary,
    ) -> Result<(Tensor<'s>, X280TensorReport)>
    where
        's: 't,
    {
        self.execute(input.into(), op as u32, 0., false)
    }
    pub fn normalize<'t>(
        &self,
        input: impl Into<View<'t, 's>>,
        axis: usize,
        op: Normalization,
    ) -> Result<(Tensor<'s>, X280TensorReport)>
    where
        's: 't,
    {
        if axis > 1 {
            return Err(Error::other("normalization axis must be 0 or 1"));
        }
        let (code, eps) = op.parameters()?;
        self.execute(input.into(), 8 + code, eps, axis == 0)
    }
    fn execute(
        &self,
        source: View<'_, 's>,
        op: u32,
        eps: f64,
        transpose: bool,
    ) -> Result<(Tensor<'s>, X280TensorReport)> {
        let start = Instant::now();
        let s = self.session;
        let mut report = X280TensorReport {
            shape: source.shape(),
            profiled: self.profile,
            vectorized: self.vectorized,
            ..X280TensorReport::default()
        };
        let view = if transpose {
            source.transpose()
        } else {
            source
        };
        view.descriptor(s)?;
        let [m, n] = view.shape();
        let vector = m == 1 || n == 1;
        let first = match self.split {
            Split::Fixed(rows, _) => rows,
            Split::Auto
                if self.mask == u16::MAX
                    && self.vectorized
                    && self.cache == X280TensorCache::Inputs =>
            {
                balanced_rows(m, n, op)
            }
            _ => 0,
        };
        if first != 0 && (vector || first >= m || !first.is_multiple_of(128)) {
            return Err(Error::other(
                "a Tensix prefix requires a matrix and complete 128-row blocks with rows left for X280",
            ));
        }
        report.tensix_rows = first;
        let t = view.tensor;
        let direct = match t.layout {
            Layout::Right => !vector && view.transpose().identity(),
            Layout::Vector => vector && (view.identity() || view.transpose().identity()),
            _ => !vector && view.identity(),
        };
        let temp;
        let input = if direct {
            t
        } else {
            let (a, r) = view.unary_with(Unary::Copy, Schedule::auto())?;
            report.materialize[0] = r.elapsed;
            temp = a;
            &temp
        };
        let mut out = s.fresh([m, n])?;
        let jobs = if vector && (op < 8 || n == 1) {
            m.max(n).div_ceil(128)
        } else if vector {
            1
        } else {
            m.next_multiple_of(128) - first
        };
        let cached_io = matches!(
            self.cache,
            X280TensorCache::Inputs | X280TensorCache::InputsAndOutput
        );
        if cached_io
            && (vector
                || input.memory.base % 4096 != 0
                || (self.cache == X280TensorCache::InputsAndOutput && out.memory.base % 4096 != 0))
        {
            return Err(Error::other(
                "X280 cached pages require 4 KiB-aligned matrices; choose Work or Lim for vectors",
            ));
        }
        report.jobs = if cached_io { jobs / 4 } else { jobs };
        self.dispatch(input, &out, op, eps, &mut report)?;
        out.valid = true;
        if transpose {
            if vector {
                out.shape = [n, m];
            } else {
                let (converted, r) = out.transpose().unary_with(Unary::Copy, Schedule::auto())?;
                report.materialize[1] = r.elapsed;
                out = converted;
            }
        }
        report.elapsed = start.elapsed();
        Ok((out, report))
    }
    fn dispatch(
        &self,
        input: &Tensor<'_>,
        output: &Tensor<'_>,
        op: u32,
        eps: f64,
        rep: &mut X280TensorReport,
    ) -> Result<()> {
        let start = Instant::now();
        let [m, n] = output.shape;
        // All eight bank ranges are reserved. Two clusters can share a
        // direct bank, so hart IDs must remain globally disjoint.
        let scratch = if self.cache == X280TensorCache::Lim {
            None
        } else {
            Some(self.session.arena.reserve(16 * PER_HART + 4096)?)
        };
        // Tiled output addressing depends on the number of block
        // columns only. Exactly the same destination base can therefore
        // be used for the prefix and the full-width X280 suffix. The
        // cut never splits a block, page, row or reduction.
        let rows = rep.tensix_rows;
        let prefix = if rows != 0 {
            let schedule = match self.split {
                Split::Fixed(_, q) => q,
                _ => Schedule::auto().noc(if matches!(op, 4 | 5 | 7) {
                    Network::Noc1
                } else {
                    Network::Alternate
                }),
            };
            let view = if input.layout == Layout::Right {
                input.transpose()
            } else {
                input.view()
            };
            let view = view.slice(0..rows, 0..n)?;
            let base = output.memory.base as u32;
            let job = match op {
                0..8 => {
                    let team = op >= Unary::Exp as u32;
                    let image = if team {
                        view::ACTIVATION
                    } else {
                        view::POINTWISE
                    };
                    let mut params = [0; 48];
                    params[23..31].copy_from_slice(&view.descriptor(self.session)?);
                    view::map_job([rows, n], schedule, image, op, params, team, base)?.0
                }
                _ => {
                    let norm = match op {
                        8 => Normalization::Softmax,
                        9 => Normalization::LayerNorm { eps },
                        10 => Normalization::RmsNorm { eps },
                        _ => return Err(invalid()),
                    };
                    view.normalize_job(1, norm, None, None, schedule, base)?.0
                }
            };
            rep.tensix_workers = job.distribution.concurrent(job.jobs);
            Some(job)
        } else {
            None
        };
        let mut d = self.session.device.borrow_mut();
        let (mut x, reused) = d.tensor_monitors(self.mask, self.job)?;
        rep.reused = reused;
        rep.cache = self.cache;
        let harts: Vec<_> = x
            .harts()
            .filter(|h| self.mask & (1 << h) != 0)
            .take(rep.jobs)
            .collect();
        let mut params = Vec::new();
        for (rank, &h) in harts.iter().enumerate() {
            rep.mask |= 1 << h;
            let offset = h % 4 * PER_HART;
            let cookie = 0x5854454e00000000u64 | ((op as u64) << 16) | h as u64;
            let words = [
                input.memory.base as u64,
                output.memory.base as u64,
                m as u64,
                n as u64,
                input.layout as u64,
                op as u64,
                eps.to_bits(),
                rank as u64,
                harts.len() as u64,
                rep.jobs as u64,
                u64::from(self.profile),
                cookie,
                scratch.as_ref().map_or(0, |lease| {
                    0x400030000000u64
                        + lease.base.next_multiple_of(4096) as u64
                        + (h * PER_HART) as u64
                }),
                self.cache as u64,
                u64::from(self.vectorized),
                rep.tensix_rows as u64,
            ];
            let mut header = [0u8; 128];
            for (dest, v) in header.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                *dest = v.to_le_bytes();
            }
            x.write_data(h / 4, offset, &header)?;
            params.push((h, offset, cookie));
        }
        rep.prepare = start.elapsed();
        let mut restore = Vec::new();
        let run = (|| -> Result<()> {
            if let Some(config) = self.prefetch {
                for &h in &harts {
                    let old = x.prefetch(h)?;
                    if old != config {
                        restore.push((h, old));
                        x.set_prefetch(h, config)?;
                    }
                }
            }
            let mut tickets = Vec::new();
            let start = Instant::now();
            for &(h, offset, cookie) in &params {
                // The prepared engine owns this LIM slice until wait() drains
                // the job. Leases of both input and output span all tickets.
                let t = unsafe { x.submit(h, self.job, X280::DATA + offset as u64)? };
                tickets.push((t, cookie));
            }
            // A nonfinite Tensix prefix is a normal domain error. Drain
            // every X280 ticket before returning it to the caller. A real
            // card failure instead quarantines all remaining work in Drop.
            let concurrent = prefix.map(|job| {
                let begin = Instant::now();
                let result = job.run(x.concurrent_tensix());
                rep.tensix = begin.elapsed();
                result
            });
            let mut ok = true;
            let timeout = Duration::from_secs(30 + (m * n / harts.len() / 100_000) as u64);
            for (ticket, cookie) in tickets {
                ok &= x.wait(ticket, timeout)? == cookie;
            }
            rep.dispatch = start.elapsed();
            rep.tensix_active = concurrent.transpose()?.unwrap_or_default();
            let start = Instant::now();
            let mut ticks = [0; 3];
            for (rank, &(h, off, _)) in params.iter().enumerate() {
                let mut result = [0u8; 32];
                x.read_data(h / 4, off + 96, &mut result)?;
                let v = result.as_chunks::<8>().0;
                for (a, b) in ticks.iter_mut().zip(v) {
                    *a = (*a).max(u64::from_le_bytes(*b));
                }
                ok &= u64::from_le_bytes(v[3]) as usize == (rep.jobs - rank).div_ceil(harts.len());
            }
            [rep.read, rep.compute, rep.write] =
                ticks.map(|t| Duration::from_nanos(t.saturating_mul(20)));
            rep.collect = start.elapsed();
            if !ok {
                return Err(Error::other(
                    "X280 tensor result is nonfinite or incomplete",
                ));
            }
            Ok(())
        })();
        // Never touch registers on a hart whose ticket hasn't drained.
        let mut restored = Ok(());
        for (h, old) in restore {
            if x.pending() & (1 << h) == 0 {
                restored = restored.and(x.set_prefetch(h, old));
            }
        }
        run.and(restored)
    }
}

#[derive(Clone, Copy)]
enum Split {
    Solo,
    ExplicitSolo,
    Fixed(usize, Schedule),
    Auto,
}

// X07, P150a at 1350/800 MHz. Estimate both end times on a common
// timeline. Tiled unary jobs charge the slowest strip and normalization
// charges the longest chain of whole rows. No candidate can split a block.
fn balanced_rows(m: usize, n: usize, op: u32) -> usize {
    if !(256..=8192).contains(&m) || !(512..=2048).contains(&n) {
        return 0;
    }
    // Tenths of a nanosecond per element on X280. For Tensix, ns per
    // 128 floats per tile (unary) or per float per hart (normalization).
    let (x, t) = match op {
        4 => (96, 100_000),
        5 => (108, 98_000),
        6 => (95, 31_000),
        7 => (128, 319_000),
        8 => (114, 4_750),
        9 => (149, 2_010),
        10 => (114, 980),
        _ => return 0,
    };
    let x_cost = |rows: usize| {
        let active = (m - rows).next_multiple_of(64);
        let padded = (m - rows).next_multiple_of(128) - active;
        (x * active + 43 * padded) * n.next_multiple_of(128) / 10
    };
    let mut best = (x_cost(0), 0);
    for rows in (128..m).step_by(128) {
        let (active, workers) = if op < 8 {
            let blocks = rows / 128 * n.div_ceil(128);
            let strips = view::team_strips(blocks, 48);
            let jobs = blocks * strips;
            (jobs.div_ceil(48) * 128 / strips * t, 48.min(jobs))
        } else {
            // All three plans are cached for the calibrated widths.
            let Ok(p) = NormalizationPlan::inspect(
                [rows, n],
                1,
                Normalization::Softmax,
                Schedule::auto().noc(Network::Alternate),
            ) else {
                continue;
            };
            (
                p.jobs.div_ceil(48) * p.groups_per_job.div_ceil(p.harts_per_worker) * n * t,
                p.workers,
            )
        };
        let finish = active + 16_000 * workers;
        best = best.min((x_cost(rows).max(finish), rows));
    }
    best.1
}

use crate::X280Prefetch;
use crate::offload::{
    AutoOffloadDecision, Operation, Placement as Target, Resources, X280DispatchPolicy,
};

impl X280DispatchPolicy {
    /// Plan in original coordinates. Row cuts refer to the normalized view.
    /// The output page alignment is checked again at allocation time.
    pub fn decide(
        self,
        shape: [usize; 2],
        operation: Operation,
        r: Resources,
    ) -> Result<AutoOffloadDecision> {
        use X280TensorCache::*;
        let [mut m, mut n] = shape;
        let op = match operation {
            Operation::Unary(u) => u as u32,
            Operation::Normalize { axis, op } => {
                if axis > 1 {
                    return Err(invalid());
                }
                if axis == 0 {
                    core::mem::swap(&mut m, &mut n);
                }
                8 + op.parameters()?.0
            }
        };
        let size = m.checked_mul(n).filter(|v| *v != 0).ok_or_else(invalid)?;
        let matrix = m > 1 && n > 1;
        let available = r.mask != 0
            && (0..4).all(|i| r.mask & (15 << (4 * i)) == 0 || (1..=15).contains(&r.cache_ways[i]));
        let scratch = r.scratch_bytes >= 16 * PER_HART + 4096;
        let (cache, cache_reason) = match self.cache {
            Some(c) => (c, "explicit cache"),
            None if !available || !scratch || size < 16384 => {
                (Lim, "LIM avoids a per-bank scratch lease")
            }
            None if !matrix || !r.input_aligned => (Work, "only private scratch is page aligned"),
            None => (Inputs, "X07 cached input avoids output flush cost"),
        };
        let (placement, reason) = match self.placement {
            Target::Split(rows)
                if !matrix || rows == 0 || rows >= m || !rows.is_multiple_of(128) =>
            {
                return Err(invalid());
            }
            Target::Auto if !available || r.mask != u16::MAX || r.cache_ways != [15; 4] => {
                (Target::Tensix, "X07 requires 16 prepared harts and 15 ways")
            }
            Target::Auto if !r.rvv || !r.direct || cache != Inputs || !scratch => (
                Target::Tensix,
                "outside X07 direct cached RVV configuration",
            ),
            Target::Auto
                if !(4..=10).contains(&op)
                    || !(256..=8192).contains(&m)
                    || !(512..=2048).contains(&n)
                    || size < 256 * 1024 =>
            {
                (Target::Tensix, "operation or shape outside X07 calibration")
            }
            Target::Auto if op == 10 && size < 1024 * 1024 => (
                Target::Tensix,
                "X07 small RMSNorm has no reliable split gain",
            ),
            Target::Auto => match balanced_rows(m, n, op) {
                0 if matches!(op, 6 | 9 | 10) => (
                    Target::Tensix,
                    "X07 cheaper Tensix operation without a profitable cut",
                ),
                0 => (Target::X280, "X07 prefix overhead exceeds overlap"),
                rows => (
                    Target::Split(rows),
                    "X07 minimum estimated parallel finish time",
                ),
            },
            explicit => (explicit, "explicit placement"),
        };
        if placement != Target::Tensix
            && (!available
                || (cache != Lim && !scratch)
                || (matches!(cache, Inputs | InputsAndOutput) && (!matrix || !r.input_aligned)))
        {
            return Err(Error::other(
                "requested X280 resources or aligned pages unavailable",
            ));
        }
        let network_reason = match (self.network, placement) {
            (Some(_), _) => "explicit NoC schedule",
            (_, Target::Split(_)) if matches!(op, 4 | 5 | 7) => {
                "X07 Exp, Log and GELU prefix on NoC 1"
            }
            (_, Target::Split(_)) => "X07 alternate prefix transfers",
            _ => "no hybrid prefix",
        };
        let network = self.network.unwrap_or(match placement {
            Target::Split(_) if matches!(op, 4 | 5 | 7) => Network::Noc1,
            Target::Split(_) => Network::Alternate,
            _ => Network::Auto,
        });
        let prefetch = self.prefetch.unwrap_or(
            if placement != Target::Tensix && matches!(cache, Inputs | InputsAndOutput) && n >= 512
            {
                X280Prefetch::RECOMMENDED
            } else {
                X280Prefetch::OFF
            },
        );
        Ok(AutoOffloadDecision {
            placement,
            cache,
            prefetch,
            network,
            reason,
            cache_reason,
            network_reason,
            prefetch_reason: if self.prefetch.is_some() {
                "explicit prefetch"
            } else if prefetch == X280Prefetch::OFF {
                "no long cached X280 input stream"
            } else {
                "long page-aligned cached input stream"
            },
        })
    }

    /// Execute against an optional, explicitly reserved engine. None is a
    /// pure Tensix path. With managed prefetch, restore idle harts on exit.
    /// After a timeout retain ownership and recheck prefetch after recovery.
    pub fn run<'s>(
        mut self,
        input: &Tensor<'s>,
        operation: Operation,
        engine: Option<&X280TensorEngine<'s>>,
    ) -> Result<(Tensor<'s>, AutoOffloadDecision)> {
        let mut resources = Resources::default();
        let mut schedule = None;
        if let Some(e) = engine
            && self.placement != Target::Tensix
        {
            if !core::ptr::eq(e.session, input.session) {
                return Err(invalid());
            }
            if self.placement == Target::Auto {
                match e.split {
                    Split::Fixed(rows, q) => {
                        self.placement = Target::Split(rows);
                        schedule = Some(q);
                        self.network = Some(q.noc);
                    }
                    Split::ExplicitSolo => self.placement = Target::X280,
                    _ => (),
                }
            }
            self.cache = self.cache.or(e.explicit_cache);
            let transpose = matches!(operation, Operation::Normalize { axis: 0, .. });
            let direct =
                input.shape.contains(&1) || matches!(input.layout, Layout::Right) == transpose;
            let aligned = direct && input.memory.base.is_multiple_of(4096);
            resources = Resources {
                mask: e.mask,
                cache_ways: e.session.device.borrow_mut().x280_status()?.cache_ways,
                rvv: e.vectorized,
                direct,
                input_aligned: aligned,
                scratch_bytes: usize::MAX,
            };
        }
        // A forced cached conversion must validate the newly materialized
        // input address in execute, not the original tensor's address.
        if !resources.direct && self.cache.is_some() && self.placement != Target::Auto {
            resources.input_aligned = true;
        }
        let mut d = self.decide(input.shape, operation, resources)?;
        if d.placement != Target::Tensix && d.cache != X280TensorCache::Lim && self.cache.is_none()
        {
            // Probe with the output held, in the same first-fit order as execute.
            let shape = if matches!(operation, Operation::Normalize { axis: 0, .. }) {
                [input.shape[1], input.shape[0]]
            } else {
                input.shape
            };
            let temp = if resources.direct {
                None
            } else {
                Some(input.session.fresh(shape)?)
            };
            let output = input.session.fresh(shape)?;
            if input.session.arena.reserve(16 * PER_HART + 4096).is_err() {
                resources.scratch_bytes = 0;
                d = self.decide(input.shape, operation, resources)?;
            }
            drop((output, temp));
        }
        let q = schedule.unwrap_or_else(|| Schedule::auto().noc(d.network));
        let result = if d.placement == Target::Tensix {
            match operation {
                Operation::Unary(u) => input.view().unary_with(u, q)?.0,
                Operation::Normalize { axis, op } => input.normalize_with(axis, op, q)?.0,
            }
        } else {
            let mut e = X280TensorEngine {
                prefetch: if self.manage_prefetch || self.prefetch.is_some() {
                    Some(d.prefetch)
                } else {
                    None
                },
                ..*engine.ok_or_else(invalid)?
            };
            e.set_cache(d.cache);
            e.set_tensix_rows(
                if let Target::Split(rows) = d.placement {
                    rows
                } else {
                    0
                },
                q,
            );
            match operation {
                Operation::Unary(u) => e.unary(input, u)?.0,
                Operation::Normalize { axis, op } => e.normalize(input, axis, op)?.0,
            }
        };
        Ok((result, d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn x280_calibrated_splits() {
        for op in 4..=10 {
            for (m, n) in [
                (256, 512),
                (513, 1017),
                (1024, 1024),
                (1935, 2048),
                (8192, 1000),
            ] {
                let rows = balanced_rows(m, n, op);
                assert!(rows < m && rows.is_multiple_of(128));
            }
            assert_eq!(balanced_rows(1024, 2049, op), 0);
            assert_eq!(balanced_rows(1, 1024, op), 0);
        }
        assert_eq!(balanced_rows(1024, 1024, 0), 0);
        assert_eq!(balanced_rows(1024, 1024, 7), 128);
        assert_eq!(balanced_rows(1024, 1024, 9), 640);
    }
}
