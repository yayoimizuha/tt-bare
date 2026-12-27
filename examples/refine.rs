//! H01. Start all 4 X280 clusters first. Explicit work lists are known by
//! construction for this test. General GEMM still uses the Guarded kernel.
use std::fmt::Write;
use tt_bare::{Device, Layout, Mode, RefineCache, Result, Schedule, Session, exact::ExactDot};
fn policy() -> RefineCache {
    if std::env::args().any(|s| s == "--work") {
        RefineCache::Work
    } else if std::env::args().any(|s| s == "--cached") {
        RefineCache::Inputs
    } else {
        RefineCache::Lim
    }
}
fn run(
    s: &Session,
    a: &[f64],
    b: &[f64],
    [m, k, n]: [usize; 3],
    targets: &[[usize; 2]],
    cores: usize,
) -> Result<()> {
    let left = s.tensor([m, k], Layout::Left, a)?;
    let right = s.tensor([k, n], Layout::Right, b)?;
    let p = s.prepare_matmul(&left, &right, Mode::Accu, Schedule::auto())?;
    let mut out = p.allocate_output()?;
    p.run_into(&left, &right, &mut out)?;
    let mut expected = out.to_vec()?;
    for &[r, c] in targets {
        let mut dot = ExactDot::ZERO;
        for i in 0..k {
            assert!(dot.product(a[r * k + i].to_bits(), b[i * n + c].to_bits()));
        }
        expected[r * n + c] = f64::from_bits(dot.finish());
    }
    assert!(unsafe { out.refine_x280(&left, &right, &[[0, 0], [0, 0]], cores) }.is_err());
    assert!(unsafe { out.refine_x280(&left, &right, &[[m, 0]], cores) }.is_err());
    let before = s.traffic();
    let report = unsafe { out.refine_with_cache(&left, &right, targets, cores, policy())? };
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    let values = out.to_vec()?;
    for (idx, (got, want)) in values.iter().zip(&expected).enumerate() {
        assert_eq!(got.to_bits(), want.to_bits(), "index={idx} {got} != {want}");
    }
    eprintln!("{m}x{k}x{n}, {report:?}, all bits checked");
    Ok(())
}
fn verify(s: &Session, quick: bool) -> Result<()> {
    let min = f64::from_bits(1);
    let big = f64::MAX;
    let eps = f64::EPSILON;
    let a = [big, big, min, 1., 1. + eps, 1., min];
    let cases = [
        [big, -big, 0.5, 0., 0., 0., min],
        [big, -big, -0.5, 0., 0., 0., 0.],
        [1., -1., 0., -1., 1. - eps, 0., 0.],
        [0., 0., 0., 1., 0., 2f64.powi(-53), min],
        [big, 0., 0., 0., 0., 0., 0.],
        [0., -big, 0., 0., 0., 0., 0.],
        [1., -1., 1., 0., 0., 0., 0.],
        [1., -1., 0., 0., 0., 0., 0.],
    ];
    let b: Vec<f64> = (0..7)
        .flat_map(|i| cases.iter().map(move |c| c[i]))
        .collect();
    let targets: Vec<_> = (0..8).map(|i| [0, i]).collect();
    run(s, &a, &b, [1, 7, 8], &targets, 1)?;
    if quick {
        return Ok(());
    }
    run(s, &a, &b, [1, 7, 8], &targets, 8)?;
    let mut state = 0x812189aafec07125u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        f64::from_bits(state & 0x800fffffffffffff | ((1000 + (state >> 53) % 47) << 52))
    };
    for [m, k, n] in [[137, 1025, 267], [1281, 13, 1537], [11, 32768, 13]] {
        let a: Vec<_> = (0..m * k).map(|_| next()).collect();
        let b: Vec<_> = (0..k * n).map(|_| next()).collect();
        let mut coords = vec![[m - 1, n - 1], [0, 0], [0, n - 1], [m - 1, 0]];
        coords.extend((1..m.min(n).min(129) - 1).map(|j| [j, j]));
        run(s, &a, &b, [m, k, n], &coords, 16)?;
    }
    // More than 1024 jobs on one hart must cross the descriptor boundary.
    run(
        s,
        &vec![1.; 35],
        &vec![3.; 34],
        [35, 1, 34],
        &(0..1025).map(|i| [i / 34, i % 34]).collect::<Vec<_>>(),
        1,
    )
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let cache = policy();
    let quick = std::env::args().any(|a| a == "--quick");
    verify(&s, quick)?;
    if quick {
        return Ok(());
    }
    const M: usize = 1280;
    const N: usize = 1536;
    let mut csv = String::from(
        "k,rows,cols,cores,targets,rep,tensix_guarded_ns,accu_ns,x_total_ns,setup_ns,upload_ns,dispatch_ns,max_read_ns,max_compute_ns,max_write_ns,combined_ns,host_call_ns,max_flush_ns,cache,errors\n",
    );
    for k in [1024, 19456] {
        for (rows, cols) in [(1, 1), (4, 8), (16, 32), (64, 128)] {
            if k > 1024 && rows > 16 {
                continue;
            }
            let mut a = vec![1.; M * k];
            let mut b = vec![1.; k * N];
            // Equal and opposite terms leave 2^-90 at each marked output.
            let picked = |i: usize, n: usize| i % 128 * (n / 128) + i / 128;
            let mut work = Vec::new();
            for i in 0..M {
                let scale = (1 + i % 7) as f64;
                let special = picked(i, M) < rows;
                for p in 0..k {
                    a[i * k + p] = scale
                        * if special {
                            match p {
                                0 => 2f64.powi(-90),
                                1 => 0.,
                                _ => 1.,
                            }
                        } else if p % 2 == 0 {
                            2.
                        } else {
                            1.
                        };
                }
                if special {
                    for j in 0..N {
                        if picked(j, N) < cols {
                            work.push([i, j]);
                        }
                    }
                }
            }
            for j in 0..N {
                let scale = (1 + j % 11) as f64;
                for p in 0..k {
                    b[p * N + j] = scale
                        * if picked(j, N) < cols && p % 2 == 1 {
                            -1.
                        } else {
                            1.
                        };
                }
            }
            let a = s.tensor([M, k], Layout::Left, &a)?;
            let b = s.tensor([k, N], Layout::Right, &b)?;
            let g = s.prepare_matmul(&a, &b, Mode::Guarded, Schedule::auto())?;
            let p = s.prepare_matmul(&a, &b, Mode::Accu, Schedule::auto())?;
            let mut out = p.allocate_output()?;
            let mut reference = g.allocate_output()?;
            let baseline = g.run_into(&a, &b, &mut reference)?;
            assert_eq!(baseline.corrections as usize, work.len());
            let reference = reference.to_vec()?;
            for rep in 0..3 {
                for cores in [1, 4, 16] {
                    if cores > work.len() || cores == 1 && (k > 1024 && rows >= 16 || rows >= 64) {
                        continue;
                    }
                    let before = s.traffic();
                    let t = std::time::Instant::now();
                    let r = p.run_into(&a, &b, &mut out)?;
                    let stats = unsafe { out.refine_with_cache(&a, &b, &work, cores, cache)? };
                    let combined = s.since_last_signal().unwrap();
                    let wall = t.elapsed();
                    let after = s.traffic();
                    assert_eq!(
                        (before.upload, before.download),
                        (after.upload, after.download)
                    );
                    let values = out.to_vec()?;
                    assert!(
                        values
                            .iter()
                            .zip(&reference)
                            .all(|(x, y)| x.to_bits() == y.to_bits())
                    );
                    writeln!(
                        csv,
                        "{k},{rows},{cols},{cores},{},{rep},{},{},{},{},{},{},{},{},{},{},{},{},{cache:?},0",
                        work.len(),
                        baseline.elapsed.as_nanos(),
                        r.elapsed.as_nanos(),
                        stats.elapsed.as_nanos(),
                        stats.setup.as_nanos(),
                        stats.upload.as_nanos(),
                        stats.dispatch.as_nanos(),
                        stats.read.as_nanos(),
                        stats.compute.as_nanos(),
                        stats.write.as_nanos(),
                        combined.as_nanos(),wall.as_nanos(),stats.flush.as_nanos()
                    )
                    .unwrap();
                    if rep == 0 {
                        eprintln!("k={k}, {} dots on {cores} harts {stats:?}", work.len());
                    }
                }
            }
        }
    }
    print!("{csv}");
    Ok(())
}
