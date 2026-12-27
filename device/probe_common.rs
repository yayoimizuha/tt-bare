// Keep a single panic site. Messages are never printed on a BRISC and
// repeated copies of assertion text can make the probe exceed its slot.
#[inline(always)]
pub(super) fn require(valid: bool) {
    if !valid {
        panic!()
    }
}
pub(super) fn read(a: u32) -> u32 {
    unsafe { (a as *const u32).read_volatile() }
}
pub(super) fn write(a: u32, v: u32) {
    unsafe { (a as *mut u32).write_volatile(v) }
}
pub(super) fn fence() {
    unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
}
pub(super) fn xy(t: u32) -> u32 {
    (t % 12 + if t % 12 < 7 { 1 } else { 3 }) | ((t / 12 + 2) << 6)
}
