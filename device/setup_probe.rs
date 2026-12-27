//! One-shot setup for verified recipients. No access to PCIe or GDDR6.
//! Expand a checked host buffer base and tile mask into descriptors in
//! local memory. Install with acknowledged writes. Gather each row and
//! the two checked program words into separate local storage.
use super::probe_common::{fence, read, require, write, xy};

const N: u32 = 0xffb2_0000;
const R: u32 = N;
const W: u32 = N + 0x800;
const WRITE_ID: u32 = 11;
const READ_ID: u32 = 12;
const IN: u32 = 0xc000;
const OUT: u32 = 0xde00;
const PARAM: u32 = 0xfc00;
const ENDS: u32 = 0xb080;
const DESC: u32 = 0xbfc0;

fn pending(id: u32) -> u32 {
    read(N + 0x240 + id * 4) & 255
}
fn drain(id: u32) {
    fence();
    while pending(id) != 0 {}
    fence();
}
fn issue(cmd: u32, source: u32, dest: u32, len: u32) {
    write(cmd, source);
    write(cmd + 12, dest);
    write(cmd + 32, len);
    fence();
    write(cmd + 64, 1);
    while read(cmd + 64) != 0 {}
}

pub fn verify(tile: u32, request: u32) -> u32 {
    let count = request >> 16;
    let len = request & 0xffff;
    require(count > 0 && count <= tile && tile < 120);
    require((0x410..=0xb000).contains(&len) && len & 3 == 0);
    require(read(0xb038) == !request && read(0xb03c) == !tile);
    require(read(N + 0x100) & 0x15000 == 0x4000);
    require(pending(READ_ID) == 0 && pending(WRITE_ID) == 0);
    require(read(R + 64) == 0 && read(W + 64) == 0);
    // Build the complete list before the first remote write. The only
    // remote targets are selected L1 descriptors, never PCIe addresses.
    let lo = read(PARAM);
    let hi = read(PARAM + 4);
    require(read(PARAM + 8) == !lo && read(PARAM + 12) == !hi);
    require(lo & 511 == 0 && hi >> 26 == 4);
    require(read(PARAM + 48) == request && read(PARAM + 52) == !request);
    require(read(PARAM + 56) == tile && read(PARAM + 60) == !tile);
    let mut row = IN;
    for j in 0..4 {
        let mut mask = read(PARAM + 16 + j * 4);
        require(read(PARAM + 32 + j * 4) == !mask);
        let mut peer = j * 32;
        while mask != 0 {
            if mask & 1 != 0 {
                require(peer < tile);
                let low = lo.wrapping_add(peer * 512);
                let high = hi + u32::from(low < lo);
                write(row, low);
                write(row + 4, high);
                write(row + 8, !low);
                write(row + 12, !high);
                write(row + 16, peer);
                write(row + 20, !peer);
                for k in 6..16 {
                    write(row + k * 4, 0);
                }
                row += 64;
            }
            mask >>= 1;
            peer += 1;
        }
    }
    require(row == IN + count * 64);
    fence();
    let reads = read(N + 0x214);
    let replies = read(N + 0x208);
    let writes = read(N + 0x228);
    let acks = read(N + 0x204);
    for cmd in [R, W] {
        write(cmd + 4, 0);
        write(cmd + 16, 0);
        write(cmd + 36, 0);
    }
    write(R + 20, xy(tile));
    write(R + 24, READ_ID << 10);
    write(R + 28, 0x10);
    write(W + 8, xy(tile));
    write(W + 24, WRITE_ID << 10);
    write(W + 28, 0x12);
    let mut start = 0;
    while start < count {
        // At most eight writes and 24 reads on a single NIU.
        let end = (start + 8).min(count);
        for i in start..end {
            let row = IN + i * 64;
            write(W + 20, xy(read(row + 16)));
            issue(W, row, DESC, 64);
        }
        drain(WRITE_ID);
        for i in start..end {
            write(R + 8, xy(read(IN + 64 * i + 16)));
            issue(R, DESC, OUT + i * 64, 64);
            let dest = ENDS + i * 32;
            issue(R, 12, dest + 12, 4);
            let tail = len - 4;
            // L1-to-L1 reads require matching offsets modulo 16.
            issue(R, tail, dest + 16 + (tail & 15), 4);
        }
        drain(READ_ID);
        start = end;
    }
    require(read(N + 0x214).wrapping_sub(reads) == 3 * count);
    require(read(N + 0x208).wrapping_sub(replies) == 3 * count);
    require(read(N + 0x228).wrapping_sub(writes) == count);
    require(read(N + 0x204).wrapping_sub(acks) == count);
    // All reads and writes have drained. Reuse the source descriptor
    // buffer for the compact replies. The two program words are gathered
    // at their original offsets modulo 16.
    for i in 0..count {
        let row = core::array::from_fn(|k| read(OUT + i * 64 + k as u32 * 4));
        let pair = ENDS + i * 32;
        let head = read(pair + 12);
        let tail = read(pair + 16 + ((len - 4) & 15));
        for (k, v) in reply(row, head, tail).into_iter().enumerate() {
            write(IN + i * 32 + k as u32 * 4, v);
        }
    }
    fence();
    request
}
