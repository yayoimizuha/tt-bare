//! P03. Time the VRAM interval for an operation on finite binary64 values.
//! Input setup, output verification and the first image upload are separate.
use tt_bare::{Binary, Device, Network, Result, Schedule, Tiles, Unary};

fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    println!(
        "m,n,operation,selected,noc,trial,workers,jobs,strips,ns,us_host,gb_s_logical,gelem_s,verified,upload,download"
    );
    for n in [129, 1024, 2048] {
        let m = n;
        let data: Vec<_> = (0..m * n)
            .map(|i| ((271 * i + 17) % 257) as f64 - 127.625)
            .collect();
        let rhs: Vec<_> = (0..m * n)
            .map(|i| ((531 * i + 77) % 149) as f64 + 1.125)
            .collect();
        let a = s.from_slice([m, n], &data)?;
        let b = s.from_slice([m, n], &rhs)?;
        let row = b.slice(0..1, 0..n)?;
        for (selected, net) in [
            (1, Network::Noc0),
            (24, Network::Auto),
            (120, Network::Noc0),
            (120, Network::Noc1),
            (120, Network::Auto),
        ] {
            if n > 1024 && selected != 120 || n < 1024 && matches!(net, Network::Noc1) {
                continue;
            }
            let q = Schedule::auto().tiles(Tiles::new(0..selected)?).noc(net);
            for op in ["transpose", "copy", "add", "broadcast", "mul", "div"] {
                if selected == 1 && !matches!(op, "transpose" | "add") {
                    continue;
                }
                for trial in 0..5 {
                    let before = s.traffic();
                    let start = std::time::Instant::now();
                    let (z, r) = match op {
                        "transpose" => a.transpose().unary_with(Unary::Copy, q)?,
                        "copy" => a.view().unary_with(Unary::Copy, q)?,
                        "add" => a.view().binary_with(&b, Binary::Add, q)?,
                        "broadcast" => a.view().binary_with(row, Binary::Add, q)?,
                        "mul" => a.view().binary_with(&b, Binary::Mul, q)?,
                        _ => a.view().binary_with(&b, Binary::Div, q)?,
                    };
                    let host = start.elapsed();
                    let after = s.traffic();
                    assert_eq!(
                        (after.upload, after.download),
                        (before.upload, before.download)
                    );
                    let elapsed = r.elapsed.as_secs_f64();
                    let read = match op {
                        "copy" | "transpose" => m * n,
                        "broadcast" => m * n + n,
                        _ => m * n * 2,
                    };
                    let gb = (read + m * n) as f64 * 8. / elapsed / 1e9;
                    let rate = (m * n) as f64 / elapsed / 1e9;
                    let verify = trial == 0 || trial == 4;
                    if verify {
                        let v = z.to_vec()?;
                        for i in 0..m * n {
                            let expected = match op {
                                "transpose" => data[i % n * m + i / n],
                                "copy" => data[i],
                                "add" => data[i] + rhs[i],
                                "broadcast" => data[i] + rhs[i % n],
                                "mul" => data[i] * rhs[i],
                                _ => data[i] / rhs[i],
                            };
                            assert_eq!(v[i].to_bits(), expected.to_bits(), "{op} {i}");
                        }
                    }
                    println!(
                        "{m},{n},{op},{selected},{net:?},{trial},{},{},{},{},{},{gb:.6},{rate:.6},{},0,0",
                        r.workers,
                        r.jobs,
                        r.strips_per_block,
                        r.elapsed.as_nanos(),
                        host.as_micros(),
                        if verify { m * n } else { 0 }
                    );
                }
            }
        }
    }
    Ok(())
}
