//! Test the default paths with non-aligned leases, partial tiles and tails.
//! Includes full and partial pages spanning the 2 MiB PCIe aperture.
use std::time::Instant;
use tt_bare::{Device, Layout, Result, Session};

fn run(s: &Session, round: usize) -> Result<()> {
    let sentinel: [u8; 1024] = core::array::from_fn(|i| i as u8);
    // Shift the following allocation by 1 KiB in every bank.
    let live = s.from_typed([1, 1024], &sentinel)?;
    let limits = [
        1usize, 127, 128, 129, 1023, 1024, 1025, 8191, 8192, 8193, 65535, 65536, 65537,
    ];
    let expect = |i: usize| match i % 113 {
        0 => -0.,
        1 => f64::from_bits(1),
        2 => f64::MAX,
        3 => f64::MIN,
        _ => ((i + round * 13) % 1597) as f64 / 7.,
    };
    let mut count = 0;
    for n in limits
        .into_iter()
        .chain([2097151, 2097152, 2097153, 2106027])
    {
        let data: Vec<_> = (0..n).map(expect).collect();
        for shape in [[1, n], [n, 1]] {
            let a = s.from_slice(shape, &data)?;
            let got = a.to_vec()?;
            assert!(
                got.iter()
                    .zip(&data)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            count += 1;
        }
    }
    for (m, n) in [
        (9, 257),
        (127, 129),
        (129, 127),
        (241, 511),
        (1024, 1031),
        (1535, 1281),
        (2049, 2017),
    ] {
        let data: Vec<_> = (0..m * n).map(expect).collect();
        for layout in [Layout::Tiled, Layout::Left, Layout::Right] {
            let a = s.tensor([m, n], layout, &data)?;
            let mut dst = vec![f64::NAN; data.len() + 2];
            a.copy_to(&mut dst[1..1 + data.len()])?;
            assert!(dst[0].is_nan() && dst.last().unwrap().is_nan());
            assert!(
                dst[1..]
                    .iter()
                    .zip(&data)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "row mismatch {m} {n} {layout:?}"
            );
            count += 1;
        }
    }
    macro_rules! typed {
        ($t:ty,$pattern:expr) => {{
            let n = core::mem::size_of::<$t>();
            for size in limits
                .into_iter()
                .chain([(16 << 20) / n + if n < 8 { 0 } else { 23 }])
            {
                let v: Vec<$t> = (0..size).map($pattern).collect();
                let before = s.traffic();
                let start = Instant::now();
                let shape = if size > 4_000_000 {
                    [size / (1024 * 1024), 1024 * 1024]
                } else {
                    [size, 1]
                };
                let x = s.from_typed(shape, &v)?;
                let time = start.elapsed().as_nanos();
                let middle = s.traffic();
                let start = Instant::now();
                let result = x.to_typed_vec::<$t>()?;
                let read = start.elapsed().as_nanos();
                let after = s.traffic();
                let bytes = x.plan().packed_bytes();
                assert_eq!(middle.upload - before.upload, bytes);
                assert_eq!(after.download - middle.download, bytes);
                assert!(
                    v.iter()
                        .zip(&result)
                        .all(|(a, b)| a.to_le_bytes() == b.to_le_bytes())
                );
                if size % 1024 != 0 {
                    let packed = x.packed_bytes(0)?;
                    assert!(packed[n * size..].iter().all(|&b| b == 0));
                }
                println!("{round},{},{size},{bytes},{time},{read}", stringify!($t));
                count += 1;
            }
        }};
    }
    typed!(f64, expect);
    typed!(f32, |i| match i % 107 {
        0 => -0.,
        1 => f32::from_bits(1),
        2 => f32::MAX,
        _ => i as f32 / 13.,
    });
    typed!(u32, |i: usize| (i as u32).wrapping_mul(0x12345679));
    typed!(i32, |i: usize| (i as i32).wrapping_mul(-13579));
    typed!(u16, |i: usize| (i as u16).wrapping_mul(137));
    typed!(i16, |i: usize| (i as i16).wrapping_mul(-137));
    typed!(u8, |i: usize| (i as u8).wrapping_mul(137));
    typed!(i8, |i: usize| (i as i8).wrapping_mul(-113));
    assert_eq!(live.to_typed_vec::<u8>()?, sentinel);
    for v in [
        f64::NAN,
        f64::from_bits(0x7ff0000000000001),
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        for k in [0, 1, 3, 15, 511, 512, 513, 1024, 1044] {
            let mut x = vec![1.; 1045];
            x[k] = v;
            let before = s.traffic();
            assert!(s.from_slice([1, 1045], &x).is_err());
            assert!(s.from_slice([5, 209], &x).is_err());
            assert!(s.from_typed([5, 209], &x).is_err());
            assert!(s.tensor([5, 209], Layout::Right, &x).is_err());
            assert_eq!(before.upload, s.traffic().upload);
            count += 4;
        }
    }
    eprintln!(
        "round={round} conditions={count} capacity={:?}",
        s.host_dma_capacity()
    );
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    println!("round,type,elements,physical_bytes,upload_ns,download_ns");
    for round in 0..3 {
        run(&s, round)?;
    }
    Ok(())
}
