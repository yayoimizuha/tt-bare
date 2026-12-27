//! Single-block, incrementing DesignWare AHB M2M. Only the local GDDR
//! mapping at reset and LIM data are supported. Each cluster owns one controller.
use super::dma_range::X280CopyPlan;

const BASE: usize = 0x20080000;
const SOURCE: usize = 0;
const DEST: usize = 8;
const NEXT: usize = 0x10;
const CTL: usize = 0x18;
const COUNT: usize = 0x1c;
const CFG: usize = 0x40;
const CFG_HI: usize = 0x44;
const DONE: usize = 0x2c0;
const BLOCK: usize = 0x2c8;
const ERR: usize = 0x2e0;
const CLEAR_DONE: usize = 0x338;
const CLEAR_BLOCK: usize = 0x340;
const CLEAR_ERR: usize = 0x358;
const GLOBAL: usize = 0x398;
const CHANNELS: usize = 0x3a0;
const FAILED: u64 = 1 << 63;

fn fence() {
    unsafe { core::arch::asm!("fence iorw,iorw", options(nostack)) }
}
fn read(off: usize) -> u32 {
    unsafe { ((BASE + off) as *const u32).read_volatile() }
}
fn write(off: usize, v: u32) {
    unsafe { ((BASE + off) as *mut u32).write_volatile(v) }
}
fn ticks() -> u64 {
    unsafe { (0x0200bff8 as *const u64).read_volatile() }
}

pub(super) fn run(arg: u64) -> u64 {
    let word = |i: usize| unsafe { (arg as *const u32).add(i).read_volatile() };
    let mut p = X280CopyPlan {
        src: word(0),
        dst: word(1),
        bytes: word(2),
        width: word(3),
        burst: word(4),
        limit: word(5),
        mode: word(6),
        channels: word(7),
        via: super::dma_range::X280CopyMethod::Dma,
    };
    if !p.valid() {
        return FAILED | 1;
    }
    if read(0x3f8) != 0x44571110 || read(0x3fc) != 0x3232332a {
        return FAILED | 2;
    }
    if read(GLOBAL) != 0 || read(CHANNELS) != 0 || (read(DONE) | read(BLOCK) | read(ERR)) != 0 {
        return FAILED | 3;
    }
    let registers = [SOURCE, DEST, NEXT, CTL, COUNT, CFG, CFG_HI];
    const STRIDE: usize = 0x58;
    let mut saved = [[0; 7]; 2];
    let channels = p.channels as usize;
    for i in 0..channels {
        saved[i] = registers.map(|off| read(i * STRIDE + off));
    }
    let width = p.width.trailing_zeros();
    let burst = p.burst.trailing_zeros().saturating_sub(1);
    // INT_EN enables raw completion status. The interrupt controller
    // masks remain unchanged and the monitor keeps global MIE clear.
    let control = 1
        | width << 1
        | width << 4
        | burst << 11
        | burst << 14
        | (p.mode & 1) << 25
        | (p.mode & 2) << 22;
    fence();
    let start = ticks();
    write(GLOBAL, 1);
    fence();
    let mut error = 0;
    for i in 0..channels {
        let ch = i * STRIDE;
        write(ch + NEXT, 0);
        write(ch + CFG, 0xc00 | ((i as u32) << 5));
        write(ch + CFG_HI, (p.mode & 4) >> 1);
        write(ch + CTL, control);
        fence();
        if read(ch + CTL) != control || read(GLOBAL) != 1 {
            error = 4;
        }
    }
    while p.bytes != 0 && error == 0 {
        let mut mask = 0u32;
        let mut ends = [(0, 0); 2];
        for i in 0..channels {
            if p.bytes == 0 {
                break;
            }
            let ch = i * STRIDE;
            let size = p.contiguous().min(p.limit << width);
            write(ch + SOURCE, p.src);
            write(ch + DEST, p.dst);
            write(ch + COUNT, size >> width);
            p.advance(size);
            ends[i] = (p.src, p.dst);
            mask |= 1 << i;
        }
        fence();
        // Enable and write-enable only these channels. Keep the monitor
        // ticket pending until both masters have stopped.
        write(CHANNELS, mask | (mask << 8));
        fence();
        while read(CHANNELS) & mask != 0 {
            core::hint::spin_loop();
        }
        fence();
        let done = read(DONE);
        let block = read(BLOCK);
        let err = read(ERR);
        if done != mask || block != mask || err != 0 {
            error = 0x100 | done | (block << 2) | (err << 4);
        }
        for i in 0..channels {
            if mask & (1 << i) != 0 {
                let ch = i * STRIDE;
                if read(ch + SOURCE) != ends[i].0 || read(ch + DEST) != ends[i].1 {
                    error |= 0x140;
                }
            }
        }
        write(CLEAR_DONE, mask);
        write(CLEAR_BLOCK, mask);
        write(CLEAR_ERR, mask);
        fence();
    }
    for i in 0..channels {
        for (off, v) in registers.into_iter().zip(saved[i]) {
            write(i * STRIDE + off, v);
        }
    }
    fence();
    write(GLOBAL, 0);
    fence();
    if read(GLOBAL) != 0
        || read(CHANNELS) != 0
        || (0..channels).any(|i| registers.map(|off| read(i * STRIDE + off)) != saved[i])
        || (read(DONE) | read(BLOCK) | read(ERR)) != 0
    {
        error |= 0x200;
    }
    fence();
    if error == 0 {
        ticks().wrapping_sub(start)
    } else {
        FAILED | error as u64
    }
}
