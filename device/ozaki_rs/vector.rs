// Logical Blackhole opcodes. Field order follows the hardware ISA.
// L0..7 are temporaries, L9 is zero and L12..14 hold programmable constants.
// All fused words are constant-evaluated before the two-bit rotation.
const SFP_NOP: u32 = 0x8f000000;
const fn sfp_iadd(imm: u32, src: u32, dest: u32, mode: u32) -> u32 {
    0x79000000 | (imm << 12) | (src << 8) | (dest << 4) | mode
}
const fn sfp_shift(imm: u32, src: u32, dest: u32, mode: u32) -> u32 {
    0x7a000000 | (imm << 12) | (src << 8) | (dest << 4) | mode
}
const fn sfp_and(imm: u32, src: u32, dest: u32, mode: u32) -> u32 {
    0x7e000000 | (imm << 12) | (src << 8) | (dest << 4) | mode
}
const fn sfp_or(imm: u32, src: u32, dest: u32, mode: u32) -> u32 {
    0x7f000000 | (imm << 12) | (src << 8) | (dest << 4) | mode
}
const fn sfp_mov(imm: u32, src: u32, dest: u32, mode: u32) -> u32 {
    0x7c000000 | (imm << 12) | (src << 8) | (dest << 4) | mode
}
const fn sfp_mad(a: u32, b: u32, c: u32, dest: u32, mode: u32) -> u32 {
    0x84000000 | (a << 16) | (b << 12) | (c << 8) | (dest << 4) | mode
}
const fn sfp_add(a: u32, b: u32, c: u32, dest: u32, mode: u32) -> u32 {
    0x85000000 | (a << 16) | (b << 12) | (c << 8) | (dest << 4) | mode
}
const fn sfp_mul24(a: u32, b: u32, c: u32, dest: u32, mode: u32) -> u32 {
    0x98000000 | (a << 16) | (b << 12) | (c << 8) | (dest << 4) | mode
}
const fn sfp_encc(imm: u32, src: u32, dest: u32, mode: u32) -> u32 {
    0x8a000000 | (imm << 12) | (src << 8) | (dest << 4) | mode
}
const fn sfp_cast(src: u32, dest: u32, mode: u32) -> u32 {
    0x90000000 | (src << 8) | (dest << 4) | mode
}
const fn sfp_config(imm: u32, dest: u32, mode: u32) -> u32 {
    0x91000000 | (imm << 8) | (dest << 4) | mode
}
const fn sfp_load(reg: u32, mode: u32, am: u32, addr: u32) -> u32 {
    0x70000000 | (reg << 20) | (mode << 16) | (am << 13) | addr
}
const fn sfp_loadi(reg: u32, mode: u32, imm: u32) -> u32 {
    0x71000000 | (reg << 20) | (mode << 16) | imm
}
const fn sfp_store(reg: u32, mode: u32, am: u32, addr: u32) -> u32 {
    0x72000000 | (reg << 20) | (mode << 16) | (am << 13) | addr
}
const fn sfp_load_macro(reg: u32, mode: u32, am: u32, addr: u32) -> u32 {
    0x93000000 | (reg << 20) | (mode << 16) | (am << 13) | addr
}
const P: u128 = {
    let mut p = 1;
    let mut j = 0;
    while j < 21 {
        p *= MOD[j] as u128;
        j += 1
    }
    p
};
const CORR: u32 = 3476342;
const fn inverse(j: usize) -> u32 {
    let p = MOD[j];
    let w = (P / p as u128 % p as u128) as u32;
    let mut v = 1;
    while v * w % p != 1 {
        v += 1
    }
    v
}
fn raw_setup(full: bool, bytes: bool) {
    for (i, x) in [
        (1, 1 << 29),
        (24, 65535),
        (28, 256),
        (50, 256),
        (56, 1 << 20),
        (59, 256),
        (64, 0x100018),
        (65, 16),
        (72, 0x808),
        (73, 19),
        (84, 64),
        (86, 0x100010),
    ] {
        cfg(i, x)
    }
    issue!(0xb2050000, 0xb20c0000, 0xb21c0000);
    if full {
        issue!(0x5e2ffc00)
    } else {
        issue!(0x5e21fc00)
    }
    cfg(12, if bytes { 16 << 16 } else { 64 << 16 });
    cfg(18, 1);
    cfg(68, 0);
    cfg(70, if bytes { 0xee1 } else { 0x881 });
    cfg(71, 0);
    cfg(40, 0);
    issue!(0x5e803c00, 0x5480000f, sfp_encc(3, 0, 0, 10));
    sync()
}
fn load_start(src: u32) {
    cfg(76, src / 16 - 1);
    fence();
    issue!(0x5120000b, 0x5420000f, 0x42000281)
}
fn raw_load(src: u32) {
    load_start(src);
    issue!(0xa2900002)
}
fn finish_vector() {
    issue!(0xa2960800)
}
fn reg(r: u32, v: u32) {
    emit(sfp_loadi(0, 2, 0) + (r << 20) + (v & 65535));
    emit(sfp_loadi(0, 8, 0) + (r << 20) + (v >> 16))
}
macro_rules! lanes {
    ($f:ident) => {
        $f!(0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30)
    };
}
const FLOATS: [[u32; 3]; 21] = {
    let mut a = [[0; 3]; 21];
    let mut i = 0;
    while i < 21 {
        let p = MOD[i];
        let b = CORR * inverse(i) % p;
        let bias = if b < p * 65 / 100 { b + p } else { b };
        assert!(bias >= p * 65 / 100 && bias + p * 65 / 100 <= 127);
        a[i] = [
            (1.0 / p as f32).to_bits(),
            (p as f32).to_bits(),
            (12582912.0 + bias as f32).to_bits(),
        ];
        i += 1
    }
    a
};
#[inline(never)]
fn reduce<const LAST: bool>(mi: usize) {
    let dst = if LAST {
        DIG + mi as u32 * NT * 4096
    } else {
        ACC
    };
    let size = if LAST { 1 } else { 4 };
    raw_setup(true, LAST);
    issue!(sfp_loadi(0, 2, 255), sfp_config(0, 12, 0));
    let [inv, p, bias] = FLOATS[mi];
    reg(4, inv);
    issue!(sfp_loadi(5, 0, 0x4b40));
    reg(6, p);
    reg(7, bias);
    raw_load(ACC);
    sync();
    for i in 0..NT * 4 {
        if i != 0 {
            let a = dst + (i - 1) * 1024 * size;
            if i & 1 != 0 {
                pack::<0, 64>(a)
            } else {
                pack::<256, 64>(a)
            }
            issue!(0xa2008008)
        }
        if i + 1 < NT * 4 {
            cfg(49, (1 - i % 2) * 16384);
            load_start(ACC + 4096 * (i + 1))
        }
        emit(0xb2010000 + i % 2 * 256);
        // Pair independent lanes to hide MAD latency. L4 = 1/p, L5 = 1.5*2^23,
        // L6 = p. Last reduction converts the centered remainder into a biased byte.
        macro_rules! pairs{($($j:literal),*)=>{$(
 issue!(sfp_load(0, 4, 7, 0)+2*$j,
     sfp_load(1, 4, 7, 2)+2*$j,
     sfp_mad(4, 0, 5, 2, 0),
     sfp_mad(4, 1, 5, 3, 0),
     sfp_add(10, 5, 2, 2, 1),
     sfp_add(10, 5, 3, 3, 1),
     sfp_mad(2, 6, 0, 2, 1),
     sfp_mad(3, 6, 1, 3, 1));
 if LAST{issue!(sfp_add(10, 7, 2, 2, 0),sfp_add(10, 7, 3, 3, 0),sfp_and(0, 12, 2, 0),sfp_and(0, 12, 3, 0))}
 issue!(sfp_store(2, 4, 7, 0)+2*$j,sfp_store(3, 4, 7, 2)+2*$j);
 )*}}
        lanes!(pairs);
        sync()
    }
    cfg(49, 0);
    issue!(0xb2010000);
    pack::<256, 64>(dst + (NT * 4 - 1) * 1024 * size);
    sync();
    issue!(sfp_config(0, 12, 1))
}
// One limb in each of four registers. The macro adds the previous
// low product to the addressed Dst vector with a delayed store.
const fn limbs(x: u128) -> [u32; 8] {
    let mut w = [0; 8];
    let mut j = 0;
    while j < 8 {
        w[j] = (x >> (16 * j)) as u32 & 65535;
        j += 1
    }
    w
}
const WEIGHTS: [[u32; 8]; 21] = {
    let mut w = [[0; 8]; 21];
    let mut j = 0;
    while j < 21 {
        w[j] = limbs(P / MOD[j] as u128);
        j += 1
    }
    w
};
#[inline(never)]
fn contribute<const H: u32, const FIRST: bool>(w: &[u32; 8]) {
    issue!(sfp_loadi(3, 2, 255));
    for i in 0..4 {
        emit(sfp_loadi(4, 2, 0) + (i << 20) + w[(H + i) as usize])
    }
    macro_rules! term {
        ($j:expr,$k:literal) => {
            issue!(sfp_mul24(0, 4, 9, 1, 0) + ($k << 12));
            if FIRST {
                issue!(SFP_NOP, sfp_store(1, 4, 7, 32) + 32 * (H + $k) + $j)
            } else {
                issue!(sfp_load_macro(2, 4, 7, 32) + 32 * (H + $k) + $j)
            }
        };
    }
    macro_rules! contributions{($($j:literal),*)=>{$(
 issue!(sfp_load(0, 4, 7, 0)+$j%8);
 if $j>=8{issue!(sfp_shift(0, 0, 0, 5)+(((4096-$j/8*8)&4095)<<12))}
 if $j<24{issue!(sfp_and(0, 3, 0, 0))}
 term!($j,0);term!($j,1);term!($j,2);term!($j,3);
 )*}}
    lanes!(contributions);
    issue!(SFP_NOP, SFP_NOP)
}
// Only full CRT is used by Guarded. sum(127/p) < 57 bounds q, so all q * limb
// products fit in the low 23 bits. Arithmetic shifts propagate borrows.
#[inline(never)]
fn center() {
    issue!(
        sfp_loadi(4, 2, 981),
        sfp_loadi(5, 2, 0x10b3),
        sfp_loadi(6, 2, 0xffff)
    );
    reg(7, 0u32.wrapping_sub(CORR));
    for j in (0..32).step_by(2) {
        emit(sfp_load(0, 4, 7, 256) + j);
        emit(sfp_load(1, 4, 7, 224) + j);
        issue!(
            sfp_shift(1, 0, 0, 5),
            sfp_shift(0xff1, 1, 1, 5),
            sfp_iadd(0, 1, 0, 4),
            sfp_iadd(0, 4, 0, 4),
            sfp_mul24(0, 5, 9, 0, 1),
            sfp_mov(0, 7, 1, 0)
        );
        for k in 0..4 {
            let a = 32 + k * 64 + j;
            emit(sfp_loadi(2, 2, 0) + limbs(P)[2 * k as usize]);
            emit(sfp_loadi(3, 2, 0) + limbs(P)[2 * k as usize + 1]);
            issue!(sfp_mul24(0, 2, 9, 2, 0), sfp_mul24(0, 3, 9, 3, 0));
            emit(sfp_load(4, 4, 7, 0) + a);
            emit(sfp_load(5, 4, 7, 32) + a);
            issue!(
                sfp_iadd(0, 1, 4, 4),
                sfp_iadd(0, 4, 2, 6),
                sfp_shift(0xff0, 2, 1, 7),
                sfp_iadd(0, 1, 5, 4),
                sfp_iadd(0, 5, 3, 6),
                sfp_shift(0xff0, 3, 1, 7),
                sfp_and(0, 6, 2, 0),
                sfp_shift(16, 3, 3, 5),
                sfp_or(0, 3, 2, 0)
            );
            emit(sfp_store(2, 4, 7, 32) + k * 32 + j)
        }
        issue!(sfp_loadi(4, 2, 981), sfp_loadi(5, 2, 0x10b3))
    }
    finish_vector()
}
#[inline(never)]
fn reconstruct(src: u32, dst: u32) {
    raw_setup(false, false);
    issue!(
        sfp_loadi(0, 2, 292),
        sfp_loadi(0, 8, 0x7900),
        sfp_config(0, 0, 0),
        sfp_loadi(0, 2, 132),
        sfp_loadi(0, 8, 0xb00),
        sfp_config(0, 4, 0),
        sfp_config(4, 8, 1),
        SFP_NOP
    );
    for (i, w) in WEIGHTS.iter().enumerate() {
        raw_load(src + i as u32 * NT * 4096);
        if i == 0 {
            contribute::<0, true>(w);
            contribute::<4, true>(w)
        } else {
            contribute::<0, false>(w);
            contribute::<4, false>(w)
        }
        finish_vector()
    }
    center();
    pack::<32, 128>(dst);
    sync()
}
struct Code {
    c: [u32; 4],
    bias: u32,
    p: u32,
}
const fn code(i: usize, right: bool) -> Code {
    let p = MOD[i];
    let b = match p {
        97 => 4,
        91 | 83 => 8,
        _ => 1,
    };
    let mut a = 1;
    while a * b % p != inverse(i) {
        a += 1
    }
    let mut f = if right { b } else { a };
    let mut c = [0; 4];
    let mut center = 0i32;
    let mut error = 0;
    let mut j = 0;
    while j < 4 {
        c[j] = ((f << 23) + p / 2) / p;
        let d = (c[j] * p) as i32 - ((f << 23) as i32);
        error += d.unsigned_abs() * 32768;
        if j < 3 {
            center += d * 32768
        }
        f = (f << 16) % p;
        j += 1
    }
    assert!(error + p < 1 << 22);
    Code {
        c,
        bias: (((2 * (p / 2) + 1) << 22) as i32 - center) as u32 / p,
        p,
    }
}
static CODES: [[Code; 21]; 2] = {
    let mut a = [const { [const { code(0, false) }; 21] }; 2];
    let mut i = 0;
    while i < 21 {
        a[0][i] = code(i, false);
        a[1][i] = code(i, true);
        i += 1
    }
    a
};
#[unsafe(link_section = ".init.residues")]
#[inline(never)]
fn residues<const WIDE: bool>(v: &Code) {
    for i in 0..4 {
        reg(4 + i, v.c[i as usize])
    }
    reg(0, v.bias);
    issue!(sfp_config(0, 12, 0));
    emit(sfp_loadi(0, 2, 0) + v.p);
    if WIDE {
        issue!(sfp_loadi(0, 8, 0x8000))
    }
    issue!(sfp_config(0, 13, 0));
    emit(sfp_loadi(0, 4, 0) + ((0 - v.p / 2) & 65535));
    issue!(sfp_config(0, 14, 0));
    // Four signed reciprocal terms, then a high product for the remainder.
    // For wide B, replace unrepresentable odd magnitudes by the congruent
    // opposite-sign code under the SFPU lane predicate.
    macro_rules! dots{($($j:literal),*)=>{$(
 issue!(sfp_load_macro(0, 4, 7, 64)+$j,
     sfp_load_macro(5, 4, 7, 96)+$j,
     sfp_load_macro(10, 4, 7, 128)+$j,
     sfp_load_macro(15, 4, 7, 160)+$j,
     sfp_iadd(0, 1, 0, 4),
     sfp_iadd(0, 2, 0, 4),
     sfp_iadd(0, 3, 0, 4),
     sfp_iadd(0, 12, 0, 4),
     sfp_mul24(0, 13, 9, 0, 1));
 if WIDE{issue!(sfp_loadi(1, 2, 33))}else{issue!(SFP_NOP)}
 issue!(sfp_iadd(0, 14, 0, 4),sfp_cast(0, 0, 3));
 if WIDE{issue!(sfp_and(0, 1, 1, 1),sfp_iadd(0xfdf, 1, 1, 9),sfp_iadd(0, 13, 0, 6),sfp_encc(3, 0, 0, 10))}
 issue!(sfp_store(0, 4, 7, 192)+$j);
 )*}}
    lanes!(dots);
    finish_vector()
}
#[unsafe(link_section = ".init.vector")]
#[inline(never)]
fn vector_encode(src: u32, dst: u32, b: u32) {
    raw_setup(true, true);
    for i in 0..4 {
        reg(0, sfp_mul24(4, 0, 9, 0, 0) + (i << 16));
        emit(sfp_config(0, 0, 0) + i * 16);
        emit(sfp_config(0x8400, 4, 1) + i * 65552)
    }
    issue!(sfp_config(0, 8, 1), SFP_NOP);
    for pos in (0..16384).step_by(512) {
        raw_load(src + pos * 8);
        issue!(sfp_loadi(2, 2, 0xffff));
        // Split each fixed-point operand into three unsigned 16-bit digits
        // and a sign-extended top digit in Dst rows 64, 96, 128 and 160.
        macro_rules! split{($($j:literal),*)=>{$(
 issue!(sfp_load(0, 4, 7, 0)+$j,
     sfp_load(1, 4, 7, 32)+$j,
     sfp_shift(0xff0, 0, 3, 5),
     sfp_shift(0xff0, 1, 4, 7),
     sfp_and(0, 2, 0, 0),
     sfp_and(0, 2, 1, 0),
     sfp_store(0, 4, 7, 64)+$j,
     sfp_store(3, 4, 7, 96)+$j,
     sfp_store(1, 4, 7, 128)+$j,
     sfp_store(4, 4, 7, 160)+$j);
 )*}}
        lanes!(split);
        finish_vector();
        for (i, v) in CODES[b as usize].iter().enumerate() {
            if b == 1 && v.p > 65 {
                residues::<true>(v)
            } else {
                residues::<false>(v)
            }
            pack::<192, 32>(dst + i as u32 * 16384 + pos);
            sync()
        }
    }
    issue!(
        sfp_config(0, 12, 1),
        sfp_config(0, 13, 1),
        sfp_config(0, 14, 1)
    );
    finish_vector()
}
