//! Explicit finite storage formats, separated from the f64 compute contract.
use super::*;
use crate::{BfpRounding, DType, Order, Placement, Storage};

const CODE: Kernel = session_kernel!("cast");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoragePlan {
    shape: [usize; 2],
    dtype: DType,
    storage: Storage,
    pages: usize,
    bytes_per_bank: usize,
}
impl StoragePlan {
    pub fn new(shape: [usize; 2], dtype: DType, storage: Storage) -> Result<Self> {
        let [m, n] = shape;
        if shape.iter().any(|&x| !(1..=4_000_000).contains(&x)) || m * n > u32::MAX as usize {
            return Err(Error::other(
                "packed tensors require 1..=4000000 per axis and at most 2^32-1 elements",
            ));
        }
        if !dtype.block_float() && storage.rounding != BfpRounding::NearestEven {
            return Err(Error::other(
                "BFP rounding policy applies to BFP formats only",
            ));
        }
        let pages = match storage.order {
            Order::Tile32 => m.div_ceil(32) * n.div_ceil(32),
            _ => (m * n).div_ceil(1024),
        };
        let banks = match storage.placement {
            Placement::Interleaved { first: 0..=7 } => 8,
            Placement::Sharded {
                first: 0..=7,
                banks: banks @ 1..=8,
            } => banks as usize,
            Placement::Replicated => 1,
            _ => {
                return Err(Error::other(
                    "first bank must be in 0..8 and shard count in 1..=8",
                ));
            }
        };
        let bytes_per_bank =
            (pages.div_ceil(banks) * dtype.page_bytes() as usize).next_multiple_of(1024);
        if bytes_per_bank > LIMIT - START {
            return Err(invalid());
        }
        Ok(Self {
            shape,
            dtype,
            storage,
            pages,
            bytes_per_bank,
        })
    }
    pub fn shape(&self) -> [usize; 2] {
        self.shape
    }
    pub fn dtype(&self) -> DType {
        self.dtype
    }
    pub fn storage(&self) -> Storage {
        self.storage
    }
    pub fn pages(&self) -> usize {
        self.pages
    }
    pub fn bytes_per_bank(&self) -> usize {
        self.bytes_per_bank
    }
    pub fn packed_bytes(&self) -> usize {
        self.pages * self.dtype.page_bytes() as usize
    }
    pub fn physical_bytes(&self) -> usize {
        self.packed_bytes() * self.storage.placement.copies() as usize
    }
    /// Logical (row, column) -> (page, datum within page).
    pub fn location(&self, row: usize, col: usize) -> Option<(usize, usize)> {
        if row >= self.shape[0] || col >= self.shape[1] {
            return None;
        }
        let [m, n] = self.shape.map(|n| n as u32);
        let (p, i) = self.storage.order.location(m, n, row as u32, col as u32);
        Some((p as usize, i as usize))
    }
    /// Physical padding has no logical coordinates.
    pub fn coordinates(&self, page: usize, index: usize) -> Option<[usize; 2]> {
        if page >= self.pages || index >= 1024 {
            return None;
        }
        let [m, n] = self.shape.map(|n| n as u32);
        let (r, c) = self
            .storage
            .order
            .coordinates(m, n, page as u32, index as u32);
        (r < m && c < n).then_some([r as usize, c as usize])
    }
    /// Bank and byte offset relative to the start of the lease.
    pub fn page_address(&self, page: usize, replica: usize) -> Option<(usize, usize)> {
        if page >= self.pages || replica >= self.storage.placement.copies() as usize {
            return None;
        }
        let (b, slot) =
            self.storage
                .placement
                .address(page as u32, self.pages as u32, replica as u32);
        Some((b as usize, slot as usize * self.dtype.page_bytes() as usize))
    }
    fn descriptor(&self, base: usize) -> [u32; 8] {
        let (placement, first, banks) = match self.storage.placement {
            Placement::Interleaved { first } => (0, first, 8),
            Placement::Sharded { first, banks } => (1, first, banks),
            Placement::Replicated => (2, 0, 8),
        };
        [
            base as u32,
            self.dtype as u32,
            self.storage.order as u32,
            placement,
            first as u32,
            banks as u32,
            u32::from(self.storage.rounding == BfpRounding::Packer),
            self.pages as u32,
        ]
    }
}
pub struct TypedTensor<'s> {
    session: &'s Session,
    plan: StoragePlan,
    memory: Lease<'s>,
}
#[derive(Debug, Clone, Copy)]
pub struct CastReport {
    pub plan: StoragePlan,
    pub elapsed: Duration,
    pub tiles: Tiles,
    pub workers: usize,
    pub max_concurrent_workers: usize,
    pub launches: usize,
    pub bytes_written: usize,
}
fn pack<'s>(
    session: &'s Session,
    plan: StoragePlan,
    schedule: Schedule,
    mut params: [u32; 48],
) -> Result<(TypedTensor<'s>, CastReport)> {
    if schedule.strips.is_some() {
        return Err(Error::other(
            "strip count applies only to the unpack direction",
        ));
    }
    let [m, n] = plan.shape;
    let direct = params[22] != 3
        && params[24] != Layout::Vector as u32
        && params[25] as usize == m
        && params[26] as usize == n
        && params[27] == 0
        && params[28] as usize == n
        && params[29] == 1;
    let schedule = view::stream_schedule(schedule);
    let row_blocks = direct && params[24] != Layout::Right as u32;
    let available = view::Distribution::select(schedule, plan.pages)?.workers;
    let max_group = (plan.pages / available).clamp(1, 32);
    let (path, group) = match plan.storage.order {
        Order::RowMajor if row_blocks && n.is_multiple_of(128) && (m * n).is_multiple_of(1024) => {
            (1, 1)
        }
        Order::ColumnMajor if row_blocks && m.is_multiple_of(1024) && n.is_multiple_of(2) => {
            let mut group = 1 << max_group.ilog2().min(n.trailing_zeros());
            let ideal = plan.pages.div_ceil(available);
            while group > 1 && plan.pages.div_ceil(group * available) * group * 8 > ideal * 9 {
                group /= 2;
            }
            (2, group)
        }
        Order::Tile32 if direct && m.is_multiple_of(128) && n.is_multiple_of(128) => (3, 1),
        _ => (0, 1),
    };
    params[18] = path;
    params[39] = group as u32;
    let jobs = plan.pages / group;
    let dist = view::Distribution::select(schedule, jobs)?;
    let memory = session.arena.reserve(plan.bytes_per_bank)?;
    let d = plan.descriptor(memory.base);
    params[19] = plan.shape[0] as u32;
    params[20] = plan.shape[1] as u32;
    if params[22] == 3 {
        params[40..48].copy_from_slice(&d);
    } else {
        params[22] = 1;
        params[31..39].copy_from_slice(&d);
    }
    let elapsed = dist.run(
        session,
        CODE,
        params,
        jobs,
        Duration::from_secs(30 + (plan.pages / dist.workers / 100) as u64),
    )?;
    Ok((
        TypedTensor {
            session,
            memory,
            plan,
        },
        CastReport {
            plan,
            elapsed,
            tiles: dist.tiles,
            workers: dist.workers.min(jobs),
            max_concurrent_workers: dist.concurrent(jobs),
            launches: dist.launches(),
            bytes_written: plan.physical_bytes(),
        },
    ))
}
impl<'s> View<'_, 's> {
    pub fn cast(&self, dtype: DType) -> Result<TypedTensor<'s>> {
        self.cast_with(dtype, Storage::default(), Schedule::auto())
            .map(|r| r.0)
    }
    /// Encode the view on card and keep the resulting pages in GDDR6.
    pub fn cast_with(
        &self,
        dtype: DType,
        storage: Storage,
        schedule: Schedule,
    ) -> Result<(TypedTensor<'s>, CastReport)> {
        let session = self.tensor.session;
        let plan = StoragePlan::new(self.shape(), dtype, storage)?;
        let mut params = [0u32; 48];
        params[23..31].copy_from_slice(&self.descriptor(session)?);
        pack(session, plan, schedule, params)
    }
}
impl<'s> Tensor<'s> {
    pub fn dtype(&self) -> DType {
        DType::F64
    }
    pub fn cast(&self, dtype: DType) -> Result<TypedTensor<'s>> {
        self.view().cast(dtype)
    }
    pub fn cast_with(
        &self,
        dtype: DType,
        storage: Storage,
        schedule: Schedule,
    ) -> Result<(TypedTensor<'s>, CastReport)> {
        self.view().cast_with(dtype, storage, schedule)
    }
}
impl<'s> TypedTensor<'s> {
    pub fn shape(&self) -> [usize; 2] {
        self.plan.shape
    }
    pub fn dtype(&self) -> DType {
        self.plan.dtype
    }
    pub fn plan(&self) -> StoragePlan {
        self.plan
    }
    /// Make an independent copy of the allocation on the device, retaining
    /// its format, ordering, sharding, padding, and all replicas.
    pub fn copy(&self) -> Result<Self> {
        Ok(Self {
            session: self.session,
            plan: self.plan,
            memory: self.session.copy_lease(&self.memory)?,
        })
    }
    /// Copy the exact bytes, preserving BFP groups and signed zeros.
    pub fn relocate(&self, placement: Placement, schedule: Schedule) -> Result<(Self, CastReport)> {
        let dest = StoragePlan::new(
            self.shape(),
            self.dtype(),
            self.plan.storage.placement(placement),
        )?;
        let mut params = [0u32; 48];
        params[22] = 3;
        params[31..39].copy_from_slice(&self.plan.descriptor(self.memory.base));
        pack(self.session, dest, schedule, params)
    }
    /// Decode into a native f64 tensor on card without host matrix traffic.
    pub fn to_tensor_with(&self, schedule: Schedule) -> Result<(Tensor<'s>, ElementwiseReport)> {
        let mut params = [0u32; 40];
        params[31..39].copy_from_slice(&self.plan.descriptor(self.memory.base));
        view::launch_map(self.session, self.shape(), schedule, CODE, 2, params)
    }
    pub fn to_tensor(&self) -> Result<Tensor<'s>> {
        self.to_tensor_with(Schedule::auto()).map(|p| p.0)
    }
    pub fn cast(&self, dtype: DType) -> Result<Self> {
        let storage = Storage::new(self.plan.storage.order).placement(self.plan.storage.placement);
        self.convert(dtype, storage)
    }
    pub fn convert(&self, dtype: DType, storage: Storage) -> Result<Self> {
        StoragePlan::new(self.shape(), dtype, storage)?;
        if self.dtype() == dtype
            && self.plan.storage.order == storage.order
            && self.plan.storage.rounding == storage.rounding
        {
            return self
                .relocate(storage.placement, Schedule::auto())
                .map(|p| p.0);
        }
        self.to_tensor()?
            .cast_with(dtype, storage, Schedule::auto())
            .map(|p| p.0)
    }
    pub fn to_vec(&self) -> Result<Vec<f64>> {
        self.to_tensor()?.to_vec()
    }
    /// One copy of all physical pages in logical page order including tail
    /// padding and the 64-byte exponent prefix of each BFP page.
    pub fn packed_bytes(&self, replica: usize) -> Result<Vec<u8>> {
        if replica >= self.plan.storage.placement.copies() as usize {
            return Err(Error::other("invalid replica"));
        }
        let mut out = vec![0; self.plan.packed_bytes()];
        if self.session.download.get() != download::Policy::Windows {
            download::hint_pages(&mut out);
        }
        self.read_packed(replica, &mut out)?;
        Ok(out)
    }
    // The last page may include padding. Always download the whole page
    // but do not copy padding beyond an unpadded host output.
    fn read_packed(&self, replica: usize, out: &mut [u8]) -> Result<()> {
        let size = self.dtype().page_bytes() as usize;
        assert_eq!(out.len().div_ceil(size), self.plan.pages);
        if self.session.read_pages(
            self.plan.pages,
            size,
            |page| {
                let (bank, off) = self.plan.page_address(page, replica).unwrap();
                (bank, self.memory.base + off)
            },
            |page, block| {
                let start = page * size;
                let n = size.min(out.len() - start);
                out[start..start + n].copy_from_slice(&block[..n]);
            },
        )? {
            return Ok(());
        }
        let mut d = self.session.device.borrow_mut();
        for (page, buf) in out.chunks_mut(size).enumerate() {
            let (b, off) = self.plan.page_address(page, replica).unwrap();
            if buf.len() == size {
                d.load(b, self.memory.base + off, buf)?;
            } else {
                let mut tail = vec![0u8; size];
                d.load(b, self.memory.base + off, &mut tail)?;
                buf.copy_from_slice(&tail[..buf.len()]);
            }
        }
        Ok(())
    }
    pub fn sum(&self) -> Result<Tensor<'s>> {
        self.to_tensor()?.sum()
    }
    pub fn sum_dim(&self, axis: usize) -> Result<Tensor<'s>> {
        self.to_tensor()?.sum_dim(axis)
    }
    pub fn matmul(&self, b: &TypedTensor<'_>) -> Result<Tensor<'s>> {
        self.matmul_with(b, Mode::Guarded, Schedule::auto())
            .map(|p| p.0)
    }
    /// All decoded values are exactly representable in f64. Include both
    /// decoding operations in the elapsed time and the launch count.
    pub fn matmul_with(
        &self,
        b: &TypedTensor<'_>,
        mode: Mode,
        schedule: Schedule,
    ) -> Result<(Tensor<'s>, Report)> {
        let [m, k] = self.shape();
        let [kk, n] = b.shape();
        if !core::ptr::eq(self.session, b.session) || k != kk {
            return Err(Error::other(
                "typed matmul requires matching session and inner dimension",
            ));
        }
        MatmulPlan::inspect_layouts(
            [m, k, n],
            [
                view::output_layout(self.shape()),
                view::output_layout(b.shape()),
            ],
            mode,
            schedule,
        )?;
        let (a, l) = self.to_tensor_with(Schedule::auto())?;
        let first = self.session.device.borrow().interval().0;
        let (b, r) = b.to_tensor_with(Schedule::auto())?;
        let (out, mut report) = a.matmul_with(&b, mode, schedule)?;
        report.elapsed = self
            .session
            .device
            .borrow()
            .interval()
            .1
            .duration_since(first);
        report.materialize = [l.elapsed, r.elapsed];
        report.tflops = 2.0 * (m * k * n) as f64 / report.elapsed.as_secs_f64() / 1e12;
        Ok((out, report))
    }
}

mod sealed {
    pub trait Sealed {}
}
/// Native little-endian types with an exact, padding-free wire format.
pub trait Element: Copy + Default + sealed::Sealed {
    const DTYPE: DType;
    fn finite(self) -> bool;
}
macro_rules! element {
    ($t:ty,$d:ident,$finite:expr) => {
        impl sealed::Sealed for $t {}
        impl Element for $t {
            const DTYPE: DType = DType::$d;
            fn finite(self) -> bool {
                ($finite)(self)
            }
        }
    };
}
element!(f64, F64, f64::is_finite);
element!(f32, F32, f32::is_finite);
element!(i8, I8, |_| true);
element!(u8, U8, |_| true);
element!(i16, I16, |_| true);
element!(u16, U16, |_| true);
element!(i32, I32, |_| true);
element!(u32, U32, |_| true);
impl Session {
    /// Direct row-major upload. Interleave whole pages on the eight banks.
    pub fn from_typed<T: Element>(&self, shape: [usize; 2], data: &[T]) -> Result<TypedTensor<'_>> {
        let plan = StoragePlan::new(shape, T::DTYPE, Storage::new(Order::RowMajor))?;
        if data.len() != shape[0] * shape[1] || !finite_elements(data) {
            return Err(invalid());
        }
        let memory = self.arena.reserve(plan.bytes_per_bank)?;
        // Only sealed little-endian primitives with no padding implement Element.
        let raw = unsafe {
            core::slice::from_raw_parts(data.as_ptr().cast::<u8>(), core::mem::size_of_val(data))
        };
        let page_bytes = plan.dtype.page_bytes() as usize;
        self.device
            .borrow_mut()
            .store_interleaved(memory.base, raw, page_bytes)?;
        Ok(TypedTensor {
            session: self,
            memory,
            plan,
        })
    }
}
impl TypedTensor<'_> {
    /// Explicit host readback into the same native type, skipping padding.
    pub fn to_typed_vec<T: Element>(&self) -> Result<Vec<T>> {
        if self.dtype() != T::DTYPE {
            return Err(Error::other(
                "cast to the requested dtype before typed readback",
            ));
        }
        let [m, n] = self.shape();
        let mut result = vec![T::default(); m * n];
        if self.session.download.get() != download::Policy::Windows {
            download::hint_pages(&mut result);
        }
        let size = core::mem::size_of::<T>();
        // Every bit pattern is valid for a sealed Element. Copying from the
        // byte buffer does not require the source to be aligned as T.
        let raw = unsafe {
            core::slice::from_raw_parts_mut(result.as_mut_ptr().cast::<u8>(), m * n * size)
        };
        if self.plan.storage.order == Order::RowMajor {
            self.read_packed(0, raw)?;
        } else {
            let bytes = self.packed_bytes(0)?;
            for (i, p) in raw.chunks_mut(size).enumerate() {
                let (page, slot) = self.plan.location(i / n, i % n).unwrap();
                let off = (page * 1024 + slot) * size;
                p.copy_from_slice(&bytes[off..off + size]);
            }
        }
        Ok(result)
    }
}

impl Session {
    /// Copy typed tensors in one or more launches. Each result has its
    /// own storage with exactly the original bytes on every bank.
    pub fn copy_typed_many(&self, inputs: &[&TypedTensor<'_>]) -> Result<Vec<TypedTensor<'_>>> {
        let copies = self.copy_leases(inputs.iter().map(|t| &t.memory))?;
        Ok(copies
            .into_iter()
            .zip(inputs)
            .map(|(memory, t)| TypedTensor {
                session: self,
                plan: t.plan,
                memory,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plan_limits_and_padding() {
        let test = |shape, storage| StoragePlan::new(shape, DType::F64, storage);
        let tile = Storage::default();
        for shape in [[0, 1], [4_000_001, 1], [usize::MAX, 2], [65536, 65536]] {
            assert!(test(shape, tile).is_err());
        }
        for placement in [
            Placement::Interleaved { first: 8 },
            Placement::Sharded { first: 0, banks: 0 },
            Placement::Sharded { first: 0, banks: 9 },
            Placement::Sharded { first: 8, banks: 4 },
        ] {
            assert!(test([1, 1], tile.placement(placement)).is_err());
        }
        assert!(test([1, 1], tile.rounding(BfpRounding::Packer)).is_err());
        assert!(test([32768, 32768], tile.placement(Placement::Replicated)).is_err());
        let a = test([35, 17], tile).unwrap();
        assert_eq!(a.pages(), 2);
        assert_eq!(a.location(34, 16), Some((1, 256 + 32)));
        assert!(a.coordinates(1, 256 + 33).is_none());
        assert!(a.coordinates(1, 48).is_none());
        assert!(a.location(35, 0).is_none());
        assert!(a.page_address(2, 0).is_none());
        assert!(a.page_address(0, 1).is_none());
        // Largest linear page index including padding must still fit u32.
        let b = StoragePlan::new([65535, 65537], DType::U8, Storage::new(Order::RowMajor)).unwrap();
        assert_eq!(b.coordinates(b.pages() - 1, 1022), Some([65534, 65536]));
        assert!(b.coordinates(b.pages() - 1, 1023).is_none());
    }
    #[test]
    fn bank_allocations_do_not_alias() {
        for placement in [
            Placement::Interleaved { first: 7 },
            Placement::Sharded { first: 7, banks: 5 },
            Placement::Sharded { first: 0, banks: 1 },
            Placement::Replicated,
        ] {
            for dtype in DType::ALL {
                let p =
                    StoragePlan::new([257, 130], dtype, Storage::default().placement(placement))
                        .unwrap();
                let mut slots = vec![];
                for page in 0..p.pages() {
                    for replica in 0..placement.copies() as usize {
                        let (bank, start) = p.page_address(page, replica).unwrap();
                        assert!(
                            bank < 8 && start + dtype.page_bytes() as usize <= p.bytes_per_bank()
                        );
                        slots.push((bank, start));
                    }
                }
                slots.sort_unstable();
                assert!(slots.windows(2).all(|s| s[0].0 != s[1].0 || s[0].1+dtype.page_bytes() as usize <=s[1].1));
                assert_eq!(
                    slots.len() * dtype.page_bytes() as usize,
                    p.physical_bytes()
                );
            }
        }
    }
}
