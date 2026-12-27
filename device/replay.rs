/// Consecutive entries in one Tensix thread's 32-instruction buffer.
/// Recording always executes the sequence once. Counts include wait slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplaySpan {
    first: u32,
    words: u32,
}
impl ReplaySpan {
    pub const CAPACITY: u32 = 32;
    pub const fn new(first: u32, words: u32) -> Option<Self> {
        if first >= Self::CAPACITY || words == 0 || words > Self::CAPACITY - first {
            None
        } else {
            Some(Self { first, words })
        }
    }
    pub const fn first(self) -> u32 {
        self.first
    }
    pub const fn words(self) -> u32 {
        self.words
    }
    /// Logical opcode before the fused instruction's two-bit rotation.
    pub const fn play(self) -> u32 {
        0x0400_0000 | (self.first << 14) | (self.words << 4)
    }
    pub const fn record(self) -> u32 {
        self.play() | 3
    }
    pub const fn overlaps(self, other: Self) -> bool {
        self.first < other.first + other.words && other.first < self.first + self.words
    }
}

/// Static lowering of a register loop. MOP trades a configuration
/// sequence for a bounded instruction footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopStrategy {
    Auto,
    Unroll,
    Replay,
    Mop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayPlan {
    strategy: LoopStrategy,
    body: u32,
    count: u32,
    copies: u32,
    first: u32,
}
impl ReplayPlan {
    const UNROLL_WORDS: u32 = 32;
    pub const fn new(body: u32, count: u32, strategy: LoopStrategy) -> Option<Self> {
        Self::at(body, count, strategy, 0)
    }
    pub const fn at(body: u32, count: u32, requested: LoopStrategy, first: u32) -> Option<Self> {
        if count < 2 || count > 1024 || ReplaySpan::new(first, body).is_none() {
            return None;
        }
        let (strategy, copies) = match requested {
            // Up through one full record, unrolling avoids the
            // expander startup. Above it, prefer fewer issue words.
            LoopStrategy::Auto if body * count <= Self::UNROLL_WORDS => (LoopStrategy::Unroll, 1),
            LoopStrategy::Auto => {
                // Multiple iterations in one record, and a shorter
                // playback of its prefix for the final partial group.
                let cap = ReplaySpan::CAPACITY - first;
                let mut n = 1;
                let mut best = 1;
                let mut cost = u32::MAX;
                while n * body <= cap && n < count {
                    let words = n * body + count.div_ceil(n);
                    if words < cost {
                        cost = words;
                        best = n;
                    }
                    n += 1;
                }
                // MOP costs about 35 cycles of setup on Blackhole.
                // Keep this below 1% of the ideal issue interval, and
                // trade setup for code space only beyond 1 KiB of words.
                if cost > 256 && body * count >= 4096 {
                    (LoopStrategy::Mop, 1)
                } else {
                    (LoopStrategy::Replay, best)
                }
            }
            LoopStrategy::Unroll if body * count > 4096 => return None,
            other => (other, 1),
        };
        Some(Self {
            strategy,
            body,
            count,
            copies,
            first,
        })
    }
    pub const fn strategy(self) -> LoopStrategy {
        self.strategy
    }
    pub const fn copies(self) -> u32 {
        self.copies
    }
    pub const fn plays(self) -> u32 {
        if matches!(self.strategy, LoopStrategy::Unroll) {
            0
        } else {
            self.count / self.copies - 1
        }
    }
    pub const fn span(self) -> Option<ReplaySpan> {
        if matches!(self.strategy, LoopStrategy::Unroll) {
            None
        } else {
            ReplaySpan::new(self.first, self.copies * self.body)
        }
    }
    pub const fn tail(self) -> Option<ReplaySpan> {
        ReplaySpan::new(self.first, (self.count % self.copies) * self.body)
    }
    /// Counts emitted Tensix instructions, excluding surrounding loads,
    /// stores and scalar setup for MOP.
    pub const fn issued_words(self) -> u32 {
        match self.strategy {
            LoopStrategy::Unroll => self.body * self.count,
            LoopStrategy::Mop => self.body + 2,
            _ => self.body * self.copies + self.count.div_ceil(self.copies),
        }
    }
}
