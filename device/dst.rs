// TRISC1-only helper for standalone vector operations on all 32 lanes.
// These are the even SFPU offsets, not byte addresses or Matrix row IDs.
pub struct Dst {
    _private: (),
}
impl Dst {
    fn write_reg(addr: u32, v: u32) {
        unsafe { (addr as *mut u32).write_volatile(v) }
    }
    fn sync() {
        unsafe {
            core::arch::asm!("sw zero,0({p})","lw {v},0({p})","andi {v},{v},0","fence rw,rw",
                p=in(reg)0xffe80004u32,v=out(reg)_,options(nostack));
        }
    }
    /// # Safety
    /// TRISC1 owns the entire DST, its mapping and SFPU configuration.
    /// No other thread may use or reconfigure them until release.
    pub unsafe fn acquire() -> Self {
        Self::write_reg(0xffef0004, 1 << 29);
        // Reset the DST offset, modifier, counters and lane enables left
        // by an earlier program. 32-bit direct access, all 32 lanes.
        for op in [
            0xb2010000, 0xb2050000, 0xb20c0000, 0xb21c0000, 0x3700000f, 0x8a00300a,
        ] {
            Self::write_reg(0xffe40000, op);
        }
        Self::sync();
        Self { _private: () }
    }
    #[inline(always)]
    fn address(offset: u32, lane: u32) -> u32 {
        assert!(offset < 512 && offset & 1 == 0 && lane < 32);
        0xffbd8000 + (offset / 4) * 256 + (offset & 2) * 2 + lane * 8
    }
    /// Call wait before accessing DST after issuing coprocessor operations.
    pub fn write(&mut self, offset: u32, lane: u32, value: u32) {
        Self::write_reg(Self::address(offset, lane), value);
    }
    pub fn read(&self, offset: u32, lane: u32) -> u32 {
        unsafe { (Self::address(offset, lane) as *const u32).read_volatile() }
    }
    /// Order scalar writes before SFPU loads.
    pub fn publish(&self) {
        unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
    }
    /// Drain SFPU stores before scalar reads or handoff to another engine.
    pub fn wait(&self) {
        Self::write_reg(0xffe40000, 0xa28e0800);
        Self::sync();
    }
}
impl Drop for Dst {
    fn drop(&mut self) {
        self.wait()
    }
}

// Called only for explicit MOP loops. Drain a previous MOP before reusing
// the thread-local template. Template 1 replays one sequence per iteration.
pub unsafe fn configure_mop(replay: u32, iterations: u32) {
    Dst::sync();
    const NOP: u32 = 0x02000000;
    for (i, value) in [1, iterations, NOP, NOP, NOP, replay, NOP, replay, replay]
        .into_iter()
        .enumerate()
    {
        Dst::write_reg(0xffb80000 + 4 * i as u32, value);
    }
    unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
}

// TRISC2 owns a ready matrix half. Keep the shared ALU configuration
// intact. Use the thread's DST base and 128 even offsets, 32 lanes each.
impl Dst {
    #[inline(never)]
    fn negate_half(high: bool) {
        Self::write_reg(0xffe40000, 0xb2010000 | ((high as u32) << 8));
        unsafe {
            core::arch::asm!(
                ".set dst_pos, 0",
                ".rept 128",
                ".4byte {load} + dst_pos",
                ".4byte {neg}",
                ".4byte {store} + dst_pos",
                ".set dst_pos, dst_pos + 8",
                ".endr",
                load=const 0x7003e000u32.rotate_left(2),
                neg=const 0x7c000001u32.rotate_left(2),
                store=const 0x7204e000u32.rotate_left(2),
                options(nostack)
            )
        }
        Self::write_reg(0xffe40000, 0xa28e0800);
        Self::sync();
    }
}
