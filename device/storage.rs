/// Physical order inside a packed tensor. Tile32 stores four row-major
/// 16x16 faces, in the order upper left, upper right, lower left, lower right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Order {
    RowMajor,
    ColumnMajor,
    Tile32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Consecutive pages rotate over eight GDDR6 banks.
    Interleaved { first: u8 },
    /// A contiguous range of pages per bank, starting at first and wrapping.
    Sharded { first: u8, banks: u8 },
    /// Every bank holds a complete, identical copy.
    Replicated,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Storage {
    pub order: Order,
    pub placement: Placement,
    pub rounding: BfpRounding,
}
impl Storage {
    pub const fn new(order: Order) -> Self {
        Self {
            order,
            placement: Placement::Interleaved { first: 0 },
            rounding: BfpRounding::NearestEven,
        }
    }
    pub const fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }
    pub const fn rounding(mut self, rounding: BfpRounding) -> Self {
        self.rounding = rounding;
        self
    }
}
impl Default for Storage {
    fn default() -> Self {
        Self::new(Order::Tile32)
    }
}
impl Order {
    pub(crate) fn coordinates(self, m: u32, n: u32, page: u32, i: u32) -> (u32, u32) {
        match self {
            Self::RowMajor => {
                let linear = page * 1024 + i;
                (linear / n, linear % n)
            }
            Self::ColumnMajor => {
                let linear = page * 1024 + i;
                (linear % m, linear / m)
            }
            Self::Tile32 => {
                let cols = n.div_ceil(32);
                (
                    page / cols * 32 + (i / 512) * 16 + i / 16 % 16,
                    page % cols * 32 + (i / 256 % 2) * 16 + i % 16,
                )
            }
        }
    }
    pub(crate) fn location(self, m: u32, n: u32, r: u32, c: u32) -> (u32, u32) {
        let index = match self {
            Self::RowMajor => r * n + c,
            Self::ColumnMajor => c * m + r,
            Self::Tile32 => {
                return (
                    r / 32 * n.div_ceil(32) + c / 32,
                    (r / 16 % 2) * 512 + (c / 16 % 2) * 256 + (r % 16) * 16 + c % 16,
                );
            }
        };
        (index / 1024, index % 1024)
    }
}
impl Placement {
    pub const fn copies(self) -> u32 {
        if matches!(self, Self::Replicated) {
            8
        } else {
            1
        }
    }
    pub(crate) fn address(self, page: u32, pages: u32, copy: u32) -> (u32, u32) {
        match self {
            Self::Interleaved { first } => ((page + first as u32) % 8, page / 8),
            Self::Sharded { first, banks } => {
                let chunk = pages.div_ceil(banks as u32);
                ((first as u32 + page / chunk) % 8, page % chunk)
            }
            Self::Replicated => (copy, page),
        }
    }
}
