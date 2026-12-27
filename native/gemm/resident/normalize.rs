//! Fused FP64 normalization. Each worker owns complete rows or complete
//! columns, including all of the reductions on the chosen dimension.
use super::view::{self, Distribution};
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Normalization {
    Softmax,
    LayerNorm { eps: f64 },
    RmsNorm { eps: f64 },
}
impl Normalization {
    pub(super) fn parameters(self) -> Result<(u32, f64)> {
        let (op, eps) = match self {
            Self::Softmax => (0, 0.),
            Self::LayerNorm { eps } => (1, eps),
            Self::RmsNorm { eps } => (2, eps),
        };
        if !eps.is_finite() || eps < 0. {
            return Err(Error::other("epsilon must be finite and nonnegative"));
        }
        Ok((op, eps))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct NormalizationPlan {
    pub shape: [usize; 2],
    pub operation: Normalization,
    pub axis: usize,
    pub width: usize,
    pub groups: usize,
    /// Largest job. Adjacent jobs can differ by one alignment unit.
    pub groups_per_job: usize,
    pub strips_per_block: usize,
    pub alignment: usize,
    pub jobs: usize,
    /// Full input traversals. The generic path may fetch the same physical
    /// source block multiple times for broadcast or strided access.
    pub passes: usize,
    pub cached: bool,
    pub tiles: Tiles,
    pub workers: usize,
    pub max_concurrent_workers: usize,
    pub harts_per_worker: usize,
    pub launches: usize,
}
impl NormalizationPlan {
    pub fn inspect(
        shape: [usize; 2],
        axis: usize,
        operation: Normalization,
        schedule: Schedule,
    ) -> Result<Self> {
        let (plan, _) = Self::distribution(shape, axis, operation, schedule)?;
        Ok(plan)
    }
    fn distribution(
        shape: [usize; 2],
        axis: usize,
        operation: Normalization,
        schedule: Schedule,
    ) -> Result<(Self, Distribution)> {
        operation.parameters()?;
        if axis > 1 {
            return Err(Error::other("normalization axis must be 0 or 1"));
        }
        if shape.iter().any(|n| !(1..=4_000_000).contains(n)) {
            return Err(invalid());
        }
        view::output_layout(shape).required_per_bank(shape)?;
        let width = shape[axis];
        let groups = shape[axis ^ 1];
        let available = Distribution::select(schedule, usize::MAX)?.workers;
        // A column stripe owns complete 64-byte lines. A vector with
        // singleton feature dimension is written a whole page at a time.
        let min = if axis == 0 && !shape.contains(&1) {
            8
        } else {
            1
        };
        let alignment = if width == 1 { 128 } else { min };
        let units = 128 / alignment;
        let blocks = width.div_ceil(128);
        let max_strips = if groups == 1 { 1 } else { units };
        if schedule.strips.is_some_and(|s| s == 0 || s > max_strips) {
            return Err(Error::other(alloc::format!(
                "normalization needs 1..={max_strips} strips for this shape and axis"
            )));
        }
        // Each independent strip is assigned round-robin to a DMA owner.
        // Restrict stripes to complete cache lines along the column axis.
        // Prefer L1 reuse, then minimize the slowest hart's group count.
        let (strips, span, jobs, cached, team) = (1..=max_strips)
            .filter(|&s| schedule.strips.is_none_or(|v| v == s))
            .map(|s| {
                let span = if groups == 1 && width > 1 {
                    1
                } else {
                    units.div_ceil(s) * alignment
                };
                let jobs = (groups.div_ceil(alignment) * s).div_ceil(units);
                let team = span > 1 && groups > 1 && span * blocks <= 640;
                (s, span, jobs, team || span * blocks <= 256, team)
            })
            .min_by_key(|&(_, g, j, c, t)| {
                let cost = j.div_ceil(available) * g.min(groups).div_ceil(if t { 5 } else { 1 });
                (!c, cost, j)
            })
            .ok_or_else(invalid)?;
        let d = if team {
            Distribution::cooperative(schedule, jobs)?
        } else {
            Distribution::select(schedule, jobs)?
        };
        let passes = if cached {
            1
        } else if matches!(operation, Normalization::LayerNorm { .. }) {
            4
        } else {
            3
        };
        let plan = Self {
            shape,
            operation,
            axis,
            width,
            groups,
            groups_per_job: span,
            alignment,
            strips_per_block: strips,
            jobs,
            passes,
            cached,
            tiles: d.tiles,
            workers: d.workers.min(jobs),
            max_concurrent_workers: d.concurrent(jobs),
            harts_per_worker: if team { 5 } else { 1 },
            launches: d.launches(),
        };
        Ok((plan, d))
    }
}
#[derive(Debug, Clone, Copy)]
pub struct NormalizationReport {
    pub plan: NormalizationPlan,
    /// First signal through the last confirmed store, including any relaunch.
    pub elapsed: Duration,
    pub weight: bool,
    pub bias: bool,
}

fn parameter(t: Option<&Tensor<'_>>, session: &Session, width: usize) -> Result<u32> {
    let Some(t) = t else { return Ok(0) };
    if t.shape != [1, width] && t.shape != [width, 1] {
        return Err(Error::other(
            "expected a vector with one value per normalized feature",
        ));
    }
    t.check_input(session, t.shape, Layout::Vector)?;
    Ok(t.memory.base as u32)
}

impl<'s> View<'_, 's> {
    /// Normalize independently over axis, followed by optional per-feature
    /// multiply and add. Parameters must be resident Vector tensors. A zero
    /// denominator is a domain error for either norm when epsilon is zero.
    pub fn normalize_affine_with(
        self,
        axis: usize,
        op: Normalization,
        weight: Option<&Tensor<'_>>,
        bias: Option<&Tensor<'_>>,
        schedule: Schedule,
    ) -> Result<(Tensor<'s>, NormalizationReport)> {
        let session = self.tensor.session;
        let mut result = session.fresh(self.shape())?;
        let (job, p) =
            self.normalize_job(axis, op, weight, bias, schedule, result.memory.base as u32)?;
        let elapsed = job.run(&mut session.device.borrow_mut())?;
        result.valid = true;
        Ok((
            result,
            NormalizationReport {
                plan: p,
                elapsed,
                weight: weight.is_some(),
                bias: bias.is_some(),
            },
        ))
    }
    pub(super) fn normalize_job(
        self,
        axis: usize,
        op: Normalization,
        weight: Option<&Tensor<'_>>,
        bias: Option<&Tensor<'_>>,
        schedule: Schedule,
        base: u32,
    ) -> Result<(view::StreamJob<48>, NormalizationPlan)> {
        const CODE: Kernel = session_kernel!("normalize");
        let session = self.tensor.session;
        let shape = self.shape();
        let (p, d) = NormalizationPlan::distribution(shape, axis, op, schedule)?;
        let (opcode, eps) = op.parameters()?;
        if opcode == 0 && (weight.is_some() || bias.is_some()) {
            return Err(Error::other("softmax does not accept affine parameters"));
        }
        let mut params = [0u32; 48];
        params[36] = p.harts_per_worker as u32;
        params[37] = p.strips_per_block as u32;
        params[38] = p.alignment as u32;
        params[23..31].copy_from_slice(&self.descriptor(session)?);
        params[31..36].copy_from_slice(&[
            axis as u32,
            eps.to_bits() as u32,
            (eps.to_bits() >> 32) as u32,
            parameter(weight, session, p.width)?,
            parameter(bias, session, p.width)?,
        ]);
        params[18..23].copy_from_slice(&[
            p.groups_per_job as u32,
            p.groups as u32,
            p.width as u32,
            base,
            opcode,
        ]);

        let timeout = Duration::from_secs(
            30 + (p.groups_per_job * p.width * p.jobs / d.workers / 5000) as u64,
        );
        Ok((
            view::StreamJob {
                distribution: d,
                image: CODE,
                params,
                jobs: p.jobs,
                timeout,
            },
            p,
        ))
    }
}
macro_rules! norm_api {
    () => {
        pub fn normalize_with(
            &self,
            axis: usize,
            operation: Normalization,
            schedule: Schedule,
        ) -> Result<(Tensor<'s>, NormalizationReport)> {
            self.view()
                .normalize_affine_with(axis, operation, None, None, schedule)
        }
        pub fn softmax(&self, axis: usize) -> Result<Tensor<'s>> {
            self.normalize_with(axis, Normalization::Softmax, Schedule::auto())
                .map(|v| v.0)
        }
        /// Normalize along the last axis, using the population variance.
        pub fn layer_norm(&self, eps: f64) -> Result<Tensor<'s>> {
            self.normalize_with(1, Normalization::LayerNorm { eps }, Schedule::auto())
                .map(|v| v.0)
        }
        pub fn rms_norm(&self, eps: f64) -> Result<Tensor<'s>> {
            self.normalize_with(1, Normalization::RmsNorm { eps }, Schedule::auto())
                .map(|v| v.0)
        }
    };
}
impl<'s> Tensor<'s> {
    norm_api!();
}
impl<'s> View<'_, 's> {
    norm_api!();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_range_and_affine_layout() {
        let check = |shape, axis, op| NormalizationPlan::inspect(shape, axis, op, Schedule::auto());
        for eps in [f64::NAN, f64::INFINITY, -1.] {
            assert!(check([1, 1], 0, Normalization::LayerNorm { eps }).is_err());
        }
        assert!(check([1, 1], 2, Normalization::Softmax).is_err());
        assert!(check([0, 32], 0, Normalization::Softmax).is_err());
        let op = Normalization::LayerNorm { eps: 0. };
        for shape in [
            [1, 1],
            [1, 257],
            [65537, 1],
            [7, 9],
            [2048, 1024],
            [255, 120],
            [4097, 129],
            [17, 32769],
            [128, 32768],
        ] {
            for axis in 0..2 {
                let p = check(shape, axis, op).unwrap();
                let g = p.groups_per_job;
                assert!((1..=128).contains(&g));
                let mut covered = 0;
                for j in 0..p.jobs {
                    let s = p.strips_per_block;
                    let a = p.alignment;
                    let units = 128 / a;
                    let start = j / s * 128 + j % s * units / s * a;
                    let end = (j / s * 128 + (j % s + 1) * units / s * a).min(p.groups);
                    assert_eq!(start, covered);
                    assert!(end > start && end - start <= g);
                    covered = end;
                }
                assert_eq!(covered, p.groups);
                assert!(p.max_concurrent_workers <= 48);
                if axis == 0 && !shape.contains(&1) {
                    assert!(g >= 8);
                }
                if p.width == 1 {
                    assert_eq!(g, 128);
                }
                if p.groups == 1 && p.width > 1 {
                    assert_eq!(g, 1);
                }
                assert_eq!(
                    p.cached,
                    g * p.width.div_ceil(128) <= if p.harts_per_worker == 5 { 640 } else { 256 }
                );
                assert_eq!(p.passes, if p.cached { 1 } else { 4 });
            }
        }
    }
}
