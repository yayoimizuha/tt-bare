//! Compare the actual RV32 source with the host's standard library.
use crate::math;

#[test]
fn elementary_functions() {
    let mut seed = 0xc191620b1ef0be94u64;
    for i in 0..200_000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let x = f64::from_bits(seed >> 1);
        if x > 0. && x.is_finite() {
            assert_eq!(math::sqrt(x).to_bits(), x.sqrt().to_bits());
            assert!(math::log(x).to_bits().abs_diff(x.ln().to_bits()) <= 2);
        }
        let x = if i % 2 == 0 {
            seed as f64 / u64::MAX as f64 * 1456. - 746.
        } else {
            f64::from_bits(seed)
        };
        if x.is_finite() {
            assert!(math::exp(x).to_bits().abs_diff(x.exp().to_bits()) <= 2);
        }
    }
    for k in -1074..=1023 {
        let x = k as f64 * core::f64::consts::LN_2;
        for x in [x, x.next_down(), x.next_up()] {
            assert!(math::exp(x).to_bits().abs_diff(x.exp().to_bits()) <= 1);
        }
    }
    assert_eq!(math::sqrt(-0.).to_bits(), (-0f64).to_bits());
    assert_eq!(math::log(1.), 0.);
    assert!(math::sqrt(-1.).is_nan());
    assert!(math::log(0.).is_nan());
    assert!(math::exp(f64::MAX.ln().next_up()).is_infinite());
    assert_eq!(math::exp(-f64::MAX), 0.);
}
#[test]
fn gaussian_tail() {
    for line in include_str!("../examples/data/gelu.txt").lines() {
        let (x, y) = line.split_once(' ').unwrap();
        let x = f64::from_bits(u64::from_str_radix(x, 16).unwrap());
        let y = u64::from_str_radix(y, 16).unwrap();
        assert!(math::gelu(x).to_bits().abs_diff(y) <= 5, "input {x}");
    }
}
