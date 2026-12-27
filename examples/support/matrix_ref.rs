//! Independent host reference for the finite, small integer probes used by
//! examples/matrix.rs. Model Blackhole MatrixUnitArithmetic, not IEEE FMA.
//! https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/WormholeB0/TensixTile/TensixCoprocessor/MatrixUnitArithmetic.md
//! The bounds below assume no FP32 overflow, underflow or subnormal.
fn parts(x: i32) -> (u32, i32) {
    if x == 0 {
        return (0, -127);
    }
    let m = x.unsigned_abs();
    let e = m.ilog2();
    assert!(e <= 10);
    (m << (10 - e), e as i32)
}
fn rounded(x: i64, shift: i32) -> i64 {
    if shift <= 0 {
        x
    } else {
        (x + (1i64 << (shift - 1))) >> shift
    }
}
fn group(pair: &[(i32, i32)], p: u32) -> (i64, i32) {
    let mut product = [(0i64, 0); 8];
    let mut maximum = -127;
    for (k, &(left, right)) in pair.iter().enumerate() {
        let (a, ea) = parts(right);
        let (b, eb) = parts(left);
        if a == 0 || b == 0 {
            continue;
        }
        let a = if p & 1 == 0 { a >> 6 } else { (a >> 1) & 31 };
        let b = if p & 2 == 0 { b >> 4 } else { (b & 15) << 3 };
        let m = i64::from(a * b);
        product[k] = (if (left ^ right) < 0 { -m } else { m }, ea + eb);
        maximum = maximum.max(ea + eb);
    }
    let sum = product
        .into_iter()
        .map(|(v, e)| v.signum() * rounded(v.abs(), maximum - e))
        .sum::<i64>();
    (
        sum << 13,
        maximum - 5 * (p as i32 & 1) - 7 * (p as i32 >> 1),
    )
}
fn step(input: &[(i32, i32); 16], p: u32, dst: u32) -> u32 {
    let (a, e) = group(&input[..8], p);
    let (b, f) = group(&input[8..], p);
    let g = ((dst >> 23) & 255) as i32 - 127;
    let top = e.max(f).max(g);
    let prev = if dst == 0 {
        0
    } else {
        i64::from(0x800000 | (dst & 0x7fffff))
    };
    let fixed = rounded(a, (top - e).min(31))
        + rounded(b, (top - f).min(31))
        + if dst >> 31 == 0 { 1 } else { -1 } * rounded(prev, (top - g).min(31));
    if fixed == 0 {
        return 0;
    }
    let shift = fixed.unsigned_abs().ilog2() as i32 - 23;
    let sig = if shift >= 0 {
        rounded(fixed.abs(), shift)
    } else {
        fixed.abs() << (-shift)
    };
    let biased = 127 + top + shift;
    assert!((1..255).contains(&biased));
    (u32::from(fixed < 0) << 31) | ((((biased - 1) as u32) << 23) + sig as u32)
}
pub fn dot(k: u32, phases: u32, terms: impl Fn(u32) -> (i32, i32)) -> u32 {
    let mut dst = 0;
    for base in (0..k).step_by(16) {
        let lane = core::array::from_fn(|i| terms(base + i as u32));
        for phase in 0..phases {
            dst = step(&lane, phase, dst);
        }
    }
    dst
}
