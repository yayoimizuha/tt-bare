// Synchronization on the first word of each dedicated 64 B slot.
// Local L1 supports Zaamo, but neither LR/SC nor general MMIO atomics.
#[derive(Clone, Copy)]
pub struct Semaphore(Local);

macro_rules! local_atomic {
    ($name:ident,$op:literal) => {
        #[inline(always)]
        pub fn $name(self, value:u32) -> u32 {
            let old;
            unsafe {
                core::arch::asm!(
                    ".option push", ".option arch, +zaamo",
                    concat!($op, ".w {old}, {value}, ({addr})"),
                    "fence rw,rw", ".option pop",
                    old=out(reg)old, value=in(reg)value, addr=in(reg)self.0.offset,
                    options(nostack)
                );
            }
            old
        }
    }
}
impl Semaphore {
    /// # Safety
    /// Reserve a dedicated initialized slot for this semaphore.
    /// Concurrent participants must use atomic operations on its first
    /// word only. Do not lend this range as a slice or DMA buffer.
    pub unsafe fn new(slot: Local) -> Result<Self> {
        if slot.bytes != 64 {
            return Err(InvalidRange);
        }
        Ok(Self(slot))
    }
    local_atomic!(fetch_add, "amoadd");
    local_atomic!(swap, "amoswap");
    local_atomic!(fetch_or, "amoor");
    local_atomic!(fetch_and, "amoand");
    local_atomic!(fetch_xor, "amoxor");
    local_atomic!(fetch_min, "amominu");
    local_atomic!(fetch_max, "amomaxu");
    #[inline(always)]
    pub fn load(self) -> u32 {
        self.fetch_add(0)
    }
    pub fn wait(self, target: u32) {
        while !reached(self.load(), target) {}
    }
    pub fn wait_cycles(self, target: u32, budget: u32) -> bool {
        fn now() -> u32 {
            let c;
            unsafe {
                core::arch::asm!("rdcycle {}",out(reg)c,options(nostack));
            }
            c
        }
        let start = now();
        while !reached(self.load(), target) {
            if now().wrapping_sub(start) >= budget {
                return false;
            }
        }
        true
    }
}

/// Reusable barrier for a fixed group of harts in one tile.
#[derive(Clone, Copy)]
pub struct Barrier {
    arrivals: Semaphore,
    generation: Semaphore,
    parties: u32,
}
impl Barrier {
    /// Arrivals must start at zero. Generation may start at any u32 value.
    /// Only participants in this barrier may update these two semaphores.
    pub fn new(arrivals: Semaphore, generation: Semaphore, parties: u32) -> Result<Self> {
        if arrivals.0 == generation.0 || !(1..=5).contains(&parties) {
            return Err(InvalidRange);
        }
        Ok(Self {
            arrivals,
            generation,
            parties,
        })
    }
    /// Returns true for the last arriving hart, which opens the next round.
    pub fn wait(self) -> bool {
        let next = self.generation.load().wrapping_add(1);
        let count = self.arrivals.fetch_add(1) + 1;
        if count == self.parties {
            self.arrivals.swap(0);
            self.generation.fetch_add(1);
            true
        } else {
            self.generation.wait(next);
            false
        }
    }
}
impl Transfers<'_> {
    /// Drain all prior reads and writes on this engine, then send one
    /// acknowledged atomic request. The response contains the original word.
    /// Only the first word of the reserved 64 B reply slot is overwritten.
    pub fn atomic(&mut self, noc: Noc, dst: Peer, reply: Local, op: AtomicOp) -> Result<u32> {
        self.owns(noc)?;
        if dst.0.bytes != 64 || reply.bytes != 64 || dst.0.intersects(reply.on(self.me)) {
            return Err(InvalidRange);
        }
        let (opcode, value) = op.encode()?;
        self.barrier();
        hardware::atomic(noc, self.me, dst.0, reply, opcode, value)
    }
    pub fn notify(&mut self, noc: Noc, dst: Peer, reply: Local) -> Result<u32> {
        self.atomic(noc, dst, reply, AtomicOp::Add(1))
    }
}
