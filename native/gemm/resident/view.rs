//! Read-only logical views keep the underlying lease borrowed. Strides are
//! measured in logical elements, independently of the source's physical layout.
use super::*;

include!("../../../device/pointwise_ops.rs");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Region {
    shape: [usize; 2],
    offset: usize,
    stride: [usize; 2],
}
fn dimensions(shape: [usize; 2]) -> Result<usize> {
    if shape.iter().any(|&n| !(1..=4_000_000).contains(&n)) {
        return Err(Error::other("view dimensions must be in 1..=4000000"));
    }
    shape[0].checked_mul(shape[1]).ok_or_else(invalid)
}
impl Region {
    fn full(shape: [usize; 2]) -> Self {
        Self {
            shape,
            offset: 0,
            stride: [shape[1], 1],
        }
    }
    fn validate(self, capacity: usize) -> Result<Self> {
        dimensions(self.shape)?;
        let mut last = self.offset;
        for i in 0..2 {
            let span = (self.shape[i] - 1)
                .checked_mul(self.stride[i])
                .ok_or_else(invalid)?;
            last = last.checked_add(span).ok_or_else(invalid)?;
        }
        if last >= capacity || capacity > u32::MAX as usize {
            return Err(Error::other("view falls outside its backing tensor"));
        }
        Ok(self)
    }
    fn contiguous(self) -> bool {
        let [m, n] = self.shape;
        (m == 1 || self.stride[0] == n) && (n == 1 || self.stride[1] == 1)
    }
    fn transpose(self) -> Self {
        Self {
            shape: [self.shape[1], self.shape[0]],
            stride: [self.stride[1], self.stride[0]],
            ..self
        }
    }
    fn reshape(self, shape: [usize; 2]) -> Result<Self> {
        if dimensions(shape)? != dimensions(self.shape)? || !self.contiguous() {
            return Err(Error::other(
                "reshape requires a contiguous view of the same size; call contiguous() first",
            ));
        }
        Ok(Self {
            offset: self.offset,
            ..Self::full(shape)
        })
    }
    fn slice(mut self, ranges: [Range<usize>; 2], step: [usize; 2]) -> Result<Self> {
        for (i, range) in ranges.into_iter().enumerate() {
            if step[i] == 0 || range.is_empty() || range.end > self.shape[i] {
                return Err(Error::other(
                    "slice requires nonempty in-bounds ranges and positive steps",
                ));
            }
            self.offset = self
                .offset
                .checked_add(
                    range
                        .start
                        .checked_mul(self.stride[i])
                        .ok_or_else(invalid)?,
                )
                .ok_or_else(invalid)?;
            self.shape[i] = range.len().div_ceil(step[i]);
            self.stride[i] = if self.shape[i] == 1 {
                0
            } else {
                self.stride[i].checked_mul(step[i]).ok_or_else(invalid)?
            };
        }
        Ok(self)
    }
    fn broadcast(mut self, shape: [usize; 2]) -> Result<Self> {
        dimensions(shape)?;
        for (i, n) in shape.into_iter().enumerate() {
            if self.shape[i] != n {
                if self.shape[i] != 1 {
                    return Err(Error::other("only singleton dimensions can be broadcast"));
                }
                self.shape[i] = n;
                self.stride[i] = 0;
            }
        }
        Ok(self)
    }
}
/// A two-dimensional, read-only borrow. No allocation, PCIe traffic or
/// launch occurs when views are created, sliced, transposed or broadcast.
#[derive(Clone, Copy)]
pub struct View<'t, 's> {
    pub(super) tensor: &'t Tensor<'s>,
    region: Region,
}
impl<'t, 's> From<&'t Tensor<'s>> for View<'t, 's> {
    fn from(t: &'t Tensor<'s>) -> Self {
        t.view()
    }
}
impl<'s> Tensor<'s> {
    pub fn view(&self) -> View<'_, 's> {
        View {
            tensor: self,
            region: Region::full(self.shape),
        }
    }
    pub fn transpose(&self) -> View<'_, 's> {
        self.view().transpose()
    }
    pub fn reshape(&self, shape: [usize; 2]) -> Result<View<'_, 's>> {
        self.view().reshape(shape)
    }
    pub fn slice(&self, rows: Range<usize>, cols: Range<usize>) -> Result<View<'_, 's>> {
        self.view().slice(rows, cols)
    }
    pub fn broadcast_to(&self, shape: [usize; 2]) -> Result<View<'_, 's>> {
        self.view().broadcast_to(shape)
    }
}
impl<'t, 's> View<'t, 's> {
    pub fn shape(&self) -> [usize; 2] {
        self.region.shape
    }
    pub fn strides(&self) -> [usize; 2] {
        self.region.stride
    }
    pub fn offset(&self) -> usize {
        self.region.offset
    }
    /// Contiguous in the logical row-major order of the backing tensor.
    pub fn is_contiguous(&self) -> bool {
        self.region.contiguous()
    }
    pub fn transpose(self) -> Self {
        Self {
            region: self.region.transpose(),
            ..self
        }
    }
    pub fn reshape(self, shape: [usize; 2]) -> Result<Self> {
        Ok(Self {
            region: self.region.reshape(shape)?,
            ..self
        })
    }
    pub fn slice(self, rows: Range<usize>, cols: Range<usize>) -> Result<Self> {
        self.strided_slice(rows, cols, [1, 1])
    }
    pub fn strided_slice(
        self,
        rows: Range<usize>,
        cols: Range<usize>,
        step: [usize; 2],
    ) -> Result<Self> {
        Ok(Self {
            region: self.region.slice([rows, cols], step)?,
            ..self
        })
    }
    pub fn broadcast_to(self, shape: [usize; 2]) -> Result<Self> {
        Ok(Self {
            region: self.region.broadcast(shape)?,
            ..self
        })
    }
    pub(super) fn identity(self) -> bool {
        self.shape() == self.tensor.shape && self.offset() == 0 && self.is_contiguous()
    }
    pub(super) fn descriptor(self, session: &Session) -> Result<[u32; 8]> {
        let t = self.tensor;
        t.check_input(session, t.shape, t.layout)?;
        let r = self.region.validate(dimensions(t.shape)?)?;
        Ok([
            t.memory.base as u32,
            t.layout as u32,
            t.shape[0] as u32,
            t.shape[1] as u32,
            r.offset as u32,
            r.stride[0] as u32,
            r.stride[1] as u32,
            0,
        ])
    }
    /// Materialize a fresh tensor in the usual Tiled or Vector layout.
    pub fn contiguous(self) -> Result<Tensor<'s>> {
        self.unary_with(Unary::Copy, Schedule::auto()).map(|p| p.0)
    }
    pub fn to_vec(&self) -> Result<Vec<f64>> {
        if self.identity() {
            self.tensor.to_vec()
        } else {
            self.contiguous()?.to_vec()
        }
    }
    pub fn sum(&self) -> Result<Tensor<'s>> {
        self.reduce(ReduceOp::Sum, None)
    }
    pub fn sum_dim(&self, axis: usize) -> Result<Tensor<'s>> {
        self.reduce(ReduceOp::Sum, Some(axis))
    }
    pub fn matmul<'u>(&self, b: impl Into<View<'u, 's>>) -> Result<Tensor<'s>>
    where
        's: 'u,
    {
        self.matmul_with(b, Mode::Guarded, Schedule::auto())
            .map(|p| p.0)
    }
    /// Time from the first required view conversion to the final GEMM ACK.
    pub fn matmul_with<'u>(
        &self,
        b: impl Into<View<'u, 's>>,
        mode: Mode,
        schedule: Schedule,
    ) -> Result<(Tensor<'s>, Report)>
    where
        's: 'u,
    {
        let b = b.into();
        let session = self.tensor.session;
        let [m, k] = self.shape();
        let [kk, n] = b.shape();
        if k != kk {
            return Err(Error::other("incompatible inner dimensions"));
        }
        schedule.check()?;
        self.descriptor(session)?;
        b.descriptor(session)?;
        if self.identity() && b.identity() {
            return self.tensor.matmul_with(b.tensor, mode, schedule);
        }
        let layouts = [self.layout_for_gemm(), b.layout_for_gemm()];
        MatmulPlan::inspect_layouts([m, k, n], layouts, mode, schedule)?;
        let mut begin = None;
        let mut materialize = [Duration::ZERO; 2];
        let mut convert = |v: View<'_, 's>, i: usize| -> Result<Option<Tensor<'s>>> {
            if v.identity() {
                return Ok(None);
            }
            let (out, r) = v.unary_with(Unary::Copy, Schedule::auto())?;
            begin.get_or_insert(session.device.borrow().interval().0);
            materialize[i] = r.elapsed;
            Ok(Some(out))
        };
        let left = convert(*self, 0)?;
        let right = convert(b, 1)?;
        let (out, mut report) = left.as_ref().unwrap_or(self.tensor).matmul_with(
            right.as_ref().unwrap_or(b.tensor),
            mode,
            schedule,
        )?;
        if let Some(t) = begin {
            report.elapsed = session.device.borrow().interval().1.duration_since(t);
            report.materialize = materialize;
            report.tflops = 2.0 * (m * k * n) as f64 / report.elapsed.as_secs_f64() / 1e12;
        }
        Ok((out, report))
    }
    fn layout_for_gemm(&self) -> Layout {
        if self.identity() {
            self.tensor.layout
        } else {
            output_layout(self.shape())
        }
    }
}

/// A scalar is transmitted inline in the launch arguments.
pub enum Operand<'t, 's> {
    View(View<'t, 's>),
    Scalar(f64),
}
impl<'t, 's> From<View<'t, 's>> for Operand<'t, 's> {
    fn from(v: View<'t, 's>) -> Self {
        Self::View(v)
    }
}
impl<'t, 's> From<&'t Tensor<'s>> for Operand<'t, 's> {
    fn from(t: &'t Tensor<'s>) -> Self {
        Self::View(t.view())
    }
}
impl From<f64> for Operand<'_, '_> {
    fn from(v: f64) -> Self {
        Self::Scalar(v)
    }
}
#[derive(Debug, Clone, Copy)]
pub struct ElementwiseReport {
    pub elapsed: Duration,
    pub shape: [usize; 2],
    pub tiles: Tiles,
    pub workers: usize,
    pub max_concurrent_workers: usize,
    /// Compute harts sharing the same worker's NoC transfers.
    pub harts_per_worker: usize,
    pub launches: usize,
    pub strips_per_block: usize,
    pub jobs: usize,
    pub bytes_written: usize,
}
pub(super) fn output_layout(shape: [usize; 2]) -> Layout {
    if shape.contains(&1) {
        Layout::Vector
    } else {
        Layout::Tiled
    }
}
impl Session {
    pub(super) fn fresh(&self, shape: [usize; 2]) -> Result<Tensor<'_>> {
        let layout = output_layout(shape);
        let len = layout.required_per_bank(shape)?;
        Ok(Tensor {
            session: self,
            shape,
            layout,
            memory: self.arena.reserve(len)?,
            valid: false,
        })
    }
}
/// Prepared arguments reference live VRAM leases owned by the caller.
/// Never expose a job outside the resident operation that prepared it.
pub(super) struct StreamJob<const N: usize> {
    pub(super) distribution: Distribution,
    pub(super) image: Kernel,
    pub(super) params: [u32; N],
    pub(super) jobs: usize,
    pub(super) timeout: Duration,
}
impl<const N: usize> StreamJob<N> {
    pub(super) fn run(&self, d: &mut Device) -> Result<Duration> {
        self.distribution
            .run_on(d, self.image, self.params, self.jobs, self.timeout)
    }
}

pub(super) struct Distribution {
    pub(super) tiles: Tiles,
    pub(super) workers: usize,
    network: u32,
    team: bool,
}
// Cast and View kernels support one transfer owner per tile on the full
// grid. Normalization has a separate strip planner and keeps its default.
pub(super) fn stream_schedule(schedule: Schedule) -> Schedule {
    if schedule.noc == Network::Auto {
        schedule.noc(Network::Read0Write1)
    } else {
        schedule
    }
}
impl Distribution {
    pub(super) fn select(schedule: Schedule, jobs: usize) -> Result<Self> {
        if schedule.matrix_profile
            || schedule.max_scratch != usize::MAX
            || schedule.reuse_output.is_some()
            || schedule.reduction != Reduction::Auto
        {
            return Err(Error::other(
                "elementwise operations accept tiles and NoC selection only",
            ));
        }
        // One owner can use both aggregate NIU counters. Preserve the
        // caller's tile mask and use separate networks by default.
        let available = if schedule.explicit_tiles {
            schedule.tiles
        } else if !matches!(schedule.noc, Network::Read0Write1 | Network::Read1Write0) {
            Tiles::new(0..48)?
        } else {
            Tiles::ALL
        };
        let network = match schedule.noc {
            Network::Auto | Network::Read0Write1 => 5,
            Network::Read1Write0 => 4,
            Network::Alternate => 3,
            Network::Noc0 => 0,
            Network::Noc1 => 1,
        };
        let tiles = Tiles::new(available.indices().take(jobs))?;
        Ok(Self {
            tiles,
            workers: tiles.indices().count(),
            network,
            team: false,
        })
    }
    /// One owner issues transfers. All five harts report each job.
    pub(super) fn cooperative(schedule: Schedule, jobs: usize) -> Result<Self> {
        let mut d = Self::select(schedule, jobs)?;
        d.team = true;
        Ok(d)
    }
    // Explicit mixed routes include fan-out workloads that failed at
    // 120 tiles even with a single write in flight. Honor explicit masks
    // in waves, retaining global ranks across launches.
    fn wave(&self) -> usize {
        if matches!(self.network, 4 | 5) {
            TILES
        } else {
            48
        }
    }
    pub(super) fn concurrent(&self, jobs: usize) -> usize {
        self.workers.min(jobs).min(self.wave())
    }
    pub(super) fn launches(&self) -> usize {
        self.workers.div_ceil(self.wave())
    }
    pub(super) fn run<const N: usize>(
        &self,
        session: &Session,
        code: Kernel,
        params: [u32; N],
        jobs: usize,
        timeout: Duration,
    ) -> Result<Duration> {
        self.run_on(
            &mut session.device.borrow_mut(),
            code,
            params,
            jobs,
            timeout,
        )
    }
    fn run_on<const N: usize>(
        &self,
        d: &mut Device,
        code: Kernel,
        mut params: [u32; N],
        jobs: usize,
        timeout: Duration,
    ) -> Result<Duration> {
        if self.team && N < 45 {
            return Err(invalid());
        }
        params[3] = jobs as u32;
        params[15] = self.workers as u32;
        params[16] = 1; // one transfer owner per tile
        params[17] = self.network;
        let mut args = vec![[0u32; N]; TILES];
        for (rank, tile) in self.tiles.indices().enumerate() {
            let a = &mut args[tile];
            *a = params;
            a[2] = tile as u32;
            a[14] = rank as u32;
            if self.network == 3 {
                a[17] = (rank % 2) as u32;
            }
        }
        // All descriptors have been checked against live leases. A single
        // worker writes each destination line, and completion includes ACKs.
        let mut first = None;
        let mut elapsed = Duration::ZERO;
        for batch in self.tiles.indices().collect::<Vec<_>>().chunks(self.wave()) {
            let subset = Tiles::new(batch.iter().copied())?;
            unsafe {
                d.launch_table(subset, code, &mut args, timeout)?;
            }
            let (start, end) = d.interval();
            elapsed = end.duration_since(*first.get_or_insert(start));
        }
        for (rank, tile) in self.tiles.indices().enumerate() {
            for h in 0..5 {
                let expected = if self.team || h == 0 {
                    jobs.saturating_sub(rank).div_ceil(self.workers)
                } else {
                    0
                };
                let got = args[tile][4 + h];
                if got == u32::MAX {
                    return Err(Error::other(alloc::format!(
                        "nonfinite value or invalid operation at tile {tile} hart {h}"
                    )));
                }
                if got as usize != expected {
                    return Err(Error::other(alloc::format!(
                        "incomplete operation at tile {tile} hart {h}, got {got} of {expected}"
                    )));
                }
            }
        }
        Ok(elapsed)
    }
}
impl<'s> View<'_, 's> {
    pub fn unary_with(
        self,
        op: Unary,
        schedule: Schedule,
    ) -> Result<(Tensor<'s>, ElementwiseReport)> {
        match op {
            Unary::Exp | Unary::Log | Unary::Sqrt | Unary::Gelu => {
                let session = self.tensor.session;
                let mut params = [0; 48];
                params[23..31].copy_from_slice(&self.descriptor(session)?);
                map_impl(
                    session,
                    self.shape(),
                    schedule,
                    ACTIVATION,
                    op as u32,
                    params,
                    true,
                )
            }
            _ => self.execute(op as u32, Operand::Scalar(0.), schedule),
        }
    }
    pub fn binary_with<'u>(
        self,
        b: impl Into<Operand<'u, 's>>,
        op: Binary,
        schedule: Schedule,
    ) -> Result<(Tensor<'s>, ElementwiseReport)>
    where
        's: 'u,
    {
        self.execute(op as u32, b.into(), schedule)
    }
    fn execute(
        self,
        op: u32,
        b: Operand<'_, 's>,
        schedule: Schedule,
    ) -> Result<(Tensor<'s>, ElementwiseReport)> {
        let session = self.tensor.session;
        let mut shape = self.shape();
        let mut params = [0u32; 40];
        match b {
            Operand::View(v) => {
                for (n, k) in shape.iter_mut().zip(v.shape()) {
                    *n = (*n).max(k);
                }
                params[31..39].copy_from_slice(&v.broadcast_to(shape)?.descriptor(session)?);
            }
            Operand::Scalar(x) => {
                if !x.is_finite() {
                    return Err(Error::other("scalar must be finite"));
                }
                params[32] = x.to_bits() as u32;
                params[33] = (x.to_bits() >> 32) as u32;
            }
        }
        params[23..31].copy_from_slice(&self.broadcast_to(shape)?.descriptor(session)?);
        launch_map(session, shape, schedule, POINTWISE, op, params)
    }
    pub(super) fn view(&self) -> Self {
        *self
    }
}
pub(super) fn launch_map<'s, const N: usize>(
    session: &'s Session,
    shape: [usize; 2],
    schedule: Schedule,
    image: Kernel,
    op: u32,
    params: [u32; N],
) -> Result<(Tensor<'s>, ElementwiseReport)> {
    map_impl(session, shape, schedule, image, op, params, false)
}
pub(super) const ACTIVATION: Kernel = session_kernel!("activation");
pub(super) const POINTWISE: Kernel = session_kernel!("pointwise");
fn map_impl<'s, const N: usize>(
    session: &'s Session,
    shape: [usize; 2],
    schedule: Schedule,
    image: Kernel,
    op: u32,
    params: [u32; N],
    team: bool,
) -> Result<(Tensor<'s>, ElementwiseReport)> {
    let mut out = session.fresh(shape)?;
    let (job, mut report) = map_job(
        shape,
        schedule,
        image,
        op,
        params,
        team,
        out.memory.base as u32,
    )?;
    report.elapsed = job.run(&mut session.device.borrow_mut())?;
    out.valid = true;
    Ok((out, report))
}
pub(super) fn team_strips(blocks: usize, available: usize) -> usize {
    // Balance the final partial set of blocks against per-strip barriers.
    [1usize, 2, 4, 8, 16, 32, 64, 128]
        .into_iter()
        .min_by_key(|&s| (blocks * s).div_ceil(available) * (128 / s + 1))
        .unwrap()
}
pub(super) fn map_job<const N: usize>(
    shape: [usize; 2],
    schedule: Schedule,
    image: Kernel,
    op: u32,
    mut params: [u32; N],
    team: bool,
    base: u32,
) -> Result<(StreamJob<N>, ElementwiseReport)> {
    let schedule = stream_schedule(schedule);
    let select = if team {
        Distribution::cooperative
    } else {
        Distribution::select
    };
    let [m, n] = shape;
    let blocks = m.div_ceil(128) * n.div_ceil(128);
    let available = select(schedule, usize::MAX)?.workers;
    let vector = output_layout(shape) == Layout::Vector;
    let strips = if let Some(k) = schedule.strips {
        if !k.is_power_of_two() || k > 128 || vector && k != 1 {
            return Err(Error::other(
                "expected a power-of-two strip count up to 128, or 1 for vectors",
            ));
        }
        k
    } else if vector {
        1
    } else if team {
        team_strips(blocks, available)
    } else {
        // Splitting entails fetching a block at multiple workers. Only
        // split when at least two workers can take every block.
        1 << (available / blocks).clamp(1, 16).ilog2()
    };
    let jobs = blocks * strips;
    let dist = select(schedule, jobs)?;
    params[18..23].copy_from_slice(&[strips as u32, m as u32, n as u32, base, op]);
    let report = ElementwiseReport {
        elapsed: Duration::ZERO,
        shape,
        tiles: dist.tiles,
        workers: dist.workers.min(jobs),
        max_concurrent_workers: dist.concurrent(jobs),
        harts_per_worker: if team { 5 } else { 1 },
        launches: dist.launches(),
        strips_per_block: strips,
        jobs,
        bytes_written: blocks * if vector { 1024 } else { TILE },
    };
    let timeout = Duration::from_secs(30 + (m * n / dist.workers / 100_000) as u64);
    Ok((
        StreamJob {
            distribution: dist,
            image,
            params,
            jobs,
            timeout,
        },
        report,
    ))
}
macro_rules! simple_binary {
    ($name:ident,$op:ident) => {
        pub fn $name<'u>(&self, b: impl Into<Operand<'u, 's>>) -> Result<Tensor<'s>>
        where
            's: 'u,
        {
            self.view()
                .binary_with(b, Binary::$op, Schedule::auto())
                .map(|p| p.0)
        }
    };
}
macro_rules! simple_unary {
    ($name:ident,$op:ident) => {
        pub fn $name(&self) -> Result<Tensor<'s>> {
            self.view()
                .unary_with(Unary::$op, Schedule::auto())
                .map(|p| p.0)
        }
    };
}
macro_rules! simple_ops {
    () => {
        simple_unary!(neg, Neg);
        simple_unary!(abs, Abs);
        simple_unary!(relu, Relu);
        simple_unary!(exp, Exp);
        simple_unary!(log, Log);
        simple_unary!(sqrt, Sqrt);
        simple_unary!(gelu, Gelu);
        simple_binary!(add, Add);
        simple_binary!(sub, Sub);
        simple_binary!(mul, Mul);
        simple_binary!(div, Div);
        simple_binary!(minimum, Min);
        simple_binary!(maximum, Max);
    };
}
impl<'s> View<'_, 's> {
    simple_ops!();
}
impl<'s> Tensor<'s> {
    simple_ops!();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn view_bounds() {
        let a = Region::full([5, 7]);
        assert_eq!(a.transpose().transpose(), a);
        assert!(a.validate(34).is_err());
        let x = a
            .transpose()
            .slice([1..7, 0..5], [2, 3])
            .unwrap()
            .validate(35)
            .unwrap();
        assert_eq!(x.shape, [3, 2]);
        assert_eq!(x.stride, [2, 21]);
        assert_eq!(x.offset, 1);
        assert!(x.reshape([3, 2]).is_err());
        assert!(a.slice([1..1, 0..1], [1, 1]).is_err());
        assert!(a.slice([0..1, 0..1], [1, 0]).is_err());
        assert!(a.slice([0..1, 0..8], [1, 1]).is_err());
        let r = a
            .slice([2..4, 0..7], [1, 1])
            .unwrap()
            .reshape([1, 14])
            .unwrap();
        assert_eq!(r.offset, 14);
        let b = r.broadcast([500, 14]).unwrap();
        assert_eq!(b.stride, [0, 1]);
        assert!(b.validate(35).is_ok());
        assert!(b.validate(27).is_err());
        assert!(b.reshape([500, 14]).is_err());
        assert!(b.broadcast([1, 14]).is_err());
        assert!(r.broadcast([0, 14]).is_err());
        assert!(r.broadcast([usize::MAX, 14]).is_err());
        assert!(
            Region {
                offset: usize::MAX,
                ..a
            }
            .validate(35)
            .is_err()
        );
        assert!(
            Region {
                stride: [1, usize::MAX],
                ..a
            }
            .validate(35)
            .is_err()
        );
        let pixel = a.slice([1..5, 6..7], [usize::MAX, usize::MAX]).unwrap();
        assert_eq!(pixel.shape, [1, 1]);
        assert_eq!(pixel.stride, [0, 0]);
        assert_eq!(
            pixel
                .broadcast([4_000_000; 2])
                .unwrap()
                .validate(35)
                .unwrap()
                .offset,
            13
        );
    }
    #[test]
    fn automatic_routes_split_directions() {
        for jobs in [1, 47, 48, 49, 97, 120, 121, 2048] {
            for select in [Distribution::select, Distribution::cooperative] {
                let d = select(stream_schedule(Schedule::auto()), jobs).unwrap();
                assert_eq!(d.concurrent(jobs), jobs.min(TILES));
                assert_eq!(d.network, 5);
                assert_eq!(d.launches(), 1);
                let mask = Tiles::new([17, 99]).unwrap();
                let small = select(stream_schedule(Schedule::auto().tiles(mask)), jobs).unwrap();
                assert_eq!(small.concurrent(jobs), jobs.min(2));
                assert_eq!(small.tiles.indices().next(), Some(17));
            }
        }
    }
    #[test]
    fn mixed_routes_keep_bounded_waves() {
        for net in [Network::Noc0, Network::Noc1, Network::Alternate] {
            let q = stream_schedule(Schedule::auto().noc(net));
            let d = Distribution::select(q, TILES).unwrap();
            assert_eq!(d.workers, 48);
            let d = Distribution::cooperative(q.tiles(Tiles::ALL), TILES).unwrap();
            assert_eq!(d.workers, TILES);
            assert_eq!(d.concurrent(TILES), 48);
            assert_eq!(d.launches(), 3);
        }
    }
    #[test]
    fn split_directions_have_one_owner() {
        for jobs in [1, 24, 48, 49, 120, 121, 2048] {
            let q = Schedule::auto().tiles(Tiles::ALL).noc(Network::Read1Write0);
            let d = Distribution::select(q, jobs).unwrap();
            assert_eq!(d.concurrent(jobs), jobs.min(TILES));
            assert_eq!(d.launches(), 1);
            assert_eq!(d.network, 4);
            let rev = Distribution::select(q.noc(Network::Read0Write1), jobs).unwrap();
            assert_eq!(rev.concurrent(jobs), jobs.min(TILES));
            assert_eq!(rev.network, 5);
        }
    }
    #[test]
    fn pointwise_assignment_is_unique() {
        for jobs in [1, 2, 9, 10, 11, 17, 257, 2049] {
            for net in [
                Network::Auto,
                Network::Alternate,
                Network::Noc0,
                Network::Noc1,
            ] {
                let d = Distribution::select(
                    Schedule::auto()
                        .tiles(Tiles::new([1, 42, 56, 80, 119]).unwrap())
                        .noc(net),
                    jobs,
                )
                .unwrap();
                let mut counts = vec![0; jobs];
                for rank in 0..d.workers {
                    for job in (rank..jobs).step_by(d.workers) {
                        counts[job] += 1;
                    }
                }
                assert_eq!(counts, vec![1; jobs]);
                assert_eq!(d.tiles.indices().count(), jobs.min(5));
            }
        }
    }
}
