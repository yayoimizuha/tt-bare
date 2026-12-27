// Shared translated worker coordinates. Logical tile indices run in row-major
// order even when the physical path passes harvested columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mesh {
    first: u32,
    rows: u32,
    cols: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Mesh {
    pub const ALL: Self = Self {
        first: 0,
        rows: 10,
        cols: 12,
    };
    pub const fn new(first: u32, rows: u32, cols: u32) -> Result<Self> {
        if first >= 120
            || rows == 0
            || cols == 0
            || rows > 10 - first / 12
            || cols > 12 - first % 12
        {
            return Err(InvalidRange);
        }
        Ok(Self { first, rows, cols })
    }
    pub const fn row(tile: u32) -> Result<Self> {
        Self::new(tile - tile % 12, 1, 12)
    }
    pub const fn column(tile: u32) -> Result<Self> {
        if tile >= 120 {
            return Err(InvalidRange);
        }
        Self::new(tile % 12, 10, 1)
    }
    pub const fn rows(self) -> u32 {
        self.rows
    }
    pub const fn cols(self) -> u32 {
        self.cols
    }
    pub const fn size(self) -> u32 {
        self.rows * self.cols
    }
    pub const fn at(self, rank: u32) -> Result<u32> {
        if rank >= self.size() {
            return Err(InvalidRange);
        }
        Ok(self.first + rank / self.cols * 12 + rank % self.cols)
    }
    pub const fn rank(self, tile: u32) -> Result<u32> {
        if tile < self.first || tile >= 120 {
            return Err(InvalidRange);
        }
        let i = tile - self.first;
        if i / 12 >= self.rows || i % 12 >= self.cols {
            return Err(InvalidRange);
        }
        Ok(i / 12 * self.cols + i % 12)
    }
    pub const fn first(self) -> u32 {
        self.first
    }
    pub const fn last(self) -> u32 {
        self.first + 12 * (self.rows - 1) + self.cols - 1
    }
    pub const fn address(self, noc: Noc) -> u32 {
        let (lo, hi) = (coord(self.first()), coord(self.last()));
        match noc {
            Noc::Zero => lo << 12 | hi,
            Noc::One => hi << 12 | lo,
        }
    }
    #[cfg(any(target_arch = "riscv32", test))]
    fn contains_xy(self, xy: u32) -> bool {
        let (lo, hi) = (coord(self.first()), coord(self.last()));
        xy >= lo && xy <= hi && xy & 63 >= lo & 63 && xy & 63 <= hi & 63
    }
}

#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn rectangles() {
    assert!(Mesh::row(u32::MAX).is_err());
    assert!(Mesh::column(120).is_err());
    assert!(Mesh::new(11, 1, 2).is_err());
    for i in 0..120 {
        for h in 1..=10 - i / 12 {
            for w in 1..=12 - i % 12 {
                let r = Mesh::new(i, h, w).unwrap();
                let addr = r.address(Noc::Zero);
                assert_eq!(r.address(Noc::One), (addr >> 12) | ((addr & 4095) << 12));
                assert_eq!(r.at(0).unwrap(), i);
                assert_eq!(r.at(h * w - 1).unwrap(), r.last());
                assert!(r.at(h * w).is_err());
                for t in 0..120 {
                    assert_eq!(r.contains_xy(coord(t)), r.rank(t).is_ok());
                    if let Ok(rank) = r.rank(t) {
                        assert_eq!(r.at(rank).unwrap(), t)
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broadcast {
    Multicast(Axis),
    Unicast,
    Ring,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gather {
    Pairwise,
    Ring,
    Multicast(Axis),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combine {
    WrappingAdd,
    Min,
    Max,
    Xor,
    And,
    Or,
}
impl Combine {
    #[inline(always)]
    pub fn apply(self, x: u32, y: u32) -> u32 {
        match self {
            Self::WrappingAdd => x.wrapping_add(y),
            Self::Min => x.min(y),
            Self::Max => x.max(y),
            Self::Xor => x ^ y,
            Self::And => x & y,
            Self::Or => x | y,
        }
    }
}
/// Seven dissemination rounds, one atomic reply slot and one ring token.
/// Each slot occupies a full flit and must be zero before the first use.
pub const GROUP_BYTES: u32 = 9 * 64;
impl Mesh {
    pub fn shard(self, block: Local, rank: u32) -> Result<Local> {
        if !block.bytes.is_multiple_of(64 * self.size()) || rank >= self.size() {
            return Err(InvalidRange);
        }
        let bytes = block.bytes / self.size();
        block.slice(bytes * rank, bytes)
    }
    #[cfg(any(test, target_arch = "riscv32"))]
    fn forward(self, rank: u32, n: Noc, delta: u32) -> u32 {
        let size = self.size();
        let fwd = if n == Noc::Zero { delta } else { size - delta };
        (rank + fwd) % size
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn ring_order_and_shards() {
    let r = Mesh::new(17, 3, 6).unwrap();
    let buf = Local::new(0x10000, r.size() * 128).unwrap();
    assert_eq!(r.shard(buf, 17).unwrap().offset(), 0x10000 + 17 * 128);
    assert!(r.shard(buf, 18).is_err());
    assert!(r.shard(buf.slice(0, 128).unwrap(), 0).is_err());
    for n in [Noc::Zero, Noc::One] {
        for rank in 0..r.size() {
            let mut seen = 0;
            for k in 0..r.size() {
                let blk = r.forward(rank, n, r.size() - k);
                seen |= 1 << blk;
                if k > 0 {
                    let prev = r.forward(rank, n, r.size() - 1);
                    assert_eq!(blk, r.forward(prev, n, r.size() - k + 1));
                }
            }
            assert_eq!(seen, (1 << r.size()) - 1);
        }
    }
}
