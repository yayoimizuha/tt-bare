use super::*;
use alloc::vec;

const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/monitor.bin"));
const SLEEP: usize = LIM + 0x1100;
const TRAPS: usize = LIM + 0x1200;
const STACK: usize = LIM + 0x2000;
const IMAGE: usize = LIM + 0x8000;
const DATA: usize = LIM + 0x10000;
const RNMI: usize = VECTOR + 0x414;
const MSIP: usize = 0x02000000;
const SENTINEL: u8 = 0xa5;
const IDLE: u32 = 1;
const READY: u32 = 2;
const RUNNING: u32 = 3;
const DONE: u32 = 4;
const FAULT: u32 = 5;
const INTERRUPTED: u32 = 6;
const RESUME: u32 = 7;
const FATAL: u32 = 8;
const _: () = assert!(CODE.len() <= 0x800 && !CODE.is_empty());

/// Loaded once at cold boot. Cache ways can only increase until a reset.
/// A cluster has four harts. Bit i enables harts 4*i through 4*i+3.
#[derive(Debug, Clone, Copy)]
pub struct X280Config {
    pub clusters: u8,
    pub cache_ways: [u8; 4],
    pub wfi: bool,
}
impl Default for X280Config {
    fn default() -> Self {
        Self {
            clusters: 1,
            cache_ways: [1; 4],
            wfi: false,
        }
    }
}
impl X280Config {
    fn validate(&self, s: &X280Status) -> Result<()> {
        if self.clusters == 0 || self.clusters & !s.enabled != 0 {
            return Err(Error::other("invalid X280 cluster set"));
        }
        if s.running != 0 {
            return Err(Error::other("X280 already released, try attach_x280"));
        }
        if self.clusters & !s.primed != 0 {
            return Err(Error::other(
                "LIM ECC missing, prime then warm reset before boot",
            ));
        }
        for (i, &w) in self.cache_ways.iter().enumerate() {
            if self.clusters & (1 << i) != 0 && (!(1..=15).contains(&w) || w < s.cache_ways[i]) {
                return Err(Error::other(
                    "L3 partition would shrink the cache or remove the monitor's LIM",
                ));
            }
        }
        Ok(())
    }
}
/// A trusted RV64GC or X280 function, linked for 0x08008000.
#[derive(Clone, Copy)]
pub struct X280Job(&'static [u8]);
impl X280Job {
    /// # Safety
    /// Image must be self-contained, follow extern "C" fn(u64) -> u64
    /// and fit the monitor job and per-hart stack regions.
    pub const unsafe fn from_bytes(bytes: &'static [u8]) -> Self {
        Self(bytes)
    }
    pub const fn bytes(self) -> &'static [u8] {
        self.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X280Ticket {
    pub hart: usize,
    pub generation: u64,
    pub sequence: u64,
}
#[derive(Debug, Clone, Copy)]
pub struct X280Trap {
    pub cause: u64,
    pub pc: u64,
    pub value: u64,
}
// Only retained after a clean detach on this descriptor. A new file
// descriptor always checks every monitor byte, vector and mailbox.
pub(in crate::device) struct Idle {
    tensor: Option<(X280Job, u8)>,
    clusters: u8,
    sleep: u8,
    generation: [u64; 16],
    sequence: [u64; 16],
}
/// Exclusive access to resident X280 monitors. Dropping this handle leaves
/// idle monitors intact. Reconnect with Device::attach_x280.
pub struct X280<'a> {
    pub(super) card: &'a mut Device,
    clusters: u8,
    sleep: u8,
    generation: [u64; 16],
    sequence: [u64; 16],
    loaded: [Option<X280Job>; 4],
    tensor: Option<(X280Job, u8)>,
    pending: u16,
    verified: bool,
}

// A read can straddle the store of completed and the publication of DONE.
// IDLE may contain an unpublished, partially written next request.
fn reconnect([state, abi, g, seq, _, _, _, done]: [u64; 8]) -> Result<(u64, bool)> {
    if abi == ABI && g != 0 && state <= u32::MAX as u64 {
        let next = done.checked_add(1) == Some(seq);
        match state as u32 {
            IDLE => return Ok((done, false)),
            DONE if seq != 0 && done == seq => return Ok((seq, true)),
            READY | RUNNING | INTERRUPTED if seq != 0 && (next || done == seq) => {
                return Ok((seq, true));
            }
            FAULT if next => return Ok((seq, true)),
            _ => (),
        }
    }
    Err(Error::other(
        "invalid X280 mailbox state, ABI, generation or sequence",
    ))
}

fn outstanding(pending: u16, expected: X280Ticket, ticket: X280Ticket) -> bool {
    ticket.hart < 16 && pending & (1 << ticket.hart) != 0 && expected == ticket
}

fn check_completion(mail: [u64; 8], ticket: X280Ticket) -> Result<u64> {
    if mail[0] != DONE as u64
        || mail[2] != ticket.generation
        || reconnect(mail)? != (ticket.sequence, true)
    {
        return Err(Error::other(
            "X280 completion sequence or generation mismatch",
        ));
    }
    Ok(mail[6])
}

fn check_recovery(state: u32, rnmi: u32, bit: u32) -> Result<()> {
    if rnmi & !bit != 0 || !matches!(state, READY | RUNNING | FAULT | INTERRUPTED) {
        return Err(Error::other(
            "unrelated RNMI or job no longer interruptible",
        ));
    }
    Ok(())
}

fn next_sequence(pending: u16, h: usize, seq: u64) -> Result<u64> {
    if h >= 16 || pending & (1 << h) != 0 {
        return Err(Error::other("X280 hart busy or unavailable"));
    }
    seq.checked_add(1)
        .ok_or_else(|| Error::other("X280 sequence exhausted"))
}

fn can_resume(drained: bool, cause: u64) -> bool {
    drained && cause == ((1 << 63) | 2)
}

fn slot(h: usize) -> usize {
    MAIL + (h % 4) * 64
}
fn generation() -> u64 {
    (Instant::now().0.as_nanos() as u64).max(1)
}

impl Device {
    fn write_pair(&mut self, xy: Coord, addr: usize, v: u64) -> Result<()> {
        self.write(xy, addr, v as u32)?;
        self.write(xy, addr + 4, (v >> 32) as u32)
    }
    fn vector(&mut self, xy: Coord, addr: usize, pc: usize) -> Result<()> {
        self.write_pair(xy, addr, pc as u64)?;
        if self.pair(xy, addr)? != pc as u64 {
            return Err(Error::other("X280 vector readback mismatch"));
        }
        Ok(())
    }
    fn verify_monitor(&mut self, xy: Coord) -> Result<()> {
        let mut actual = [0u8; CODE.len().next_multiple_of(4)];
        self.burst(xy, LIM, &mut actual)?;
        if &actual[..CODE.len()] != CODE {
            return Err(Error::other(format!("unrecognized X280 monitor at {xy:?}")));
        }
        for h in 0..4 {
            for (addr, pc) in [
                (VECTOR + 8 * h, LIM),
                (RNMI + 4 + 16 * h, LIM + 4),
                (RNMI + 12 + 16 * h, LIM + 8),
            ] {
                if self.pair(xy, addr)? != pc as u64 {
                    return Err(Error::other("foreign X280 reset or RNMI vector"));
                }
            }
        }
        Ok(())
    }
    fn install_monitor(&mut self, xy: Coord, wfi: bool, gen_id: u64) -> Result<()> {
        let mut image = vec![0u8; CODE.len().next_multiple_of(4)];
        image[..CODE.len()].copy_from_slice(CODE);
        self.put(xy, LIM, &image)?;
        self.put(xy, STACK, &vec![SENTINEL; 4 * 4096])?;
        self.put(xy, MAIL, &[0; 1024])?;
        self.checked_write(xy, SLEEP, u32::from(wfi))?;
        if self.read(xy, RNMI)? & 15 != 0 {
            return Err(Error::other("RNMI pending before boot"));
        }
        for h in 0..4 {
            self.write_pair(xy, slot(h) + 16, gen_id)?;
            if self.pair(xy, slot(h) + 16)? != gen_id {
                return Err(Error::other("generation readback mismatch"));
            }
            self.vector(xy, VECTOR + 8 * h, LIM)?;
            self.vector(xy, RNMI + 4 + 16 * h, LIM + 4)?;
            self.vector(xy, RNMI + 12 + 16 * h, LIM + 8)?;
        }
        self.verify_monitor(xy)
    }
    fn trap_info(&mut self, h: usize) -> Result<X280Trap> {
        let xy = CLUSTERS[h / 4];
        let p = TRAPS + (h % 4) * 64;
        Ok(X280Trap {
            cause: self.pair(xy, p)?,
            pc: self.pair(xy, p + 8)?,
            value: self.pair(xy, p + 16)?,
        })
    }
    fn wait_boot(&mut self, h: usize, gen_id: u64) -> Result<()> {
        let xy = CLUSTERS[h / 4];
        let start = Instant::now();
        loop {
            let state = self.read(xy, slot(h))?;
            if state == IDLE
                && self.pair(xy, slot(h) + 8)? == ABI
                && self.pair(xy, slot(h) + 16)? == gen_id
                && self.pair(xy, slot(h) + 56)? == 0
            {
                return Ok(());
            }
            if !matches!(state, 0 | RESUME) || start.elapsed() > Duration::from_secs(2) {
                let trap = self.trap_info(h)?;
                return Err(Error::other(format!(
                    "X280 hart {h} boot state {state:#x} {trap:x?}"
                )));
            }
        }
    }
    /// Install the embedded monitor and release all selected clusters together.
    /// Does not reset the card or replace a running image.
    ///
    /// # Safety
    /// The caller must own the entire card including all X280 clusters,
    /// suspend monitoring tools and ensure setup cannot be interrupted.
    pub unsafe fn boot_x280(&mut self, config: X280Config) -> Result<X280<'_>> {
        let s = self.x280_status()?;
        config.validate(&s)?;
        self.cold(s, |d| {
            let gen_id = generation();
            for (i, xy) in CLUSTERS.into_iter().enumerate() {
                if config.clusters & (1 << i) == 0 {
                    continue;
                }
                if config.cache_ways[i] != s.cache_ways[i] {
                    d.ways(xy, config.cache_ways[i])?;
                }
                d.install_monitor(xy, config.wfi, gen_id)?;
            }
            let r = d.read(ARC, RELEASE)?;
            if r & 0xf0 != 0 {
                return Err(Error::other("X280 released during boot"));
            }
            d.checked_write(ARC, RELEASE, r | (config.clusters as u32) << 4)?;
            for h in 0..16 {
                if config.clusters & (1 << (h / 4)) != 0 {
                    d.wait_boot(h, gen_id)?;
                }
            }
            Ok(())
        })?;
        self.attach_x280()
    }
    // One producer on an exclusively held device. Recheck the selected
    // hart's idle state, ABI, generation and sequence before every reuse.
    pub(in crate::device) fn resume_x280(&mut self, h: usize) -> Result<X280<'_>> {
        self.healthy()?;
        let Some(state) = self.idle.take() else {
            return self.attach_x280();
        };
        if h >= 16 || state.clusters & (1 << (h / 4)) == 0 {
            return Err(Error::other("producer hart unavailable"));
        }
        let mut mail = [0u64; 8];
        self.burst(CLUSTERS[h / 4], slot(h), &mut mail)?;
        if self.read(CLUSTERS[h / 4], QUARANTINE)? != 0
            || mail[0] != IDLE as u64
            || mail[1] != ABI
            || mail[2] != state.generation[h]
            || mail[7] != state.sequence[h]
        {
            self.x280_busy = true;
            return Err(Error::other("stale X280 producer state, reattach required"));
        }
        Ok(X280 {
            card: self,
            clusters: state.clusters,
            sleep: state.sleep,
            generation: state.generation,
            sequence: state.sequence,
            loaded: [None; 4],
            tensor: None,
            pending: 0,
            verified: true,
        })
    }
    /// Reuse the eight fixed GDDR windows only while this card handle
    /// retains the same tensor image. A raw attach or other producer
    /// discards this state. Every selected mailbox is checked again.
    pub(crate) fn tensor_monitors(&mut self, mask: u16, job: X280Job) -> Result<(X280<'_>, bool)> {
        if mask == 0 {
            return Err(Error::other("empty X280 hart mask"));
        }
        let first = mask.trailing_zeros() as usize;
        let trusted = self.idle.as_ref().and_then(|state| state.tensor);
        let mut x = self.resume_x280(first)?;
        if x.pending() != 0 {
            return Err(Error::other("outstanding X280 jobs"));
        }
        let mut selected = 0u8;
        for h in 0..16 {
            if mask & (1 << h) == 0 {
                continue;
            }
            let xy = x.coord(h)?;
            selected |= 1 << (h / 4);
            if h == first {
                continue;
            }
            let mut mail = [0u64; 8];
            x.card.burst(xy, slot(h), &mut mail)?;
            if x.card.read(xy, QUARANTINE)? != 0
                || mail[0] != IDLE as u64
                || mail[1] != ABI
                || mail[2] != x.generation[h]
                || mail[7] != x.sequence[h]
            {
                x.card.x280_busy = true;
                x.verified = false;
                return Err(Error::other("stale X280 tensor mailbox, reattach required"));
            }
        }
        let ready = match trusted {
            Some((old, bits)) if core::ptr::eq(old.0, job.0) => bits,
            _ => 0,
        };
        for cluster in 0..4 {
            let bit = 1 << cluster;
            if selected & bit == 0 {
                continue;
            }
            if ready & bit != 0 {
                x.loaded[cluster] = Some(job);
                continue;
            }
            for bank in 0..8 {
                // An idle cluster is exclusively owned and no cached
                // alias is carried across invocations of a tensor job.
                let addr = unsafe {
                    x.map_window(
                        cluster,
                        X280Window::Large(bank as u8),
                        X280Target::Gddr(bank),
                        0,
                    )?
                };
                if addr != 0x080430000000 + ((bank as u64) << 37) {
                    return Err(Error::other("unexpected X280 GDDR window"));
                }
            }
            x.load(cluster, job)?;
        }
        x.tensor = Some((job, selected | ready));
        Ok((x, selected & !ready == 0))
    }

    /// Recognize an existing monitor by checking code, vectors, ABI, state
    /// and sequence. A pending job is retained for explicit collection.
    pub fn attach_x280(&mut self) -> Result<X280<'_>> {
        self.idle = None;
        let s = self.x280_status()?;
        if s.running != 0 {
            self.x280_busy = true;
        }
        if s.running == 0 || s.running & !s.primed != 0 {
            return Err(Error::other("no compatible resident X280 monitor"));
        }
        let mut x = X280 {
            card: self,
            clusters: s.running,
            sleep: 0,
            generation: [0; 16],
            sequence: [0; 16],
            loaded: [None; 4],
            tensor: None,
            pending: 0,
            verified: false,
        };
        for (i, xy) in CLUSTERS.into_iter().enumerate() {
            if s.running & (1 << i) == 0 {
                continue;
            }
            x.card.verify_monitor(xy)?;
            if x.card.read(xy, QUARANTINE)? != 0 {
                return Err(Error::other("X280 writes unverified, reset required"));
            }
            match x.card.read(xy, SLEEP)? {
                0 => (),
                1 => x.sleep |= 1 << i,
                _ => return Err(Error::other("invalid X280 sleep mode")),
            }
            for h in (4 * i)..(4 * i + 4) {
                let p = slot(h);
                let mut mailbox = [0u64; 8];
                x.card.burst(xy, p, &mut mailbox)?;
                let (sequence, pending) = reconnect(mailbox)?;
                x.generation[h] = mailbox[2];
                x.sequence[h] = sequence;
                if pending {
                    x.pending |= 1 << h;
                }
            }
        }
        x.card.x280_busy = false;
        x.verified = true;
        Ok(x)
    }
}

impl X280<'_> {
    pub const fn monitor_bytes() -> usize {
        CODE.len()
    }
    pub fn clusters(&self) -> u8 {
        self.clusters
    }
    pub fn wfi_clusters(&self) -> u8 {
        self.sleep
    }
    pub fn harts(&self) -> impl Iterator<Item = usize> + use<> {
        let mask = self.clusters;
        (0..16).filter(move |h| mask & (1 << (h / 4)) != 0)
    }
    pub(super) fn coord(&self, h: usize) -> Result<Coord> {
        self.card.healthy()?;
        if h >= 16 || self.clusters & (1 << (h / 4)) == 0 {
            return Err(Error::other("X280 hart unavailable"));
        }
        Ok(CLUSTERS[h / 4])
    }
    pub fn telemetry(&mut self) -> Result<Telemetry> {
        self.card.telemetry()
    }
    pub fn ticket(&self, h: usize) -> Result<X280Ticket> {
        self.coord(h)?;
        Ok(X280Ticket {
            hart: h,
            generation: self.generation[h],
            sequence: self.sequence[h],
        })
    }
    pub fn pending(&self) -> u16 {
        self.pending
    }
    pub fn stack_watermark(&mut self, h: usize) -> Result<usize> {
        let xy = self.coord(h)?;
        if self.pending & (1 << h) != 0 {
            return Err(Error::other("stack in use"));
        }
        for offset in (0..4096).step_by(4) {
            if self.card.read(xy, STACK + (h % 4) * 4096 + offset)?
                != u32::from_le_bytes([SENTINEL; 4])
            {
                return Ok(4096 - offset);
            }
        }
        Ok(0)
    }
}

impl X280<'_> {
    pub(super) fn idle_cluster(&self, i: usize) -> Result<Coord> {
        if i >= 4 {
            return Err(Error::other("invalid X280 cluster index"));
        }
        let xy = self.coord(i * 4)?;
        if self.pending & (15 << (4 * i)) != 0 {
            return Err(Error::other("X280 cluster has an outstanding job"));
        }
        Ok(xy)
    }
    /// Upload at most 32 KiB of code. An idle cluster is required even
    /// when only one hart will execute the replacement.
    pub fn load(&mut self, i: usize, job: X280Job) -> Result<()> {
        let xy = self.idle_cluster(i)?;
        if job.0.is_empty() || job.0.len() > DATA - IMAGE || !job.0.len().is_multiple_of(4) {
            return Err(Error::other("invalid X280 job image"));
        }
        self.loaded[i] = None;
        self.card.put(xy, IMAGE, job.0)?;
        self.loaded[i] = Some(job);
        Ok(())
    }
    /// Base address of a 64 KiB uncached, per-cluster data area in LIM.
    pub const DATA: u64 = DATA as u64;
    pub fn write_data(&mut self, i: usize, off: usize, bytes: &[u8]) -> Result<()> {
        let xy = self.idle_cluster(i)?;
        let p = data_addr(off, bytes.len())?;
        self.card.put(xy, p, bytes)
    }
    pub fn read_data(&mut self, i: usize, off: usize, bytes: &mut [u8]) -> Result<()> {
        let xy = self.idle_cluster(i)?;
        let p = data_addr(off, bytes.len())?;
        self.card.burst(xy, p, bytes)
    }
    /// Internal access for a prevalidated, disjoint Tensix job while this
    /// guard retains all outstanding tickets. Never open a second monitor
    /// or touch the guard's windows or LIM through this reference.
    pub(crate) fn concurrent_tensix(&mut self) -> &mut Device {
        self.card
    }

    /// Publish one request. Same-image jobs may run concurrently on
    /// distinct harts. A replaced image is synchronized with fence.i.
    ///
    /// # Safety
    /// Code must be trusted and use only the caller's device regions.
    /// Arguments, stack bounds, DMA lifetimes, inter-hart synchronization
    /// and the absence of conflicting accesses are the caller's responsibility.
    pub unsafe fn submit(&mut self, h: usize, job: X280Job, arg: u64) -> Result<X280Ticket> {
        let xy = self.coord(h)?;
        let i = h / 4;
        let seq = next_sequence(self.pending, h, self.sequence[h])?;
        let p = slot(h);
        let mut mail = [0u64; 8];
        self.card.burst(xy, p, &mut mail)?;
        if self.card.read(xy, QUARANTINE)? != 0
            || mail[0] != IDLE as u64
            || mail[1] != ABI
            || mail[2] != self.generation[h]
            || mail[7] != self.sequence[h]
        {
            self.verified = false;
            self.card.x280_busy = true;
            return Err(Error::other("stale X280 mailbox before submission"));
        }
        if !self.loaded[i].is_some_and(|j| core::ptr::eq(j.0, job.0)) {
            self.load(i, job)?;
        }
        self.card.write_pair(xy, p + 24, seq)?;
        self.card.write_pair(xy, p + 32, IMAGE as u64)?;
        self.card.write_pair(xy, p + 40, arg)?;
        // Flush posted writes before publishing the low word of state.
        if self.card.read(xy, p)? != IDLE {
            self.verified = false;
            self.card.x280_busy = true;
            return Err(Error::other("X280 hart no longer idle"));
        }
        self.sequence[h] = seq;
        self.pending |= 1 << h;
        self.card.write(xy, p, READY)?;
        if self.sleep & (1 << i) != 0 {
            let _ = self.card.read(xy, p)?;
            self.card.write(xy, MSIP + 4 * (h % 4), 1)?;
        }
        self.ticket(h)
    }
    /// Retain ownership on timeout or fault so a late completion cannot be
    /// mistaken for the next job. An already collected ticket is invalid.
    pub fn wait(&mut self, ticket: X280Ticket, timeout: Duration) -> Result<u64> {
        self.wait_inner(ticket, timeout, false)
    }
    pub(super) fn wait_inner(
        &mut self,
        ticket: X280Ticket,
        timeout: Duration,
        copy: bool,
    ) -> Result<u64> {
        let h = ticket.hart;
        let xy = self.coord(h)?;
        if !outstanding(self.pending, self.ticket(h)?, ticket) {
            return Err(Error::other("stale X280 ticket"));
        }
        let p = slot(h);
        let start = Instant::now();
        loop {
            let state = self.card.read(xy, p)?;
            match state {
                DONE => {
                    let mut mailbox = [0u64; 8];
                    self.card.burst(xy, p, &mut mailbox)?;
                    let result = check_completion(mailbox, ticket)?;
                    // Keep DONE published through quarantine, including if
                    // the host disconnects before the marker is confirmed.
                    if copy && dma::requires_reset(result) {
                        self.card.failed = true;
                        self.card.checked_write(xy, QUARANTINE, 1)?;
                        return Err(Error::other(format!(
                            "X280 copy completion {result:#x}, reset required"
                        )));
                    }
                    self.card.checked_write(xy, p, IDLE)?;
                    self.pending &= !(1 << h);
                    return Ok(result);
                }
                READY | RUNNING => {
                    if start.elapsed() >= timeout {
                        return Err(Error::other(format!(
                            "X280 timeout at hart {h} state {state}"
                        )));
                    }
                }
                FAULT | INTERRUPTED | FATAL => {
                    let trap = self.card.trap_info(h)?;
                    return Err(Error::other(format!(
                        "X280 hart {h} state {state}, trap {trap:x?}"
                    )));
                }
                _ => {
                    return Err(Error::other(format!(
                        "X280 hart {h} unexpected state {state:x}"
                    )));
                }
            }
        }
    }
    /// # Safety
    /// The requirements of submit apply through completion.
    pub unsafe fn run(&mut self, h: usize, job: X280Job, arg: u64) -> Result<u64> {
        let ticket = unsafe { self.submit(h, job, arg)? };
        self.wait(ticket, Duration::from_secs(3))
    }
    /// Interrupt a stalled job. Restart the monitor only if the caller can
    /// establish quiescence. Unknown outstanding stores require an ASIC reset.
    ///
    /// # Safety
    /// Set writes_drained only for local jobs without outstanding DMA, NoC
    /// or cached writes, or after independent verification of their completion.
    pub unsafe fn recover(&mut self, h: usize, writes_drained: bool) -> Result<X280Trap> {
        let xy = self.coord(h)?;
        if self.pending & (1 << h) == 0 {
            return Err(Error::other("no X280 request to interrupt"));
        }
        let bit = 1 << (h % 4);
        let p = slot(h);
        let state = self.card.read(xy, p)?;
        let r = self.card.read(xy, RNMI)?;
        check_recovery(state, r, bit)?;
        if self.card.pair(xy, p + 16)? != self.generation[h]
            || self.card.pair(xy, p + 24)? != self.sequence[h]
        {
            return Err(Error::other("stale RNMI request"));
        }
        if state != INTERRUPTED {
            self.card.write(xy, RNMI, bit)?;
            let start = Instant::now();
            while self.card.read(xy, p)? != INTERRUPTED {
                if start.elapsed() > Duration::from_secs(1) {
                    self.card.failed = true;
                    self.card.checked_write(xy, QUARANTINE, 1)?;
                    self.card.write(xy, RNMI, 0)?;
                    return Err(Error::other("RNMI timed out, reset required"));
                }
            }
        }
        self.card.checked_write(xy, RNMI, 0)?;
        let trap = self.card.trap_info(h)?;
        if !can_resume(writes_drained, trap.cause) {
            self.card.failed = true;
            self.card.checked_write(xy, QUARANTINE, 1)?;
            return Err(Error::other(format!(
                "X280 interrupted at {trap:x?}, writes or cause unverified, reset required"
            )));
        }
        let g = generation().max(self.generation[h].saturating_add(1));
        if g == self.generation[h] {
            return Err(Error::other("generation exhausted"));
        }
        self.card.write_pair(xy, p + 16, g)?;
        self.card.write_pair(xy, p + 24, 0)?;
        if self.card.pair(xy, p + 16)? != g
            || self.card.pair(xy, p + 24)? != 0
            || self.card.pair(xy, p)? != INTERRUPTED as u64
        {
            return Err(Error::other("generation readback mismatch"));
        }
        self.card.write(xy, p, RESUME)?;
        self.card.wait_boot(h, g)?;
        self.generation[h] = g;
        self.sequence[h] = 0;
        self.pending &= !(1 << h);
        Ok(trap)
    }
}
impl Drop for X280<'_> {
    fn drop(&mut self) {
        if self.pending != 0 {
            self.card.x280_busy = true;
        } else if self.verified && !self.card.failed {
            self.card.idle = Some(Idle {
                tensor: self.tensor,
                clusters: self.clusters,
                sleep: self.sleep,
                generation: self.generation,
                sequence: self.sequence,
            });
        }
    }
}
fn data_addr(offset: usize, len: usize) -> Result<usize> {
    if (offset | len) & 3 != 0 || offset > 65536 || len > 65536 - offset {
        return Err(Error::other("X280 data outside LIM or not word aligned"));
    }
    Ok(DATA + offset)
}

/// Per-hart L2 prefetch settings. A snapshot can be restored after a trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct X280Prefetch([u32; 2]);
impl X280Prefetch {
    pub const RECOMMENDED: Self = Self([0x15811, 0x38c84e]);
    pub const OFF: Self = Self([0, 0]);
    pub const fn registers(self) -> [u32; 2] {
        self.0
    }
}
impl X280<'_> {
    pub fn prefetch(&mut self, h: usize) -> Result<X280Prefetch> {
        let xy = self.coord(h)?;
        let addr = 0x02030000 + (h % 4) * 0x2000;
        let basic = self.card.read(xy, addr)?;
        let user = self.card.read(xy, addr + 4)?;
        if basic == u32::MAX || user == u32::MAX {
            return Err(Error::other("L2 prefetcher unavailable"));
        }
        Ok(X280Prefetch([basic, user]))
    }
    pub fn set_prefetch(&mut self, h: usize, config: X280Prefetch) -> Result<()> {
        let xy = self.coord(h)?;
        if self.pending & (1 << h) != 0 {
            return Err(Error::other("cannot reconfigure a running hart"));
        }
        let addr = 0x02030000 + (h % 4) * 0x2000;
        self.card.checked_write(xy, addr, config.0[0])?;
        self.card.checked_write(xy, addr + 4, config.0[1])
    }
}
/// Post-interrupt diagnostics. Never grant access to a writable buffer here.
impl X280<'_> {
    /// Read an owned region for evidence of partial or late stores after a
    /// quarantined RNMI. Snapshot equality cannot prove a drain.
    ///
    /// # Safety
    /// The range must belong to the interrupted job. Treat data as
    /// potentially torn. Do not use for synchronization or to resume work.
    pub unsafe fn inspect_interrupted(
        &mut self,
        h: usize,
        mem: Memory,
        addr: usize,
        bytes: &mut [u8],
    ) -> Result<()> {
        if h >= 16
            || !self.card.failed
            || self.pending & (1 << h) == 0
            || self.card.read(CLUSTERS[h / 4], slot(h))? != INTERRUPTED
            || self.card.read(CLUSTERS[h / 4], QUARANTINE)? != 1
        {
            return Err(Error::other("no quarantined RNMI to inspect"));
        }
        let xy = mem.region(addr, bytes.len())?;
        self.card.burst(xy, addr, bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn x280_ranges() {
        let mut s = X280Status {
            enabled: 15,
            running: 0,
            pll1: 0,
            pll5: 0,
            mhz: [800; 4],
            cache_ways: [1; 4],
            primed: 15,
            vectors: [0; 4],
        };
        for (ways, mask, ok) in [
            (1, 1, true),
            (15, 15, true),
            (16, 1, false),
            (0, 1, false),
            (1, 0, false),
            (2, 16, false),
        ] {
            assert_eq!(
                X280Config {
                    clusters: mask,
                    cache_ways: [ways; 4],
                    wfi: false
                }
                .validate(&s)
                .is_ok(),
                ok
            );
        }
        let config = X280Config::default();
        s.primed = 14;
        assert!(config.validate(&s).is_err());
        s.primed = 15;
        s.cache_ways[0] = 2;
        assert!(config.validate(&s).is_err());
        s.cache_ways[0] = 1;
        s.running = 8;
        assert!(config.validate(&s).is_err());
        assert!(data_addr(0xffff, 4).is_err() && data_addr(usize::MAX - 3, 4).is_err());
        assert_eq!(data_addr(65532, 4).unwrap(), LIM + EXTENT as usize - 4);
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    #[test]
    fn disconnect_and_late_completion() {
        let mut m = [IDLE as u64, ABI, 12, u64::MAX, 0, 0, 99, 8];
        assert_eq!(reconnect(m).unwrap(), (8, false));
        m[3] = 9;
        for state in [READY, RUNNING, FAULT, INTERRUPTED] {
            m[0] = state as u64;
            assert_eq!(reconnect(m).unwrap(), (9, true));
        }
        m[0] = DONE as u64;
        assert!(reconnect(m).is_err());
        m[7] = 9;
        let ticket = X280Ticket {
            hart: 15,
            generation: 12,
            sequence: 9,
        };
        assert_eq!(check_completion(m, ticket).unwrap(), 99);
        let mut pending = 1 << 15;
        assert!(outstanding(pending, ticket, ticket));
        assert!(!outstanding(
            pending,
            ticket,
            X280Ticket {
                sequence: 8,
                ..ticket
            }
        ));
        pending &= !(1 << ticket.hart);
        assert!(!outstanding(pending, ticket, ticket));
        for i in [0, 1, 2, 3, 7] {
            let mut bad = m;
            bad[i] ^= 1 << 32;
            assert!(check_completion(bad, ticket).is_err());
        }
        assert!(
            check_completion(
                m,
                X280Ticket {
                    generation: 11,
                    ..ticket
                }
            )
            .is_err()
        );
        assert!(
            check_completion(
                m,
                X280Ticket {
                    sequence: 8,
                    ..ticket
                }
            )
            .is_err()
        );
        for state in [0, RESUME, FATAL, u32::MAX] {
            m[0] = state as u64;
            assert!(reconnect(m).is_err());
        }
        m[0] = RUNNING as u64;
        assert!(reconnect(m).is_ok()); // before DONE publication
        for (i, v) in [(1, 0), (2, 0), (3, 0), (3, 11), (7, 10)] {
            let mut bad = m;
            bad[i] = v;
            assert!(reconnect(bad).is_err());
        }
    }
    #[test]
    fn pending_and_rnmi_boundaries() {
        assert!(next_sequence(1 << 15, 15, 8).is_err());
        assert_eq!(next_sequence(1 << 15, 14, 8).unwrap(), 9);
        assert!(next_sequence(0, 16, 8).is_err());
        assert!(next_sequence(0, 0, u64::MAX).is_err());
        for state in [IDLE, DONE, FATAL, RESUME, 0] {
            assert!(check_recovery(state, 0, 1).is_err());
        }
        for state in [READY, RUNNING, FAULT, INTERRUPTED] {
            assert!(check_recovery(state, 0, 1).is_ok());
            assert!(check_recovery(state, 3, 1).is_err());
        }
        let cause = (1 << 63) | 2;
        assert!(!can_resume(false, cause));
        assert!(!can_resume(true, 2));
        assert!(can_resume(true, cause));
    }
}
