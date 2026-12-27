use super::*;
/// Short-lived X280 producer. No dedicated management core outside run().
pub struct Delegated<'a> {
    x: X280<'a>,
    hart: usize,
    cursor: &'a mut usize,
    count: usize,
    mode: WorkerMode,
}
impl Worker<'_> {
    /// Map this tile into large window 31 of an idle X280 cluster.
    ///
    /// # Safety
    /// Window 31 must be free, with no queued DMA or cached aliases.
    pub unsafe fn delegate(&mut self, hart: usize) -> Result<Delegated<'_>> {
        let mut x = self.card.resume_x280(hart)?;
        if hart >= 16 || x.pending() != 0 {
            return Err(Error::other("X280 producer unavailable"));
        }
        let ptr = unsafe {
            x.map_window(
                hart / 4,
                X280Window::Large(31),
                X280Target::Tensix(self.tile),
                0,
            )?
        };
        if ptr != 0x0be430000000 {
            return Err(Error::other("unexpected producer TLB mapping"));
        }
        x.load(hart / 4, dispatch())?;
        Ok(Delegated {
            x,
            hart,
            cursor: &mut self.cursor,
            count: self.count,
            mode: self.mode,
        })
    }
}
impl Delegated<'_> {
    /// Submit one X280 program for the next n jobs. Return elapsed CLINT
    /// ticks at 50 MHz, excluding the PCIe round trip.
    pub fn run(&mut self, n: usize, policy: Publication) -> Result<u64> {
        let end = range(*self.cursor, self.count, n, self.mode, policy)?;
        let arg = *self.cursor as u64
            | ((end as u64) << 16)
            | (u64::from(self.mode == WorkerMode::Direct) << 32)
            | (u64::from(policy == Publication::Batch) << 33);
        let result = unsafe { self.x.run(self.hart, dispatch(), arg)? };
        if result >> 32 != end as u64 {
            return Err(Error::other(format!(
                "X280 worker protocol error {result:#x}"
            )));
        }
        *self.cursor = end;
        Ok(result as u32 as u64)
    }
    pub fn code_bytes(&self) -> usize {
        dispatch().bytes().len()
    }
}
#[crate::x280]
fn dispatch(arg: u64) -> u64 {
    let base = 0x0be430000000usize;
    let head = base + 0xb100;
    let done = base + 0xb104;
    let reset = base + 0xffb121b0;
    let stop = 0x47800u32;
    let direct = arg & (1 << 32) != 0;
    let batch = arg & (1 << 33) != 0;
    let end = (arg >> 16) as u16 as u32;
    let mut seq = arg as u16 as u32;
    let read = |p: usize| unsafe { (p as *const u32).read_volatile() };
    let write = |p: usize, v: u32| unsafe { (p as *mut u32).write_volatile(v) };
    let fence = || unsafe { core::arch::asm!("fence iorw,iorw", options(nostack)) };
    let time = || unsafe { (0x0200bff8 as *const u64).read_volatile() };
    let t = time();
    if read(done) != seq {
        return 1;
    }
    if direct && read(reset) != stop {
        return 2;
    }
    while seq < end {
        let goal = if batch { end } else { seq + 1 };
        write(head, goal);
        fence();
        if direct {
            write(reset, 0);
            fence();
        }
        loop {
            let ack = read(done);
            if ack == goal {
                break;
            }
            if ack > goal {
                return 3;
            }
            if time().wrapping_sub(t) > 50_000_000 {
                return 4;
            }
        }
        fence();
        if direct {
            write(reset, stop);
            fence();
            if read(reset) != stop {
                return 5;
            }
        }
        seq = goal;
    }
    ((seq as u64) << 32) | time().wrapping_sub(t)
}
