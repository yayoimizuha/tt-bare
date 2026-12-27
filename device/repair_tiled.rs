// Guarded overlay only. The transposed copy of B was consumed by the
// encoder and is now output space. Reload the original Tiled B for each
// exact correction. This function tail-calls back to the caller of load_pair.
// Its channel ABI is the same as device/shared/load_pair.s.
use core::ptr::{read_volatile, write_volatile};

#[inline(always)]
fn get(addr: u32) -> u32 {
    unsafe { read_volatile(addr as *const u32) }
}
#[inline(always)]
fn put(addr: u32, v: u32) {
    unsafe { write_volatile(addr as *mut u32, v) }
}
#[inline(always)]
fn fence() {
    unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn tiled_column(
    channel: u32,
    panel: u32,
    col: u32,
    _right: u32,
    mut dst: u32,
    start: u32,
    end: u32,
) {
    const CTRL: u32 = 0xb000;
    // Exchange mailboxes end at 0xbbff, scales start at 0xc000.
    const TEMP: u32 = CTRL + 0xc00;
    let base = get(CTRL + 120 * 4);
    let k = get(CTRL + 121 * 4);
    let n = get(CTRL + 122 * 4);
    let noc = get(channel);
    let me = get(channel + 4);
    let id = get(channel + 20);
    let mut r = start * 8;
    while r < end * 8 {
        if r * 128 >= k || panel * 128 + col >= n {
            for x in 0..256 {
                put(dst + x * 4, 0);
            }
        } else {
            let block = r * n.div_ceil(128) + panel;
            let b = block % 8;
            let from = (17 + b / 4) | ((12 + 3 * (b % 4)) << 6);
            let mut addr = base + (block / 8) * 131072 + (col / 8) * 64;
            // Each invocation has exclusive use of the read command buffer.
            put(noc + 24, id << 10);
            fence();
            for group in 0..16 {
                for j in 0..8 {
                    put(noc, addr);
                    put(noc + 4, 0);
                    put(noc + 8, from);
                    put(noc + 12, TEMP + j * 64);
                    put(noc + 16, 0);
                    put(noc + 20, me);
                    put(noc + 28, 0x10);
                    put(noc + 32, 64);
                    fence();
                    put(noc + 64, 1);
                    while get(noc + 64) != 0 {}
                    addr += 1024;
                }
                if get(noc + 0x100) & (1 << 16) != 0 {
                    while get(noc + 0x64) & 255 != 16 {}
                }
                while get(noc + 0x240 + id * 4) != 0 {}
                fence();
                for j in 0..8 {
                    let v = TEMP + j * 64 + (col % 8) * 8;
                    let out = dst + group * 64 + j * 8;
                    put(out, get(v));
                    put(out + 4, get(v + 4));
                }
            }
        }
        r += 1;
        dst += 1024;
    }
    fence();
}
