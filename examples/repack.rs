//! P02. Move finite f64 bit patterns between resident physical layouts.
use tt_bare::{Device, Layout, Session};
fn check(
    s: &Session,
    [m, n]: [usize; 2],
    source: Layout,
    dest: Layout,
    trials: u32,
) -> tt_bare::Result<()> {
    let av: Vec<_> = (0..m * n)
        .map(|i| {
            let x = (i as u64).wrapping_mul(0xa24baed4963ee407);
            f64::from_bits(if i % 257 == 0 {
                1 << 63
            } else {
                x & !(1 << 62)
            })
        })
        .collect();
    let a = s.tensor([m, n], source, &av)?;
    for rep in 0..trials {
        let before = s.traffic();
        let (b, elapsed) = a.repack_timed(dest)?;
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        if rep == 0 || rep == trials - 1 {
            let got = b.to_vec()?;
            for (i, (x, y)) in av.iter().zip(&got).enumerate() {
                assert_eq!(x.to_bits(), y.to_bits(), "{source:?}->{dest:?} {m}x{n} {i}");
            }
        }
        println!(
            "{source:?},{dest:?},{m},{n},{rep},{},{},{},{},pass",
            b.bytes_per_bank() * 8,
            elapsed.as_nanos(),
            16. * (m * n) as f64 / elapsed.as_nanos() as f64,
            rep == 0 || rep == trials - 1
        );
    }
    Ok(())
}
fn main() -> tt_bare::Result<()> {
    let s = Device::open()?.into_session();
    println!("source,destination,m,n,trial,dst_bytes,elapsed_ns,useful_GBs,checked,verification");
    if std::env::args().any(|a| a == "--full") {
        return check(&s, [19456, 23040], Layout::Tiled, Layout::Right, 5);
    }
    if !std::env::args().any(|a| a == "--bench") {
        for (source, dest) in [
            (Layout::Vector, Layout::Left),
            (Layout::Vector, Layout::Right),
        ] {
            for shape in [[1, 2067], [259, 1]] {
                check(&s, shape, source, dest, 2)?;
            }
        }
        for (source, dest) in [
            (Layout::Tiled, Layout::Right),
            (Layout::Tiled, Layout::Left),
            (Layout::Left, Layout::Right),
            (Layout::Right, Layout::Left),
        ] {
            for shape in [[3, 5], [120, 259], [141, 113], [1291, 1541]] {
                check(&s, shape, source, dest, 2)?;
            }
        }
    }
    for (shape, dest) in [([4096, 6144], Layout::Right), ([3840, 4096], Layout::Left)] {
        check(&s, shape, Layout::Tiled, dest, 15)?;
    }
    Ok(())
}
