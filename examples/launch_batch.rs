//! D01. Collect and check every result from five harts, including tails.
//! Input generation, allocation, validation and printing stay outside the timer.
use std::time::Instant;
use tt_bare::{CompletionMode, Device, Result, TILES, Tiles};

#[tt_bare::kernel]
fn mix(tile: u32, hart: u32, x: u32) -> u32 {
    (x.wrapping_mul(0x9e3779b9) ^ tile).rotate_left(hart + 3)
}

fn main() -> Result<()> {
    let flag = |v: &str| std::env::args().any(|s| s == v);
    let smoke = flag("--smoke");
    let serial = flag("--mailbox");
    let trials = std::env::args()
        .find_map(|x| {
            x.strip_prefix("--trials=")
                .map(|n| n.parse::<usize>().unwrap())
        })
        .unwrap_or(if smoke { 2 } else { 13 });
    let mut d = Device::open()?;
    if serial {
        d.set_completion_mode(CompletionMode::Mailbox)?;
    }
    if flag("--shared") {
        d.set_control_window_limit(0)?;
        d.set_launch_window_limit(0)?;
    }
    println!("shape,workers,n,trial,mode,setup_ns,host_ns,ns_per_job,code,arguments,status");
    let small = [1usize, 2, 3, 16, 17, 33];
    let all = [1, 2, 3, 7, 8, 15, 16, 17, 31, 32, 33, 64, 127];
    for (shape, workers) in [
        ("row", 1),
        ("row", 8),
        ("scatter", 8),
        ("row", 48),
        ("scatter", 64),
        ("row", 120),
    ] {
        let tiles = Tiles::new((0..workers).map(|i| {
            if shape == "scatter" {
                i * 43 % TILES
            } else {
                i
            }
        }))?;
        let mut mask = [false; TILES];
        for i in tiles.indices() {
            mask[i] = true;
        }
        assert!(unsafe { d.run_batch(tiles, mix_image(), &[])? }.is_empty());
        let mut p = unsafe { d.prepare_kernel(tiles, mix_image())? };
        let mut invalid = [[[0; 5]; TILES]; 1];
        let before = p.traffic().arguments;
        assert!(unsafe { p.run_batch(&[], &mut invalid) }.is_err());
        assert_eq!(p.traffic().arguments, before);
        drop(p);
        for &n in if smoke || serial || flag("--small") {
            &small[..]
        } else {
            &all[..]
        } {
            let start = Instant::now();
            let mut k = unsafe { d.prepare_kernel(tiles, mix_image())? };
            let prep = start.elapsed().as_nanos();
            let mut input = vec![[0u32; TILES]; n];
            let mut output = vec![[[0u32; 5]; TILES]; n];
            for t in 0..trials {
                for (j, row) in input.iter_mut().enumerate() {
                    for (i, x) in row.iter_mut().enumerate() {
                        *x = ((t * n + j) as u32).wrapping_mul(0x5bd1e995)
                            ^ (i as u32).wrapping_mul(0x7feb352d);
                    }
                }
                input[0][0] = if t % 2 == 0 { 0 } else { u32::MAX };
                for batch in [t % 2 == 0, t % 2 == 1] {
                    output.fill([[0x37; 5]; TILES]);
                    let initial = k.traffic();
                    let start = Instant::now();
                    if batch {
                        unsafe {
                            k.run_batch(&input, &mut output)?;
                        }
                    } else {
                        for (a, b) in input.iter().zip(&mut output) {
                            *b = k.run(a)?;
                        }
                    }
                    let host = start.elapsed().as_nanos();
                    let e = k.traffic();
                    for (j, rows) in output.iter().enumerate() {
                        for (i, row) in rows.iter().enumerate() {
                            let want = if mask[i] {
                                core::array::from_fn(|h| {
                                    (input[j][i].wrapping_mul(0x9e3779b9) ^ i as u32)
                                        .rotate_left(h as u32 + 3)
                                })
                            } else {
                                [0; 5]
                            };
                            assert_eq!(
                                *row, want,
                                "{shape}/{workers}, n={n}, trial {t}, item {j}, tile {i}"
                            );
                        }
                    }
                    assert_eq!(
                        (e.code, e.upload, e.download),
                        (initial.code, initial.upload, initial.download)
                    );
                    let mode = if batch { "batch" } else { "single" };
                    println!(
                        "{shape},{workers},{n},{t},{mode},{prep},{host},{:.3},{},{},{}",
                        host as f64 / n as f64,
                        e.code - initial.code,
                        e.arguments - initial.arguments,
                        e.status - initial.status
                    );
                }
            }
            drop(k);
            let (got, seq) =
                d.measure_tensix(|d| unsafe { d.run_batch(tiles, mix_image(), &input) })?;
            assert!(got == output);
            let grouped = n > 1 && d.dma_completion();
            assert_eq!(seq.launches, if grouped { n.div_ceil(16) } else { n });
            assert_eq!(seq.preparations, 1);
            let (again, warm) =
                d.measure_tensix(|d| unsafe { d.run_batch(tiles, mix_image(), &input) })?;
            assert!(again == output);
            assert_eq!(warm.launches, seq.launches);
            assert_eq!((warm.preparations, warm.traffic.code), (0, 0));
            d.verify_idle(Tiles::ALL)?;
        }
        if smoke {
            break;
        }
    }
    Ok(())
}
