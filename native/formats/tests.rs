use super::*;
#[test]
fn exhaustive_low_precision_codes() {
    for kind in [
        DType::F16,
        DType::Bf16,
        DType::F8E4M3Fn,
        DType::I16,
        DType::U16,
        DType::I8,
        DType::U8,
    ] {
        let mut count = 0;
        for word in 0..1 << kind.bits() {
            if let Some(x) = kind.decode(word) {
                assert_eq!(kind.encode(x), Some(word), "{kind:?} at {word:x}");
                count += 1;
            }
        }
        let expected = match kind {
            DType::F16 => 65536 - 2048,
            DType::Bf16 => 65536 - 256,
            DType::F8E4M3Fn => 254,
            _ => 1 << kind.bits(),
        };
        assert_eq!(count, expected);
        assert!(kind.decode(1 << kind.bits()).is_none());
        assert!(kind.encode(f64::NAN).is_none());
    }
    assert_eq!(DType::F16.decode(0x7bff), Some(65504.));
    assert_eq!(DType::F8E4M3Fn.decode(0x7e), Some(448.));
    assert_eq!(DType::Bf16.decode(0x3f80), Some(1.));
    assert_eq!(DType::I32.decode(0x80000000), Some(i32::MIN as f64));
    assert_eq!(DType::F16.encode(1. + 2f64.powi(-11)), Some(0x3c00));
    assert_eq!(
        DType::F16.encode(1. + 2f64.powi(-11) + f64::EPSILON),
        Some(0x3c01)
    );
}
#[test]
fn rust_narrowing() {
    let mut s = 0x27290610ac54f171_u64;
    for _ in 0..200000 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let x = f64::from_bits(s);
        if !x.is_finite() {
            continue;
        }
        let f = (x as f32).clamp(-f32::MAX, f32::MAX);
        assert_eq!(DType::F32.encode(x), Some(f.to_bits() as u64));
        assert_eq!(
            DType::F32.decode(f.to_bits() as u64).unwrap().to_bits(),
            (f as f64).to_bits()
        );
        assert_eq!(DType::I32.encode(x), Some(x as i32 as u32 as u64));
        assert_eq!(DType::U32.encode(x), Some(x as u32 as u64));
        assert_eq!(DType::I8.encode(x), Some(x as i8 as u8 as u64));
        assert_eq!(DType::U16.encode(x), Some(x as u16 as u64));
        assert_eq!(DType::F64.encode(x), Some(s));
    }
}
#[test]
fn block_ties_and_subnormals() {
    let mut xs = [1.; 16];
    xs[..7].copy_from_slice(&[0., -0., -1., 0.390625, 0.0078125, 1.5, 1.9921875]);
    let r = DType::Bfp8
        .encode_block(xs, BfpRounding::NearestEven)
        .unwrap();
    assert_eq!(r.exponent, 127);
    assert_eq!(&r.values[..7], &[0, 0, 192, 25, 0, 96, 127]);
    let r = DType::Bfp8.encode_block(xs, BfpRounding::Packer).unwrap();
    assert_eq!(&r.values[..7], &[0, 0, 192, 25, 1, 96, 127]);
    let r = DType::Bfp4
        .encode_block(xs, BfpRounding::NearestEven)
        .unwrap();
    assert_eq!(&r.values[..7], &[0, 0, 12, 2, 0, 6, 7]);
    let r = DType::Bfp4.encode_block(xs, BfpRounding::Packer).unwrap();
    assert_eq!(&r.values[..7], &[0, 0, 12, 1, 0, 6, 7]);
    let tiny = 2f64.powi(-133);
    assert_eq!(DType::Bfp8.decode_block_value(0, 1), Some(tiny));
    assert_eq!(
        DType::Bfp8
            .encode_block([tiny; 16], BfpRounding::NearestEven)
            .unwrap()
            .values,
        [1; 16]
    );
    assert!(DType::Bfp8.decode_block_value(255, 1).is_none());
    assert!(DType::Bfp8.decode_block_value(1, 128).is_none());
}
#[test]
fn storage_roundtrips() {
    for [m, n] in [[1, 1], [33, 43], [1024, 1], [1029, 7], [129, 131]] {
        for order in [Order::RowMajor, Order::ColumnMajor, Order::Tile32] {
            for r in 0..m {
                for c in 0..n {
                    let (page, i) = order.location(m, n, r, c);
                    assert!(i < 1024);
                    assert_eq!(order.coordinates(m, n, page, i), (r, c));
                }
            }
        }
    }
}
