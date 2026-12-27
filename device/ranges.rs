// Typed ranges used by host layout planning and the identical RV32 kernels.
// Region handles carry coordinates and byte extents, never host pointers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    InvalidRange,
    Busy,
    Exhausted,
    Stale,
    UnsupportedFifo,
}
type Result<T> = core::result::Result<T, TransferError>;
use TransferError::*;
const L1_START: u32 = 0x10000;
const L1_END: u32 = 0x180000;
const DRAM_START: u32 = 0x04000000;
const DRAM_END: u32 = 4_000_000_000;
#[cfg(any(target_arch = "riscv32", test))]
const MAX_PACKETS: u32 = 8;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noc {
    Zero,
    One,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    xy: u32,
    start: u32,
    bytes: u32,
}
impl Span {
    const fn valid(start: u32, bytes: u32, lo: u32, hi: u32) -> bool {
        start >= lo && start < hi && bytes != 0 && bytes <= hi - start && (start | bytes) & 63 == 0
    }
    fn intersects(self, other: Self) -> bool {
        fn canonical(xy: u32) -> u32 {
            // Ports 0, 1 and 2 of each GDDR6 bank share all addresses.
            if xy & 63 >= 17 {
                xy - (((xy >> 6) % 3) << 6)
            } else {
                xy
            }
        }
        canonical(self.xy) == canonical(other.xy)
            && self.start < other.start + other.bytes
            && other.start < self.start + self.bytes
    }
}
const fn coord(tile: u32) -> u32 {
    (tile % 12 + if tile % 12 < 7 { 1 } else { 3 }) | ((tile / 12 + 2) << 6)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    offset: u32,
    bytes: u32,
}
impl Local {
    pub const fn new(offset: u32, bytes: u32) -> Result<Self> {
        if !Span::valid(offset, bytes, L1_START, L1_END) {
            return Err(InvalidRange);
        }
        Ok(Self { offset, bytes })
    }
    pub const fn offset(self) -> u32 {
        self.offset
    }
    pub const fn bytes(self) -> u32 {
        self.bytes
    }
    pub const fn slice(self, offset: u32, len: u32) -> Result<Self> {
        if !Span::valid(offset, len, 0, self.bytes) {
            return Err(InvalidRange);
        }
        Self::new(self.offset + offset, len)
    }
    fn on(self, xy: u32) -> Span {
        Span {
            xy,
            start: self.offset,
            bytes: self.bytes,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peer(Span);
impl Peer {
    pub fn new(tile: u32, region: Local) -> Result<Self> {
        if tile >= 120 {
            return Err(InvalidRange);
        }
        Ok(Self(region.on(coord(tile))))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dram(Span);
impl Dram {
    pub const fn bank(self) -> u32 {
        ((self.0.xy & 63) - 17) * 4 + ((self.0.xy >> 6) - 12) / 3
    }
    pub const fn port(self) -> u32 {
        (self.0.xy >> 6) % 3
    }
    pub const fn address(self) -> u32 {
        self.0.start
    }
    pub const fn bytes(self) -> u32 {
        self.0.bytes
    }
    pub const fn new(bank: u32, address: u32, bytes: u32) -> Result<Self> {
        Self::via(bank, 0, address, bytes)
    }
    /// A 64-byte-aligned subrange on the same physical bank and port.
    pub const fn slice(self, offset: u32, len: u32) -> Result<Self> {
        if !Span::valid(offset, len, 0, self.bytes()) {
            return Err(InvalidRange);
        }
        Self::via(self.bank(), self.port(), self.address() + offset, len)
    }
    /// All three ports of a bank alias the same storage.
    pub const fn via(bank: u32, port: u32, address: u32, bytes: u32) -> Result<Self> {
        if bank >= 8 || port >= 3 || !Span::valid(address, bytes, DRAM_START, DRAM_END) {
            return Err(InvalidRange);
        }
        Ok(Self(Span {
            xy: (17 + bank / 4) | ((12 + 3 * (bank % 4) + port) << 6),
            start: address,
            bytes,
        }))
    }
}
#[derive(Clone, Copy)]
pub struct Remote(Span);
impl Remote {
    pub const fn bytes(self) -> u32 {
        self.0.bytes
    }
}
impl From<Peer> for Remote {
    fn from(v: Peer) -> Self {
        Self(v.0)
    }
}
impl From<Dram> for Remote {
    fn from(v: Dram) -> Self {
        Self(v.0)
    }
}

/// A static, monotone layout. Capacity checks are also usable in const code.
pub struct L1Layout {
    next: u32,
}
impl Default for L1Layout {
    fn default() -> Self {
        Self::new()
    }
}
impl L1Layout {
    pub const fn new() -> Self {
        Self { next: L1_START }
    }
    pub const fn used(&self) -> u32 {
        self.next - L1_START
    }
    pub const fn allocate(&mut self, bytes: u32, align: u32) -> Result<Local> {
        if align < 64 || !align.is_power_of_two() || align > L1_END {
            return Err(InvalidRange);
        }
        let addr = (self.next + align - 1) & !(align - 1);
        if !Span::valid(addr, bytes, L1_START, L1_END) {
            return Err(InvalidRange);
        }
        self.next = addr + bytes;
        Ok(Local {
            offset: addr,
            bytes,
        })
    }
    pub const fn circular<const N: usize>(&mut self, bytes: u32) -> Result<Circular<N>> {
        if bytes & 63 != 0
            || N == 0
            || N >= (L1_END / 64) as usize
            || bytes > (L1_END - L1_START) / N as u32
        {
            return Err(InvalidRange);
        }
        match self.allocate(bytes * N as u32, 64) {
            Ok(range) if bytes & 63 == 0 => Ok(Circular {
                range,
                bytes,
                index: 0,
            }),
            _ => Err(InvalidRange),
        }
    }
}
pub struct Circular<const N: usize> {
    range: Local,
    bytes: u32,
    index: usize,
}
impl<const N: usize> Circular<N> {
    pub fn at(&self, i: usize) -> Result<Local> {
        if i >= N {
            return Err(InvalidRange);
        }
        self.range.slice(i as u32 * self.bytes, self.bytes)
    }
    pub fn advance(&mut self) -> Local {
        let slot = self.at(self.index).unwrap();
        self.index = (self.index + 1) % N;
        slot
    }
}

/// Acknowledged unicast operations on the first word of an L1 slot.
/// Increment wraps within the low `bits` and preserves the remaining bits.
/// Compare-and-swap compares the entire word with a four-bit immediate.
#[derive(Debug, Clone, Copy)]
pub enum AtomicOp {
    Add(u32),
    AddLow { bits: u8, increment: u32 },
    CompareSwap { expected: u8, value: u8 },
}
impl AtomicOp {
    pub const fn encode(self) -> Result<(u32, u32)> {
        match self {
            Self::Add(v) => Ok((0x1000 | (31 << 2), v)),
            Self::AddLow {
                bits: bits @ 1..=32,
                increment,
            } => Ok((0x1000 | ((bits as u32 - 1) << 2), increment)),
            Self::CompareSwap { expected, value } if expected < 16 && value < 16 => {
                Ok((0x4000 | ((expected as u32) << 2) | ((value as u32) << 6), 0))
            }
            _ => Err(InvalidRange),
        }
    }
}
/// Modular comparison, assuming producer and consumer differ by less
/// than half the 32-bit sequence space.
pub const fn reached(current: u32, target: u32) -> bool {
    current.wrapping_sub(target) < (1 << 31)
}
