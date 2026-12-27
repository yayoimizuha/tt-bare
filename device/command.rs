// Shared by the host and direct-launch entry. The low 25 bits count
// submissions. Bits 25..28 describe immutable argument lines. Bits 29
// and 30 request a multicast table or a batch, respectively.
pub const BATCH: u32 = 1 << 30;
pub const PACKED: u32 = 1 << 29;
pub const EXTRA_SHIFT: u32 = 25;
pub const REDUCTION: u32 = 15;
pub const MASK: u32 = 0x81ff_ffff;
pub const TABLE: usize = 0xb800;
pub const DESCRIPTOR: usize = 0xbfc0;

// In a packed extended request the common header can carry words 14,
// 15. This frees two entries in each table row for per-worker metadata.
// Only fixed, immutable input words may be overwritten before validation.
// Never accept a destination address or offset from the command stream.
pub const PROJECTED: u32 = 0x41cb_3a16;
#[inline(always)]
pub fn columns(kind: u32) -> [usize; 2] {
    if kind == REDUCTION {
        [23, 25] // parent and network
    } else {
        [14, 17] // worker rank and network
    }
}

#[inline(always)]
pub fn guard(ticket: u32, i: usize, [arg, a, b]: [u32; 3]) -> u32 {
    ticket ^ i as u32 ^ arg.rotate_left(7) ^ a.rotate_left(11) ^ b.rotate_left(17)
}

// Guard control words against stale mailboxes. Local flags are clear at
// launch. Reduction peers can already be updating words 32..88 when a
// parent starts, so those flags must not be part of its input checksum.
#[inline]
pub fn signature(kind: u32, mut read: impl FnMut(usize) -> u32) -> u32 {
    let mut v = 0x91e1_0da5u32;
    let mut consume = |idx| v = (v ^ read(idx)).wrapping_mul(0x0100_0193);
    if kind == REDUCTION {
        for i in 16..32 {
            consume(i);
        }
        for i in 88..96 {
            consume(i);
        }
    } else {
        for i in 16..16 + kind as usize * 16 {
            consume(i);
        }
    }
    v
}
