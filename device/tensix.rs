#[inline(always)]
pub fn rdcycle() -> u32 {
    let v;
    unsafe { core::arch::asm!("rdcycle {}",out(reg)v) }
    v
}
#[inline(always)]
pub fn fence() {
    unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
}
pub mod dataflow {
    /// Caller owns the command buffer and supplies a writable register offset.
    #[inline(always)]
    pub unsafe fn write_command(base: u32, offset: u32, value: u32) {
        unsafe { ((base + offset) as *mut u32).write_volatile(value) }
    }
}
#[allow(unused_macros)]
macro_rules! tensix_seq {
    (@word $w:expr)=>{".4byte {}"};
    (repeat $count:expr; $($w:expr),+ $(,)?)=>{
        core::arch::asm!(".rept {count}",$($crate::tt::tensix_seq!(@word $w),)+".endr",
            $(const ($w).rotate_left(2),)+count=const $count,options(nostack))
    };
    ($($w:expr),+ $(,)?)=>{
        core::arch::asm!($($crate::tt::tensix_seq!(@word $w),)+$(const ($w).rotate_left(2),)+options(nostack))
    };
}
#[allow(unused_imports)]
pub(crate) use tensix_seq;
/// Raw Tensix operations require ownership of the pipeline and its MMIO
/// registers. The FIFO takes logical words. Inline instructions rotate
/// them left by two to form the custom RV32 encoding.
pub mod tensix {
    #[inline(always)]
    pub unsafe fn op(word: u32) {
        unsafe { (0xffe40000 as *mut u32).write_volatile(word) }
    }
    #[inline(always)]
    pub unsafe fn cfg(index: u32, val: u32) {
        unsafe { ((0xffef0000 + 4 * index) as *mut u32).write_volatile(val) }
    }
    #[inline(always)]
    pub unsafe fn drain() {
        unsafe {
            core::arch::asm!("sw zero,0({p})","lw {v},0({p})","andi {v},{v},0","fence rw,rw",p=in(reg)0xffe80004u32,v=out(reg)_)
        }
    }
    pub mod isa {
        pub const fn load_imm(reg: u8, mode: u8, value: u16) -> u32 {
            assert!(reg < 16 && mode < 16);
            0x71000000 | (reg as u32) << 20 | (mode as u32) << 16 | value as u32
        }
        pub const fn load_macro(reg: u8, offset: u16) -> u32 {
            assert!(reg < 16 && offset < 8192);
            0x9302e000 | (reg as u32) << 20 | offset as u32
        }
        pub const fn mad(a: u8, b: u8, c: u8, d: u8) -> u32 {
            assert!(a < 16 && b < 16 && c < 16 && d < 16);
            0x84000000 | (a as u32) << 16 | (b as u32) << 12 | (c as u32) << 8 | (d as u32) << 4
        }
        pub const fn set_row(row: u16) -> u32 {
            0x50840000 | row as u32
        }
        pub const fn pack(bfp: bool, last: bool) -> u32 {
            0x41000000 | (bfp as u32) << 8 | last as u32
        }
        pub const fn replay(n: u32, record: bool) -> u32 {
            let span = super::super::ReplaySpan::new(0, n).expect("invalid replay length");
            if record { span.record() } else { span.play() }
        }
    }
    use isa::*;
    #[inline(always)]
    pub unsafe fn broadcast(base: usize, r: usize, x: f32) {
        unsafe {
            core::arch::asm!(".set lane,0",".rept 8","sw {x},lane({d})",".set lane,lane+8",".endr",x=in(reg)x.to_bits(),d=in(reg)0xffbd8000+(base+r)*64);
        }
    }
    #[inline(always)]
    pub unsafe fn pack_rows<const N: u32, const BASE: u16>() {
        unsafe {
            core::arch::asm!(".set hw_row,0",".rept {n}",".4byte {set}+hw_row",".4byte {pac}",".set hw_row,hw_row+16",".endr",".4byte {set}+hw_row",".4byte {end}",
set=const set_row(BASE).rotate_left(2),pac=const pack(false,false).rotate_left(2),end=const pack(false,true).rotate_left(2),n=const N-1,options(nostack))
        }
    }
    #[inline(always)]
    pub unsafe fn record_loads<const N: u32, const STEP: u32, const REG: u8>() {
        unsafe {
            core::arch::asm!(
            ".4byte {record}", ".set vector_offset,0", ".rept {n}",
            ".4byte {load}+vector_offset", ".set vector_offset,vector_offset+{step}", ".endr",
            record=const replay(N,true).rotate_left(2),load=const load_macro(REG,0).rotate_left(2), n=const N,step=const STEP*4,options(nostack))
        }
    }
}
