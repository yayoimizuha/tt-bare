// One tile-wide owner per bank. Select events only after freezing the bank.
#[inline(always)]
fn load(offset: u32) -> u32 {
    unsafe { ((0xffb12000u32 + offset) as *const u32).read_volatile() }
}
#[inline(always)]
fn store(offset: u32, value: u32) {
    unsafe { ((0xffb12000u32 + offset) as *mut u32).write_volatile(value) }
}
#[inline(always)]
fn fence() {
    unsafe { core::arch::asm!("fence iorw,iorw", options(nostack)) }
}

#[must_use]
pub struct Active(Option<Owner>);
struct Owner {
    bank: Bank,
    mux: u32,
}
pub struct Frozen(Owner);
impl Bank {
    /// # Safety
    /// This hart exclusively owns this stopped counter bank until Frozen
    /// is dropped. L1 also needs exclusive use of the debug mux.
    /// Bound the interval to less than 2^32 reference cycles.
    #[inline(always)]
    pub unsafe fn start(self) -> Active {
        let mux = if self.base == 0x30 {
            let old = load(0x218);
            store(0x218, (old & !0x70) | self.group << 4);
            old
        } else {
            0
        };
        store(self.base, u32::MAX);
        store(self.base + 4, 0);
        store(self.base + 8, 0);
        store(self.base + 8, 1);
        fence();
        Active(Some(Owner { bank: self, mux }))
    }
}
impl Active {
    /// Drain the measured engine before calling this method.
    #[inline(always)]
    pub fn stop(mut self) -> Frozen {
        self.0.take().unwrap().freeze()
    }
}
impl Drop for Active {
    fn drop(&mut self) {
        if let Some(owner) = self.0.take() {
            drop(owner.freeze())
        }
    }
}
impl Owner {
    fn freeze(self) -> Frozen {
        fence();
        store(self.bank.base + 8, 0);
        store(self.bank.base + 8, 2);
        fence();
        Frozen(self)
    }
}
impl Frozen {
    /// None for mismatched banks, a selector timeout or invalid elapsed time.
    #[inline(always)]
    pub fn read(&self, event: Event) -> Option<Reading> {
        let (cycles, [count]) = self.read_many([event])?;
        Some(Reading { cycles, count })
    }
    /// All events share the same frozen reference period.
    #[inline(always)]
    pub fn read_many<const N: usize>(&self, events: [Event; N]) -> Option<(u32, [u32; N])> {
        if N == 0 {
            return None;
        }
        let mut counts = [0; N];
        for (i, event) in events.into_iter().enumerate() {
            counts[i] = self.count(event)?;
        }
        let cycles = load(self.0.bank.output);
        if cycles == 0 || cycles == u32::MAX {
            None
        } else {
            Some((cycles, counts))
        }
    }
    #[inline(always)]
    fn count(&self, event: Event) -> Option<u32> {
        let bank = self.0.bank;
        if event.bank != bank {
            return None;
        }
        let mode = event.selector << 8;
        store(bank.base + 4, mode);
        for _ in 0..64 {
            if load(bank.base + 4) == mode {
                return Some(load(bank.output + 4));
            }
        }
        None
    }
}
impl Drop for Frozen {
    #[inline(always)]
    fn drop(&mut self) {
        let b = self.0.bank;
        store(b.base + 8, 0);
        store(b.base + 4, 0);
        if b.base == 0x30 {
            store(0x218, self.0.mux)
        }
        fence();
    }
}

/// Read the tile-wide WALL_CLOCK, using the live high word at 0x1f4.
/// Retry on a low-word carry. No shared latch or RV32 high CSR required.
#[inline(always)]
pub fn wall_cycles() -> u64 {
    loop {
        let hi = load(0x1f4);
        let lo = load(0x1f0);
        if load(0x1f4) == hi {
            return (u64::from(hi) << 32) | u64::from(lo);
        }
    }
}
#[must_use]
pub struct Window<'a, const N: usize> {
    series: &'a mut Series<N>,
    start: u64,
    active: Active,
}
impl<const N: usize> Series<N> {
    /// Measure a bounded region, then drain the engine and call finish.
    /// Dropping a window just releases the bank and discards the sample.
    ///
    /// # Safety
    /// Same exclusivity as Bank::start. Keep each region and each event
    /// under 2^32 cycles/increments. finish rejects overlong spans.
    #[inline(always)]
    pub unsafe fn start(&mut self) -> Window<'_, N> {
        let bank = self.events[0].bank;
        let start = wall_cycles();
        let active = unsafe { bank.start() };
        Window {
            series: self,
            start,
            active,
        }
    }
}
impl<const N: usize> Window<'_, N> {
    pub fn finish(self) -> Result<(), CounterError> {
        let frozen = self.active.stop();
        let span = wall_cycles().wrapping_sub(self.start);
        let (cycles, counts) = frozen
            .read_many(self.series.events)
            .ok_or(CounterError::InvalidReading)?;
        self.series.record(cycles, counts, span)
    }
}
