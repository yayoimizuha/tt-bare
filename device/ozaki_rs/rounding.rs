fn near(be: u32, s: i32) -> bool {
    be.wrapping_sub(2) >= 2044 || (be as i32 + s) < 1106
}
#[inline(never)]
fn general(x: i128, scale: i32, id: u32, row: u32) -> u64 {
    let sign = ((x < 0) as u64) << 63;
    let m = x.unsigned_abs();
    let top = 127 - m.leading_zeros() as i32;
    let e = (top + scale).max(-1022);
    let s = e - 52 - scale;
    let d = if m == 0 {
        0
    } else if e > 1023 {
        sign | 0x7ff0000000000000
    } else if s >= 128 {
        sign
    } else {
        let q = if s <= 0 {
            m << (-s)
        } else {
            let q = m >> s;
            let half = 1u128 << (s - 1);
            let r = m & ((half << 1) - 1);
            q + u128::from(r > half || (r == half && q & 1 != 0))
        };
        sign | ((((e + 1022) as u64) << 52) + q as u64)
    };
    if near((d >> 52) as u32 & 2047, -scale) {
        wr(80 + id, rd(80 + id) | 1 << (row / 8))
    }
    d
}
// For a nonzero low word, negating a negative CRT result cannot
// carry into the top three limbs. The low word supplies a sticky bit.
fn rounded(p: u32, e: i32, id: u32, row: u32) -> u64 {
    let z = get(p);
    let y = get(p + 2048);
    let x = get(p + 4096);
    let w = get(p + 6144);
    let mask = ((w as i32) >> 31) as u32;
    let a = w ^ mask;
    let b = x ^ mask;
    let c = y ^ mask;
    let n = a.leading_zeros();
    let be = 1150 - n + e as u32;
    if a.wrapping_sub(1) >= (1 << 18) - 1 || z == 0 || be.wrapping_sub(2) >= 2043 {
        return general(
            ((w as i128) << 96) | ((x as i128) << 64) | ((y as i128) << 32) | z as i128,
            e,
            id,
            row,
        );
    }
    let s = n - 11;
    let hi = (a << s) | (b >> (32 - s));
    let lo = (b << s) | (c >> (32 - s));
    let g = c >> (31 - s) & 1;
    (((hi + ((be - 1) << 20) + (mask << 31)) as u64) << 32) + lo as u64 + g as u64
}
