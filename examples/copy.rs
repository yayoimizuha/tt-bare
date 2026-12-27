//! Copy FP64 and packed tensors without transferring payload via the host.
use tt_bare::{DType, Device, Layout, Order, Placement, Result, Schedule, Storage};
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    println!("format,layout,bytes_per_bank,signal_wait_ns,host_ns");
    for layout in [Layout::Vector, Layout::Tiled, Layout::Left, Layout::Right] {
        let shape = if layout == Layout::Vector {
            [1, 2049]
        } else {
            [263, 527]
        };
        let input: Vec<_> = (0..shape[0] * shape[1])
            .map(|i| match i % 257 {
                0 => -0.0,
                1 => f64::from_bits(1),
                2 => f64::MAX,
                _ => i as f64 / 7.,
            })
            .collect();
        let x = s.tensor(shape, layout, &input)?;
        let before = s.traffic();
        let begin = std::time::Instant::now();
        let y = x.copy()?;
        let wall = begin.elapsed();
        let stats = s.last_launch();
        assert_eq!(before.upload, s.traffic().upload);
        assert_eq!(before.download, s.traffic().download);
        assert_eq!(layout, y.layout());
        assert_eq!(shape, y.shape());
        drop(x);
        assert!(
            y.to_vec()?
                .iter()
                .zip(&input)
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
        println!(
            "F64,{layout:?},{},{},{}",
            y.bytes_per_bank(),
            (stats.signal + stats.wait).as_nanos(),
            wall.as_nanos()
        );
    }
    let shape = [137, 259];
    let input: Vec<_> = (0..shape[0] * shape[1])
        .map(|i| (i % 203) as f64 / 7. - 13.)
        .collect();
    let x = s.from_slice(shape, &input)?;
    for dtype in DType::ALL {
        for (order, placement) in [
            (Order::Tile32, Placement::Interleaved { first: 5 }),
            (
                Order::ColumnMajor,
                Placement::Sharded { first: 6, banks: 3 },
            ),
            (Order::RowMajor, Placement::Replicated),
        ] {
            let storage = Storage::new(order).placement(placement);
            let (a, _) = x.cast_with(dtype, storage, Schedule::auto())?;
            let before = s.traffic();
            let begin = std::time::Instant::now();
            let b = a.copy()?;
            let wall = begin.elapsed();
            let stats = s.last_launch();
            assert_eq!(before.upload, s.traffic().upload);
            assert_eq!(before.download, s.traffic().download);
            assert_eq!(a.plan(), b.plan());
            for j in 0..placement.copies() {
                assert!(a.packed_bytes(j as usize)? == b.packed_bytes(j as usize)?);
            }
            println!(
                "{dtype:?},{order:?},{},{},{}",
                b.plan().bytes_per_bank(),
                (stats.signal + stats.wait).as_nanos(),
                wall.as_nanos()
            );
        }
    }
    Ok(())
}
