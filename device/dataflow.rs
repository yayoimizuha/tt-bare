#[derive(Clone, Copy)]
struct Transfer {
    source: Span,
    destination: Span,
    noc: Noc,
    serial: u32,
}
#[must_use = "wait on the ticket or drain the scope with barrier"]
pub struct Event<'scope> {
    index: usize,
    serial: u32,
    scope: core::marker::PhantomData<fn(&'scope ()) -> &'scope ()>,
}
#[derive(Debug, Clone, Copy, Default)]
pub struct Counters {
    pub reads: u32,
    pub writes: u32,
    pub waited: u32,
    pub wait_cycles: u32,
}
pub struct Transfers<'scope> {
    me: u32,
    slots: [Option<Transfer>; 12],
    serial: u32,
    networks: u32,
    gddr_vc: GddrVc,
    counters: Counters,
    scope: core::marker::PhantomData<fn(&'scope ()) -> &'scope ()>,
}
pub struct Access<'a> {
    region: Local,
    borrow: core::marker::PhantomData<&'a mut ()>,
}
impl Access<'_> {
    #[cfg(target_arch = "riscv32")]
    pub fn words(&mut self) -> &mut [u32] {
        unsafe {
            core::slice::from_raw_parts_mut(
                self.region.offset as *mut u32,
                self.region.bytes as usize / 4,
            )
        }
    }
    pub fn bytes(&self) -> u32 {
        self.region.bytes
    }
}
impl<'scope> Transfers<'scope> {
    fn owns(&self, n: Noc) -> Result<()> {
        if self.networks & (1 << n as u32) == 0 {
            return Err(Busy);
        }
        Ok(())
    }
    /// Set the GDDR6 VC policy, including batches. Only UNICAST_VC1 also fixes reads.
    pub fn set_gddr_vc(&mut self, vc: GddrVc) {
        self.gddr_vc = vc;
    }
    /// Sample the hardware counters without draining the queue.
    pub fn niu_counts(&self, n: Noc) -> Result<NiuCounts> {
        self.owns(n)?;
        Ok(hardware::counts(n))
    }
    pub fn counters(&self) -> Counters {
        self.counters
    }
    /// A mutable local view cannot survive a second engine operation.
    pub fn local(&mut self, region: Local) -> Result<Access<'_>> {
        if self.busy(region.on(self.me), true) {
            return Err(Busy);
        }
        Ok(Access {
            region,
            borrow: core::marker::PhantomData,
        })
    }
    fn busy(&self, span: Span, mutable: bool) -> bool {
        self.slots
            .iter()
            .flatten()
            .any(|a| span.intersects(a.destination) || (mutable && span.intersects(a.source)))
    }
    pub fn read(&mut self, noc: Noc, src: impl Into<Remote>, dst: Local) -> Result<Event<'scope>> {
        self.issue(noc, src.into().0, dst.on(self.me), false)
    }
    pub fn write(&mut self, noc: Noc, src: Local, dst: impl Into<Remote>) -> Result<Event<'scope>> {
        self.issue(noc, src.on(self.me), dst.into().0, true)
    }
    /// Send a single non-posted rectangle, including the source tile if
    /// requested. Drains the engine and returns the number of receivers.
    /// No recipient can share the destination with another live transfer.
    ///
    /// # Safety
    /// Verify Device::topology first and own transaction ID 15 and the
    /// aggregate ACK counter on this NIU. Only one broadcast may be live
    /// per routing tree: use disjoint rows or disjoint columns per NoC,
    /// or serialize phases. Do not change the hardware exclusion masks.
    pub unsafe fn multicast(
        &mut self,
        noc: Noc,
        src: Local,
        to: Mesh,
        dst: Local,
        include_self: bool,
        axis: Axis,
    ) -> Result<u32> {
        self.owns(noc)?;
        let local = to.contains_xy(self.me);
        let count = to.size() - u32::from(local && !include_self);
        if count == 0
            || src.bytes != dst.bytes
            || src.bytes > MAX_PACKETS * 16384
            || (local && include_self && src.on(self.me).intersects(dst.on(self.me)))
        {
            return Err(InvalidRange);
        }
        self.barrier();
        let start = hardware::cycle();
        if to.size() == 1 {
            let e = self.write(noc, src, Peer::new(to.first(), dst)?)?;
            self.wait(e)?;
            return Ok(1);
        }
        let mode = 0x32 | ((axis as u32) << 16) | ((include_self as u32) << 17);
        hardware::multicast(noc, src.on(self.me), dst.on(to.address(noc)), count, mode)?;
        self.counters.wait_cycles = self
            .counters
            .wait_cycles
            .wrapping_add(hardware::cycle().wrapping_sub(start));
        self.counters.writes += 1;
        self.counters.waited += 1;
        Ok(count)
    }
    fn issue(
        &mut self,
        noc: Noc,
        source: Span,
        destination: Span,
        write: bool,
    ) -> Result<Event<'scope>> {
        self.owns(noc)?;
        if source.bytes != destination.bytes
            || source.intersects(destination)
            || source.bytes > MAX_PACKETS * 16384
        {
            return Err(InvalidRange);
        }
        if self.busy(source, false) || self.busy(destination, true) {
            return Err(Busy);
        }
        let index = self
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(Exhausted)?;
        let serial = self.serial.checked_add(1).ok_or(Exhausted)?;
        let transfer = Transfer {
            source,
            destination,
            noc,
            serial,
        };
        hardware::check(noc, index)?;
        hardware::send(transfer, index, write, self.gddr_vc, 0);
        self.slots[index] = Some(transfer);
        self.serial = serial;
        if write {
            self.counters.writes += 1;
        } else {
            self.counters.reads += 1;
        }
        Ok(Event {
            index,
            serial,
            scope: core::marker::PhantomData,
        })
    }
    pub fn wait(&mut self, event: Event<'scope>) -> Result<()> {
        if self.slots[event.index].is_none_or(|t| t.serial != event.serial) {
            return Err(Stale);
        }
        self.complete(event.index);
        Ok(())
    }
    fn complete(&mut self, i: usize) {
        if let Some(t) = self.slots[i] {
            let cycles = hardware::wait(t.noc, i);
            self.counters.wait_cycles = self.counters.wait_cycles.wrapping_add(cycles);
            self.counters.waited += 1;
            self.slots[i] = None;
        }
    }
    pub fn barrier(&mut self) {
        for i in 0..self.slots.len() {
            self.complete(i);
        }
    }
}

/// Scope ownership stays here even if the user forgets an Event.
///
/// # Safety
/// One producer must exclusively own command buffers 0 and 1 and transaction
/// IDs 1..=12 on both NIUs. The application must own all memory it names,
/// initialize buffers and synchronize with all other harts and agents.
#[cfg(any(target_arch = "riscv32", test))]
pub unsafe fn transfers<R>(tile: u32, f: impl for<'s> FnOnce(&mut Transfers<'s>) -> R) -> R {
    scoped(tile, 3, f)
}

/// # Safety
/// As for transfers, with exclusive ownership required only on the selected
/// NIU. Producers on separate NIUs must still have disjoint writable ranges.
#[cfg(any(target_arch = "riscv32", test))]
pub unsafe fn transfers_on<R>(
    tile: u32,
    n: Noc,
    f: impl for<'s> FnOnce(&mut Transfers<'s>) -> R,
) -> R {
    scoped(tile, 1 << n as u32, f)
}
#[cfg(any(target_arch = "riscv32", test))]
fn scoped<R>(tile: u32, networks: u32, f: impl for<'s> FnOnce(&mut Transfers<'s>) -> R) -> R {
    assert!(tile < 120);
    let mut engine = Transfers {
        me: coord(tile),
        networks,
        gddr_vc: GddrVc::AUTO,
        slots: [None; 12],
        serial: 0,
        counters: Counters::default(),
        scope: core::marker::PhantomData,
    };
    let result = f(&mut engine);
    engine.barrier();
    result
}

#[cfg(target_arch = "riscv32")]
mod hardware {
    use super::*;
    fn read(a: u32) -> u32 {
        unsafe { (a as *const u32).read_volatile() }
    }
    fn write(a: u32, v: u32) {
        unsafe { (a as *mut u32).write_volatile(v) }
    }
    fn fence() {
        unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
    }
    pub(super) fn cycle() -> u32 {
        let v;
        unsafe {
            core::arch::asm!("rdcycle {}",out(reg)v,options(nostack));
        }
        v
    }
    fn base(n: Noc) -> u32 {
        0xffb20000 + (n as u32) * 0x10000
    }
    fn counter(n: Noc, i: usize) -> u32 {
        base(n) + 0x240 + 4 * i as u32
    }
    pub(super) fn check(noc: Noc, i: usize) -> Result<()> {
        check_id(noc, i + 1)
    }
    pub(super) fn check_id(noc: Noc, i: usize) -> Result<()> {
        let b = base(noc);
        if read(b + 0x100) & (1 << 16) != 0 {
            return Err(UnsupportedFifo);
        }
        if read(counter(noc, i)) & 255 != 0 {
            return Err(Busy);
        }
        Ok(())
    }
    pub(super) fn counts(n: Noc) -> NiuCounts {
        let b = base(n);
        fence();
        let counts = NiuCounts {
            reads: read(b + 0x214),
            read_responses: read(b + 0x208),
            writes: read(b + 0x228),
            write_acks: read(b + 0x204),
            write_flits: read(b + 0x220),
        };
        fence();
        counts
    }
    pub(super) fn send(t: Transfer, i: usize, out: bool, vc: GddrVc, limit: u32) {
        issue::<false>(t, i + 1, out as usize, out, vc, limit);
    }
    // A full L1 buffer spans at most 92 packets. Limit the number of
    // outstanding packets for this ID without inserting a full drain.
    pub(super) fn paced(t: Transfer, i: usize, out: bool, vc: GddrVc, limit: u32) -> u32 {
        issue::<true>(t, i + 1, out as usize, out, vc, limit)
    }
    #[inline(always)]
    pub(super) fn issue<const BOUNDED: bool>(
        t: Transfer,
        i: usize,
        lane: usize,
        out: bool,
        vc: GddrVc,
        limit: u32,
    ) -> u32 {
        let b = base(t.noc);
        let cmd = b + ((lane as u32) << 11);
        let (a, z) = (t.source, t.destination);
        fence();
        if out {
            let _ = read(a.start + a.bytes - 4);
            fence();
        }
        // Retain the invariant initiator fields between 16 KiB packets.
        // Static VCs avoid a measured 4x bandwidth drop under load.
        let ctrl = if out {
            vc.control(z.xy, limit)
        } else {
            vc.read_control(a.xy)
        };
        write(cmd + 4, 0);
        write(cmd + 8, a.xy);
        write(cmd + 16, 0);
        write(cmd + 20, z.xy);
        write(cmd + 24, (i as u32) << 10);
        write(cmd + 28, ctrl);
        write(cmd + 36, 0);
        let mut off = 0;
        let mut waited = 0u32;
        while off < a.bytes {
            if BOUNDED && off >= limit * 16384 {
                let start = cycle();
                while read(counter(t.noc, i)) & 255 >= limit {}
                waited = waited.wrapping_add(cycle().wrapping_sub(start));
            }
            write(cmd, a.start + off);
            write(cmd + 12, z.start + off);
            write(cmd + 32, (a.bytes - off).min(16384));
            fence();
            write(cmd + 64, 1);
            while read(cmd + 64) != 0 {}
            off += 16384;
        }
        fence();
        waited
    }
    pub(super) fn multicast(
        n: Noc,
        src: Span,
        dst: Span,
        recipients: u32,
        ctrl: u32,
    ) -> Result<()> {
        let b = base(n);
        if read(b + 0x100) & 0x15000 != 0x4000 {
            return Err(UnsupportedFifo);
        }
        let cmd = b + 0x800;
        const ID: u32 = 15;
        let ack = b + 0x204;
        let before = read(ack);
        fence();
        let _ = read(src.start + src.bytes - 4);
        fence();
        write(cmd, src.start);
        write(cmd + 4, 0);
        write(cmd + 8, src.xy);
        write(cmd + 12, dst.start);
        write(cmd + 16, 0);
        write(cmd + 20, dst.xy);
        write(cmd + 24, ID << 10);
        // No path reservation, VC linking or inline write.
        write(cmd + 28, ctrl);
        write(cmd + 32, src.bytes);
        write(cmd + 36, 0);
        write(cmd + 44, 0);
        fence();
        write(cmd + 64, 1);
        // No other initiator on this NIU is touched during auto-split.
        while read(cmd + 64) != 0 {}
        let expected = src.bytes.div_ceil(16384) * recipients;
        while read(ack).wrapping_sub(before) < expected {}
        // One increment per packet but *one decrement per recipient*.
        // Only the aggregate count above is a completion test.
        fence();
        write(b + 0x60, 1 << ID);
        fence();
        Ok(())
    }
    pub(super) fn atomic(
        n: Noc,
        me: u32,
        dst: Span,
        reply: Local,
        opcode: u32,
        value: u32,
    ) -> Result<u32> {
        let cmd = base(n);
        if read(cmd + 0x100) & (1 << 16) != 0 {
            return Err(UnsupportedFifo);
        }
        if read(counter(n, 1)) & 255 != 0 {
            return Err(Busy);
        }
        fence();
        write(cmd, dst.start);
        write(cmd + 4, 0);
        write(cmd + 8, dst.xy);
        write(cmd + 12, reply.offset);
        write(cmd + 16, 0);
        write(cmd + 20, me);
        write(cmd + 24, 1 << 10);
        write(cmd + 28, 0x11);
        write(cmd + 32, opcode);
        write(cmd + 36, 0);
        write(cmd + 40, value);
        fence();
        write(cmd + 64, 1);
        while read(cmd + 64) != 0 {}
        wait(n, 0);
        Ok(read(reply.offset))
    }
    pub(super) fn wait(n: Noc, i: usize) -> u32 {
        wait_id(n, i + 1)
    }
    pub(super) fn ready(n: Noc, lane: usize) -> bool {
        read(base(n) + ((lane as u32) << 11) + 64) & 1 == 0
    }
    pub(super) fn wait_id(n: Noc, i: usize) -> u32 {
        let start = cycle();
        fence();
        while read(counter(n, i)) & 255 != 0 {}
        fence();
        cycle().wrapping_sub(start)
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
mod hardware {
    use super::*;
    pub(super) fn cycle() -> u32 {
        0
    }
    pub(super) fn multicast(_: Noc, _: Span, _: Span, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    pub(super) fn counts(_: Noc) -> NiuCounts {
        NiuCounts::default()
    }
    pub(super) fn paced(t: Transfer, _: usize, _: bool, _: GddrVc, limit: u32) -> u32 {
        assert!(limit != 0);
        // One synthetic cycle per credit check, as for wait().
        t.source.bytes.div_ceil(16384).saturating_sub(limit)
    }
    pub(super) fn send(_: Transfer, _: usize, _: bool, _: GddrVc, _: u32) {}
    pub(super) fn check(_: Noc, _: usize) -> Result<()> {
        Ok(())
    }
    pub(super) fn ready(_: Noc, lane: usize) -> bool {
        lane < 4
    }
    pub(super) fn check_id(_: Noc, id: usize) -> Result<()> {
        assert!(id < 16);
        Ok(())
    }
    pub(super) fn issue<const BOUNDED: bool>(
        _: Transfer,
        id: usize,
        lane: usize,
        _: bool,
        _: GddrVc,
        _: u32,
    ) -> u32 {
        assert_eq!(id, lane);
        0
    }
    pub(super) fn wait_id(_: Noc, id: usize) -> u32 {
        assert!(id < 16);
        1
    }
    pub(super) fn wait(_: Noc, _: usize) -> u32 {
        1
    }
}

impl Transfers<'_> {
    /// Borrow three disjoint idle buffers for a pointwise computation.
    pub fn local3(
        &mut self,
        a: Local,
        b: Local,
        c: Local,
    ) -> Result<(Access<'_>, Access<'_>, Access<'_>)> {
        let spans = [a.on(self.me), b.on(self.me), c.on(self.me)];
        for (i, &x) in spans.iter().enumerate() {
            if self.busy(x, true) || spans[..i].iter().any(|&y| x.intersects(y)) {
                return Err(Busy);
            }
        }
        let make = |region| Access {
            region,
            borrow: core::marker::PhantomData,
        };
        Ok((make(a), make(b), make(c)))
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
mod tests {
    use super::*;
    #[test]
    fn dma_scope() {
        let mut plan = L1Layout::new();
        let a = plan.allocate(128, 64).unwrap();
        let b = plan.allocate(128, 128).unwrap();
        let c = plan.allocate(128, 256).unwrap();
        let peer = Peer::new(7, a).unwrap();
        let d = Dram::new(0, 0x4000000, 128).unwrap();
        unsafe {
            transfers(1, |t| {
                let x = t.read(Noc::Zero, d, a).unwrap();
                assert!(matches!(t.read(Noc::One, d, a), Err(Busy)));
                assert!(matches!(t.write(Noc::Zero, a, peer), Err(Busy)));
                assert!(matches!(t.local(a.slice(64, 64).unwrap()), Err(Busy)));
                assert!(matches!(t.local3(a, b, c), Err(Busy)));
                let y = t.read(Noc::One, d, b).unwrap();
                t.wait(y).unwrap();
                assert!(t.local(b).is_ok());
                assert!(t.local(a).is_err());
                t.barrier();
                let next = t.write(Noc::One, b, peer).unwrap();
                assert_eq!(t.wait(x), Err(Stale));
                assert!(t.read(Noc::Zero, peer, c).is_err());
                assert!(t.local(b).is_err());
                t.wait(next).unwrap();
                assert!(t.local3(a, b, c).is_ok());
                assert!(t.local3(a, b, a).is_err());
                let _discarded = t.read(Noc::Zero, peer, c).unwrap();
                assert!(t.local(c).is_err());
                t.barrier();
                assert!(t.local(c).is_ok());
                assert_eq!(t.counters().waited, 4);
            });
        }
    }
    #[test]
    fn wrap_and_atomic_encoding() {
        assert!(reached(0, u32::MAX));
        assert!(reached(123, 123));
        assert!(!reached(u32::MAX, 0));
        assert!(!reached(1 << 31, 0));
        assert_eq!(
            AtomicOp::AddLow {
                bits: 32,
                increment: 37
            }
            .encode(),
            AtomicOp::Add(37).encode()
        );
        for bits in [0, 33, 255] {
            assert!(AtomicOp::AddLow { bits, increment: 1 }.encode().is_err());
        }
        assert_eq!(
            AtomicOp::CompareSwap {
                expected: 12,
                value: 3
            }
            .encode(),
            Ok((0x40f0, 0))
        );
        assert!(
            AtomicOp::CompareSwap {
                expected: 1,
                value: 16
            }
            .encode()
            .is_err()
        );
        let region = Local::new(0x10000, 64).unwrap();
        let d = Dram::new(0, 0x04000000, 64).unwrap();
        unsafe {
            transfers(0, |q| {
                for i in 0..12 {
                    let _e = q
                        .read(Noc::One, d, Local::new(0x10000 + 64 * i, 64).unwrap())
                        .unwrap();
                }
                assert!(matches!(
                    q.read(Noc::Zero, d, Local::new(0x20000, 64).unwrap()),
                    Err(Exhausted)
                ));
                assert!(q.local(region).is_err());
                q.barrier();
                assert_eq!(q.counters().waited, 12);
            });
        }
    }
    #[test]
    fn static_ranges() {
        let mut layout = L1Layout::new();
        assert!(layout.circular::<2>(32).is_err());
        assert_eq!(layout.used(), 0);
        let mut ring = layout.circular::<3>(4096).unwrap();
        let first = ring.advance();
        assert_ne!(first, ring.advance());
        assert_ne!(first, ring.advance());
        assert_eq!(first, ring.advance());
        assert!(layout.allocate(u32::MAX, 64).is_err());
        assert!(Local::new(0xb000, 64).is_err());
        assert!(Local::new(0x17ffc0, 128).is_err());
        assert!(Dram::new(8, 0x4000000, 64).is_err());
    }
}
