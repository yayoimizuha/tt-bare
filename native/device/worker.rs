//! One producer, one BRISC consumer. Inputs, sequence numbers and results
//! remain in L1 for the lifetime of the queue, including across soft resets.
use super::*;
use alloc::{vec, vec::Vec};
const GO: usize = 0xb000;
const HEAD: usize = 0xb100;
const DONE: usize = 0xb104;
const READY: usize = 0xb108;
const INPUT: usize = 0xc000;
const OUTPUT: usize = 0xd000;
const LIMIT: usize = 1024;
#[derive(Clone, Copy)]
pub struct WorkerImage(&'static [u8]);
impl WorkerImage {
    /// # Safety
    /// The image must implement the protocol in macros/src/worker.rs.
    pub const unsafe fn from_bytes(code: &'static [u8]) -> Self {
        Self(code)
    }
    pub fn bytes(self) -> &'static [u8] {
        self.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerMode {
    Direct,
    Resident,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Publication {
    Individual,
    Batch,
}
pub struct Worker<'d> {
    card: &'d mut Device,
    tile: usize,
    mode: WorkerMode,
    cursor: usize,
    count: usize,
}
fn range(
    cursor: usize,
    count: usize,
    n: usize,
    mode: WorkerMode,
    policy: Publication,
) -> Result<usize> {
    if n == 0 || n > count.saturating_sub(cursor) {
        return Err(Error::other("worker queue exhausted or empty request"));
    }
    if policy == Publication::Batch && mode == WorkerMode::Direct && n > 1 {
        return Err(Error::other("direct mode requires individual publication"));
    }
    Ok(cursor + n)
}
impl Device {
    /// Stage an independent worker on one tile. Inputs are copied once.
    /// Resident mode releases the tile before returning. Direct mode
    /// releases and stops the tile for every job, reusing the staged code.
    ///
    /// # Safety
    /// The trusted job may access the entire card. It must not conflict
    /// with other code, the queue at 0xb000..0xf000 or the host's mappings.
    pub unsafe fn worker(
        &mut self,
        id: usize,
        image: WorkerImage,
        mode: WorkerMode,
        inputs: &[u32],
    ) -> Result<Worker<'_>> {
        let tiles = Tiles::new([id])?;
        let n = inputs.len();
        if n == 0 || n > LIMIT || image.0.len() > GO {
            return Err(Error::other(
                "expected 1 to 1024 jobs and code ending below 0xb000",
            ));
        }
        let xy = tile(id);
        let mut args = vec![[0u32; 14]; TILES];
        args[id][2] = id as u32;
        self.stage(tiles, image.0, GO, &args)?;
        self.put(xy, HEAD, &[0; 12])?;
        self.put(xy, INPUT, bytes(inputs))?;
        self.put(xy, OUTPUT, &vec![0; 8 * n])?;
        self.traffic.arguments += 12 + 12 * n;
        self.checked_l1(xy, GO, 1)?;
        self.running = Some(tiles);
        let w = Worker {
            card: self,
            tile: id,
            mode,
            cursor: 0,
            count: n,
        };
        if mode == WorkerMode::Resident {
            w.card
                .write(xy, RESET, 0)
                .and_then(|_| w.card.worker_wait(xy, READY, 1))
                .map_err(|e| w.card.transport_failure(e))?;
        }
        Ok(w)
    }
    fn checked_l1(&mut self, xy: Coord, addr: usize, v: u32) -> Result<()> {
        self.write(xy, addr, v)?;
        if self.read(xy, addr)? != v {
            return Err(Error::other("worker register readback mismatch"));
        }
        Ok(())
    }
    fn worker_wait(&mut self, xy: Coord, addr: usize, goal: u32) -> Result<()> {
        let start = Instant::now();
        loop {
            let got = self.read(xy, addr)?;
            if got == goal {
                return Ok(());
            }
            if got > goal || start.elapsed() > Duration::from_secs(2) {
                self.failed = true;
                return Err(Error::other(format!(
                    "worker expected {goal}, saw {got} at {addr:#x}"
                )));
            }
        }
    }
}
impl Worker<'_> {
    pub fn completed(&self) -> usize {
        self.cursor
    }
    pub fn run(&mut self, n: usize, policy: Publication) -> Result<()> {
        self.card.healthy()?;
        let end = range(self.cursor, self.count, n, self.mode, policy)?;
        self.publish(end, policy)
            .map_err(|e| self.card.transport_failure(e))
    }
    fn publish(&mut self, end: usize, policy: Publication) -> Result<()> {
        let xy = tile(self.tile);
        let direct = self.mode == WorkerMode::Direct;
        while self.cursor < end {
            let goal = if policy == Publication::Batch {
                end
            } else {
                self.cursor + 1
            };
            self.card.write(xy, HEAD, goal as u32)?;
            if direct {
                self.card.write(xy, RESET, 0)?;
            }
            self.card.worker_wait(xy, DONE, goal as u32)?;
            if direct {
                self.card.checked_l1(xy, RESET, STOP)?;
            }
            self.cursor = goal;
        }
        Ok(())
    }
    /// Read already completed results and verify every sequence number.
    pub fn results(&mut self) -> Result<Vec<u32>> {
        self.card.healthy()?;
        let mut pairs = vec![0u32; self.cursor * 2];
        self.card
            .burst(tile(self.tile), OUTPUT, &mut pairs)
            .map_err(|e| self.card.transport_failure(e))?;
        self.card.traffic.download += pairs.len() * 4;
        let mut values = Vec::with_capacity(self.cursor);
        for (i, &[seq, value]) in pairs.as_chunks::<2>().0.iter().enumerate() {
            if seq != i as u32 + 1 {
                return Err(self
                    .card
                    .transport_failure(Error::other("worker sequence mismatch")));
            }
            values.push(value);
        }
        Ok(values)
    }
    /// Stop the worker and check that its soft reset was asserted.
    pub fn finish(self) -> Result<()> {
        let xy = tile(self.tile);
        self.card.stop()?;
        if self.card.read(xy, RESET)? != STOP {
            self.card.failed = true;
            return Err(Error::other("Tensix soft reset not acknowledged"));
        }
        Ok(())
    }
}
impl Drop for Worker<'_> {
    fn drop(&mut self) {
        if self.card.running.is_some() && self.card.stop().is_err() {
            self.card.failed = true;
        }
    }
}

#[cfg(feature = "x280")]
mod delegate;
pub(crate) mod graph;
#[cfg(feature = "x280")]
pub use delegate::Delegated;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_bounds() {
        assert_eq!(
            range(2, 12, 10, WorkerMode::Resident, Publication::Batch).unwrap(),
            12
        );
        for n in [0, 11, usize::MAX] {
            assert!(range(2, 12, n, WorkerMode::Resident, Publication::Batch).is_err());
        }
        assert!(range(0, 32, 2, WorkerMode::Direct, Publication::Batch).is_err());
    }
}
