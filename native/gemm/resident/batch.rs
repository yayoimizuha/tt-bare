//! Uniform batched GEMM. Reserve all destinations before choosing the
//! GEMM window, and share the scratch arena across synchronous launches.
use super::*;

#[derive(Debug)]
pub struct BatchReport {
    pub elapsed: Duration,
    pub tflops: f64,
    pub launches: usize,
    pub corrections: u64,
    /// Successful conversions skipped on the left and right respectively.
    pub reused: [usize; 2],
    /// Number of 128-row or 128-column panels retained in encoded form.
    pub reused_panels: [usize; 2],
    pub items: Vec<Report>,
}
pub struct PreparedBatch<'s> {
    plan: Prepared<'s>,
    outputs: Vec<Tensor<'s>>,
}
fn count(a: usize, b: usize) -> Result<usize> {
    if a == 0 || b == 0 || (a != b && a != 1 && b != 1) {
        return Err(Error::other(
            "nonempty batches must match or broadcast a singleton",
        ));
    }
    Ok(a.max(b))
}
fn validate(
    session: &Session,
    items: &[&Tensor<'_>],
    shape: [usize; 2],
    layout: Layout,
) -> Result<()> {
    for x in items {
        x.check_input(session, shape, layout)?;
    }
    Ok(())
}

impl Session {
    pub fn prepare_batched_matmul(
        &self,
        a: &[&Tensor<'_>],
        b: &[&Tensor<'_>],
        mode: Mode,
        schedule: Schedule,
    ) -> Result<PreparedBatch<'_>> {
        let batch = count(a.len(), b.len())?;
        schedule.check()?;
        let [m, k] = a[0].shape;
        let n = b[0].shape[1];
        validate(self, a, [m, k], a[0].layout)?;
        validate(self, b, [k, n], b[0].layout)?;
        let bytes = Layout::Output.required_per_bank([m, n])?;
        if batch > (LIMIT - START) / bytes {
            return Err(Error::other("batch output exceeds GDDR6 capacity"));
        }
        // The normal planner leaves room for a single result. Hold all
        // other outputs while planning so that a smaller window can win.
        let mut memory = Vec::with_capacity(batch);
        for _ in 1..batch {
            memory.push(self.arena.reserve(bytes)?);
        }
        let plan = self.prepare_matmul(a[0], b[0], mode, schedule)?;
        memory.push(self.arena.reserve(bytes)?);
        let outputs = memory
            .into_iter()
            .map(|lease| plan.initialize_output(lease))
            .collect::<Result<Vec<_>>>()?;
        Ok(PreparedBatch { plan, outputs })
    }
    /// Both slices must be nonempty. A singleton is shared across batches.
    pub fn batched_matmul(&self, a: &[&Tensor<'_>], b: &[&Tensor<'_>]) -> Result<Vec<Tensor<'_>>> {
        self.batched_matmul_with(a, b, Mode::Guarded, Schedule::auto())
            .map(|p| p.0)
    }
    pub fn batched_matmul_with(
        &self,
        a: &[&Tensor<'_>],
        b: &[&Tensor<'_>],
        mode: Mode,
        schedule: Schedule,
    ) -> Result<(Vec<Tensor<'_>>, BatchReport)> {
        let mut plan = self.prepare_batched_matmul(a, b, mode, schedule)?;
        let report = plan.run(a, b)?;
        Ok((plan.into_outputs(), report))
    }
}
impl<'s> PreparedBatch<'s> {
    /// The single GEMM plan used for every member of the batch.
    pub fn plan(&self) -> MatmulPlan {
        self.plan.plan()
    }
    pub fn outputs(&self) -> &[Tensor<'s>] {
        &self.outputs
    }
    pub fn into_outputs(self) -> Vec<Tensor<'s>> {
        self.outputs
    }
    /// The interval includes descriptor changes, all conversions and
    /// intervening launches. Reuse never crosses a call boundary.
    pub fn run(&mut self, a: &[&Tensor<'_>], b: &[&Tensor<'_>]) -> Result<BatchReport> {
        let batch = count(a.len(), b.len())?;
        if batch != self.outputs.len() {
            return Err(Error::other("batch size differs from prepared plan"));
        }
        let session = self.plan.session;
        let p = self.plan.plan();
        let [m, k, n] = p.shape;
        validate(session, a, [m, k], p.inputs[0])?;
        validate(session, b, [k, n], p.inputs[1])?;
        let mut items = Vec::with_capacity(batch);
        let mut first = None;
        let mut reused = [0; 2];
        let mut last = [0; 2];
        let mut elapsed = Duration::ZERO;
        for y in &mut self.outputs {
            y.valid = false;
        }
        for i in 0..batch {
            let (left, right) = (a[i % a.len()], b[i % b.len()]);
            let bases = [left.memory.base, right.memory.base];
            let same = core::array::from_fn(|side| bases[side] == last[side]);
            let reuse = core::array::from_fn(|side| p.repack_per_bank[side] != 0 && same[side]);
            let archive = items.last().map_or(Archive::default(), |r| {
                Archive::retained(&self.plan.buffers.plan, same, r)
            });
            // The original operands remain borrowed for this entire loop.
            // No overlay survives. If both encoded operands match, even
            // rebuilding the overlay can be skipped.
            let result =
                self.plan
                    .run_batch_item(left, right, &mut self.outputs[i], reuse, archive);
            let report = match result {
                Ok(r) => r,
                Err(e) => {
                    for y in &mut self.outputs {
                        y.valid = false;
                    }
                    return Err(e);
                }
            };
            let end = session.device.borrow().interval().1;
            let (first_end, first_duration) = *first.get_or_insert((end, report.elapsed));
            elapsed = first_duration + end.duration_since(first_end);
            for side in 0..2 {
                reused[side] += usize::from(
                    reuse[side]
                        || side == 1
                            && p.staged_right_per_bank > 0
                            && report.repack[side].is_zero(),
                );
            }
            last = bases;
            items.push(report);
        }
        Ok(BatchReport {
            elapsed,
            tflops: 2. * (m * k * n) as f64 * batch as f64 / elapsed.as_secs_f64() / 1e12,
            launches: items.iter().map(Report::total_launches).sum(),
            corrections: items.iter().map(|r| r.corrections).sum(),
            reused,
            reused_panels: core::array::from_fn(|i| items.iter().map(|r| r.reused_panels[i]).sum()),
            items,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broadcast_lengths() {
        for a in 0..9 {
            for b in 0..9 {
                match count(a, b) {
                    Ok(c) => {
                        assert!(c > 0 && [1, c].contains(&a) && [1, c].contains(&b));
                    }
                    Err(_) => assert!(a == 0 || b == 0 || (a != 1 && b != 1 && a != b)),
                }
            }
        }
    }
}

/// One launch per group of at most 256 small GEMMs. Accumulation uses
/// integer products and one final nearest-even rounding, as in Exact.
#[derive(Clone, Copy, Debug)]
pub struct ExactBatchReport {
    pub shape: [usize; 3],
    pub count: usize,
    pub launches: usize,
    pub elapsed: Duration,
    pub tflops: f64,
}

impl Session {
    /// Directly consume resident tensors. Best suited to small problems.
    /// No packed or encoded scratch is allocated. A singleton broadcasts.
    pub fn batched_exact(
        &self,
        a: &[&Tensor<'_>],
        b: &[&Tensor<'_>],
        schedule: Schedule,
    ) -> Result<(Vec<Tensor<'_>>, ExactBatchReport)> {
        let batch = count(a.len(), b.len())?;
        if schedule.strips.is_some() {
            return Err(Error::other("strip count is not supported by this kernel"));
        }
        if schedule.matrix_profile
            || schedule.max_scratch != usize::MAX
            || schedule.reuse_output.is_some()
            || schedule.reduction != Reduction::Auto
        {
            return Err(Error::other(
                "direct exact batch accepts tiles and NoC selection only",
            ));
        }
        let [m, k] = a[0].shape;
        let n = b[0].shape[1];
        if k > 32768 {
            return Err(Error::other("exact inner dimension exceeds 32768"));
        }
        validate(self, a, [m, k], a[0].layout)?;
        validate(self, b, [k, n], b[0].layout)?;
        let per = if n == 1 {
            m.div_ceil(128)
        } else {
            m * n.div_ceil(128)
        };
        let per_launch = (u32::MAX as usize / k.div_ceil(128) / per).min(256);
        if per_launch == 0 {
            return Err(Error::other("too many direct dot-product panels"));
        }
        let mut outputs = Vec::new();
        for _ in 0..batch {
            outputs.push(self.fresh([m, n])?);
        }
        let mut first = None;
        let mut elapsed = Duration::ZERO;
        let mut launches = 0;
        for (i, group) in outputs.chunks_mut(per_launch).enumerate() {
            let mut bases = Vec::with_capacity(group.len());
            for (j, y) in group.iter().enumerate() {
                let index = i * per_launch + j;
                bases.push([
                    a[index % a.len()].memory.base as u32,
                    b[index % b.len()].memory.base as u32,
                    y.memory.base as u32,
                ]);
            }
            let image = DirectGroup {
                shape: [m, k, n],
                inputs: [a[0].layout, b[0].layout],
                bases: &bases,
                jobs: per * bases.len(),
                schedule,
            };
            match bases.len() {
                1..=8 => image.run::<56>(self)?,
                9..=32 => image.run::<128>(self)?,
                _ => image.run::<800>(self)?,
            };
            let (start, end) = self.device.borrow().interval();
            elapsed = end.duration_since(*first.get_or_insert(start));
            launches += 1;
            for y in group {
                y.valid = true;
            }
        }
        let tflops = 2.0 * (m * k * n) as f64 * batch as f64 / elapsed.as_secs_f64() / 1e12;
        Ok((
            outputs,
            ExactBatchReport {
                shape: [m, k, n],
                count: batch,
                launches,
                elapsed,
                tflops,
            },
        ))
    }
}
struct DirectGroup<'t> {
    shape: [usize; 3],
    inputs: [Layout; 2],
    bases: &'t [[u32; 3]],
    jobs: usize,
    schedule: Schedule,
}
impl DirectGroup<'_> {
    fn run<const WORDS: usize>(&self, session: &Session) -> Result<()> {
        const IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/batch_dot.bin"));
        let [m, k, n] = self.shape;
        let tiles = Tiles::new(self.schedule.tiles.indices().take(self.jobs))?;
        let workers = tiles.indices().count();
        let mut args = vec![[0u32; WORDS]; TILES];
        for (rank, i) in tiles.indices().enumerate() {
            let row = &mut args[i];
            row[2] = i as u32;
            row[3] = self.jobs as u32;
            let noc = match self.schedule.noc {
                Network::Noc0 => 0,
                Network::Noc1 => 1,
                Network::Read1Write0 => 4,
                Network::Read0Write1 => 5,
                _ => rank % 2,
            };
            row[14..22].copy_from_slice(&[
                rank as u32,
                workers as u32,
                m as u32,
                k as u32,
                n as u32,
                self.inputs[0] as u32,
                self.inputs[1] as u32,
                noc as u32,
            ]);
            for (set, bases) in row[32..].as_chunks_mut::<3>().0.iter_mut().zip(self.bases) {
                set.copy_from_slice(bases);
            }
        }
        let timeout =
            Duration::from_secs(30 + (m * k * n / workers * self.bases.len() / 100_000) as u64);
        // All jobs write disjoint result rows. All five harts account for
        // identical job counts and the BRISC waits for every write ACK.
        unsafe {
            session
                .device
                .borrow_mut()
                .launch_on(tiles, IMAGE, 0xb000, &mut args, timeout)?;
        }
        for (rank, i) in tiles.indices().enumerate() {
            let expected = (self.jobs - rank).div_ceil(workers);
            if args[i][4..9].iter().any(|&x| x as usize != expected) {
                return Err(Error::other(alloc::format!(
                    "incomplete exact batch or nonfinite input at tile {i}"
                )));
            }
        }
        Ok(())
    }
}
