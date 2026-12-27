// Blackhole select numbers from tt-llk/tools/include/perf_counters/blackhole.h.
// The L1 multiplexer selects a group of request/grant ports before counting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bank {
    base: u32,
    output: u32,
    group: u32,
}

impl Bank {
    const fn new(base: u32, output: u32) -> Self {
        Self {
            base,
            output,
            group: 0,
        }
    }
    pub const THREAD: Self = Self::new(0, 0x100);
    pub const FPU: Self = Self::new(0x18, 0x120);
    pub const UNPACK: Self = Self::new(0xc, 0x108);
    pub const PACK: Self = Self::new(0xf0, 0x110);
    pub const fn l1(group: u32) -> Option<Self> {
        if group >= 6 {
            return None;
        }
        Some(Self {
            base: 0x30,
            output: 0x118,
            group,
        })
    }
    pub const fn event(self, selector: u32) -> Option<Event> {
        let valid = match self.base {
            0 => matches!(selector, 0..=8 | 12..=57 | 256 | 264 | 272 | 283),
            0x18 => matches!(selector, 0 | 1 | 257),
            0xc => matches!(selector, 0 | 1 | 3..=10 | 259..=266),
            0xf0 => matches!(selector, 11 | 18 | 267 | 271 | 272),
            _ => (selector & !256) < if self.group == 5 { 2 } else { 8 },
        };
        if valid {
            Some(Event {
                bank: self,
                selector,
            })
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Event {
    bank: Bank,
    selector: u32,
}
impl Event {
    pub const MATRIX: Self = Self {
        bank: Bank::FPU,
        selector: 0,
    };
    pub const SFPU: Self = Self {
        bank: Bank::FPU,
        selector: 1,
    };
    pub const MATH: Self = Self {
        bank: Bank::FPU,
        selector: 257,
    };
    pub const PACK_BUSY: Self = Self {
        bank: Bank::PACK,
        selector: 18,
    };
    pub const fn issued(thread: u32) -> Option<Self> {
        if thread > 2 {
            None
        } else {
            Bank::THREAD.event(256 + 8 * thread)
        }
    }
    pub const fn stalled(thread: u32) -> Option<Self> {
        if thread > 2 {
            None
        } else {
            Bank::THREAD.event(24 + thread)
        }
    }
    pub const fn l1(port: u32, grant: bool) -> Option<Self> {
        match Bank::l1(port / 8) {
            Some(bank) => bank.event(port % 8 + (grant as u32) * 256),
            None => None,
        }
    }
    pub const fn bank(self) -> Bank {
        self.bank
    }
    pub const fn selector(self) -> u32 {
        self.selector
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub cycles: u32,
    pub count: u32,
}

/// A sequence of bounded measurements of one counter bank. A cycle
/// total is the sum of active intervals, not a running wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Series<const N: usize> {
    events: [Event; N],
    windows: u64,
    cycles: u64,
    counts: [u64; N],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterError {
    EventSet,
    InvalidReading,
    WindowTooLong,
    Overflow,
}
impl<const N: usize> Series<N> {
    pub fn new(events: [Event; N]) -> Result<Self, CounterError> {
        if N == 0 || events.iter().any(|e| e.bank != events[0].bank) {
            return Err(CounterError::EventSet);
        }
        Ok(Self {
            events,
            windows: 0,
            cycles: 0,
            counts: [0; N],
        })
    }
    pub fn events(&self) -> [Event; N] {
        self.events
    }
    pub fn windows(&self) -> u64 {
        self.windows
    }
    pub fn cycles(&self) -> u64 {
        self.cycles
    }
    pub fn counts(&self) -> [u64; N] {
        self.counts
    }

    /// Add one frozen sample in event order. 'span' is an outer bound
    /// in tile clock cycles, including the counter start/stop. Split the
    /// workload sooner for events that may increment more than once per
    /// cycle. A failed addition never changes the previous totals.
    pub fn record(&mut self, cycles: u32, counts: [u32; N], span: u64) -> Result<(), CounterError> {
        if span >= u32::MAX as u64 {
            return Err(CounterError::WindowTooLong);
        }
        if cycles == 0 || u64::from(cycles) > span || counts.contains(&u32::MAX) {
            return Err(CounterError::InvalidReading);
        }
        self.accumulate(1, cycles as u64, counts.map(u64::from))
    }
    /// Aggregate runs or tiles. Use the same bank, group and event order.
    /// For parallel tiles the denominator is tile cycles.
    pub fn merge(&mut self, other: &Self) -> Result<(), CounterError> {
        if self.events != other.events {
            return Err(CounterError::EventSet);
        }
        self.accumulate(other.windows, other.cycles, other.counts)
    }
    fn accumulate(&mut self, n: u64, cycles: u64, counts: [u64; N]) -> Result<(), CounterError> {
        let add = |a: u64, b: u64| a.checked_add(b).ok_or(CounterError::Overflow);
        let mut next = self.counts;
        for (v, inc) in next.iter_mut().zip(counts) {
            *v = add(*v, inc)?;
        }
        let cycles = add(self.cycles, cycles)?;
        let windows = add(self.windows, n)?;
        self.counts = next;
        self.cycles = cycles;
        self.windows = windows;
        Ok(())
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn bounded_aggregation() {
    use CounterError::*;
    let events = [Event::SFPU, Event::MATRIX];
    assert_eq!(Series::new([]), Err(EventSet));
    assert_eq!(
        Series::new([Event::MATRIX, Event::PACK_BUSY]),
        Err(EventSet)
    );
    let mut s = Series::new(events).unwrap();
    let mut swapped = events;
    swapped.reverse();
    s.record(1 << 31, [1 << 31, 0], (1 << 31) + 64).unwrap();
    let before = s;
    assert_eq!(s.merge(&Series::new(swapped).unwrap()), Err(EventSet));
    assert_eq!(s.record(0, [0, 0], 20), Err(InvalidReading));
    assert_eq!(s.record(42, [0, 0], 41), Err(InvalidReading));
    assert_eq!(s.record(1, [0, 0], 1 << 32), Err(WindowTooLong));
    assert_eq!(s.record(1, [0, u32::MAX], 123), Err(InvalidReading));
    assert_eq!(s, before);
    s.merge(&before).unwrap();
    assert_eq!(
        (s.windows(), s.cycles(), s.counts()),
        (2, 1 << 32, [1 << 32, 0])
    );
    s.counts[1] = u64::MAX;
    let before = s;
    assert_eq!(s.record(2, [1, 1], 4), Err(Overflow));
    assert_eq!(s, before);
}
