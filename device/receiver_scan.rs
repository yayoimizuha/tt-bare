//! Read NoC 0 receiver configuration, using a single BRISC initiator.
//! The four registers are read-only for the duration of a scan.
use super::probe_common::{fence, read, require, write, xy};

const BASE: u32 = 0xffb2_0000;
const ID: u32 = 12;
const COUNT: u32 = BASE + 0x240 + ID * 4;
const OUT: u32 = 0xb800;
pub fn scan(tile: u32, first: u32, count: u32) -> u32 {
    require(tile < 120 && first < 120 && count > 0 && count <= 120 - first);
    require(read(BASE + 0x100) & 0x15000 == 0x4000);
    require(read(COUNT) & 255 == 0 && read(BASE + 64) == 0);
    let requests = read(BASE + 0x214);
    let responses = read(BASE + 0x208);
    write(BASE + 4, 0);
    write(BASE + 16, 0);
    write(BASE + 20, xy(tile));
    write(BASE + 24, ID << 10);
    write(BASE + 28, 0x10);
    write(BASE + 32, 4);
    write(BASE + 36, 0);
    let mut pos = OUT;
    for i in 0..count {
        write(BASE + 8, xy(first + i));
        for reg in [0x44, 0x100, 0x108, 0x110] {
            write(BASE, BASE + reg);
            write(BASE + 12, pos);
            fence();
            write(BASE + 64, 1);
            while read(BASE + 64) != 0 {}
            pos += 4;
        }
        // Sole initiator. At most 32 responses before the next drain
        // of the 8-bit transaction counter, all to disjoint words.
        if i & 7 == 7 || i + 1 == count {
            fence();
            while read(COUNT) & 255 != 0 {}
            fence();
        }
    }
    require(read(BASE + 0x214).wrapping_sub(requests) == count * 4);
    require(read(BASE + 0x208).wrapping_sub(responses) == count * 4);
    pos - OUT
}
