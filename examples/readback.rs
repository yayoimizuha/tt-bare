//! M03. Full Tensor readback, including allocation and layout conversion.
//! Alternates existing windows with DMA. All outputs checked outside timing.
use std::time::Instant;
use tt_bare::{DType, Device, Layout, Order, Placement, Result, Schedule, Session, Storage, Tensor};
fn compare(s: &Session, t: &Tensor<'_>, expected: &[f64], trials: usize, cap: usize) -> Result<()> {
    let [m, n] = t.shape();
    let mut volume = None;
    let mut buffer = vec![f64::NAN; expected.len() + 1];
    assert!(t.copy_to(&mut buffer).is_err());
    buffer.pop();
    for trial in 0..trials {
        for dma in [trial % 2 != 0, trial % 2 == 0] {
            s.set_dma_readback(dma.then_some(cap))?;
            for reuse in [false, true] {
                buffer.fill(f64::NAN);
                let before = s.traffic();
                let start = Instant::now();
                let allocated;
                let out = if reuse {
                    t.copy_to(&mut buffer)?;
                    &buffer
                } else {
                    allocated = t.to_vec()?;
                    &allocated
                };
                let wall = start.elapsed().as_nanos();
                let after = s.traffic();
                assert_eq!(after.upload, before.upload);
                let physical = after.download - before.download;
                assert_eq!(*volume.get_or_insert(physical), physical);
                assert_eq!(out.len(), expected.len());
                assert!(
                    out.iter()
                        .zip(expected)
                        .all(|(a, b)| a.to_bits() == b.to_bits()),
                    "{:?} {m}x{n} dma={dma}",
                    t.layout()
                );
                println!(
                    "{:?},{m},{n},{trial},{dma},{reuse},{physical},{wall},{:.6}",
                    t.layout(),
                    (8 * m * n) as f64 / wall as f64
                );
            }
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let arg = |s: &str, d: usize| {
        std::env::args()
            .find_map(|x| x.strip_prefix(s).map(|v| v.parse().unwrap()))
            .unwrap_or(d)
    };
    let cap = arg("--capacity-kib=", 4096);
    let trials = arg("--trials=", 3);
    assert!((4..=262144).contains(&cap) && cap.is_multiple_of(4) && (1..=100).contains(&trials));
    let cap = cap << 10;
    let s = Device::open()?.into_session();
    let begin = Instant::now();
    s.set_dma_readback(Some(cap))?;
    eprintln!("first_enable_ns={}", begin.elapsed().as_nanos());
    assert!(s.set_dma_readback(Some(cap * 2)).is_err());
    println!("layout,rows,cols,trial,dma,reuse,device_bytes,host_ns,logical_gb_s");
    for shape in [
        [1, 65537],
        [65537, 1],
        [1, 17],
        [131, 257],
        [1031, 1591],
        [2048, 2048],
    ] {
        let input: Vec<_> = (0..shape[0] * shape[1])
            .map(|i| match i % 971 {
                0 => -0.,
                1 => f64::MAX,
                2 => f64::from_bits(1),
                _ => i as f64 / 37.,
            })
            .collect();
        if shape.contains(&1) {
            compare(&s, &s.from_slice(shape, &input)?, &input, trials, cap)?;
        } else {
            for layout in [Layout::Tiled, Layout::Left, Layout::Right] {
                compare(&s, &s.tensor(shape, layout, &input)?, &input, trials, cap)?;
            }
        }
    }
    // A rank-one product supplies a checked Output allocation with partial
    // waves and an exactly representable integer answer.
    let [m, n] = [1293usize, 1551];
    let x: Vec<_> = (0..m).map(|r| (r % 29) as f64).collect();
    let y: Vec<_> = (0..n).map(|c| (c % 17) as f64).collect();
    let product = s
        .from_slice([m, 1], &x)?
        .matmul(&s.from_slice([1, n], &y)?)?;
    let expected: Vec<_> = (0..m * n).map(|i| x[i / n] * y[i % n]).collect();
    compare(&s, &product, &expected, trials, cap)?;
    let shape = [417, 321];
    let data: Vec<_> = (0..shape[0] * shape[1])
        .map(|i| (i % 127) as f64 / 8.)
        .collect();
    let src = s.from_slice(shape, &data)?;
    let mut cases = 0;
    for dtype in DType::ALL {
        for (order, p) in [
            (Order::Tile32, Placement::Interleaved { first: 7 }),
            (Order::RowMajor, Placement::Sharded { first: 5, banks: 5 }),
            (Order::ColumnMajor, Placement::Replicated),
        ] {
            let (t, _) =
                src.cast_with(dtype, Storage::new(order).placement(p), Schedule::auto())?;
            for replica in 0..p.copies() as usize {
                s.set_dma_readback(None)?;
                let expected = t.packed_bytes(replica)?;
                s.set_dma_readback(Some(cap))?;
                let before = s.traffic();
                let got = t.packed_bytes(replica)?;
                assert!(got == expected, "{dtype:?} {order:?} {replica}");
                assert_eq!(s.traffic().download - before.download, expected.len());
                assert_eq!(
                    s.traffic().arguments > before.arguments,
                    cap >= dtype.page_bytes() as usize
                );
                cases += 1;
            }
        }
    }
    eprintln!("packed and replicated buffers verified={cases}");
    Ok(())
}
