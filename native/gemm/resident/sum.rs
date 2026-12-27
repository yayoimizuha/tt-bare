use super::*;
/// Whole assigns each output block to one tile. Tree and Chain split
/// each reduced dimension over the requested number of contributors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reduction {
    Auto,
    Whole,
    Tree(usize),
    Chain(usize),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    Auto,
    Noc0,
    Noc1,
    Alternate,
    /// One transfer owner per tile. NoC 1 reads, NoC 0 acknowledged writes.
    Read1Write0,
    /// One transfer owner per tile. NoC 0 reads, NoC 1 acknowledged writes.
    Read0Write1,
}
#[derive(Clone, Copy)]
pub struct SumKernel(Kernel);
impl SumKernel {
    /// # Safety
    /// Only an image following the complete device/sum.rs ABI is valid.
    pub const unsafe fn from_bytes(code: &'static [u8]) -> Self {
        Self(unsafe { Kernel::from_bytes(code) })
    }
    /// # Safety
    /// Requires a kernel following the device/sum.rs ABI.
    #[doc(hidden)]
    pub const unsafe fn from_kernel(kernel: Kernel) -> Self {
        Self(kernel)
    }
    pub const fn bytes(self) -> &'static [u8] {
        self.0.bytes()
    }
}
#[crate::sum_kernel]
fn exact_local(block: &SumBlock, sums: &mut [ExactSum]) -> bool {
    for i in 0..block.rows {
        for j in 0..block.cols {
            if !sums[block.slot(i, j)].add_bits(block.bits(i, j)) {
                return false;
            }
        }
    }
    true
}
// Apply the same element-wise rounding as the unfused operation, then
// feed the exact accumulator. Do not rewrite sum(x+a) as sum(x)+n*a.
#[crate::sum_kernel]
fn add_local(block: &SumBlock, sums: &mut [ExactSum]) -> bool {
    let delta = f64::from_bits(u64::from(arg(28)) | (u64::from(arg(29)) << 32));
    for i in 0..block.rows {
        for j in 0..block.cols {
            let value = f64::from_bits(block.bits(i, j)) + delta;
            if !sums[block.slot(i, j)].add_bits(value.to_bits()) {
                return false;
            }
        }
    }
    true
}
#[crate::sum_kernel]
fn neg_local(block: &SumBlock, sums: &mut [ExactSum]) -> bool {
    for i in 0..block.rows {
        for j in 0..block.cols {
            if !sums[block.slot(i, j)].add_bits(block.bits(i, j) ^ (1u64 << 63)) {
                return false;
            }
        }
    }
    true
}
/// Sum uses exact accumulation. For extrema, -0 precedes +0 and equal
/// bit patterns pick the first logical index. Arg results use binary64,
/// which represents every possible index of these views exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ReduceOp {
    Sum = 0,
    Max = 1,
    Min = 2,
    ArgMax = 3,
    ArgMin = 4,
}
pub type SumPlan = ReductionPlan;
pub type PreparedSum<'a> = PreparedReduction<'a>;
pub type SumReport = ReductionReport;
#[derive(Debug, Clone, Copy)]
pub struct ReductionPlan {
    pub op: ReduceOp,
    pub shape: [usize; 2],
    pub output: [usize; 2],
    pub source: Layout,
    pub dim: Option<usize>,
    pub tiles: Tiles,
    pub reduction: Reduction,
    pub noc: Network,
    pub input_blocks: usize,
    pub output_blocks: usize,
    pub parts: usize,
    pub partial_bytes: usize,
    pub code_bytes: usize,
}
#[derive(Debug, Clone, Copy)]
pub struct ReductionReport {
    pub elapsed: Duration,
    pub input_blocks: usize,
    pub partial_bytes: usize,
}
pub struct PreparedReduction<'a> {
    session: &'a Session,
    plan: SumPlan,
    kernel: SumKernel,
    scalar: u64,
}
impl ReductionPlan {
    fn new(
        shape: [usize; 2],
        layout: Layout,
        dim: Option<usize>,
        schedule: Schedule,
    ) -> Result<Self> {
        if schedule.strips.is_some() {
            return Err(Error::other("strip count is not supported by this kernel"));
        }
        if schedule.matrix_profile
            || schedule.max_scratch != usize::MAX
            || schedule.reuse_output.is_some()
        {
            return Err(Error::other(
                "Matrix counters and workspace limits apply only to GEMM",
            ));
        }
        let [m, n] = shape;
        let (output, groups, stripes) = match dim {
            Some(0) => ([1, n], n.div_ceil(128), m.div_ceil(128)),
            Some(1) => ([m, 1], m.div_ceil(128), n.div_ceil(128)),
            None => ([1, 1], 1, m.div_ceil(128) * n.div_ceil(128)),
            _ => return Err(Error::other("matrix reduction requires dimension 0 or 1")),
        };
        let count = schedule.tiles.indices().count();
        let max_parts = (count / groups).max(1).min(stripes);
        let parts = match schedule.reduction {
            Reduction::Auto => {
                // Fewer participants if they have the same maximum work.
                // A very short final stripe can share a full stripe's worker.
                let full = match dim {
                    Some(0) => m,
                    Some(1) => n,
                    _ => 0,
                };
                let work = if full > 128 && (1..=8).contains(&(full % 128)) {
                    stripes - 1
                } else {
                    stripes
                };
                work.div_ceil(work.div_ceil(max_parts))
            }
            Reduction::Whole => 1,
            Reduction::Tree(p) | Reduction::Chain(p) => p,
        };
        if parts == 0 || parts > max_parts {
            return Err(Error::other(alloc::format!(
                "can split this reduction into 1..={max_parts} parts on the selected tiles"
            )));
        }
        let reduction = match schedule.reduction {
            Reduction::Auto if parts > 1 => Reduction::Tree(parts),
            Reduction::Auto => Reduction::Whole,
            fixed => fixed,
        };
        let noc = match schedule.noc {
            Network::Auto => Network::Alternate,
            manual => manual,
        };
        let tiles = Tiles::new(schedule.tiles.indices().take(groups * parts))?;
        Ok(Self {
            op: ReduceOp::Sum,
            shape,
            output,
            source: layout,
            dim,
            tiles,
            reduction,
            noc,
            input_blocks: groups * stripes,
            output_blocks: groups,
            parts,
            partial_bytes: (parts - 1) * (544 * output[0] * output[1] + 32 * groups),
            code_bytes: exact_local().bytes().len(),
        })
    }
}
impl<'a> Tensor<'a> {
    /// Add a finite scalar with binary64 rounding before exact reduction.
    /// The intermediate tensor never leaves local memory.
    pub fn add_sum(&self, scalar: f64) -> Result<Self> {
        self.view().add_sum(scalar)
    }
    /// Negate each element before exact summation, in one launch.
    pub fn neg_sum(&self) -> Result<Self> {
        self.view().neg_sum()
    }
    pub fn prepare_sum_dim(&self, dim: usize, schedule: Schedule) -> Result<PreparedSum<'a>> {
        self.reduction_plan(Some(dim), schedule)
    }
    pub fn prepare_sum(&self, schedule: Schedule) -> Result<PreparedSum<'a>> {
        self.reduction_plan(None, schedule)
    }
    fn reduction_plan(&self, dim: Option<usize>, schedule: Schedule) -> Result<PreparedSum<'a>> {
        self.prepare_reduce(ReduceOp::Sum, dim, schedule)
    }
    pub fn prepare_reduce(
        &self,
        op: ReduceOp,
        dim: Option<usize>,
        schedule: Schedule,
    ) -> Result<PreparedReduction<'a>> {
        self.view().prepare_reduce(op, dim, schedule)
    }
    /// Sum over dimension 0 (rows) or 1 (columns), keeping both dimensions.
    pub fn sum_dim(&self, dim: usize) -> Result<Self> {
        self.prepare_sum_dim(dim, Schedule::auto())?.run(self)
    }
    /// Sum all real elements. The result is a `[1, 1]` resident tensor.
    pub fn sum(&self) -> Result<Self> {
        self.prepare_sum(Schedule::auto())?.run(self)
    }
}
impl<'a> View<'_, 'a> {
    /// Fuse binary64 addition and exact summation over all elements.
    pub fn add_sum(&self, scalar: f64) -> Result<Tensor<'a>> {
        self.prepare_add_sum(scalar, None, Schedule::auto())?
            .run_view(*self)
    }
    /// Fuse negation and exact summation over all elements.
    pub fn neg_sum(&self) -> Result<Tensor<'a>> {
        self.prepare_neg_sum(None, Schedule::auto())?
            .run_view(*self)
    }
    /// Retain the scalar and optionally reduce just one dimension.
    pub fn prepare_add_sum(
        &self,
        scalar: f64,
        dim: Option<usize>,
        schedule: Schedule,
    ) -> Result<PreparedSum<'a>> {
        if !scalar.is_finite() {
            return Err(Error::other("expected finite scalar"));
        }
        let mut plan = self.prepare_reduce(ReduceOp::Sum, dim, schedule)?;
        plan.kernel = add_local();
        plan.plan.code_bytes = plan.kernel.bytes().len();
        plan.scalar = scalar.to_bits();
        Ok(plan)
    }
    /// Prepare a sign flip followed by exact summation.
    pub fn prepare_neg_sum(
        &self,
        dim: Option<usize>,
        schedule: Schedule,
    ) -> Result<PreparedSum<'a>> {
        let mut plan = self.prepare_reduce(ReduceOp::Sum, dim, schedule)?;
        plan.kernel = neg_local();
        plan.plan.code_bytes = plan.kernel.bytes().len();
        Ok(plan)
    }
    pub fn prepare_reduce(
        &self,
        op: ReduceOp,
        dim: Option<usize>,
        schedule: Schedule,
    ) -> Result<PreparedReduction<'a>> {
        let t = self.tensor;
        self.descriptor(t.session)?;
        let mut plan = ReductionPlan::new(self.shape(), t.layout, dim, schedule)?;
        let kernel = if op == ReduceOp::Sum {
            exact_local()
        } else {
            plan.op = op;
            plan.partial_bytes =
                (plan.parts - 1) * 32 * (plan.output[0] * plan.output[1] + plan.output_blocks);
            let image = session_kernel!("extrema");
            plan.code_bytes = image.bytes().len();
            SumKernel(image)
        };
        Ok(PreparedReduction {
            session: t.session,
            plan,
            kernel,
            scalar: 0,
        })
    }
    pub fn reduce(&self, op: ReduceOp, dim: Option<usize>) -> Result<Tensor<'a>> {
        self.prepare_reduce(op, dim, Schedule::auto())?
            .run_view(*self)
    }
}
impl<'a> Tensor<'a> {
    pub fn reduce(&self, op: ReduceOp, dim: Option<usize>) -> Result<Tensor<'a>> {
        self.view().reduce(op, dim)
    }
}
macro_rules! reduce_methods {
    ($name:ident,$dim:ident,$kind:ident) => {
        pub fn $name(&self) -> Result<Tensor<'a>> {
            self.reduce(ReduceOp::$kind, None)
        }
        pub fn $dim(&self, axis: usize) -> Result<Tensor<'a>> {
            self.reduce(ReduceOp::$kind, Some(axis))
        }
    };
}
macro_rules! extrema {
    () => {
        reduce_methods!(max, max_dim, Max);
        reduce_methods!(min, min_dim, Min);
        reduce_methods!(argmax, argmax_dim, ArgMax);
        reduce_methods!(argmin, argmin_dim, ArgMin);
    };
}
impl<'a> Tensor<'a> {
    extrema!();
}
impl<'a> View<'_, 'a> {
    extrema!();
}
impl<'a> PreparedReduction<'a> {
    pub fn plan(&self) -> SumPlan {
        self.plan
    }
    /// # Safety
    /// The code is trusted, may access any address, and must add each
    /// logical element to the designated ExactSum exactly once. Only
    /// valid on a sum plan.
    pub unsafe fn local_kernel(mut self, kernel: SumKernel) -> Self {
        assert_eq!(self.plan.op, ReduceOp::Sum);
        self.kernel = kernel;
        self.scalar = 0;
        self.plan.code_bytes = kernel.bytes().len();
        self
    }
    pub fn allocate_output(&self) -> Result<Tensor<'a>> {
        self.session.vector_output(self.plan.output)
    }
    pub fn run(&self, x: &Tensor<'_>) -> Result<Tensor<'a>> {
        self.run_view(x.view())
    }
    pub fn run_view(&self, v: View<'_, '_>) -> Result<Tensor<'a>> {
        let mut out = self.allocate_output()?;
        self.run_view_into(v, &mut out)?;
        Ok(out)
    }
    pub fn run_into(&self, x: &Tensor<'_>, out: &mut Tensor<'_>) -> Result<SumReport> {
        self.run_view_into(x.view(), out)
    }
    pub fn run_view_into(&self, v: View<'_, '_>, out: &mut Tensor<'_>) -> Result<ReductionReport> {
        let p = self.plan;
        let x = v.tensor;
        let descriptor = v.descriptor(self.session)?;
        if v.shape() != p.shape
            || x.layout != p.source
            || !core::ptr::eq(out.session, self.session)
            || out.shape != p.output
            || out.layout != Layout::Vector
        {
            return Err(Error::other(
                "reduction requires a matching input and vector destination",
            ));
        }
        let tiles: Vec<_> = p.tiles.indices().collect();
        let mut args = vec![[0u32; 96]; TILES];
        let linear = matches!(p.reduction, Reduction::Chain(_));
        for (rank, &tile) in tiles.iter().enumerate() {
            let part = rank % p.parts;
            let parent = if part == 0 {
                tile
            } else if linear {
                tiles[rank - 1]
            } else {
                tiles[rank - part.isolate_lowest_one()]
            };
            let net = match p.noc {
                Network::Noc0 => 0,
                Network::Noc1 => 1,
                Network::Read1Write0 => 4,
                Network::Read0Write1 => 5,
                _ => rank % 2,
            };
            let row = &mut args[tile];
            row[2] = tile as u32;
            row[3] = rank as u32;
            row[26] = p.op as u32;
            row[27] = u32::from(!v.identity());
            row[28] = self.scalar as u32;
            row[29] = (self.scalar >> 32) as u32;
            row[88..96].copy_from_slice(&descriptor);
            row[14..26].copy_from_slice(&[
                x.memory.base as u32,
                out.memory.base as u32,
                p.shape[0] as u32,
                p.shape[1] as u32,
                p.source as u32,
                p.dim.unwrap_or(2) as u32,
                p.output_blocks as u32,
                p.parts as u32,
                tiles.len() as u32,
                parent as u32,
                u32::from(linear),
                net as u32,
            ]);
        }
        out.valid = false;
        let elapsed = unsafe {
            self.session.device.borrow_mut().launch_reduction(
                p.tiles,
                self.kernel.0,
                &mut args,
                Duration::from_secs(60 + (p.shape[0] * p.shape[1] / tiles.len() / 100_000) as u64),
            )?
        };
        let stripes = p.input_blocks / p.output_blocks;
        for (rank, &id) in tiles.iter().enumerate() {
            let groups = (p.output_blocks - rank / p.parts).div_ceil(tiles.len() / p.parts);
            let blocks = (stripes - rank % p.parts).div_ceil(p.parts) * groups;
            if args[id][4] as usize != blocks {
                return Err(Error::other(alloc::format!(
                    "nonfinite input or incomplete reduction at tile {id}"
                )));
            }
        }
        out.valid = true;
        Ok(SumReport {
            elapsed,
            input_blocks: p.input_blocks,
            partial_bytes: p.partial_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    mod bits {
        include!("../../../device/exact_sum.rs");
    }
    use bits::ExactSum;
    fn total(xs: &[f64]) -> u64 {
        let mut a = ExactSum::ZERO;
        for &x in xs {
            assert!(a.add_bits(x.to_bits()));
        }
        a.finish()
    }
    #[test]
    fn round_once() {
        assert_eq!(core::mem::size_of::<ExactSum>(), 544);
        let min = f64::from_bits(1);
        let max = f64::MAX;
        let tie = 2.0f64.powi(-53);
        for (values, want) in [
            ([1., tie, 0., 0.], 1.0),
            ([1., tie, min, 0.], 1. + f64::EPSILON),
            ([1. + f64::EPSILON, tie, 0., 0.], 1. + 2. * f64::EPSILON),
            ([1., tie, -min, 0.], 1.),
            ([max, max, -max, -max], 0.),
            ([max, max, -max, min], max),
            ([max, max, 0., 0.], f64::INFINITY),
            ([max, -max, -min, 0.], -min),
            (
                [f64::MIN_POSITIVE, -min, 0., 0.],
                f64::from_bits((1 << 52) - 1),
            ),
            ([1., -1., min, 0.], min),
            (
                [f64::from_bits(1 << 32), -f64::from_bits(1 << 32), min, 0.],
                min,
            ),
        ] {
            assert_eq!(total(&values), want.to_bits());
            let mut a = ExactSum::ZERO;
            let mut b = ExactSum::ZERO;
            for (i, x) in values.into_iter().enumerate() {
                assert!(if i % 2 == 0 {
                    a.add_bits(x.to_bits())
                } else {
                    b.add_bits(x.to_bits())
                });
            }
            a.merge(&b);
            assert_eq!(a.finish(), want.to_bits());
        }
        let mut a = ExactSum::ZERO;
        assert!(!a.add_bits(f64::NAN.to_bits()));
        assert!(!a.add_bits(f64::NEG_INFINITY.to_bits()));
    }
    #[test]
    fn binary_add_reference() {
        let mut state = 0x1909202442504321u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            f64::from_bits(state)
        };
        for _ in 0..100000 {
            let (x, y) = (next(), next());
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            let expected = (x + y).to_bits();
            for terms in [[x, y, 0., 0.], [f64::MAX, x, -f64::MAX, y], [x, -y, y, y]] {
                assert_eq!(total(&terms), expected, "{terms:?}");
            }
        }
    }
    #[test]
    fn schedules() {
        let shape = [129, 257];
        let make = |policy| {
            SumPlan::new(
                shape,
                Layout::Right,
                Some(1),
                Schedule::auto().reduction(policy),
            )
        };
        assert!(make(Reduction::Tree(0)).is_err());
        assert!(make(Reduction::Chain(4)).is_err());
        assert_eq!(make(Reduction::Auto).unwrap().parts, 2);
        assert!(SumPlan::new(shape, Layout::Tiled, Some(2), Schedule::auto()).is_err());
        let p = SumPlan::new([1, 100_000], Layout::Tiled, None, Schedule::auto()).unwrap();
        assert_eq!(p.parts, 112);
        assert_eq!(p.partial_bytes, 111 * (544 + 32));
    }
}
