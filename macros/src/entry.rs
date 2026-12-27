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

const BOX: *mut u32 = 0xb000 as *mut u32;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { write_volatile(BOX.add(1), 2) };
    loop {
        core::hint::spin_loop()
    }
}

// Layout: go, status, tile, input, five results, five ready flags.
#[unsafe(no_mangle)]
extern "C" fn worker(id: usize) -> ! {
    unsafe {
        // L0 does not snoop writes made by host or another hart.
        while read_volatile(BOX) == 0 {
            asm!("fence rw,rw")
        }
        asm!("fence rw,rw");
        let value = __KERNEL__(
            read_volatile(BOX.add(2)),
            id as u32,
            read_volatile(BOX.add(3)),
        );
        write_volatile(BOX.add(4 + id), value);
        asm!("fence rw,rw");
        write_volatile(BOX.add(9 + id), 1);
        if id == 0 {
            for i in 1..5 {
                while read_volatile(BOX.add(9 + i)) == 0 {
                    asm!("fence rw,rw")
                }
            }
            asm!("fence rw,rw");
            write_volatile(BOX.add(1), 1);
        }
    }
    loop {
        core::hint::spin_loop()
    }
}
