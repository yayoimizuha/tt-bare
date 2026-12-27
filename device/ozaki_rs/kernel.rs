#![no_std]
#![no_main]
use core::arch::asm;
#[allow(dead_code)]
#[path = "../exact_dot.rs"]
mod dot;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    post(1, 2);
    loop {
        core::hint::spin_loop()
    }
}
// Before entering Rust, install the private 4 KiB stack and hart index.
macro_rules! entry {
    ($name:ident, $id:literal) => {
        #[unsafe(naked)]
        #[unsafe(no_mangle)]
        #[unsafe(link_section = concat!(".start", stringify!($id)))]
        pub extern "C" fn $name() -> ! {
            core::arch::naked_asm!("li sp,0xffb01000", "li a0,{}", "j {}", const $id, sym work)
        }
    };
}
entry!(brisc_entry, 0);
entry!(ncrisc_entry, 1);
entry!(trisc0_entry, 2);
entry!(trisc1_entry, 3);
entry!(trisc2_entry, 4);
fn get(a: u32) -> u32 {
    unsafe { (a as *const u32).read_volatile() }
}
fn put(a: u32, x: u32) {
    unsafe { (a as *mut u32).write_volatile(x) }
}
fn pair(a: u32) -> u64 {
    get(a) as u64 | ((get(a + 4) as u64) << 32)
}
fn store(a: u32, x: u64) {
    put(a, x as u32);
    put(a + 4, (x >> 32) as u32)
}
fn rd(i: u32) -> u32 {
    get(0xb000 + i * 4)
}
fn wr(i: u32, x: u32) {
    put(0xb000 + i * 4, x)
}
fn tick() -> u32 {
    get(0xffb121f0)
}
fn add(i: u32, x: u32) {
    wr(i, rd(i) + x)
}
fn fence() {
    unsafe { asm!("fence rw,rw", options(nostack)) }
}
fn wait_at(a: u32, v: u32) {
    while get(a) < v {}
    fence()
}
fn wait(i: u32, v: u32) {
    wait_at(0xb000 + 4 * i, v)
}
fn post(i: u32, v: u32) {
    fence();
    wr(i, v)
}
const TALL: bool = cfg!(tall);
const BM: u32 = if TALL { 3 } else { 2 };
const NT: u32 = BM * 2;
const INPUT: u32 = 0xd000;
const AB: u32 = BM + 4;
const ACC: u32 = INPUT + (AB + 6) * 69632;
const DIG: u32 = ACC + NT * 16384;
const SA: u32 = if TALL { 0xcc00 } else { 0xc000 };
const SB: u32 = 0xc800;
const MOD: [u32; 21] = [
    97, 95, 91, 89, 83, 81, 79, 73, 71, 67, 64, 61, 59, 53, 47, 43, 41, 37, 31, 29, 11,
];
const _: () = assert!(DIG + 21 * NT * 4096 <= 0x180000);
include!("noc.rs");
include!("stream.rs");
include!("tile.rs");
include!("vector.rs");
include!("compute.rs");
include!("rounding.rs");
include!("finish.rs");
#[path = "../repair_tiled.rs"]
mod staged;
include!("repair.rs");
include!("lift.rs");
include!("balance.rs");
include!("encode.rs");
extern "C" fn work(id: u32) -> ! {
    // Wait in resident code before the first stream write into the encoder.
    // Words 124..128 are free until the first pending repair list.
    wait(0, 1);
    let t = tick();
    encode_all(id);
    post(124 + id, 1);
    for h in 0..5 {
        wait(124 + h, 1)
    }
    if id == 0 {
        wr(55, tick() - t)
    }
    let waves = rd(51) * 2 / BM * rd(52);
    for w in 0..waves {
        if id < 4 {
            wait(70, w)
        }
        if id < 2 {
            distribute(id, w)
        } else {
            compute(id, w)
        }
        if id == 4 {
            finish_wave(w);
            resolve(w, w + 1 == waves);
            post(70, w + 1)
        } else {
            round_worker(id, w);
            recompute(id, w)
        }
    }
    if id == 4 {
        post(1, 1)
    }
    loop {
        core::hint::spin_loop()
    }
}
