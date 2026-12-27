//! Bounded command queues sharing one timeline counter per resident BRISC.
use super::*;
use core::sync::atomic::{AtomicU64, Ordering};
mod protocol {
    include!("../../../device/queue.rs");
}
use protocol::{Op, Port};

static NEXT: AtomicU64 = AtomicU64::new(1);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Controller {
    Host,
    #[cfg(feature = "x280")]
    X280(usize),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandQueue {
    graph: u64,
    id: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    graph: u64,
    index: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobInput {
    Literal(u32),
    Result(Event),
}
impl From<u32> for JobInput {
    fn from(v: u32) -> Self {
        Self::Literal(v)
    }
}
impl From<Event> for JobInput {
    fn from(v: Event) -> Self {
        Self::Result(v)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    FixedPoint,
    Equal(u32),
    Masked { mask: u32, value: u32 },
}
struct Consumer {
    tile: usize,
    image: WorkerImage,
    slots: usize,
    waits: Vec<Event>,
}
pub struct CommandGraph {
    id: u64,
    queues: Vec<Consumer>,
    program: Vec<Op>,
}
impl Default for CommandGraph {
    fn default() -> Self {
        Self::new()
    }
}
impl CommandGraph {
    pub fn new() -> Self {
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |x| x.checked_add(1))
            .expect("command graph IDs exhausted");
        Self {
            id,
            queues: Vec::new(),
            program: Vec::new(),
        }
    }
    /// Each queue requires a separate BRISC. A graph can be run repeatedly.
    pub fn queue(&mut self, tile: usize, image: WorkerImage) -> Result<CommandQueue> {
        if tile >= TILES
            || self.queues.len() >= protocol::QUEUES
            || self.queues.iter().any(|q| q.tile == tile)
        {
            return Err(Error::other("choose up to 32 distinct Tensix tiles"));
        }
        let q = CommandQueue {
            graph: self.id,
            id: self.queues.len(),
        };
        self.queues.push(Consumer {
            tile,
            image,
            slots: 0,
            waits: Vec::new(),
        });
        Ok(q)
    }
    fn index(&self, q: CommandQueue) -> Result<usize> {
        if q.graph != self.id || q.id >= self.queues.len() {
            return Err(Error::other("queue belongs to another graph"));
        }
        Ok(q.id)
    }
    fn check(&self, e: Event) -> Result<()> {
        if e.graph != self.id
            || e.index >= self.program.len()
            || self.program[e.index][0] == protocol::WAIT
        {
            return Err(Error::other("invalid event or cross-graph dependency"));
        }
        Ok(())
    }
    /// Before publishing the next command to this queue, wait for the
    /// producer's timeline semaphore to reach this event's final sequence.
    pub fn wait_for(&mut self, q: CommandQueue, event: Event) -> Result<()> {
        let i = self.index(q)?;
        self.check(event)?;
        let waits = &mut self.queues[i].waits;
        if !waits.contains(&event) {
            waits.push(event);
        }
        Ok(())
    }
    /// Passing an event as input creates a data dependency without
    /// transferring that result through the host when X280 is in charge.
    pub fn submit(&mut self, q: CommandQueue, input: impl Into<JobInput>) -> Result<Event> {
        self.push(q, input.into(), 1, None)
    }
    /// Run exactly `count` steps on one queue using the previous result as
    /// the next input. Occupies one instruction and `count` result slots.
    /// The returned event names the last step. No convergence test is made.
    pub fn repeat(
        &mut self,
        q: CommandQueue,
        seed: impl Into<JobInput>,
        count: usize,
    ) -> Result<Event> {
        self.push(q, seed.into(), count, None)
    }
    /// Feed each result back as the next input. The last value remains
    /// available even when the budget is exhausted before convergence.
    pub fn repeat_until(
        &mut self,
        q: CommandQueue,
        seed: impl Into<JobInput>,
        limit: usize,
        cond: Until,
    ) -> Result<Event> {
        self.push(q, seed.into(), limit, Some(cond))
    }
    fn push(
        &mut self,
        q: CommandQueue,
        input: JobInput,
        limit: usize,
        cond: Option<Until>,
    ) -> Result<Event> {
        let i = self.index(q)?;
        let (src, immediate) = match input {
            JobInput::Literal(v) => (protocol::LITERAL, v),
            JobInput::Result(e) => {
                self.check(e)?;
                (e.index as u32, 0)
            }
        };
        let (op, target, mask) = match cond {
            None if limit == 1 => (protocol::SUBMIT, 0, 0),
            None => (protocol::REPEAT, 0, 0),
            Some(Until::FixedPoint) => (protocol::FIXED, 0, 0),
            Some(Until::Equal(v)) => (protocol::BITS, v, u32::MAX),
            Some(Until::Masked { mask, value }) if value & !mask == 0 => {
                (protocol::BITS, value, mask)
            }
            _ => return Err(Error::other("masked target has bits outside its mask")),
        };
        let c = &mut self.queues[i];
        if limit == 0
            || limit > LIMIT - c.slots
            || self.program.len() + c.waits.len() >= protocol::MAX_OPS
        {
            return Err(Error::other(
                "exceeded graph budget of 1024 commands or 1024 results per queue",
            ));
        }
        for w in c.waits.drain(..) {
            self.program.push([
                protocol::WAIT,
                i as u32,
                w.index as u32,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ]);
        }
        c.slots += limit;
        let event = Event {
            graph: self.id,
            index: self.program.len(),
        };
        self.program.push([
            op,
            i as u32,
            src,
            immediate,
            limit as u32,
            target,
            mask,
            0,
            0,
            0,
        ]);
        Ok(event)
    }
    pub fn command_count(&self) -> usize {
        self.program.len()
    }
    pub fn program_bytes(&self) -> usize {
        core::mem::size_of_val(self.program.as_slice())
    }
    pub fn reserved_jobs(&self) -> usize {
        self.queues.iter().map(|q| q.slots).sum()
    }
    fn validate(&self) -> Result<Tiles> {
        if self.program.is_empty()
            || self
                .queues
                .iter()
                .any(|c| !c.waits.is_empty() || c.slots == 0)
        {
            return Err(Error::other(
                "empty queue or a wait with no consuming command",
            ));
        }
        Tiles::new(self.queues.iter().map(|c| c.tile))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct GraphTiming {
    pub prepare: Duration,
    pub run: Duration,
    pub collect: Duration,
    pub stop: Duration,
    pub controller_ticks: Option<u32>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Completion {
    pub value: u32,
    pub sequence: usize,
    pub iterations: usize,
    pub converged: Option<bool>,
}
pub struct GraphRun {
    id: u64,
    program: Vec<Op>,
    results: Vec<Vec<u32>>,
    pub timing: GraphTiming,
}
impl GraphRun {
    pub fn result(&self, event: Event) -> Result<Completion> {
        if self.id != event.graph || event.index >= self.program.len() {
            return Err(Error::other("event unavailable in this execution"));
        }
        let op = self.program[event.index];
        let seq = op[8] as usize;
        Ok(Completion {
            value: self.results[op[1] as usize][seq - 1],
            iterations: seq - op[7] as usize + 1,
            sequence: seq,
            converged: matches!(op[0], protocol::FIXED | protocol::BITS).then_some(op[9] != 0),
        })
    }
    pub fn values(&self, q: CommandQueue) -> Result<&[u32]> {
        if self.id != q.graph || q.id >= self.results.len() {
            return Err(Error::other("queue unavailable in this execution"));
        }
        Ok(&self.results[q.id])
    }
}

struct Host<'a> {
    card: &'a mut Device,
    g: &'a CommandGraph,
    start: Instant,
    error: Option<Error>,
}
impl Port for Host<'_> {
    fn read(&mut self, q: usize, a: u32) -> core::result::Result<u32, u32> {
        self.card
            .read(tile(self.g.queues[q].tile), a as usize)
            .map_err(|e| {
                self.error = Some(e);
                10
            })
    }
    fn write(&mut self, q: usize, a: u32, v: u32) -> core::result::Result<(), u32> {
        self.card
            .write(tile(self.g.queues[q].tile), a as usize, v)
            .map_err(|e| {
                self.error = Some(e);
                11
            })
    }
    fn expired(&self) -> bool {
        self.start.elapsed() > Duration::from_secs(2)
    }
    fn fence(&mut self) {
        unsafe { _mm_mfence() }
    }
}
fn fault(code: u32) -> Error {
    Error::other(format!(
        "queue {} controller status {}",
        code >> 8,
        code & 255
    ))
}

impl Device {
    /// Share the same graph between the host and a device-side producer.
    /// All queue slots are freshly initialized, including sequence numbers.
    ///
    /// # Safety
    /// The caller trusts every worker to obey the mailbox protocol, access
    /// only owned addresses, synchronize conflicting operations and finish
    /// all NoC writes before returning. The X280 controller additionally
    /// requires exclusive use of its cluster's LIM data and small windows
    /// 0 through queue_count - 1, with no dirty aliases or outstanding DMA.
    pub unsafe fn run_graph(
        &mut self,
        g: &CommandGraph,
        controller: Controller,
    ) -> Result<GraphRun> {
        let tiles = g.validate()?;
        self.healthy()?;
        #[cfg(feature = "x280")]
        if matches!(controller, Controller::X280(h) if h>=16) {
            return Err(Error::other("invalid X280 controller"));
        }
        let start = Instant::now();
        #[cfg(feature = "x280")]
        if let Controller::X280(h) = controller {
            let x = self.resume_x280(h)?;
            if x.pending() != 0 || !x.harts().any(|v| v == h) {
                return Err(Error::other("selected controller hart is unavailable"));
            }
        }
        let mut args = vec![[0u32; 16]; TILES];
        for c in &g.queues {
            args[c.tile][2] = c.tile as u32;
            let xy = tile(c.tile);
            self.stage(Tiles::new([c.tile])?, c.image.0, GO, &args)?;
            self.put(xy, HEAD, &[0; 12])?;
            self.put(xy, OUTPUT, &vec![0; c.slots * 8])?;
            self.traffic.arguments += 12 + c.slots * 8;
            self.checked_l1(xy, GO, 1)?;
        }
        self.running = Some(tiles);
        let mut result = self
            .execute_graph(g, controller, start)
            .map_err(|e| self.transport_failure(e));
        if self.running.is_none() {
            return result;
        }
        let stop = Instant::now();
        self.failed = true;
        self.stop()?;
        for t in tiles.indices() {
            if self.read(tile(t), RESET)? != STOP {
                return Err(Error::other("queue reset failed"));
            }
        }
        self.failed = result.is_err();
        if let Ok(r) = &mut result {
            r.timing.stop = stop.elapsed();
        }
        result
    }
    fn execute_graph(
        &mut self,
        g: &CommandGraph,
        controller: Controller,
        start: Instant,
    ) -> Result<GraphRun> {
        for c in &g.queues {
            self.write(tile(c.tile), RESET, 0)?;
        }
        for c in &g.queues {
            self.worker_wait(tile(c.tile), READY, 1)?;
        }
        let mut code = g.program.clone();
        let mut timing = GraphTiming::default();
        match controller {
            Controller::Host => {
                timing.prepare = start.elapsed();
                let mut bus = Host {
                    card: self,
                    g,
                    start: Instant::now(),
                    error: None,
                };
                if let Err(status) = protocol::execute(&mut bus, g.queues.len(), &mut code) {
                    return Err(bus.error.unwrap_or_else(|| fault(status)));
                }
                timing.run = bus.start.elapsed();
            }
            #[cfg(feature = "x280")]
            Controller::X280(h) => unsafe {
                self.control_graph(g, &mut code, h, start, &mut timing)?
            },
        }
        let check = Instant::now();
        let mut expected = [0; protocol::QUEUES];
        for (now, original) in code.iter().zip(&g.program) {
            if now[..7] != original[..7] {
                return Err(Error::other("controller changed graph instructions"));
            }
            if now[0] == protocol::WAIT {
                continue;
            }
            let pos = &mut expected[now[1] as usize];
            if now[7] != *pos + 1
                || now[8] < now[7]
                || now[8] > *pos + now[4]
                || now[9] > 1
                || (now[9] == 0 && now[8] != *pos + now[4])
                || (matches!(now[0], protocol::SUBMIT | protocol::REPEAT) && now[9] != 0)
            {
                return Err(Error::other("missing jobs or invalid iteration count"));
            }
            *pos = now[8];
        }
        let mut results = Vec::with_capacity(g.queues.len());
        for (c, n) in g.queues.iter().zip(expected) {
            let xy = tile(c.tile);
            if self.read(xy, HEAD)? != n || self.read(xy, DONE)? != n {
                return Err(Error::other("queue not drained"));
            }
            let mut pairs = vec![0u32; 2 * c.slots];
            self.burst(xy, OUTPUT, &mut pairs)?;
            self.traffic.download += pairs.len() * 4;
            let mut values = Vec::with_capacity(n as usize);
            for (i, &[seq, value]) in pairs.as_chunks::<2>().0.iter().enumerate() {
                if i < n as usize {
                    if seq != i as u32 + 1 {
                        return Err(Error::other("queue sequence mismatch"));
                    }
                    values.push(value);
                } else if seq != 0 || value != 0 {
                    return Err(Error::other("unexpected job after convergence"));
                }
            }
            results.push(values);
        }
        timing.collect += check.elapsed();
        Ok(GraphRun {
            id: g.id,
            program: code,
            results,
            timing,
        })
    }
}

#[cfg(feature = "x280")]
impl Device {
    unsafe fn control_graph(
        &mut self,
        g: &CommandGraph,
        code: &mut [Op],
        h: usize,
        start: Instant,
        timing: &mut GraphTiming,
    ) -> Result<()> {
        let mut x = self.resume_x280(h)?;
        let cluster = h / 4;
        for (i, q) in g.queues.iter().enumerate() {
            let address = unsafe {
                x.map_window(
                    cluster,
                    X280Window::Small(i as u8),
                    X280Target::Tensix(q.tile),
                    0,
                )?
            };
            if address != 0x000430000000 + ((i as u64) << 21) {
                return Err(Error::other("invalid queue window"));
            }
        }
        let kernel = dispatch_graph();
        x.load(cluster, kernel)?;
        let data = unsafe {
            core::slice::from_raw_parts_mut(
                code.as_mut_ptr().cast::<u8>(),
                core::mem::size_of_val(code),
            )
        };
        x.write_data(cluster, 0, data)?;
        let arg = (g.queues.len() as u64) << 32 | g.program.len() as u64;
        timing.prepare = start.elapsed();
        let run = Instant::now();
        let status = unsafe { x.run(h, kernel, arg)? };
        timing.run = run.elapsed();
        if status >> 32 != 0 {
            return Err(fault((status >> 32) as u32));
        }
        timing.controller_ticks = Some(status as u32);
        let collect = Instant::now();
        x.read_data(cluster, 0, data)?;
        timing.collect += collect.elapsed();
        Ok(())
    }
}

#[cfg(feature = "x280")]
#[crate::x280(scalar)]
fn dispatch_graph(arg: u64) -> u64 {
    use tt::queue::{self, Port};
    let n = arg as u32 as usize;
    if n == 0 || n > queue::MAX_OPS {
        return 5 << 32;
    }
    fn address(q: usize, addr: u32) -> usize {
        0x000430000000 + (q << 21) + addr as usize
    }
    fn ticks() -> u64 {
        unsafe { (0x0200bff8 as *const u64).read_volatile() }
    }
    struct Remote(u64);
    impl Port for Remote {
        fn read(&mut self, q: usize, addr: u32) -> Result<u32, u32> {
            Ok(unsafe { (address(q, addr) as *const u32).read_volatile() })
        }
        fn write(&mut self, q: usize, addr: u32, v: u32) -> Result<(), u32> {
            unsafe {
                (address(q, addr) as *mut u32).write_volatile(v);
            }
            Ok(())
        }
        fn fence(&mut self) {
            unsafe {
                core::arch::asm!("fence iorw,iorw", options(nostack));
            }
        }
        fn expired(&self) -> bool {
            ticks().wrapping_sub(self.0) > 100_000_000
        }
    }
    let program = unsafe { core::slice::from_raw_parts_mut(0x08010000 as *mut queue::Op, n) };
    let mut bus = Remote(ticks());
    let status = queue::execute(&mut bus, (arg >> 32) as usize, program);
    bus.fence();
    ((status.err().unwrap_or(0) as u64) << 32) | ticks().wrapping_sub(bus.0).min(u32::MAX as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dummy() -> WorkerImage {
        WorkerImage(&[])
    }
    #[test]
    fn graph_handles_and_budgets() {
        let mut g = CommandGraph::new();
        let mut other = CommandGraph::new();
        assert!(g.validate().is_err());
        let a = g.queue(119, dummy()).unwrap();
        assert!(g.queue(119, dummy()).is_err());
        assert!(g.queue(120, dummy()).is_err());
        let b = other.queue(119, dummy()).unwrap();
        let j = g.submit(a, 0u32).unwrap();
        assert!(other.wait_for(b, j).is_err());
        assert!(other.submit(b, j).is_err());
        assert!(g.submit(b, 42).is_err());
        assert!(g.repeat_until(a, j, 1024, Until::FixedPoint).is_err());
        assert!(g.repeat_until(a, j, 0, Until::FixedPoint).is_err());
        assert!(
            g.repeat_until(a, j, 3, Until::Masked { value: 2, mask: 1 })
                .is_err()
        );
        g.wait_for(a, j).unwrap();
        assert!(g.validate().is_err());
        g.repeat_until(a, j, 1023, Until::FixedPoint).unwrap();
        assert!(g.validate().is_ok());
        assert!(g.submit(a, 1).is_err());
        let mut g = CommandGraph::new();
        for i in 0..32 {
            g.queue(i, dummy()).unwrap();
        }
        assert!(g.queue(32, dummy()).is_err());
    }
    #[test]
    fn counted_feedback_has_one_command() {
        let mut g = CommandGraph::new();
        let a = g.queue(0, dummy()).unwrap();
        let b = g.queue(1, dummy()).unwrap();
        assert!(g.repeat(a, 0, 0).is_err());
        assert!(g.repeat(a, 0, 1025).is_err());
        let first = g.submit(b, 9).unwrap();
        g.wait_for(a, first).unwrap();
        let last = g.repeat(a, first, 1024).unwrap();
        assert_eq!(g.command_count(), 3);
        assert_eq!(g.reserved_jobs(), 1025);
        assert_eq!(g.program[last.index][0], protocol::REPEAT);
        assert!(g.repeat(a, last, 1).is_err());
        g.submit(b, last).unwrap();
        assert!(g.validate().is_ok());
    }
    #[test]
    fn stale_or_missing_completion() {
        struct Bad(u32);
        impl Port for Bad {
            fn read(&mut self, _: usize, _: u32) -> core::result::Result<u32, u32> {
                Ok(self.0)
            }
            fn write(&mut self, _: usize, _: u32, _: u32) -> core::result::Result<(), u32> {
                Ok(())
            }
            fn fence(&mut self) {}
            fn expired(&self) -> bool {
                self.0 == 0
            }
        }
        let mut g = CommandGraph::new();
        let q = g.queue(0, dummy()).unwrap();
        g.submit(q, 1).unwrap();
        for (observed, err) in [(2, 2), (0, 3)] {
            assert_eq!(
                protocol::execute(&mut Bad(observed), 1, &mut g.program.clone()),
                Err(err)
            );
        }
        let mut invalid = g.program.clone();
        invalid[0][2] = 0;
        assert_eq!(protocol::execute(&mut Bad(1), 1, &mut invalid), Err(8));
    }
}
