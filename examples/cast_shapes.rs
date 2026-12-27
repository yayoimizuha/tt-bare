//! Held-out shapes for the automatic GDDR6 routes. No host reads within timing.
use tt_bare::{DType, Device, Network, Order, Result, Schedule, Storage, Tiles};
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    println!("rows,cols,dtype,order,trial,policy,pack,unpack,host_ns,pack_ns,unpack_ns,checked");
    for [m, n] in [
        [256, 1024],
        [512, 1024],
        [512, 1280],
        [1024, 768],
        [1152, 1536],
        [1536, 896],
        [769, 961],
        [1537, 1025],
    ] {
        let values: Vec<_> = (0..m * n)
            .map(|i| ((i * 139 + 17) % 127) as f64 - 63.)
            .collect();
        let x = s.from_slice([m, n], &values)?;
        for layout in [Order::Tile32, Order::RowMajor, Order::ColumnMajor] {
            for dtype in [DType::F64, DType::F32, DType::Bfp8] {
                for trial in 0..6 {
                    let prior = Schedule::auto().tiles(Tiles::new(0..24)?);
                    let split = Schedule::auto().tiles(Tiles::ALL).noc(Network::Read0Write1);
                    let policies = [
                        ("prior", prior),
                        ("auto", Schedule::auto()),
                        ("split", split),
                    ];
                    for j in 0..3 {
                        let (policy, q) = policies[(trial + j) % 3];
                        let before = s.traffic();
                        let start = std::time::Instant::now();
                        let (p, a) = x.cast_with(dtype, Storage::new(layout), q)?;
                        let (z, b) = p.to_tensor_with(q)?;
                        let host = start.elapsed().as_nanos();
                        let after = s.traffic();
                        assert_eq!(
                            (before.upload, before.download),
                            (after.upload, after.download)
                        );
                        let checked = if trial == 0 || trial == 5 {
                            assert!(
                                z.to_vec()?
                                    .iter()
                                    .zip(&values)
                                    .all(|(a, b)| a.to_bits() == b.to_bits())
                            );
                            m * n
                        } else {
                            0
                        };
                        println!(
                            "{m},{n},{dtype:?},{layout:?},{trial},{policy},{},{},{host},{},{},{checked}",
                            a.max_concurrent_workers,
                            b.max_concurrent_workers,
                            a.elapsed.as_nanos(),
                            b.elapsed.as_nanos()
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
