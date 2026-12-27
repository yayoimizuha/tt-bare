//! Compare out-of-the-box Tensor transfers with explicit PCIe windows.
//! Every shape gets a newly opened card. Trial zero includes first use.
use std::time::Instant;
use tt_bare::{Device, Layout, Result};
fn main() -> Result<()> {
    let rounds = std::env::args()
        .find_map(|s| {
            s.strip_prefix("--rounds=")
                .map(|v| v.parse::<usize>().unwrap())
        })
        .unwrap_or(1);
    let trials = std::env::args()
        .find_map(|s| {
            s.strip_prefix("--trials=")
                .map(|v| v.parse::<usize>().unwrap())
        })
        .unwrap_or(3);
    assert!((1..=50).contains(&rounds) && (1..=100).contains(&trials));
    use Layout::*;
    // Keep these separate from the grid used to choose the crossover.
    let cases = if std::env::args().any(|v| v == "--unseen") {
        [
            (Vector, 113, 1),
            (Vector, 1, 4031),
            (Vector, 10249, 1),
            (Vector, 1, 16128),
            (Vector, 16257, 1),
            (Vector, 1, 21007),
            (Vector, 1, 500003),
            (Tiled, 63, 117),
            (Tiled, 255, 17),
            (Tiled, 513, 9),
            (Tiled, 734, 401),
            (Tiled, 1473, 2351),
            (Left, 517, 771),
            (Left, 2023, 1102),
            (Right, 687, 1297),
            (Right, 1639, 1175),
        ]
    } else {
        [
            (Vector, 1, 17),
            (Vector, 1, 1025),
            (Vector, 1, 8192),
            (Vector, 1, 16384),
            (Vector, 1, 32768),
            (Vector, 65537, 1),
            (Tiled, 17, 17),
            (Tiled, 128, 128),
            (Tiled, 129, 128),
            (Tiled, 131, 257),
            (Right, 257, 129),
            (Tiled, 512, 512),
            (Tiled, 1025, 991),
            (Left, 991, 1025),
            (Right, 1291, 669),
            (Tiled, 2048, 2048),
        ]
    };
    println!(
        "layout,rows,cols,round,trial,policy,dma,capacity,upload_bytes,upload_ns,upload_transfer_ns,download_bytes,host_ns,gb_s"
    );
    for round in 0..rounds {
        for i in 0..cases.len() {
            let (layout, m, n) = cases[(i + 3 * round) % cases.len()];
            let s = Device::open()?.into_session();
            let values: Vec<_> = (0..m * n)
                .map(|i| match i % 103 {
                    0 => -0.,
                    1 => f64::from_bits(1),
                    2 => f64::MAX,
                    _ => i as f64 / 11.,
                })
                .collect();
            let start = Instant::now();
            let t = s.tensor([m, n], layout, &values)?;
            let upload = start.elapsed().as_nanos();
            let written = s.traffic().upload;
            let transfer = s.traffic().upload_time.as_nanos();
            assert_eq!(s.host_dma_capacity(), None);
            let mut out = vec![f64::NAN; m * n];
            let mut bytes = None;
            for trial in 0..trials {
                let first = (trial + round) % 2 != 0;
                for windows in [first, !first] {
                    let policy = if windows {
                        s.set_dma_readback(None)?;
                        "windows"
                    } else {
                        if trial != 0 || first {
                            s.auto_readback();
                        }
                        "auto"
                    };
                    out.fill(f64::NAN);
                    let before = s.traffic();
                    let start = Instant::now();
                    t.copy_to(&mut out)?;
                    let elapsed = start.elapsed().as_nanos();
                    let after = s.traffic();
                    let dma = after.arguments != before.arguments;
                    let capacity = s.host_dma_capacity().unwrap_or(0);
                    let physical = after.download - before.download;
                    assert_eq!(*bytes.get_or_insert(physical), physical);
                    assert_eq!(before.upload, after.upload);
                    assert!(!windows || !dma);
                    assert!(
                        out.iter()
                            .zip(&values)
                            .all(|(x, y)| x.to_bits() == y.to_bits())
                    );
                    println!(
                        "{layout:?},{m},{n},{round},{trial},{policy},{dma},{capacity},{written},{upload},{transfer},{physical},{elapsed},{:.6}",
                        physical as f64 / elapsed as f64
                    );
                }
            }
        }
    }
    Ok(())
}
