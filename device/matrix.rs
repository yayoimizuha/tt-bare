// Host and device share the layout contract. A conventional left operand
// enters SrcB. The conventional right operand enters SrcA.
use super::{Dram, Local, Noc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Format {
    F16 = 1,
    Bf16 = 5,
    Bfp8 = 6,
    Bfp4 = 7,
    Fp8 = 10,
    I8 = 14,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Fidelity {
    LoFi = 1,
    HiFi2,
    HiFi3,
    HiFi4,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    Depth,
    Unsupported,
    TooSmall,
    Size,
    Overlap,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Left(Local);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Right(Local);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Output(Local);
macro_rules! port {
    ($name:ident) => {
        impl $name {
            pub const fn new(region: Local) -> Self {
                Self(region)
            }
            pub const fn region(self) -> Local {
                self.0
            }
        }
    };
}
port!(Left);
port!(Right);
port!(Output);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub(super) format: Format,
    pub(super) fidelity: Fidelity,
    pub(super) depth: u32,
    pub(super) a: Left,
    pub(super) b: Right,
    pub(super) c: Output,
}
impl Fidelity {
    pub const fn phases(self) -> u32 {
        self as u32
    }
    pub const fn new(count: u32) -> Option<Self> {
        match count {
            1 => Some(Self::LoFi),
            2 => Some(Self::HiFi2),
            3 => Some(Self::HiFi3),
            4 => Some(Self::HiFi4),
            _ => None,
        }
    }
}
impl Format {
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::F16),
            5 => Some(Self::Bf16),
            6 => Some(Self::Bfp8),
            7 => Some(Self::Bfp4),
            10 => Some(Self::Fp8),
            14 => Some(Self::I8),
            _ => None,
        }
    }
    pub const fn supports(self, f: Fidelity) -> bool {
        match self {
            Self::Bfp8 => matches!(f, Fidelity::LoFi | Fidelity::HiFi2),
            Self::Bfp4 | Self::Fp8 => matches!(f, Fidelity::LoFi),
            Self::I8 => matches!(f, Fidelity::HiFi4),
            Self::F16 | Self::Bf16 => true,
        }
    }
    pub const fn header_bytes(self, k: u32) -> u32 {
        match self {
            Self::Bfp8 | Self::Bfp4 => 4 * k,
            _ => 0,
        }
    }
    pub const fn bytes(self, k: u32) -> u32 {
        self.header_bytes(k)
            + k * match self {
                Self::Bfp4 => 32,
                Self::F16 | Self::Bf16 => 128,
                _ => 64,
            }
    }
}
impl Tile {
    pub const OUTPUT_BYTES: u32 = 64 * 64 * 4;
    pub fn new(
        format: Format,
        fidelity: Fidelity,
        depth: u32,
        a: Left,
        b: Right,
        c: Output,
    ) -> Result<Self, LayoutError> {
        if !(16..=1024).contains(&depth) || !depth.is_multiple_of(16) {
            return Err(LayoutError::Depth);
        }
        if !format.supports(fidelity) {
            return Err(LayoutError::Unsupported);
        }
        let len = format.bytes(depth);
        if a.0.bytes() < len || b.0.bytes() < len || c.0.bytes() < Self::OUTPUT_BYTES {
            return Err(LayoutError::TooSmall);
        }
        let ranges = [a.0, b.0, c.0];
        for (i, r) in ranges.iter().enumerate() {
            if ranges[..i]
                .iter()
                .any(|s| r.offset() < s.offset() + s.bytes() && s.offset() < r.offset() + r.bytes())
            {
                return Err(LayoutError::Overlap);
            }
        }
        Ok(Self {
            format,
            fidelity,
            depth,
            a,
            b,
            c,
        })
    }
    pub const fn format(self) -> Format {
        self.format
    }
    pub const fn fidelity(self) -> Fidelity {
        self.fidelity
    }
    pub const fn depth(self) -> u32 {
        self.depth
    }
    pub const fn left(self) -> Left {
        self.a
    }
    pub const fn right(self) -> Right {
        self.b
    }
    pub const fn output(self) -> Output {
        self.c
    }
    /// Linear element index within the payload after any exponent header.
    pub const fn left_index(self, row: u32, k: u32) -> usize {
        assert!(row < 64 && k < self.depth);
        (k / 16 * 1024 + row * 16 + k % 16) as usize
    }
    pub const fn right_index(self, k: u32, col: u32) -> usize {
        assert!(col < 64 && k < self.depth);
        (k / 16 * 1024 + col / 16 * 256 + k % 16 * 16 + col % 16) as usize
    }
    /// Word index of a packed 32-bit result.
    pub const fn output_index(row: u32, col: u32) -> usize {
        assert!(row < 64 && col < 64);
        (row / 8 * 512 + col / 16 * 128 + row % 8 * 16 + col % 16) as usize
    }
}
/// One product with two already packed operands in GDDR6. The order is
/// always left, right, output, including for the choice of NoC.
#[derive(Debug, Clone, Copy)]
pub struct Gddr {
    local: Tile,
    a: Dram,
    b: Dram,
    c: Dram,
    noc: [Noc; 3],
}
impl Tile {
    pub fn in_gddr(self, a: Dram, b: Dram, c: Dram, noc: [Noc; 3]) -> Result<Gddr, LayoutError> {
        let bytes = self.format.bytes(self.depth);
        if a.0.bytes != bytes || b.0.bytes != bytes || c.0.bytes != Self::OUTPUT_BYTES {
            return Err(LayoutError::Size);
        }
        for input in [a.0, b.0] {
            if input.intersects(c.0) {
                return Err(LayoutError::Overlap);
            }
        }
        Ok(Gddr {
            local: self,
            a,
            b,
            c,
            noc,
        })
    }
}
impl Gddr {
    pub const fn tile(self) -> Tile {
        self.local
    }
    pub const fn buffers(self) -> [Dram; 3] {
        [self.a, self.b, self.c]
    }
    pub const fn networks(self) -> [Noc; 3] {
        self.noc
    }
}

/// Streaming BF16 64×128×64 products. Each operand and FP32 result
/// occupies one 16 KiB slot. The output stream retains every product.
#[derive(Clone, Copy, Debug)]
pub struct NegStream {
    tile: Tile,
    control: Local,
    buffers: [Dram; 3],
    count: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamMode {
    Copy,
    Matrix,
    Negate,
    Serial,
    Overlap,
    Resident,
}
impl NegStream {
    pub const fn tile(self) -> Tile {
        self.tile
    }
    pub const fn control(self) -> Local {
        self.control
    }
    pub const fn buffers(self) -> [Dram; 3] {
        self.buffers
    }
    pub const fn count(self) -> u32 {
        self.count
    }
    pub fn new(
        tile: Tile,
        control: Local,
        buffers: [Dram; 3],
        count: u32,
    ) -> Result<Self, LayoutError> {
        if tile.format != Format::Bf16 || tile.depth != 128 {
            return Err(LayoutError::Unsupported);
        }
        let bytes = count
            .checked_mul(Tile::OUTPUT_BYTES)
            .ok_or(LayoutError::Size)?;
        if count == 0 || buffers.iter().any(|b| b.bytes() != bytes) {
            return Err(LayoutError::Size);
        }
        let regions = [tile.a.0, tile.b.0, tile.c.0];
        if control.bytes() < 256 || regions.iter().any(|r| r.bytes() < bytes) {
            return Err(LayoutError::TooSmall);
        }
        if regions.iter().any(|r| r.on(0).intersects(control.on(0)))
            || buffers[..2].iter().any(|r| r.0.intersects(buffers[2].0))
        {
            return Err(LayoutError::Overlap);
        }
        Ok(Self {
            tile,
            control,
            buffers,
            count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn factors_and_layout() {
        let a = Left::new(Local::new(0x20000, 0x11000).unwrap());
        let b = Right::new(Local::new(0x40000, 0x11000).unwrap());
        let c = Output::new(Local::new(0x60000, 0x4000).unwrap());
        let make = |k| Tile::new(Format::Bfp8, Fidelity::LoFi, k, a, b, c);
        for k in [0, 15, 17, 1040, u32::MAX] {
            assert_eq!(make(k), Err(LayoutError::Depth))
        }
        let alias = Output::new(Local::new(0x30000, 0x4000).unwrap());
        assert_eq!(
            Tile::new(Format::Bfp8, Fidelity::LoFi, 16, a, b, alias),
            Err(LayoutError::Overlap)
        );
        assert_eq!(
            Tile::new(
                Format::Bfp8,
                Fidelity::LoFi,
                16,
                a,
                b,
                Output::new(Local::new(0x60000, 64).unwrap())
            ),
            Err(LayoutError::TooSmall)
        );
        for k in [16, 128, 1008, 1024] {
            let t = make(k).unwrap();
            let mut left = alloc::vec![false;64*k as usize];
            let mut right = left.clone();
            let mut out = [false; 4096];
            for i in 0..64 {
                for j in 0..k {
                    assert!(!core::mem::replace(&mut left[t.left_index(i, j)], true));
                    assert!(!core::mem::replace(&mut right[t.right_index(j, i)], true))
                }
                for j in 0..64 {
                    assert!(!core::mem::replace(
                        &mut out[Tile::output_index(i, j)],
                        true
                    ))
                }
            }
        }
    }

    #[test]
    fn stream_layout() {
        let slot = |a| Local::new(a, 32768).unwrap();
        let tile = Tile::new(
            Format::Bf16,
            Fidelity::HiFi4,
            128,
            Left::new(slot(0x20000)),
            Right::new(slot(0x30000)),
            Output::new(slot(0x40000)),
        )
        .unwrap();
        let control = Local::new(0x10000, 256).unwrap();
        let buffers = [0, 1, 2].map(|bank| Dram::new(bank, 0x4000000, 32768).unwrap());
        let plan = NegStream::new(tile, control, buffers, 2).unwrap();
        assert_eq!(plan.count(), 2);
        for count in [0, 1, u32::MAX] {
            assert_eq!(
                NegStream::new(tile, control, buffers, count).unwrap_err(),
                LayoutError::Size
            );
        }
        assert_eq!(
            NegStream::new(tile, slot(0x20000), buffers, 2).unwrap_err(),
            LayoutError::Overlap
        );
        let mut alias = buffers;
        alias[2] = Dram::via(0, 2, 0x4000040, 32768).unwrap();
        assert_eq!(
            NegStream::new(tile, control, alias, 2).unwrap_err(),
            LayoutError::Overlap
        );
        assert_eq!(
            NegStream::new(tile, control.slice(0, 64).unwrap(), buffers, 2).unwrap_err(),
            LayoutError::TooSmall
        );
    }
}
