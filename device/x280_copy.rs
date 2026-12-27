//! One X280 hart, uncached system-port and LIM addresses. Keep reads
//! and writes in separate phases when a staging area has been reserved.
fn fence() {
    unsafe { core::arch::asm!("fence iorw,iorw", options(nostack)) }
}
fn copy(src: u64, dst: u64, n: u64) {
    if (src | dst | n) & 7 != 0 {
        unsafe {
            core::arch::asm!(
                "2:",
                "vsetvli {vl},{n},e8,m8,ta,ma",
                "vle8.v v8,({a})","vse8.v v8,({b})",
                "sub {n},{n},{vl}",
                "add {a},{a},{vl}","add {b},{b},{vl}",
                "bnez {n},2b",
                a=inout(reg)src=>_,b=inout(reg)dst=>_,n=inout(reg)n=>_,vl=out(reg)_,
                out("v8")_,out("v9")_,out("v10")_,out("v11")_,out("v12")_,out("v13")_,out("v14")_,out("v15")_,
                options(nostack)
            );
        }
        return;
    }
    // Delay GDDR writes until four 512-byte loads have issued. With
    // a LIM endpoint a steady stream of single loads and stores won X08.
    let unroll = if src >= 0x30000000 && dst >= 0x30000000 {
        256u64
    } else {
        u64::MAX
    };
    unsafe {
        core::arch::asm!(
            "bltu {n},{per},2f",
            "vsetvli {vl},zero,e64,m8,ta,ma",
            "3:",
            "vle64.v v0,({a})", "addi {a},{a},512",
            "vle64.v v8,({a})", "addi {a},{a},512",
            "vle64.v v16,({a})", "addi {a},{a},512",
            "vle64.v v24,({a})", "addi {a},{a},512",
            "vse64.v v0,({b})", "addi {b},{b},512",
            "vse64.v v8,({b})", "addi {b},{b},512",
            "vse64.v v16,({b})", "addi {b},{b},512",
            "vse64.v v24,({b})", "addi {b},{b},512",
            "addi {n},{n},-256",
            "bgeu {n},{per},3b",
            "beqz {n},4f",
            "2:",
            "vsetvli {vl},{n},e64,m8,ta,ma",
            "vle64.v v8,({a})","vse64.v v8,({b})",
            "sub {n},{n},{vl}",
            "slli {vl},{vl},3",
            "add {a},{a},{vl}","add {b},{b},{vl}",
            "bnez {n},2b",
            "4:",
            per=in(reg)unroll,
            a=inout(reg)src=>_,b=inout(reg)dst=>_,n=inout(reg)n/8=>_,vl=out(reg)_,
            out("v0")_,out("v1")_,out("v2")_,out("v3")_,
            out("v4")_,out("v5")_,out("v6")_,out("v7")_,
            out("v8")_,out("v9")_,out("v10")_,out("v11")_,
            out("v12")_,out("v13")_,out("v14")_,out("v15")_,
            out("v16")_,out("v17")_,out("v18")_,out("v19")_,
            out("v20")_,out("v21")_,out("v22")_,out("v23")_,
            out("v24")_,out("v25")_,out("v26")_,out("v27")_,
            out("v28")_,out("v29")_,out("v30")_,out("v31")_,
            options(nostack)
        );
    }
}
pub(super) fn run(arg: u64) -> u64 {
    let ticks = || unsafe { (0x0200bff8 as *const u64).read_volatile() };
    let word = |i: usize| unsafe { (arg as *const u64).add(i).read_volatile() };
    let (src, dst, n, block) = (word(0), word(1), word(2), word(3));
    if n == 0 || block & 7 != 0 || block > 61440 {
        return (1 << 63) | 1;
    }
    fence();
    let t = ticks();
    if block == 0 {
        copy(src, dst, n);
    } else {
        let mut pos = 0;
        while pos < n {
            let len = block.min(n - pos);
            // Read the staging buffer on the same hart that just filled it.
            copy(src + pos, 0x08011000, len);
            copy(0x08011000, dst + pos, len);
            pos += len;
        }
    }
    fence();
    let last = |s: u64| unsafe { ((s + n - 1) as *const u8).read_volatile() };
    if last(src) != last(dst) {
        return (1 << 63) | 0x400;
    }
    fence();
    ticks().wrapping_sub(t)
}
