//! Safe copies of independent tensors. A list may cross a launch boundary.
//! Check packed replicas and logical FP64 values including signed zeros.
use tt_bare::{DType, Device, Layout, Order, Placement, Result, Schedule, Storage};

fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let (_, r) = s.measure_tensix(|| s.copy_many(&[]))?;
    assert_eq!(r.launches, 0);
    assert!(s.copy_typed_many(&[])?.is_empty());
    let values = |n: usize| {
        (0..n)
            .map(|i| match i % 23 {
                0 => -0.,
                1 => f64::from_bits(1),
                2 => -f64::MAX,
                _ => i as f64 * 0.25 - 1.,
            })
            .collect::<Vec<_>>()
    };
    let v = s.from_slice([1, 777], &values(777))?;
    let bad = v.empty_like()?;
    let (_, r) = s.measure_tensix(|| {
        assert!(s.copy_many(&[&v, &bad]).is_err());
        Ok(())
    })?;
    assert_eq!(r.launches, 0);
    let other = [Layout::Tiled, Layout::Left, Layout::Right]
        .map(|l| s.tensor([129, 13], l, &values(129 * 13)).unwrap());
    println!("family,jobs,mode,trial,launches,arguments,host_ns,active_ns");
    for n in [1, 2, 7, 16, 65, 257, 1025] {
        let mixed = n <= 65;
        let list = (0..n)
            .map(|i| {
                if mixed && i % 5 == 1 {
                    &other[i % 3]
                } else {
                    &v
                }
            })
            .collect::<Vec<_>>();
        for trial in 0..=6 {
            for batch in [trial % 2 == 0, trial % 2 != 0] {
                let (out, r) = s.measure_tensix(|| {
                    if batch {
                        s.copy_many(&list)
                    } else {
                        list.iter().map(|x| x.copy()).collect()
                    }
                })?;
                assert_eq!(out.len(), n);
                assert_eq!(r.launches, if batch { n.div_ceil(1024) } else { n });
                assert_eq!((r.traffic.upload, r.traffic.download), (0, 0));
                println!(
                    "fp64,{n},{},{trial},{},{},{},{}",
                    if batch { "batch" } else { "single" },
                    r.launches,
                    r.traffic.arguments,
                    r.host.as_nanos(),
                    r.active.as_nanos()
                );
                if trial == 6 {
                    for (a, b) in list.iter().zip(out.iter()) {
                        assert_eq!(a.shape(), b.shape());
                        assert_eq!(a.layout(), b.layout());
                        let want = values(a.shape().into_iter().product());
                        let got = b.to_vec()?;
                        assert_eq!(want.len(), got.len());
                        assert!(
                            want.iter()
                                .zip(got)
                                .all(|(x, y)| x.to_bits() == y.to_bits())
                        );
                    }
                }
            }
        }
    }
    let a = s.from_slice(
        [17, 37],
        &(0..17 * 37)
            .map(|i| i as f64 / 19.0 - 2.)
            .collect::<Vec<_>>(),
    )?;
    let mut all = Vec::new();
    for dtype in DType::ALL {
        for (order, place) in [
            (Order::Tile32, Placement::Replicated),
            (Order::RowMajor, Placement::Sharded { first: 7, banks: 3 }),
            (Order::ColumnMajor, Placement::Interleaved { first: 5 }),
        ] {
            let (b, _) = a.cast_with(
                dtype,
                Storage::new(order).placement(place),
                Schedule::auto(),
            )?;
            all.push((b, place.copies() as usize));
        }
    }
    for reverse in [false, true] {
        if reverse {
            all.reverse();
        }
        let inputs = all.iter().map(|(x, _)| x).collect::<Vec<_>>();
        let (out, r) = s.measure_tensix(|| s.copy_typed_many(&inputs))?;
        assert_eq!(r.launches, 1);
        assert_eq!(inputs.len(), out.len());
        assert_eq!((r.traffic.upload, r.traffic.download), (0, 0));
        for ((x, n), y) in all.iter().zip(out) {
            assert_eq!(x.plan(), y.plan());
            for j in 0..*n {
                assert_eq!(x.packed_bytes(j)?, y.packed_bytes(j)?);
            }
        }
        println!(
            "typed,{},batch,{},{},{},{},{}",
            inputs.len(),
            u8::from(reverse),
            r.launches,
            r.traffic.arguments,
            r.host.as_nanos(),
            r.active.as_nanos()
        );
    }
    Ok(())
}
