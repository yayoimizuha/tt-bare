//! A checked host index list is compiled to a resident table. Scatter
//! inverts the map before uploading, so workers never share an output line.
use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexOp {
    Gather,
    Scatter,
}

#[derive(Debug, Clone, Copy)]
pub struct IndexPlan {
    pub op: IndexOp,
    pub axis: usize,
    pub per_element: bool,
    pub source: [usize; 2],
    pub output: [usize; 2],
    pub bytes_per_bank: usize,
    pub upload_bytes: usize,
}
pub struct PreparedIndex<'s> {
    session: &'s Session,
    plan: IndexPlan,
    table: Lease<'s>,
}
struct Map {
    plan: IndexPlan,
    entries: Vec<u64>,
    block: usize,
}
fn slot([r, c]: [usize; 2], shape: [usize; 2]) -> usize {
    if shape.contains(&1) {
        r + c
    } else {
        (r / 128 * shape[1].div_ceil(128) + c / 128) * 16384 + r % 128 * 128 + c % 128
    }
}
impl Map {
    fn new(
        op: IndexOp,
        shape: [usize; 2],
        axis: usize,
        per_cell: Option<[usize; 2]>,
        indices: &[usize],
    ) -> Result<Self> {
        if axis > 1 || indices.is_empty() {
            return Err(Error::other("expected axis 0 or 1 and nonempty indices"));
        }
        let mut selected = shape;
        if let Some(s) = per_cell {
            if s[axis ^ 1] != shape[axis ^ 1] || s[0].checked_mul(s[1]) != Some(indices.len()) {
                return Err(Error::other(
                    "index array does not match the unreduced dimension",
                ));
            }
            selected = s;
        } else {
            selected[axis] = indices.len();
        }
        for dims in [shape, selected] {
            if dims.iter().any(|&n| !(1..=4_000_000).contains(&n)) {
                return Err(invalid());
            }
        }
        let (source, output) = match op {
            IndexOp::Gather => (shape, selected),
            IndexOp::Scatter => (selected, shape),
        };
        let layout = if output.contains(&1) {
            Layout::Vector
        } else {
            Layout::Tiled
        };
        layout.required_per_bank(output)?;
        let storage = if per_cell.is_some() {
            output
        } else {
            [1, output[axis]]
        };
        let block = if storage.contains(&1) { 128 } else { 16384 };
        let blocks = storage[0].div_ceil(128) * storage[1].div_ceil(128);
        let bytes_per_bank = (blocks.div_ceil(8) * block * 4).next_multiple_of(1024);
        // A u32 position fits because the padded output is limited to
        // less than four billion f64 elements by the eight bank leases.
        if blocks * block > u32::MAX as usize {
            return Err(invalid());
        }
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(indices.len())
            .map_err(|_| Error::other("index list too large"))?;
        for (i, &index) in indices.iter().enumerate() {
            if index >= shape[axis] {
                return Err(Error::other(alloc::format!(
                    "index {index} at offset {i} exceeds dimension {}",
                    shape[axis]
                )));
            }
            let (dest, source_index) = if per_cell.is_some() {
                let mut pos = [i / selected[1], i % selected[1]];
                let j = if op == IndexOp::Scatter {
                    core::mem::replace(&mut pos[axis], index)
                } else {
                    index
                };
                (slot(pos, storage), j)
            } else if op == IndexOp::Scatter {
                (index, i)
            } else {
                (i, index)
            };
            entries.push(((dest as u64) << 32) | source_index as u64);
        }
        entries.sort_unstable();
        if op == IndexOp::Scatter && entries.windows(2).any(|v| v[0] >> 32 == v[1] >> 32) {
            return Err(Error::other("scatter destinations must be unique"));
        }
        Ok(Self {
            block,
            entries,
            plan: IndexPlan {
                op,
                axis,
                per_element: per_cell.is_some(),
                source,
                output,
                bytes_per_bank,
                upload_bytes: blocks * block * 4,
            },
        })
    }
    fn upload(self, session: &Session) -> Result<PreparedIndex<'_>> {
        let table = session.arena.reserve(self.plan.bytes_per_bank)?;
        let mut d = session.device.borrow_mut();
        let mut values = vec![u32::MAX; self.block];
        let mut entries = self.entries.into_iter().peekable();
        for i in 0..self.plan.upload_bytes / (4 * self.block) {
            values.fill(u32::MAX);
            let end = (i + 1) * self.block;
            while let Some(v) = entries.next_if(|&v| ((v >> 32) as usize) < end) {
                values[(v >> 32) as usize % self.block] = v as u32;
            }
            d.store(i % 8, table.base + i / 8 * self.block * 4, &values)?;
        }
        debug_assert!(entries.next().is_none());
        Ok(PreparedIndex {
            session,
            plan: self.plan,
            table,
        })
    }
}

impl Session {
    /// One index per row or column. Repeated reads are allowed.
    pub fn prepare_gather(
        &self,
        shape: [usize; 2],
        axis: usize,
        indices: &[usize],
    ) -> Result<PreparedIndex<'_>> {
        Map::new(IndexOp::Gather, shape, axis, None, indices)?.upload(self)
    }
    /// One destination per source row or column. Duplicates are rejected.
    pub fn prepare_scatter(
        &self,
        shape: [usize; 2],
        axis: usize,
        indices: &[usize],
    ) -> Result<PreparedIndex<'_>> {
        Map::new(IndexOp::Scatter, shape, axis, None, indices)?.upload(self)
    }
    /// The flattened row-major list contains one index per selected element.
    pub fn prepare_index_elements(
        &self,
        op: IndexOp,
        shape: [usize; 2],
        axis: usize,
        index_shape: [usize; 2],
        indices: &[usize],
    ) -> Result<PreparedIndex<'_>> {
        Map::new(op, shape, axis, Some(index_shape), indices)?.upload(self)
    }
}
impl<'s> PreparedIndex<'s> {
    pub fn plan(&self) -> IndexPlan {
        self.plan
    }
    pub fn gather(&self, x: &Tensor<'_>) -> Result<Tensor<'s>> {
        self.run(x.view(), None, Schedule::auto()).map(|p| p.0)
    }
    pub fn scatter(&self, base: &Tensor<'_>, updates: &Tensor<'_>) -> Result<Tensor<'s>> {
        self.run(updates.view(), Some(base.view()), Schedule::auto())
            .map(|p| p.0)
    }
    /// A gather takes only the source. A scatter takes updates as source
    /// and preserves unselected elements from base. Returns a fresh tensor.
    pub fn run(
        &self,
        x: View<'_, '_>,
        base: Option<View<'_, '_>>,
        schedule: Schedule,
    ) -> Result<(Tensor<'s>, ElementwiseReport)> {
        const CODE: Kernel = session_kernel!("indexing");
        let p = self.plan;
        if x.shape() != p.source
            || base.map(|v| v.shape()) != (p.op == IndexOp::Scatter).then_some(p.output)
        {
            return Err(Error::other(
                "incorrect source or base tensor for index operation",
            ));
        }
        let mut params = [0u32; 43];
        params[23..31].copy_from_slice(&x.descriptor(self.session)?);
        if let Some(old) = base {
            params[31..39].copy_from_slice(&old.descriptor(self.session)?);
        }
        params[39..43].copy_from_slice(&[
            self.table.base as u32,
            p.per_element as u32,
            p.source[p.axis] as u32,
            base.is_some() as u32,
        ]);
        view::launch_map(
            self.session,
            p.output,
            schedule,
            CODE,
            p.axis as u32,
            params,
        )
    }
}

impl<'s> View<'_, 's> {
    /// Select complete rows (0) or columns (1). The order may repeat.
    pub fn gather(&self, axis: usize, indices: &[usize]) -> Result<Tensor<'s>> {
        self.descriptor(self.tensor.session)?;
        self.tensor
            .session
            .prepare_gather(self.shape(), axis, indices)?
            .run(*self, None, Schedule::auto())
            .map(|p| p.0)
    }
    pub fn gather_elements(
        &self,
        axis: usize,
        index_shape: [usize; 2],
        indices: &[usize],
    ) -> Result<Tensor<'s>> {
        self.descriptor(self.tensor.session)?;
        self.tensor
            .session
            .prepare_index_elements(IndexOp::Gather, self.shape(), axis, index_shape, indices)?
            .run(*self, None, Schedule::auto())
            .map(|p| p.0)
    }
    pub fn scatter<'u>(
        &self,
        axis: usize,
        indices: &[usize],
        updates: impl Into<View<'u, 's>>,
    ) -> Result<Tensor<'s>>
    where
        's: 'u,
    {
        self.scatter_impl(axis, indices, updates.into(), false)
    }
    pub fn scatter_elements<'u>(
        &self,
        axis: usize,
        indices: &[usize],
        updates: impl Into<View<'u, 's>>,
    ) -> Result<Tensor<'s>>
    where
        's: 'u,
    {
        self.scatter_impl(axis, indices, updates.into(), true)
    }
    fn scatter_impl(
        &self,
        axis: usize,
        indices: &[usize],
        updates: View<'_, 's>,
        per_element: bool,
    ) -> Result<Tensor<'s>> {
        let session = self.tensor.session;
        self.descriptor(session)?;
        updates.descriptor(session)?;
        let map = Map::new(
            IndexOp::Scatter,
            self.shape(),
            axis,
            per_element.then_some(updates.shape()),
            indices,
        )?;
        if updates.shape() != map.plan.source {
            return Err(Error::other("incorrect update dimensions"));
        }
        map.upload(session)?
            .run(updates, Some(*self), Schedule::auto())
            .map(|p| p.0)
    }
}
impl<'s> Tensor<'s> {
    pub fn gather(&self, axis: usize, indices: &[usize]) -> Result<Self> {
        self.view().gather(axis, indices)
    }
    pub fn gather_elements(
        &self,
        axis: usize,
        index_shape: [usize; 2],
        indices: &[usize],
    ) -> Result<Self> {
        self.view().gather_elements(axis, index_shape, indices)
    }
    pub fn scatter<'u>(
        &self,
        axis: usize,
        indices: &[usize],
        updates: impl Into<View<'u, 's>>,
    ) -> Result<Self>
    where
        's: 'u,
    {
        self.view().scatter(axis, indices, updates)
    }
    pub fn scatter_elements<'u>(
        &self,
        axis: usize,
        indices: &[usize],
        updates: impl Into<View<'u, 's>>,
    ) -> Result<Self>
    where
        's: 'u,
    {
        self.view().scatter_elements(axis, indices, updates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_maps() {
        let new = |op, axis, cells, indices: &[usize]| Map::new(op, [3, 4], axis, cells, indices);
        use IndexOp::{Gather, Scatter};
        assert!(new(Gather, 2, None, &[1]).is_err());
        assert!(new(Scatter, 1, None, &[]).is_err());
        assert!(new(Gather, 0, None, &[3]).is_err());
        assert!(new(Scatter, 1, Some([2, 1]), &[1, 2]).is_err());
        assert!(new(Gather, 0, Some([usize::MAX, 4]), &[0]).is_err());
        assert!(new(Scatter, 0, None, &[1, 1]).is_err());
        assert!(new(Gather, 0, None, &[1, 1]).is_ok());
        assert!(new(Scatter, 1, Some([3, 2]), &[3, 0, 2, 2, 0, 3]).is_err());
        let m = new(Scatter, 1, Some([3, 2]), &[3, 0, 2, 1, 0, 3]).unwrap();
        assert_eq!(m.plan.source, [3, 2]);
        assert_eq!(m.plan.output, [3, 4]);
        assert_eq!(
            m.entries,
            [
                1,
                3 << 32,
                (129 << 32) | 1,
                130 << 32,
                256 << 32,
                (259 << 32) | 1
            ]
        );
    }
}
