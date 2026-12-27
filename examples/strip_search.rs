//! P07. Compare automatic strip assignment to explicit alternatives.
//! Use --held-out only after fixing the plan for the training shapes.
use tt_bare::{Device, Normalization, Result, Schedule, Session, Unary};

fn compare(s: &Session, [m, n]: [usize; 2], held: bool) -> Result<()> {
    let salt = if held { 893 } else { 107 };
    let data: Vec<_> = (0..m * n)
        .map(|i| ((i * salt + 103) % 2017) as f64 / 252. - 4.)
        .collect();
    let x = s.from_slice([m, n], &data)?;
    for (op, axis) in [("Exp", 1), ("Rms", 1), ("Rms", 0)] {
        let candidates: Vec<usize> = if op == "Exp" {
            vec![1, 2, 4, 8, 16, 32, 64, 128]
        } else if axis == 0 {
            (1..=16).collect()
        } else {
            (1..=32)
                .chain([36, 40, 42, 43, 48, 56, 64, 85, 96, 128])
                .collect()
        };
        let mut baseline = Vec::new();
        let mut choices = vec![0];
        choices.extend(candidates);
        for trial in 0..3 {
            // Shift later rounds so that the same choice is not always first.
            if trial != 0 {
                choices.rotate_left(5);
            }
            for &requested in &choices {
                let q = if requested == 0 {
                    Schedule::auto()
                } else {
                    Schedule::auto().strips_per_block(requested)
                };
                let before = s.traffic();
                let (out, elapsed, strips, workers, harts, jobs, passes) = if op == "Exp" {
                    let (y, r) = x.view().unary_with(Unary::Exp, q)?;
                    (
                        y,
                        r.elapsed,
                        r.strips_per_block,
                        r.max_concurrent_workers,
                        r.harts_per_worker,
                        r.jobs,
                        1,
                    )
                } else {
                    let (y, r) = x.normalize_with(axis, Normalization::RmsNorm { eps: 1e-5 }, q)?;
                    let p = r.plan;
                    (
                        y,
                        r.elapsed,
                        p.strips_per_block,
                        p.max_concurrent_workers,
                        p.harts_per_worker,
                        p.jobs,
                        p.passes,
                    )
                };
                if requested != 0 {
                    assert_eq!(requested, strips);
                }
                let after = s.traffic();
                assert_eq!(
                    (before.upload, before.download),
                    (after.upload, after.download)
                );
                let values = out.to_vec()?;
                if baseline.is_empty() {
                    let mut ss = vec![0.; if axis == 1 { m } else { n }];
                    if op != "Exp" {
                        for (i, &v) in data.iter().enumerate() {
                            ss[if axis == 1 { i / n } else { i % n }] += v * v;
                        }
                    }
                    let width = if axis == 1 { n } else { m };
                    for (i, (&a, &v)) in data.iter().zip(&values).enumerate() {
                        let expected = if op == "Exp" {
                            a.exp()
                        } else {
                            a / (ss[if axis == 1 { i / n } else { i % n }] / width as f64 + 1e-5)
                                .sqrt()
                        };
                        assert!((v - expected).abs() <= 3e-14 * (1. + expected.abs()));
                    }
                    baseline = values;
                } else {
                    for (i, (&a, &b)) in baseline.iter().zip(&values).enumerate() {
                        assert_eq!(
                            a.to_bits(),
                            b.to_bits(),
                            "{op} axis {axis} strips {strips} element {i}"
                        );
                    }
                }
                println!(
                    "{held},{m},{n},{op},{axis},{trial},{requested},{strips},{workers},{harts},{jobs},{passes},{},{},0,0,pass",
                    elapsed.as_nanos(),
                    m * n
                );
            }
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let held = std::env::args().any(|a| a == "--held-out");
    let shapes = if held {
        [[913, 1153], [2049, 257], [384, 384]]
    } else {
        [[1024, 1024], [768, 1280], [193, 257]]
    };
    let s = Device::open()?.into_session();
    let a = s.from_slice([2, 3], &[1.; 6])?;
    for n in [0, 3, 256] {
        assert!(
            a.view()
                .unary_with(Unary::Exp, Schedule::auto().strips_per_block(n))
                .is_err()
        );
    }
    assert!(
        a.normalize_with(
            0,
            Normalization::Softmax,
            Schedule::auto().strips_per_block(17)
        )
        .is_err()
    );
    println!(
        "held,m,n,op,axis,trial,requested,strips,workers,harts,jobs,passes,ns,verified,upload,download,verification"
    );
    for shape in shapes {
        compare(&s, shape, held)?;
    }
    Ok(())
}
