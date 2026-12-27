//! P06. Measure f64 to packed storage and back as distinct VRAM intervals.
use tt_bare::{DType, Device, Order, Result, Schedule, Storage, Tiles};
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let prior = std::env::args().any(|a| a == "--prior");
    let reverse = std::env::args().any(|a| a == "--reverse");
    let split = std::env::args().any(|a| a == "--split");
    let manual = std::env::args().any(|a| a == "--all-tiles");
    let count = std::env::args().find_map(|a| {
        a.strip_prefix("--tiles=")
            .map(|n| n.parse::<usize>().unwrap())
    });
    if let Some(n) = count {
        assert!((1..=tt_bare::TILES).contains(&n) && !manual && !prior);
    }
    let full = std::env::args().any(|a| a == "--full");
    println!(
        "n,order,dtype,trial,tiles,pack_workers,unpack_workers,pack_concurrent,unpack_concurrent,pack_launches,unpack_launches,pack_ns,unpack_ns,host_ns,bytes,pack_gbs,unpack_gbs,verified,upload,download"
    );
    for n in [1024, 2048] {
        if !full && n > 1024 {
            continue;
        }
        let values: Vec<_> = (0..n * n)
            .map(|i| ((i * 89 + 7) % 113) as f64 - 47.)
            .collect();
        let x = s.from_slice([n, n], &values)?;
        for order in [Order::Tile32, Order::RowMajor, Order::ColumnMajor] {
            for dt in DType::ALL {
                if !matches!(dt, DType::F64 | DType::Bfp8 | DType::F32)
                    && (n > 1024 || order != Order::Tile32)
                {
                    continue;
                }
                let storage = Storage::new(order);
                let q = if let Some(n) = count {
                    Schedule::auto().tiles(Tiles::new(0..n)?)
                } else if manual {
                    Schedule::auto().tiles(Tiles::ALL)
                } else if full {
                    Schedule::auto()
                } else {
                    Schedule::auto().tiles(Tiles::new(0..24)?)
                };
                let q = if prior {
                    q.tiles(Tiles::new(0..24)?)
                } else if reverse {
                    q.noc(tt_bare::Network::Read0Write1)
                } else if split {
                    q.noc(tt_bare::Network::Read1Write0)
                } else {
                    q
                };
                for trial in 0..5 {
                    let before = s.traffic();
                    let begin = std::time::Instant::now();
                    let (p, a) = x.cast_with(dt, storage, q)?;
                    let (z, b) = p.to_tensor_with(q)?;
                    let host = begin.elapsed();
                    let after = s.traffic();
                    assert_eq!(
                        (before.upload, before.download),
                        (after.upload, after.download)
                    );
                    let bytes = 8 * n * n + p.plan().physical_bytes();
                    let checked = if trial == 0 || trial == 4 {
                        let actual = z.to_vec()?;
                        // The selected integer range is exact in BFP8. BFP4
                        // uses a shared exponent which depends on the order.
                        if dt == DType::Bfp4 {
                            for (input, got) in values
                                .as_chunks::<16>()
                                .0
                                .iter()
                                .zip(actual.as_chunks::<16>().0)
                            {
                                let block = dt.encode_block(*input, storage.rounding).unwrap();
                                for (&u, &v) in block.values.iter().zip(got) {
                                    assert_eq!(dt.decode_block_value(block.exponent, u), Some(v));
                                }
                            }
                        } else if dt == DType::Bfp8 {
                            assert_eq!(values, actual);
                        } else {
                            for (&v, &x) in values.iter().zip(&actual) {
                                assert_eq!(dt.decode(dt.encode(v).unwrap()), Some(x));
                            }
                        }
                        n * n
                    } else {
                        0
                    };
                    println!(
                        "{n},{order:?},{dt:?},{trial},{},{},{},{},{},{},{},{},{},{},{bytes},{:.5},{:.5},{checked},0,0",
                        a.tiles.indices().count(),
                        a.workers,
                        b.workers,
                        a.max_concurrent_workers,
                        b.max_concurrent_workers,
                        a.launches,
                        b.launches,
                        a.elapsed.as_nanos(),
                        b.elapsed.as_nanos(),
                        host.as_nanos(),
                        bytes as f64 / a.elapsed.as_nanos() as f64,
                        bytes as f64 / b.elapsed.as_nanos() as f64
                    );
                }
            }
        }
    }
    Ok(())
}
