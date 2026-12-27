// Template for an independent riscv32im-unknown-none-elf application.
#![no_std]
#![no_main]
use core::{
    arch::{asm, global_asm},
    ptr::{read_volatile, write_volatile},
};

global_asm!(
    r#"
.option norelax
.section .text.entries,"ax"
.macro start id
    .org 256 * \id
    li sp, 0xffb01000
    li a0, \id
    j worker
.endm
.global brisc_entry
brisc_entry:
start 0
start 1
start 2
start 3
start 4
"#,
    options(raw)
);

#[allow(dead_code)]
mod command {
    __TTBARE_COMMAND__!();
}
const IMAGE: u32 = __TTBARE_TAG__;
#[used]
#[unsafe(link_section = ".ttbare_end")]
static TRAILER: u32 = IMAGE;

// Keep the immediate, the reference to the trailer and the user function
// together. Avoid spreading a different immediate throughout the common
// entry on every change of program. The equality check is unconditional.
#[inline(never)]
#[unsafe(link_section = ".ttbare_tag")]
fn checked_image() -> u32 {
    let image: u32;
    // Materialize the expected value in a register at this one site.
    // The generated load is independent of the installed trailer.
    unsafe {
        asm!("li {out}, {tag}",out=out(reg) image, tag=const IMAGE as i32,
            options(pure,nomem,nostack));
        require(read_volatile(&TRAILER) == image);
    }
    image
}

const BOX: *mut u32 = 0xb000 as *mut u32;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    fault()
}

// Only the fault status is observable. Keep every check, but don't put
// assertion text and source locations in the image for each condition.
#[inline(always)]
fn require(valid: bool) {
    if !valid {
        fault()
    }
}
#[inline(never)]
#[cold]
fn fault() -> ! {
    unsafe { write_volatile(BOX.add(1), 2) };
    loop {
        core::hint::spin_loop()
    }
}

// Complete a ticketed direct launch. The 64-byte payload uses a
// non-posted write. After its NoC acknowledgement, issue a separate
// commit word on the same ordered, snooping PCIe route. Its receipt by
// the host is the drain. The final posted packet leaves no ACK pending.
#[inline(never)]
fn complete(tile: u32, batch: u32) {
    const ID: u32 = 15;
    const N: u32 = 0xffb20000;
    const C: u32 = N + 0x800;
    let rd = |a: u32| unsafe { (a as *const u32).read_volatile() };
    let wr = |a: u32, v| unsafe { (a as *mut u32).write_volatile(v) };
    let fence = || unsafe { asm!("fence rw,rw", options(nostack)) };
    let lo = rd(0xbfc0);
    let hi = rd(0xbfc4);
    require(tile < 120 && rd(0xbfc8) == !lo && rd(0xbfcc) == !hi);
    require(rd(0xbfd0) == tile && rd(0xbfd4) == !tile);
    require(hi >> 26 == 4 && lo & 511 == 0);
    require(rd(N + 0x100) & 0x15000 == 0x4000);
    let outstanding = || rd(N + 0x240 + ID * 4) & 255;
    require(outstanding() == 0 && rd(C + 64) == 0);
    let me = (tile % 12 + if tile % 12 < 7 { 1 } else { 3 }) | ((tile / 12 + 2) << 6);
    fence();
    let _ = rd(0xb004);
    fence();
    wr(C + 4, 0);
    wr(C + 8, me);
    wr(C + 16, hi);
    wr(C + 20, 19 | (24 << 6));
    wr(C + 24, ID << 10);
    wr(C + 36, 0);
    let send = |src, addr, count, cmd| {
        wr(C, src);
        wr(C + 12, addr);
        wr(C + 28, cmd);
        wr(C + 32, count);
        fence();
        wr(C + 64, 1);
        while rd(C + 64) != 0 {}
        fence();
    };
    if batch != 0 {
        require(batch <= 16);
        send(0xb500, lo + 128, batch * 20, 0x92);
        while outstanding() != 0 {}
        fence();
    }
    send(0xb000, lo, 64, 0x92);
    while outstanding() != 0 {}
    fence();
    send(0xb004, lo + 68, 4, 0x82);
}

// The BRISC checks the descriptor words before peers may enter a
// kernel that uses some of them as writable synchronization flags.
// The host sends an invalid tile number in the normal mailbox. Publish
// the actual tile last, after reconstructing the standard header.
#[inline(never)]
unsafe fn accept_extra(id: usize, go: u32, kind: u32, image: u32) {
    unsafe {
        let tile = read_volatile(0xbfd0 as *const u32);
        require(tile < 120 && read_volatile(0xbfd4 as *const u32) == !tile);
        if id == 0 {
            let (arg, a, b, expected) = if go & command::PACKED != 0 {
                let row = (command::TABLE as *const u32).add(tile as usize * 4);
                let arg = read_volatile(row);
                let x = read_volatile(row.add(1));
                let y = read_volatile(row.add(2));
                let check = read_volatile(row.add(3));
                let mode = read_volatile(BOX.add(4));
                if mode == command::PROJECTED {
                    let [i, j] = command::columns(kind);
                    write_volatile(BOX.add(i), x);
                    write_volatile(BOX.add(j), y);
                    asm!("fence rw,rw");
                    (
                        arg,
                        read_volatile(BOX.add(14)),
                        read_volatile(BOX.add(15)),
                        check ^ command::PROJECTED,
                    )
                } else {
                    require(mode == 0);
                    (arg, x, y, check)
                }
            } else {
                (
                    read_volatile(BOX.add(3)),
                    read_volatile(BOX.add(14)),
                    read_volatile(BOX.add(15)),
                    read_volatile(BOX.add(4)),
                )
            };
            let g = command::guard(go, tile as usize, [arg, a, b]) ^ image;
            let extra = command::signature(kind, |i| read_volatile(BOX.add(i)));
            require(expected == g ^ extra && read_volatile(BOX.add(1)) == !go);
            write_volatile(BOX.add(3), arg);
            write_volatile(BOX.add(14), a);
            write_volatile(BOX.add(15), b);
            for h in 0..5 {
                write_volatile(BOX.add(4 + h), g);
            }
            asm!("fence rw,rw");
            write_volatile(BOX.add(2), tile);
        } else {
            while read_volatile(BOX.add(2)) != tile {
                asm!("fence rw,rw")
            }
        }
        asm!("fence rw,rw");
    }
}

// Layout: go, status, tile, input, five results, five ready flags.
#[unsafe(no_mangle)]
extern "C" fn worker(id: usize) -> ! {
    unsafe {
        // L0 does not snoop writes made by host or another hart.
        let go = loop {
            let v = read_volatile(BOX);
            if v != 0 {
                break v;
            }
            asm!("fence rw,rw")
        };
        asm!("fence rw,rw");
        let kind = (go >> command::EXTRA_SHIFT) & 15;
        let image = if go == 1 { 0 } else { checked_image() };
        if kind != 0 {
            accept_extra(id, go, kind, image);
        }
        let packed = kind == 0 && go & command::PACKED != 0;
        let (tile, arg, check) = if packed {
            // The descriptor was read back on the host at preparation.
            // All harts can independently validate their input before use.
            let tile = read_volatile(0xbfd0 as *const u32);
            require(tile < 120 && read_volatile(0xbfd4 as *const u32) == !tile);
            let row = (command::TABLE as *const u32).add(tile as usize * 2);
            (tile, read_volatile(row), read_volatile(row.add(1)))
        } else {
            (
                read_volatile(BOX.add(2)),
                read_volatile(BOX.add(3)),
                read_volatile(BOX.add(4 + id)),
            )
        };
        if go != 1 {
            // A stale mailbox cannot authorize a new request. Each hart
            // validates its own guard before replacing it with the result.
            let a = read_volatile(BOX.add(14));
            let b = read_volatile(BOX.add(15));
            let guard = command::guard(go, tile as usize, [arg, a, b]) ^ image;
            require(go >> 31 == 1 && tile < 120 && read_volatile(BOX.add(1)) == !go);
            require(check == guard && read_volatile(BOX.add(9 + id)) == 0);
            if packed {
                // Reconstruct the normal mailbox before user code runs.
                // u32::MAX is sent in the tile field on every launch.
                if id == 0 {
                    write_volatile(BOX.add(3), arg);
                    asm!("fence rw,rw");
                    write_volatile(BOX.add(2), tile);
                } else {
                    while read_volatile(BOX.add(2)) != tile {
                        asm!("fence rw,rw")
                    }
                }
                asm!("fence rw,rw");
            }
        }
        let batch = if go & command::BATCH != 0 { arg } else { 0 };
        let args = 0xb400 as *const u32;
        if go & command::BATCH != 0 {
            require((1..=16).contains(&batch));
            let mut check = 0x31fb2071u32;
            for j in 0..batch {
                check = check.rotate_left(5) ^ read_volatile(args.add(j as usize));
            }
            require(read_volatile(BOX.add(14)) == check && read_volatile(BOX.add(15)) == !check);
        }
        let mut index = 0usize;
        let value = loop {
            let input = if batch != 0 {
                read_volatile(args.add(index))
            } else {
                arg
            };
            let value = __KERNEL__(tile, id as u32, input);
            if batch == 0 {
                break value;
            }
            write_volatile((0xb500 as *mut u32).add(5 * index + id), value);
            index += 1;
            let step = index as u32;
            if step == batch {
                break value;
            }
            // Each worker observes its own five-hart barrier. A new
            // phase cannot overwrite an old one until all five joined.
            asm!("fence rw,rw");
            if id == 0 {
                for h in 1..5 {
                    while read_volatile(BOX.add(9 + h)) != step {
                        asm!("fence rw,rw")
                    }
                }
                asm!("fence rw,rw");
                write_volatile(BOX.add(9), step);
            } else {
                write_volatile(BOX.add(9 + id), step);
                while read_volatile(BOX.add(9)) != step {
                    asm!("fence rw,rw")
                }
            }
            asm!("fence rw,rw");
        };
        write_volatile(BOX.add(4 + id), value);
        asm!("fence rw,rw");
        write_volatile(BOX.add(9 + id), go);
        if id == 0 {
            for i in 1..5 {
                while read_volatile(BOX.add(9 + i)) != go {
                    asm!("fence rw,rw")
                }
            }
            asm!("fence rw,rw");
            if go != 1 {
                write_volatile(BOX, 0);
            }
            write_volatile(BOX.add(1), go);
            if go != 1 {
                complete(tile, batch);
            }
        }
    }
    loop {
        core::hint::spin_loop()
    }
}
