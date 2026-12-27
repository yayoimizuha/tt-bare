// Every reservation spans the same address interval in each of eight banks.
// No host pointers are embedded in a mailbox.
use super::*;
use crate::{Tiles, Traffic};
use core::{cell::RefCell, ops::Range};

mod mapping {
    include!("../../device/blocks.rs");
}
// Built with the same ticketed entry as #[kernel]. build.rs enforces
// empty writable sections for these internal, reusable kernels.
macro_rules! session_kernel {
    ("normalize") => {
        session_kernel!("normalize_stream")
    };
    ("pointwise") => {
        session_kernel!("pointwise_stream")
    };
    ("activation") => {
        session_kernel!("activation_stream")
    };
    ("cast") => {
        session_kernel!("cast_stream")
    };
    ($name:literal) => {{
        const IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/", $name, "_direct.bin"));
        unsafe { Kernel::from_readonly_bytes(IMAGE) }
    }};
}
mod batch;
mod fixed;
pub use batch::{BatchReport, ExactBatchReport, PreparedBatch};
pub use fixed::{FixedMatmul, FixedOperand};
mod custom;
mod download;
mod indexing;
mod normalize;
mod topk;
pub use indexing::{IndexOp, IndexPlan, PreparedIndex};
pub use normalize::{Normalization, NormalizationPlan, NormalizationReport};
#[cfg(feature = "x280")]
mod refine;
#[cfg(feature = "x280")]
pub use refine::{RefineCache, RefineReport};
mod sum;
mod typed;
mod view;
#[cfg(feature = "x280")]
mod x280_tensor;
pub use custom::{Binding, Kernel, KernelReport};
pub use sum::{
    Network, PreparedReduction, PreparedSum, ReduceOp, Reduction, ReductionPlan, ReductionReport,
    SumKernel, SumPlan, SumReport,
};
pub use typed::{CastReport, Element, StoragePlan, TypedTensor};
pub use view::{Binary, ElementwiseReport, Operand, Unary, View};
#[cfg(feature = "x280")]
pub use x280_tensor::{X280TensorCache, X280TensorEngine, X280TensorReport};
const START: usize = 0x4000000;
#[derive(Default)]
struct Arena(RefCell<Vec<Range<usize>>>);
struct Lease<'a> {
    arena: &'a Arena,
    base: usize,
    len: usize,
}
impl Arena {
    // Select a contiguous gap while leaving room for the eventual result.
    // If two gaps fit the result, the largest gap is entirely available.
    fn workspace(&self, output: usize) -> Result<(usize, usize)> {
        let slots = self.0.borrow();
        let mut top = [(0usize, START); 2];
        let mut base = START;
        for entry in slots.iter().chain(core::iter::once(&(LIMIT..LIMIT))) {
            let gap = (entry.start - base, base);
            if gap.0 > top[0].0 {
                top[1] = top[0];
                top[0] = gap;
            } else if gap.0 > top[1].0 {
                top[1] = gap;
            }
            base = entry.end;
        }
        let [(large, a), (small, b)] = top;
        if large < output {
            return Err(Error::other(
                "no free range for GEMM output in all eight banks",
            ));
        }
        if small >= output {
            return Ok((a, large));
        }
        if small > large - output {
            Ok((b, small))
        } else {
            Ok((a, large - output))
        }
    }
    fn exact_range(&self, base: usize, len: usize) -> Result<Lease<'_>> {
        if len == 0 {
            return self.reserve(0);
        }
        let mut used = self.0.borrow_mut();
        if !(START..=LIMIT).contains(&base)
            || len > LIMIT - base
            || (base | len) & 1023 != 0
            || used.iter().any(|r| r.start < base + len && base < r.end)
        {
            return Err(Error::other("invalid or overlapping scratch region"));
        }
        let index = used.partition_point(|r| r.start < base);
        used.insert(index, base..base + len);
        Ok(Lease {
            arena: self,
            base,
            len,
        })
    }
    fn reserve(&self, len: usize) -> Result<Lease<'_>> {
        let mut used = self.0.borrow_mut();
        let mut base = START;
        if len > 0 {
            if len > LIMIT - START || !len.is_multiple_of(1024) {
                return Err(invalid());
            }
            let mut index = 0;
            for slot in used.iter() {
                if slot.start - base >= len {
                    break;
                }
                base = slot.end;
                index += 1;
            }
            if base + len > LIMIT {
                return Err(Error::other("no contiguous range in all eight banks"));
            }
            used.insert(index, base..base + len);
        }
        Ok(Lease {
            arena: self,
            base,
            len,
        })
    }
}
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if self.len != 0 {
            self.arena.0.borrow_mut().retain(|r| r.start != self.base);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Layout {
    Left,
    Right,
    Output,
    Tiled,
    Vector,
}
impl Layout {
    /// Physical reservation in every GDDR6 bank, including all padding.
    pub fn required_per_bank(self, [m, n]: [usize; 2]) -> Result<usize> {
        if !(1..=4_000_000).contains(&m) || !(1..=4_000_000).contains(&n) {
            return Err(invalid());
        }
        let size = match self {
            Self::Vector if m.min(n) == 1 => m.max(n).div_ceil(1024) * 1024,
            Self::Tiled => (m.div_ceil(128) * n.div_ceil(128)).div_ceil(8) * TILE,
            Self::Output => m.div_ceil(1280) * n.div_ceil(1536) * WAVE,
            Self::Left if n <= 32768 => panels(0, m) * n.div_ceil(1024) * TILE,
            Self::Right if m <= 32768 => panels(1, n) * m.div_ceil(1024) * TILE,
            _ => return Err(invalid()),
        };
        if size > LIMIT - START {
            return Err(invalid());
        }
        Ok(size)
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Schedule {
    tiles: Tiles,
    explicit_tiles: bool,
    strips: Option<usize>,
    reduction: Reduction,
    noc: Network,
    matrix_profile: bool,
    max_scratch: usize,
    reuse_output: Option<bool>,
    reuse_encoding: bool,
}
impl Schedule {
    pub fn auto() -> Self {
        Self {
            tiles: Tiles::ALL,
            explicit_tiles: false,
            strips: None,
            reduction: Reduction::Auto,
            noc: Network::Auto,
            matrix_profile: false,
            max_scratch: usize::MAX,
            reuse_output: None,
            reuse_encoding: true,
        }
    }
    pub fn tiles(mut self, tiles: Tiles) -> Self {
        self.tiles = tiles;
        self.explicit_tiles = true;
        self
    }
    /// Split a 128-row output block, or 128 independent reductions for
    /// normalization. Elementwise kernels accept powers of two up to 128.
    /// Normalization permits uneven widths, with column stripes aligned
    /// to eight values. Vector outputs have no further subdivision.
    pub fn strips_per_block(mut self, count: usize) -> Self {
        self.strips = Some(count);
        self
    }
    pub fn reduction(mut self, mode: Reduction) -> Self {
        self.reduction = mode;
        self
    }
    pub fn noc(mut self, network: Network) -> Self {
        self.noc = network;
        self
    }
    /// Explicit opt-in, limited to the Guarded GEMM measurement images.
    pub fn profile_matrix(mut self, enabled: bool) -> Self {
        self.matrix_profile = enabled;
        self
    }
    /// Limit encoded GEMM workspace, in bytes per GDDR6 bank. Input
    /// layouts and the output are additional allocations reported in plan().
    pub fn matmul_workspace(mut self, max_per_bank: usize) -> Self {
        self.max_scratch = max_per_bank;
        self
    }
    /// Keep compatible Ozaki panels between windows, bound calls and
    /// adjacent batch items. Raw layout conversions are independent.
    pub fn reuse_encoding(mut self, enabled: bool) -> Self {
        self.reuse_encoding = enabled;
        self
    }
    /// Temporarily place the right panel copy in the output buffer.
    /// None (default) only does this to avoid splitting an otherwise
    /// single-window calculation. True forces the optimization or errors.
    pub fn reuse_output(mut self, enabled: bool) -> Self {
        self.reuse_output = Some(enabled);
        self
    }
    fn check(self) -> Result<()> {
        if self.strips.is_some() {
            return Err(Error::other("GEMM does not accept strip settings"));
        }
        if self.noc != Network::Auto || self.reduction != Reduction::Auto {
            return Err(Error::other(
                "GEMM uses fixed routes and does not accept reduction settings",
            ));
        }
        if self.tiles != Tiles::ALL {
            return Err(Error::other("GEMM images require all 120 tiles"));
        }
        Ok(())
    }
}
/// Owns the card while any resident tensors exist. Launches are synchronous.
pub struct Session {
    device: RefCell<Device>,
    arena: Arena,
    download: core::cell::Cell<download::Policy>,
    small_reads: core::cell::Cell<usize>,
}
pub struct Tensor<'a> {
    session: &'a Session,
    shape: [usize; 2],
    layout: Layout,
    memory: Lease<'a>,
    valid: bool,
}
/// Checked image selection without opening a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatmulPlan {
    pub shape: [usize; 3],
    pub mode: Mode,
    pub worker_rows: usize,
    pub direct_side: Option<usize>,
    pub window_waves: [usize; 2],
    pub launches: usize,
    pub scratch_per_bank: usize,
    /// Logical input layouts expected on every call to run_into().
    pub inputs: [Layout; 2],
    pub input_per_bank: [usize; 2],
    /// Additional temporary space to convert each input, zero when shared.
    pub repack_per_bank: [usize; 2],
    /// Right panel bytes per bank placed in the output until encoding ends.
    pub staged_right_per_bank: usize,
    pub output_per_bank: usize,
    pub image_bytes: usize,
    pub matrix_profile: bool,
    pub reuse_encoding: bool,
}
impl MatmulPlan {
    pub fn inspect(shape: [usize; 3], mode: Mode, schedule: Schedule) -> Result<Self> {
        Self::inspect_layouts(shape, [Layout::Left, Layout::Right], mode, schedule)
    }
    /// Plan for two distinct allocations on an otherwise empty card. The
    /// actual plan uses the current arena and can differ if it is fragmented.
    pub fn inspect_layouts(
        shape: [usize; 3],
        inputs: [Layout; 2],
        mode: Mode,
        schedule: Schedule,
    ) -> Result<Self> {
        let arena = Arena::default();
        let [m, k, n] = shape;
        let _a = arena.reserve(inputs[0].required_per_bank([m, k])?)?;
        let _b = arena.reserve(inputs[1].required_per_bank([k, n])?)?;
        let buffers = arena.gemm(shape, inputs, mode, schedule)?;
        Ok(buffers.describe(inputs))
    }
    pub fn peak_per_bank(&self) -> usize {
        self.input_per_bank.iter().sum::<usize>()
            + self.output_per_bank
            + self.scratch_per_bank
            + self.repack_per_bank.iter().sum::<usize>()
    }
    fn describe(p: &Plan, scratch: usize) -> Self {
        Self {
            shape: [p.m, p.k, p.n],
            mode: p.mode,
            worker_rows: p.rows,
            direct_side: (p.side != 0).then_some(p.side),
            window_waves: [p.height, p.width],
            launches: p.mw.div_ceil(p.height) * p.nw.div_ceil(p.width),
            scratch_per_bank: scratch,
            inputs: [Layout::Left, Layout::Right],
            input_per_bank: [0; 2],
            repack_per_bank: [0, 0],
            staged_right_per_bank: if p.staged_b.is_some() {
                p.nw * 12 * p.sections * TILE
            } else {
                0
            },
            output_per_bank: p.mw * p.nw * WAVE,
            image_bytes: p.image().len(),
            matrix_profile: p.matrix_profile,
            reuse_encoding: p.reuse && p.side == 0,
        }
    }
}
pub struct Prepared<'a> {
    session: &'a Session,
    inputs: [Layout; 2],
    buffers: Buffers<'a>,
}
struct Buffers<'a> {
    plan: Plan,
    scratch: Lease<'a>,
    repack: [Option<Lease<'a>>; 2],
}
impl Buffers<'_> {
    fn describe(&self, inputs: [Layout; 2]) -> MatmulPlan {
        let p = &self.plan;
        MatmulPlan {
            inputs,
            input_per_bank: [
                inputs[0].required_per_bank([p.m, p.k]).unwrap(),
                inputs[1].required_per_bank([p.k, p.n]).unwrap(),
            ],
            repack_per_bank: core::array::from_fn(|i| self.repack[i].as_ref().map_or(0, |b| b.len)),
            ..MatmulPlan::describe(p, self.scratch.len)
        }
    }
}
impl Arena {
    fn gemm(
        &self,
        [m, k, n]: [usize; 3],
        inputs: [Layout; 2],
        mode: Mode,
        schedule: Schedule,
    ) -> Result<Buffers<'_>> {
        schedule.check()?;
        if !(1..=32768).contains(&k) {
            return Err(invalid());
        }
        let prepare = |side: usize, outer: usize| {
            needs_repack(inputs[side], side, [[m, k], [k, n]][side])
                .then(|| self.reserve(panels(side, outer) * k.div_ceil(1024) * TILE))
                .transpose()
        };
        let output = m.div_ceil(1280) * n.div_ceil(1536) * WAVE;
        let can_stage = mode != Mode::Exact
            && inputs[1] == Layout::Tiled
            && panels(1, n) * k.div_ceil(1024) * TILE <= output;
        let make_plan = || -> Result<_> {
            let (base, budget) = self.workspace(output)?;
            let plan = Plan::with_workspace(m, k, n, mode, budget.min(schedule.max_scratch))?
                .profile(schedule.matrix_profile)?;
            Ok((base, plan))
        };
        let mut repack = [prepare(0, m)?, None];
        let force = schedule.reuse_output == Some(true);
        let regular = if force {
            None
        } else {
            Some(prepare(1, n).and_then(|lease| {
                repack[1] = lease;
                make_plan()
            }))
        };
        let may_save = match regular.as_ref() {
            Some(Ok((_, p))) => p.height < p.mw,
            _ => true,
        };
        let (base, mut plan) = if may_save && can_stage && schedule.reuse_output != Some(false) {
            // Release the temporary reservation before recomputing the best
            // gap. Only a single archive barrier permits overlaying C.
            repack[1] = None;
            let (base, mut p) = make_plan()?;
            if p.height == p.mw {
                p.staged_b = Some(0);
                (base, p)
            } else if force {
                return Err(Error::other("output reuse requires one GEMM window"));
            } else {
                repack[1] = prepare(1, n)?;
                make_plan()?
            }
        } else {
            regular.ok_or_else(|| {
                Error::other(
                    "output reuse requires a tiled B, sufficient output space and a non-Exact mode",
                )
            })??
        };
        plan.reuse = schedule.reuse_encoding;
        let origin = plan.encoded[0];
        let scratch = self.exact_range(base, plan.out - origin)?;
        for offset in plan.encoded.iter_mut().chain([&mut plan.scales]) {
            *offset = (*offset - origin) + scratch.base;
        }

        Ok(Buffers {
            plan,
            scratch,
            repack,
        })
    }
}
/// An eight-block multiple along K gives the same bank and slot as
/// Left. The panel rows must also fill the last group of ten blocks.
/// Every safe tensor producer initializes its physical padding.
fn needs_repack(layout: Layout, side: usize, [m, n]: [usize; 2]) -> bool {
    match (layout, side) {
        (Layout::Left, 0) | (Layout::Right, 1) => false,
        (Layout::Tiled, 0) => {
            !(n.div_ceil(128).is_multiple_of(8) && m.div_ceil(128).is_multiple_of(10))
        }
        _ => true,
    }
}
// The standalone GEMM owns all banks. Only its completed output is
// live when moving the device into this short-lived session.
pub(super) fn download_output(device: Device, plan: &Plan) -> Result<Vec<f64>> {
    let session = device.into_session();
    let output = Tensor {
        session: &session,
        shape: [plan.m, plan.n],
        layout: Layout::Output,
        memory: session
            .arena
            .exact_range(plan.out, plan.mw * plan.nw * WAVE)?,
        valid: true,
    };
    output.to_vec()
}

impl Device {
    pub fn into_session(self) -> Session {
        Session {
            device: RefCell::new(self),
            arena: Arena::default(),
            download: core::cell::Cell::new(download::Policy::Auto),
            small_reads: core::cell::Cell::new(0),
        }
    }
}
// Finite input is part of the Tensor contract. A bitwise reduction
// within each chunk lets LLVM vectorize it and still fail early on
// invalid blocks, before allocating or writing any device memory.
fn finite_elements<T: Element>(data: &[T]) -> bool {
    data.chunks(512)
        .all(|chunk| chunk.iter().fold(true, |valid, &v| valid & v.finite()))
}

impl Session {
    /// Measure the sequence of synchronous Tensix launches in this session.
    /// Nested scopes are independent. X280-only jobs have no Tensix interval.
    /// Use traffic to check for host transfers before interpreting elapsed.
    pub fn measure_tensix<T>(
        &self,
        run: impl FnOnce() -> Result<T>,
    ) -> Result<(T, crate::SequenceReport)> {
        struct Scope<'s>(Option<&'s Session>);
        impl Drop for Scope<'_> {
            fn drop(&mut self) {
                if let Some(s) = self.0.take() {
                    s.device.borrow_mut().finish_sequence();
                }
            }
        }
        self.device.borrow_mut().begin_sequence();
        let mut guard = Scope(Some(self));
        let value = run()?;
        guard.0 = None;
        let report = self.device.borrow_mut().finish_sequence();
        Ok((value, report))
    }

    /// Inspect ARC without opening a second PCIe handle.
    pub fn telemetry(&self) -> Result<crate::Telemetry> {
        self.device.borrow_mut().telemetry()
    }
    /// Wait for a new firmware sample without reopening the device.
    pub fn fresh_telemetry(&self, timeout: Duration) -> Result<crate::Telemetry> {
        self.device.borrow_mut().fresh_telemetry(timeout)
    }
    pub fn start_trace(&self, interval: Duration, limit: usize) -> Result<()> {
        self.device.borrow_mut().start_trace(interval, limit)
    }
    pub fn start_update_trace(&self, interval: Duration, limit: usize) -> Result<()> {
        self.device.borrow_mut().start_update_trace(interval, limit)
    }
    pub fn finish_trace(&self) -> Option<crate::Trace> {
        self.device.borrow_mut().finish_trace()
    }
    pub fn since_last_signal(&self) -> Option<Duration> {
        self.device.borrow().since_last_signal()
    }
    pub fn set_launch_pacing(&self, policy: Option<crate::LaunchPacing>) {
        self.device.borrow_mut().set_launch_pacing(policy);
    }
    /// See Device::set_poll_delay. Applies to subsequent direct launches.
    pub fn set_poll_delay(&self, delay: Duration) {
        self.device.borrow_mut().set_poll_delay(delay);
    }
    /// Select the completion protocol for generated kernels.
    pub fn set_completion_mode(&self, mode: crate::CompletionMode) -> Result<()> {
        self.device.borrow_mut().set_completion_mode(mode)
    }
    /// Allow or disable reuse of immutable generated images.
    pub fn set_kernel_reuse(&self, enabled: bool) {
        self.device.borrow_mut().set_kernel_reuse(enabled);
    }
    /// Allow or disable grouping of reset, code and start writes.
    pub fn set_launch_broadcast(&self, enabled: bool) -> Result<()> {
        self.device.borrow_mut().set_launch_broadcast(enabled)
    }
    /// Allow or disable multicast argument tables.
    pub fn set_argument_broadcast(&self, enabled: bool) {
        self.device.borrow_mut().set_argument_broadcast(enabled);
    }
    pub fn last_launch(&self) -> crate::LaunchStats {
        self.device.borrow().last_launch()
    }
    pub fn traffic(&self) -> Traffic {
        self.device.borrow().traffic()
    }
    // Allocate all destinations first. No command can write to a live
    // source, so adjacent physical intervals can safely be coalesced.
    fn copy_leases<'a>(
        &self,
        inputs: impl ExactSizeIterator<Item = &'a Lease<'a>>,
    ) -> Result<Vec<Lease<'_>>> {
        use crate::GddrCopy;
        let mut jobs = Vec::<GddrCopy>::with_capacity(inputs.len());
        let mut copies = Vec::with_capacity(inputs.len());
        for src in inputs {
            if !core::ptr::eq(src.arena, &self.arena) || src.len == 0 {
                return Err(Error::other("copy requires a local nonempty tensor"));
            }
            let dest = self.arena.reserve(src.len)?;
            if let Some(prev) = jobs.last_mut()
                && (prev.src + prev.bytes_per_bank) as usize == src.base
                && (prev.dst + prev.bytes_per_bank) as usize == dest.base
            {
                prev.bytes_per_bank += src.len as u32;
            } else {
                jobs.push(GddrCopy {
                    src: src.base as u32,
                    dst: dest.base as u32,
                    bytes_per_bank: src.len as u32,
                });
            }
            copies.push(dest);
        }
        if !jobs.is_empty() {
            let mut d = self.device.borrow_mut();
            let paths = d.gddr_paths()?;
            let mut plan = d.prepare_gddr_copy(&paths)?;
            for group in jobs.chunks(GddrCopy::MAX_BATCH) {
                // Inputs and the new, disjoint leases remain live here.
                // If a launch fails, no uninitialized storage escapes.
                unsafe {
                    plan.copy_batch(group)?;
                }
            }
        }
        Ok(copies)
    }
    /// Duplicate any number of initialized FP64 tensors within this
    /// session. Preserve their order, layouts and padding. Duplicate
    /// inputs are allowed and each result owns distinct storage.
    pub fn copy_many(&self, inputs: &[&Tensor<'_>]) -> Result<Vec<Tensor<'_>>> {
        for t in inputs {
            t.check_input(self, t.shape, t.layout)?;
        }
        let copies = self.copy_leases(inputs.iter().map(|t| &t.memory))?;
        Ok(copies
            .into_iter()
            .zip(inputs)
            .map(|(memory, t)| Tensor {
                session: self,
                shape: t.shape,
                layout: t.layout,
                memory,
                valid: true,
            })
            .collect())
    }
    fn copy_lease(&self, src: &Lease<'_>) -> Result<Lease<'_>> {
        let dst = self.arena.reserve(src.len)?;
        // Both reservations cover all eight banks. Arena bounds fit u32
        // and the device borrow excludes concurrent session launches.
        unsafe {
            self.device
                .borrow_mut()
                .copy_gddr(src.base as u32, dst.base as u32, src.len as u32)?;
        }
        Ok(dst)
    }
    /// Upload row-major values with no operand role or tile choice.
    pub fn from_slice(&self, shape: [usize; 2], data: &[f64]) -> Result<Tensor<'_>> {
        if shape.contains(&1) {
            if data.len() != shape[0].max(shape[1]) || !finite_elements(data) {
                return Err(invalid());
            }
            let mut x = self.vector_output(shape)?;
            self.device
                .borrow_mut()
                .store_interleaved(x.memory.base, data, 128)?;
            x.valid = true;
            return Ok(x);
        }
        self.upload_tiled(shape, data)
    }
    fn vector_output(&self, shape: [usize; 2]) -> Result<Tensor<'_>> {
        let n = shape[0].max(shape[1]);
        if shape[0].min(shape[1]) != 1 || n > 4_000_000 {
            return Err(Error::other("vector requires [n,1] or [1,n]"));
        }
        let memory = self.arena.reserve(n.div_ceil(1024) * 1024)?;
        Ok(Tensor {
            session: self,
            shape,
            layout: Layout::Vector,
            memory,
            valid: false,
        })
    }
    fn upload_tiled(&self, shape: [usize; 2], data: &[f64]) -> Result<Tensor<'_>> {
        let [m, n] = shape;
        if !(1..=4_000_000).contains(&m)
            || !(1..=4_000_000).contains(&n)
            || m * n != data.len()
            || !finite_elements(data)
        {
            return Err(invalid());
        }
        let mut result = self.tiled_output(shape)?;
        let mut block = if (m | n).is_multiple_of(128) {
            Vec::new()
        } else {
            vec![0.0; TILE / 8]
        };
        let mut d = self.device.borrow_mut();
        for r in (0..m).step_by(128) {
            for c in (0..n).step_by(128) {
                let (bank, address) = result.block(r / 128, c / 128);
                if m - r >= 128 && n - c >= 128 {
                    d.store_rows(bank, address, &data[r * n + c..], [128, 128, n])?;
                    continue;
                }
                let w = 128.min(n - c);
                block.fill(0.0);
                for i in 0..128.min(m - r) {
                    let a = (r + i) * n + c;
                    block[i * 128..i * 128 + w].copy_from_slice(&data[a..a + w]);
                }
                d.store(bank, address, &block)?;
            }
        }
        result.valid = true;
        Ok(result)
    }
    fn tiled_output(&self, shape: [usize; 2]) -> Result<Tensor<'_>> {
        let count = shape[0].div_ceil(128) * shape[1].div_ceil(128);
        let memory = self.arena.reserve(count.div_ceil(8) * TILE)?;
        Ok(Tensor {
            session: self,
            shape,
            layout: Layout::Tiled,
            memory,
            valid: false,
        })
    }
    pub fn tensor(&self, shape: [usize; 2], layout: Layout, data: &[f64]) -> Result<Tensor<'_>> {
        let (side, outer, k) = match layout {
            Layout::Tiled => return self.upload_tiled(shape, data),
            Layout::Vector if shape.contains(&1) => return self.from_slice(shape, data),
            Layout::Vector => return Err(Error::other("expected a vector")),
            Layout::Left => (0, shape[0], shape[1]),
            Layout::Right => (1, shape[1], shape[0]),
            Layout::Output => return Err(Error::other("use allocate_output for output tensors")),
        };
        if !(1..=4_000_000).contains(&outer)
            || !(1..=32768).contains(&k)
            || data.len() != outer * k
            || !finite_elements(data)
        {
            return Err(invalid());
        }
        let memory = self
            .arena
            .reserve(panels(side, outer) * k.div_ceil(1024) * TILE)?;
        upload(
            &mut self.device.borrow_mut(),
            memory.base,
            side,
            outer,
            k,
            data,
        )?;
        Ok(Tensor {
            session: self,
            shape,
            layout,
            memory,
            valid: true,
        })
    }
    pub fn prepare_matmul(
        &self,
        a: &Tensor<'_>,
        b: &Tensor<'_>,
        mode: Mode,
        schedule: Schedule,
    ) -> Result<Prepared<'_>> {
        schedule.check()?;
        let [m, k] = a.shape;
        let n = b.shape[1];
        a.check_input(self, [m, k], a.layout)?;
        b.check_input(self, [k, n], b.layout)?;
        let inputs = [a.layout, b.layout];
        Ok(Prepared {
            session: self,
            inputs,
            buffers: self.arena.gemm([m, k, n], inputs, mode, schedule)?,
        })
    }
}
impl<'a> Tensor<'a> {
    pub fn shape(&self) -> [usize; 2] {
        self.shape
    }
    pub fn layout(&self) -> Layout {
        self.layout
    }
    pub fn bytes_per_bank(&self) -> usize {
        self.memory.len
    }
    fn check(&self, session: &Session, shape: [usize; 2], layout: Layout) -> Result<()> {
        if !core::ptr::eq(self.session, session)
            || self.shape != shape
            || self.layout != layout
            || (!self.valid && layout != Layout::Output)
        {
            return Err(Error::other(
                "wrong session, shape, layout or uninitialized input",
            ));
        }
        Ok(())
    }
    fn check_input(&self, session: &Session, shape: [usize; 2], layout: Layout) -> Result<()> {
        if !self.valid {
            return Err(Error::other("incomplete input tensor"));
        }
        self.check(session, shape, layout)
    }
    fn block(&self, r: usize, c: usize) -> (usize, usize) {
        let (bank, slot) = mapping::location(
            self.layout as u32,
            self.shape[0] as u32,
            self.shape[1] as u32,
            r as u32,
            c as u32,
        );
        (
            bank as usize,
            self.memory.base
                + slot as usize
                    * if self.layout == Layout::Vector {
                        1024
                    } else {
                        TILE
                    },
        )
    }
    /// Make an independent, bit-preserving copy in VRAM. Includes padding
    /// and keeps the physical layout. No payload passes through the host.
    pub fn copy(&self) -> Result<Self> {
        self.check_input(self.session, self.shape, self.layout)?;
        Ok(Self {
            session: self.session,
            shape: self.shape,
            layout: self.layout,
            memory: self.session.copy_lease(&self.memory)?,
            valid: true,
        })
    }
    /// Convert a result to either input layout entirely on the card.
    pub fn repack(&self, layout: Layout) -> Result<Self> {
        self.repack_timed(layout).map(|(out, _)| out)
    }
    /// Start notification through the last GDDR6 write completion.
    pub fn repack_timed(&self, layout: Layout) -> Result<(Self, Duration)> {
        if !self.valid || !matches!(layout, Layout::Left | Layout::Right) || self.layout == layout {
            return Err(Error::other(
                "repack requires a completed tensor and a different left/right destination",
            ));
        }
        let [m, n] = self.shape;
        let right = layout == Layout::Right;
        let (outer, k) = if right { (n, m) } else { (m, n) };
        if k > 32768 {
            return Err(invalid());
        }
        let len = panels(right as usize, outer) * k.div_ceil(1024) * TILE;
        let memory = self.session.arena.reserve(len)?;
        transform(
            self.session,
            Some((self.memory.base, self.layout)),
            &memory,
            self.shape,
            right,
        )?;
        let (start, end) = self.session.device.borrow().interval();
        Ok((
            Self {
                session: self.session,
                shape: self.shape,
                layout,
                memory,
                valid: true,
            },
            end.duration_since(start),
        ))
    }
    pub fn matmul(&self, b: &Tensor<'_>) -> Result<Self> {
        self.matmul_with(b, Mode::Guarded, Schedule::auto())
            .map(|(out, _)| out)
    }
    /// Automatic VRAM-to-VRAM GEMM, including all necessary layout changes.
    pub fn matmul_with(
        &self,
        b: &Tensor<'_>,
        mode: Mode,
        schedule: Schedule,
    ) -> Result<(Self, Report)> {
        let plan = self.session.prepare_matmul(self, b, mode, schedule)?;
        let mut out = plan.allocate_output()?;
        let report = plan.run_into(self, b, &mut out)?;
        Ok((out, report))
    }
    pub fn to_vec(&self) -> Result<Vec<f64>> {
        if !self.valid {
            return Err(Error::other("readback requires a completed tensor"));
        }
        let [m, n] = self.shape;
        let mut out = vec![0.; m * n];
        if self.session.download.get() != download::Policy::Windows {
            download::hint_pages(&mut out);
        }
        self.copy_to(&mut out)?;
        Ok(out)
    }
}
impl<'a> Prepared<'a> {
    pub fn plan(&self) -> MatmulPlan {
        self.buffers.describe(self.inputs)
    }
    pub fn scratch_bytes_per_bank(&self) -> usize {
        self.buffers.scratch.len
    }
    pub fn rows(&self) -> usize {
        self.buffers.plan.rows
    }
    pub fn allocate_output(&self) -> Result<Tensor<'a>> {
        let p = &self.buffers.plan;
        let memory = self.session.arena.reserve(p.mw * p.nw * WAVE)?;
        self.initialize_output(memory)
    }
    fn initialize_output(&self, memory: Lease<'a>) -> Result<Tensor<'a>> {
        let p = &self.buffers.plan;
        if memory.len != p.mw * p.nw * WAVE {
            return Err(Error::other("output reservation differs from plan"));
        }
        transform(self.session, None, &memory, [p.m, p.n], false)?;
        Ok(Tensor {
            session: self.session,
            shape: [p.m, p.n],
            layout: Layout::Output,
            memory,
            valid: false,
        })
    }
    /// No host matrix transfers. The mailbox and executable still cross PCIe.
    pub fn run_into(&self, a: &Tensor<'_>, b: &Tensor<'_>, out: &mut Tensor<'_>) -> Result<Report> {
        self.run_batch_item(a, b, out, [false; 2], Archive::default())
    }
    /// Run a Guarded plan with the Rust BFP8 and SFPU kernels.
    pub fn run_rust_ozaki_into(
        &self,
        a: &Tensor<'_>,
        b: &Tensor<'_>,
        out: &mut Tensor<'_>,
    ) -> Result<Report> {
        let mut plan = self.buffers.plan;
        if plan.mode != Mode::Guarded || plan.matrix_profile {
            return Err(Error::other("Rust Ozaki requires uninstrumented Guarded"));
        }
        plan.rust_ozaki = true;
        plan.reuse = false;
        self.run_plan(a, b, out, [false; 2], Archive::default(), plan)
    }
    // Only a prior, successful call with the same borrowed input, same
    // lease and no intervening writer permits retaining a panel copy.
    fn run_batch_item(
        &self,
        a: &Tensor<'_>,
        b: &Tensor<'_>,
        out: &mut Tensor<'_>,
        reuse: [bool; 2],
        archive: Archive,
    ) -> Result<Report> {
        self.run_plan(a, b, out, reuse, archive, self.buffers.plan)
    }
    fn run_plan(
        &self,
        a: &Tensor<'_>,
        b: &Tensor<'_>,
        out: &mut Tensor<'_>,
        reuse: [bool; 2],
        archive: Archive,
        mut p: Plan,
    ) -> Result<Report> {
        a.check_input(self.session, [p.m, p.k], self.inputs[0])?;
        b.check_input(self.session, [p.k, p.n], self.inputs[1])?;
        out.check(self.session, [p.m, p.n], Layout::Output)?;
        p.raw = [a.memory.base, b.memory.base];
        p.out = out.memory.base;
        let mut begin = None;
        let mut repack = [Duration::ZERO; 2];
        for (side, src) in [a, b].iter().enumerate() {
            let target = if p.staged_b.is_some() && side == 1 {
                // Refresh the source on every call. A plan may be reused
                // with another tensor of the same shape and layout.
                p.staged_b = Some(b.memory.base);
                if archive.both() {
                    // No encoder will read this overlay. Guarded
                    // corrections read the original tiled operand.
                    p.raw[side] = out.memory.base;
                    continue;
                }
                out.valid = false;
                Some(&out.memory)
            } else {
                self.buffers.repack[side].as_ref()
            };
            if let Some(dst) = target {
                if reuse[side] && self.buffers.repack[side].is_some() {
                    p.raw[side] = dst.base;
                    continue;
                }
                transform(
                    self.session,
                    Some((src.memory.base, src.layout)),
                    dst,
                    src.shape,
                    side == 1,
                )?;
                let (first, last) = self.session.device.borrow().interval();
                begin.get_or_insert(first);
                repack[side] = last.duration_since(first);
                p.raw[side] = dst.base;
            }
        }
        out.valid = false;
        let mut report = execute_reusing(&mut self.session.device.borrow_mut(), &p, archive)?;
        if let Some(first) = begin {
            let (_, last) = self.session.device.borrow().interval();
            report.repack = repack;
            if let Some(work) = &mut report.work {
                for (side, src) in [a, b].into_iter().enumerate() {
                    if !repack[side].is_zero() {
                        work.repack(src.shape, src.layout, side);
                    }
                }
            }
            report.elapsed = last.duration_since(first);
            report.tflops = 2.0 * (p.m * p.n * p.k) as f64 / report.elapsed.as_secs_f64() / 1e12;
        }
        out.valid = true;
        Ok(report)
    }
}
fn transform(
    session: &Session,
    src: Option<(usize, Layout)>,
    dst: &Lease<'_>,
    [m, n]: [usize; 2],
    right: bool,
) -> Result<()> {
    const CODE: Kernel = session_kernel!("repack");
    let needed = if src.is_none() {
        dst.len
    } else if right {
        panels(1, n) * m.div_ceil(1024) * TILE
    } else {
        panels(0, m) * n.div_ceil(1024) * TILE
    };
    if needed > dst.len {
        return Err(Error::other("short repack destination"));
    }
    let jobs = needed / TILE * 8;
    let mut args = vec![[0u32; 25]; TILES];
    for (i, row) in args.iter_mut().enumerate() {
        row[2] = i as u32;
        row[3] = jobs as u32;
        row[14..20].copy_from_slice(&[
            src.map_or(0, |p| p.0) as u32,
            dst.base as u32,
            m as u32,
            n as u32,
            right as u32,
            src.map_or(0, |p| p.1 as u32),
        ]);
    }
    // Both regions are leased through this synchronous call. A zero source
    // requests a fill and cannot be an allocated address.
    unsafe {
        session.device.borrow_mut().launch_table(
            Tiles::ALL,
            CODE,
            &mut args,
            Duration::from_secs(30),
        )?;
    }
    for (i, row) in args.iter().enumerate() {
        let end = if src.is_some() { 9 } else { 5 };
        if row[4..end]
            .iter()
            .any(|&v| v as usize != jobs.saturating_sub(i).div_ceil(TILES))
        {
            return Err(Error::other("nonfinite result or incomplete device repack"));
        }
    }
    Ok(())
}
// Force 2x2 windows with a small K so the multi-launch path can be
// checked exhaustively without filling the card.
#[cfg(test)]
pub(crate) fn exact_windows(session: &Session) -> Result<()> {
    let (m, n) = (1281, 1537);
    let av: Vec<_> = (0..m).map(|i| (i % 13) as f64 - 6.).collect();
    let bv: Vec<_> = (0..n).map(|i| (i % 17) as f64 - 8.).collect();
    let a = session.tensor([m, 1], Layout::Left, &av)?;
    let b = session.tensor([1, n], Layout::Right, &bv)?;
    // Physically disjoint reservations, but no PCIe writes to the large
    // guard range. Leave one gap for C and a second for a 1x1 window.
    let initial = MatmulPlan::inspect([m, 1, n], Mode::Exact, Schedule::auto())?;
    assert_eq!(initial.launches, 1);
    let available = session.arena.reserve(initial.output_per_bank)?;
    let scratch = 22 * 2 * 22 * 16384 + 6 * 1024;
    let used = available.base + available.len;
    let _guard = session.arena.reserve(LIMIT - used - scratch)?;
    drop(available);
    let p = session.prepare_matmul(&a, &b, Mode::Exact, Schedule::auto())?;
    assert_eq!(p.plan().window_waves, [1, 1]);
    assert_eq!(p.plan().direct_side, None);
    assert_eq!(p.plan().launches, 4);
    let mut out = p.allocate_output()?;
    let before = session.traffic();
    let report = p.run_into(&a, &b, &mut out)?;
    let after = session.traffic();
    assert_eq!(report.launches, 4);
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    for (i, x) in out.to_vec()?.into_iter().enumerate() {
        assert_eq!(x, av[i / n] * bv[i % n], "window output {i}");
    }
    std::println!("Exact {m}x1x{n}, all {} values checked, {report:?}", m * n);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_reservations() {
        let dims = [23040, 19456, 23040];
        let plan =
            |mode, schedule| MatmulPlan::inspect_layouts(dims, [Layout::Tiled; 2], mode, schedule);
        let auto = Schedule::auto();
        let p = plan(Mode::Guarded, auto).unwrap();
        assert_eq!(p.peak_per_bank(), 3865621504 - START);
        assert_eq!(p.input_per_bank, [448266240; 2]);
        assert_eq!(p.repack_per_bank, [0; 2]);
        assert_eq!(p.staged_right_per_bank, 448266240);
        assert_eq!(p.launches, 1);
        let separate = plan(Mode::Guarded, auto.reuse_output(false)).unwrap();
        assert_eq!(separate.window_waves, [12, 15]);
        assert_eq!(separate.launches, 2);
        assert_eq!(separate.staged_right_per_bank, 0);
        assert_eq!(separate.repack_per_bank, [0, 448266240]);
        assert!(plan(Mode::Exact, auto.reuse_output(true)).is_err());
        assert!(MatmulPlan::inspect(dims, Mode::Fast, auto.reuse_output(true)).is_err());
        assert!(plan(Mode::Guarded, auto.matmul_workspace(0)).is_err());
        assert!(
            MatmulPlan::inspect_layouts(
                [17, 2048, 17],
                [Layout::Tiled; 2],
                Mode::Guarded,
                auto.reuse_output(true)
            )
            .is_err()
        );
        assert!(Layout::Vector.required_per_bank([2, 2]).is_err());
        assert!(Layout::Tiled.required_per_bank([usize::MAX, 0]).is_err());
    }
    #[test]
    fn left_alias_matches_all_blocks() {
        for m in [1usize, 129, 1152, 1153, 1279, 1280, 1281, 2560, 23040] {
            for n in [1usize, 895, 896, 897, 1023, 1024, 1025, 19456, 32768] {
                let shape = [m, n];
                let mut same = m.div_ceil(128usize) * n.div_ceil(128usize)
                    == panels(0, m) * n.div_ceil(1024) * 8;
                for r in 0..m.div_ceil(128) {
                    for c in 0..n.div_ceil(128) {
                        let place = |layout: Layout| {
                            mapping::location(layout as u32, m as u32, n as u32, r as u32, c as u32)
                        };
                        same &= place(Layout::Tiled) == place(Layout::Left);
                    }
                }
                assert_eq!(same, !needs_repack(Layout::Tiled, 0, shape));
                assert!(needs_repack(Layout::Tiled, 1, shape));
            }
        }
    }
    #[test]
    fn windowed_fidelity() {
        for mode in [Mode::Guarded, Mode::Fast, Mode::Accu] {
            for mw in 1usize..=20 {
                for cap in 0..=mw {
                    let left = mw * 1280 - 1;
                    let budget = (10 * cap + 24) * 22 * 16384 + (mw * 10 + 24).div_ceil(8) * 1024;
                    let plan = Plan::with_workspace(left, 64, 1537, mode, budget);
                    if cap == 0 {
                        assert!(plan.is_err());
                        continue;
                    }
                    let plan = plan.unwrap();
                    assert_eq!(plan.width, 2);
                    assert!(plan.height <= cap);
                    assert!(plan.out - plan.encoded[0] <= budget);
                    let mut total = 0;
                    for i in (0..mw).step_by(plan.height) {
                        let b = plan.config(i, 0);
                        let w = &b[0];
                        let rows = w[51] as usize;
                        assert_eq!(w[23] as usize, plan.out + i * 2 * WAVE);
                        assert_eq!(w[56] as usize, plan.raw[0] + i * 10 * TILE);
                        assert_eq!(w[57] as usize, plan.raw[1]);
                        assert!((128 * rows).is_multiple_of(plan.rows));
                        total += rows;
                    }
                    assert_eq!(total, mw);
                }
            }
        }
    }
    #[test]
    fn gaps() {
        let arena = Arena::default();
        let a = arena.reserve(32768).unwrap();
        let _guard = arena.reserve(LIMIT - START - 32768 - 8192).unwrap();
        drop(a);
        assert_eq!(arena.workspace(4096).unwrap(), (START, 32768));
        assert_eq!(arena.workspace(24576).unwrap(), (START, 8192));
        assert_eq!(arena.workspace(32768).unwrap(), (LIMIT - 8192, 8192));
        assert!(arena.workspace(32769).is_err());
        assert!(arena.exact_range(START + 32768, 1024).is_err());
        assert!(arena.exact_range(START, 32768).is_ok());
        assert!(arena.exact_range(LIMIT - 512, 1024).is_err());
    }
    #[test]
    fn reservations() {
        let a = Arena::default();
        let x = a.reserve(1024).unwrap();
        let y = a.reserve(2048).unwrap();
        assert_eq!(y.base, x.base + 1024);
        assert!(a.reserve(LIMIT - START).is_err());
        drop(x);
        let z = a.reserve(1024).unwrap();
        assert_eq!(z.base, START);
        assert!(
            Schedule::auto()
                .tiles(Tiles::new([1]).unwrap())
                .check()
                .is_err()
        );
        assert!(Tiles::new([1, 1]).is_err());
        assert!(Tiles::new([120]).is_err());
        assert!(Tiles::new([]).is_err());
    }
}
