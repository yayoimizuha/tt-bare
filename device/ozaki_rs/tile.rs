// Fused Tensix instructions are rotated by two bits. Use the instruction
// port for words with run-time fields (e.g. the ring buffer index).
macro_rules! issue {($($x:expr),+$(,)?)=>{{$(unsafe{asm!(".4byte {}",const ($x | 0u32).rotate_left(2),options(nostack))})+}}}
fn emit(x: u32) {
    put(0xffe40000, x)
}
fn cfg(i: u32, x: u32) {
    put(0xffef0000 + 4 * i, x)
}
fn sync() {
    unsafe {
        asm!("sw zero,0({p})","lw {t},0({p})","andi {t},{t},0","fence rw,rw",p=in(reg)0xffe80004u32,t=out(reg)_,options(nostack))
    }
}
fn mop(len: u32) {
    let nop = 0x02000000;
    let replay = 0x04000000 + 16 * len;
    for (i, x) in [1, 63, nop, nop, nop, replay, nop, replay, replay]
        .into_iter()
        .enumerate()
    {
        put(0xffb80000 + 4 * i as u32, x)
    }
    fence();
    sync()
}
fn tile_setup() {
    for (i, x) in [
        (1, 1 << 29 | 6 << 17 | 6 << 21),
        (71, 0),
        (119, 0),
        (24, 65535),
        (28, 256),
        (50, 256),
        (56, 1 << 20),
        (59, 256),
        (84, 0x400040),
        (64, 0x100016),
        (65, 0x400040),
        (72, 6),
        (73, 3),
        (86, 0x100010),
        (112, 0x100016),
        (113, 0x400040),
        (120, 6),
        (121, 3),
    ] {
        cfg(i, x)
    }
    issue!(
        0xb2010000, 0xb2050004, 0xb20c0000, 0xb21c0000, 0x5e2ffc00, 0x5e4ffc00
    );
    mop(2)
}
fn queue(a: u32, b: u32) {
    issue!(0xa2400006);
    emit(0xb000004c + (b << 16));
    emit(0xb000007c + (a << 16));
    issue!(
        0x5160000b, 0x5460000f, 0x04000023, 0x420080c1, 0x428080c1, 0x01800000
    )
}
fn math_setup() {
    issue!(
        0xb2010000, 0xb20b0000, 0xb21d0000, 0xb21e0000, 0xb21f0000, 0xb20d0800, 0xb20e8010,
        0xb20f8080, 0xa3200004, 0xa3220008
    );
    mop(32)
}
#[inline(never)]
fn multiply(h: u32) {
    issue!(0xa6010009, 0xa5000008);
    emit(0xb2010000 + h * 256);
    emit(0x10140000 + h);
    issue!(0x04000203);
    macro_rules! column {
        ($c:literal,$last:literal) => {
            issue!(
                0x26004000 + $c,
                0x26004020 + $c,
                0x26004040 + $c,
                0x26004060 + $c,
                0x26004080 + $c,
                0x260040a0 + $c,
                0x260040c0 + $c,
                $last + $c
            )
        };
    }
    column!(0, 0x260080e0);
    column!(8, 0x260080e0);
    column!(16, 0x260080e0);
    column!(24, 0x26c0c0e0);
    issue!(0x01800000, 0xa2010010, 0xa4000004)
}
fn pack_setup() {
    cfg(12, 64 << 16);
    cfg(18, 1);
    cfg(68, 0);
    cfg(70, 1);
    issue!(0x5e803c00, 0x5480000f)
}
#[inline(always)]
fn pack<const BASE: u32, const ROWS: u32>(dst: u32) {
    cfg(69, dst / 16 - 1);
    fence();
    macro_rules! group{($($i:expr),*)=>{$(if $i<ROWS{issue!(0x50840000+BASE+$i,0x41000000+(($i+4==ROWS)as u32))})*}}
    group!(
        0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88,
        92, 96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 148, 152, 156, 160,
        164, 168, 172, 176, 180, 184, 188, 192, 196, 200, 204, 208, 212, 216, 220, 224, 228, 232,
        236, 240, 244, 248, 252
    );
}
