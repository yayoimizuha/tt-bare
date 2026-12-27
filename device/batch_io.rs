// Reuse checked NoC descriptors without borrowing application buffers
// between submissions. submit drains on return. start_on returns a completion guard.
#[derive(Clone, Copy)]
struct Descriptor {
    transfer: Transfer,
    write: bool,
}
pub struct TransferBatch {
    me: u32,
    mask: u32,
    entries: [Option<Descriptor>; 12],
    count: usize,
    reads: u32,
}
impl TransferBatch {
    pub fn new(tile: u32) -> Result<Self> {
        if tile >= 120 {
            return Err(InvalidRange);
        }
        Ok(Self {
            me: coord(tile),
            mask: 0,
            entries: [None; 12],
            count: 0,
            reads: 0,
        })
    }
    pub fn read(&mut self, noc: Noc, src: impl Into<Remote>, dst: Local) -> Result<()> {
        self.push(noc, src.into().0, dst.on(self.me), false)
    }
    pub fn write(&mut self, noc: Noc, src: Local, dst: impl Into<Remote>) -> Result<()> {
        self.push(noc, src.on(self.me), dst.into().0, true)
    }
    fn push(&mut self, noc: Noc, source: Span, destination: Span, write: bool) -> Result<()> {
        if self.count == self.entries.len() {
            return Err(Exhausted);
        }
        if source.bytes != destination.bytes
            || source.intersects(destination)
            || source.bytes > MAX_PACKETS * 16384
        {
            return Err(InvalidRange);
        }
        for d in self.entries[..self.count].iter().flatten() {
            let t = d.transfer;
            if t.destination.intersects(source)
                || t.destination.intersects(destination)
                || t.source.intersects(destination)
            {
                return Err(Busy);
            }
        }
        self.mask |= 1 << noc as u32;
        self.entries[self.count] = Some(Descriptor {
            transfer: Transfer {
                source,
                destination,
                noc,
                serial: 0,
            },
            write,
        });
        self.count += 1;
        self.reads += u32::from(!write);
        Ok(())
    }
}
impl Transfers<'_> {
    /// A batch requires an idle scope. All validation and NIU checks happen
    /// before the first issue. Each entry uses a different transaction ID.
    /// Return after every ID has drained, without creating per-entry events.
    #[inline(always)]
    pub fn submit(&mut self, batch: &TransferBatch) -> Result<()> {
        self.submit_inner::<0>(batch)
    }

    /// Limit concurrent 16 KiB packets across both directions. A tail
    /// shorter than one packet consumes a full credit. Counts remain in
    /// logical transfers. wait_cycles includes intermediate drains.
    pub fn submit_windowed<const PACKETS: u32>(&mut self, batch: &TransferBatch) -> Result<()> {
        if PACKETS == 0 || PACKETS > 12 * MAX_PACKETS {
            return Err(InvalidRange);
        }
        self.submit_inner::<PACKETS>(batch)
    }
    fn drain_entries(&mut self, batch: &TransferBatch, first: usize, end: usize) {
        for (offset, entry) in batch.entries[first..end].iter().enumerate() {
            let i = first + offset;
            let d = entry.unwrap();
            let t = hardware::wait(d.transfer.noc, i);
            self.counters.wait_cycles = self.counters.wait_cycles.wrapping_add(t);
        }
    }
    fn submit_inner<const LIMIT: u32>(&mut self, batch: &TransferBatch) -> Result<()> {
        if batch.me != self.me || batch.count == 0 {
            return Err(InvalidRange);
        }
        if batch.mask & !self.networks != 0 || self.slots.iter().any(Option::is_some) {
            return Err(Busy);
        }
        let entries = &batch.entries[..batch.count];
        for (i, d) in entries.iter().enumerate() {
            hardware::check(d.unwrap().transfer.noc, i)?;
        }
        let mut first = 0;
        let mut free = LIMIT;
        for (i, d) in entries.iter().enumerate() {
            let d = d.unwrap();
            if LIMIT == 0 {
                hardware::send(d.transfer, i, d.write, self.gddr_vc, LIMIT);
                continue;
            }
            // Short transfers share a window. Give a longer transfer
            // the whole window and recycle returned credits packet by
            // packet, without waiting for the other packets in this ID.
            let packets = d.transfer.source.bytes.div_ceil(16384);
            if packets > free {
                self.drain_entries(batch, first, i);
                first = i;
                free = LIMIT;
            }
            if packets > LIMIT {
                let cycles = hardware::paced(d.transfer, i, d.write, self.gddr_vc, LIMIT);
                self.counters.wait_cycles = self.counters.wait_cycles.wrapping_add(cycles);
                free = 0;
            } else {
                hardware::send(d.transfer, i, d.write, self.gddr_vc, LIMIT);
                free -= packets;
            }
        }
        self.drain_entries(batch, first, batch.count);
        self.counters.reads = self.counters.reads.wrapping_add(batch.reads);
        self.counters.writes = self
            .counters
            .writes
            .wrapping_add(batch.count as u32 - batch.reads);
        self.counters.waited = self.counters.waited.wrapping_add(batch.count as u32);
        Ok(())
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn checked_batch() {
    use Noc::*;
    let l = Local::new(0x20000, 64).unwrap();
    let m = Local::new(0x40000, 64).unwrap();
    let remote = Dram::new(1, 0x4000000, 64).unwrap();
    let alias = Dram::via(1, 2, 0x4000000, 64).unwrap();
    let mut b = TransferBatch::new(7).unwrap();
    unsafe { transfers(7, |q| assert_eq!(q.submit(&b), Err(InvalidRange))) }
    b.read(Zero, remote, l).unwrap();
    assert_eq!(b.write(One, l, alias), Err(Busy));
    assert_eq!(b.write(One, m, alias), Err(Busy));
    assert_eq!(b.read(One, remote, l), Err(Busy));
    b.read(One, alias, m).unwrap();
    unsafe {
        transfers(0, |q| assert_eq!(q.submit(&b), Err(InvalidRange)));
        transfers_on(7, Zero, |q| assert_eq!(q.submit(&b), Err(Busy)));
        transfers(7, |q| {
            let e = q.read(Zero, remote, l).unwrap();
            assert_eq!(q.submit(&b), Err(Busy));
            q.wait(e).unwrap();
            q.submit(&b).unwrap();
            q.submit(&b).unwrap();
            assert_eq!(q.counters().waited, 5);
            assert_eq!(q.submit_windowed::<0>(&b), Err(InvalidRange));
            assert_eq!(q.submit_windowed::<97>(&b), Err(InvalidRange));
            q.submit_windowed::<1>(&b).unwrap();
            assert_eq!(q.counters().waited, 7);
            assert!(q.local(l).is_ok());
        })
    }
    for j in 0..10 {
        b.read(Zero, remote, Local::new(0x50000 + 64 * j, 64).unwrap())
            .unwrap();
    }
    assert_eq!(b.read(One, remote, l), Err(Exhausted));
}

#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn partial_window() {
    let mut b = TransferBatch::new(0).unwrap();
    for i in 0..3 {
        let bytes = 4 * 16384 + 64;
        let l = Local::new(0x20000 + i * 0x20000, bytes).unwrap();
        b.write(Noc::Zero, l, Dram::new(i, 0x4000000, bytes).unwrap())
            .unwrap();
    }
    unsafe {
        transfers(0, |q| {
            q.submit_windowed::<2>(&b).unwrap();
            // Three credit checks and a final drain per transfer.
            assert_eq!(q.counters().wait_cycles, 12);
            assert_eq!(q.counters().waited, 3);
        })
    }
}

/// Outstanding unicast work. Dropping the guard waits for reads and write ACKs.
#[must_use = "retain the guard to overlap communication with other work"]
pub struct InitiatorFlight {
    id: usize,
    mask: u32,
}
impl InitiatorFlight {
    pub fn wait(self) {
        drop(self)
    }
}
impl Drop for InitiatorFlight {
    fn drop(&mut self) {
        for n in [Noc::Zero, Noc::One] {
            if self.mask & (1 << n as u32) != 0 {
                hardware::wait_id(n, self.id);
            }
        }
    }
}
impl TransferBatch {
    /// Use initiator 0..=3 on each selected network. Each uses the matching transaction ID.
    /// One completion counter covers at most 12 * 8 packets (<256).
    ///
    /// # Safety
    /// Construct the batch for this tile. Exclusively reserve each selected
    /// initiator and its IDs until completion. Exclude ordinary transfer
    /// scopes, multicast, atomics and host traffic on those NIUs. Keep all
    /// buffers live and prevent conflicting accesses across harts and tiles
    /// until drained, including if the guard is forgotten. Ensure routes
    /// make progress (in particular separate dense GDDR reads and writes).
    pub unsafe fn start_on(&self, lane: usize) -> Result<InitiatorFlight> {
        if lane >= 4 || self.count == 0 {
            return Err(InvalidRange);
        }
        let entries = &self.entries[..self.count];
        let id = lane;
        for n in [Noc::Zero, Noc::One] {
            if self.mask & (1 << n as u32) != 0 {
                if !hardware::ready(n, lane) {
                    return Err(Busy);
                }
                hardware::check_id(n, id)?;
            }
        }
        for d in entries.iter().flatten() {
            hardware::issue::<false>(d.transfer, id, lane, d.write, GddrVc::AUTO, 0);
        }
        Ok(InitiatorFlight {
            id,
            mask: self.mask,
        })
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn parallel_ids() {
    let mut b = TransferBatch::new(0).unwrap();
    assert!(matches!(unsafe { b.start_on(0) }, Err(InvalidRange)));
    let add = |b: &mut TransferBatch, i: u32| {
        b.read(
            if i.is_multiple_of(2) {
                Noc::One
            } else {
                Noc::Zero
            },
            Dram::new(0, 1 << 26, 64).unwrap(),
            Local::new(0x20000 + i * 64, 64).unwrap(),
        )
        .unwrap();
    };
    for i in 0..8 {
        add(&mut b, i);
    }
    assert!(matches!(unsafe { b.start_on(4) }, Err(InvalidRange)));
    for lane in 0..4 {
        let f = unsafe { b.start_on(lane) }.unwrap();
        assert_eq!((f.id, f.mask), (lane, 3));
        f.wait();
    }
}
