//! P07. Independent high precision inputs/outputs, including hard cancellations.
use tt_bare::{Device, Network, Normalization as Op, Result, Schedule, Session, Tiles};
fn smoke(s: &Session) -> Result<()> {
    let x = s.from_slice([2, 2], &[0., 0., -3., 3.])?;
    assert!(x.layer_norm(0.).is_err());
    assert!(x.rms_norm(0.).is_err());
    assert!(x.rms_norm(-1.).is_err());
    assert!(x.softmax(2).is_err());
    let expected = x.softmax(1)?.to_vec()?;
    assert_eq!(expected[..2], [0.5, 0.5]);
    assert!(
        x.view()
            .normalize_affine_with(0, Op::Softmax, Some(&x), None, Schedule::auto())
            .is_err()
    );
    assert!(
        x.view()
            .normalize_affine_with(0, Op::RmsNorm { eps: 1. }, Some(&x), None, Schedule::auto())
            .is_err()
    );
    let weight = s.from_slice([1, 2], &[2., 3.])?;
    let bias = s.from_slice([2, 1], &[4., 5.])?;
    let (out, meta) = x.view().normalize_affine_with(
        1,
        Op::LayerNorm { eps: 7. },
        Some(&weight),
        Some(&bias),
        Schedule::auto(),
    )?;
    assert!(meta.weight && meta.bias);
    assert_eq!(out.to_vec()?, [4., 5., 2.5, 7.25]);
    let (_, empty) = s.measure_tensix(|| Ok(()))?;
    assert!(empty.elapsed.is_zero() && empty.launches == 0);
    let error = s.measure_tensix(|| x.layer_norm(0.));
    assert!(error.is_err());
    let ((nested, _), all) = s.measure_tensix(|| {
        let (a, t) = s.measure_tensix(|| x.relu())?;
        Ok((t, a.add(1.)?))
    })?;
    assert_eq!((nested.launches, all.launches), (1, 2));
    assert!(all.active >= nested.elapsed && all.elapsed >= all.active && all.host >= all.elapsed);
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    smoke(&s)?;
    println!(
        "case,op,eps,axis,n,ns,verified,nonidentical,max_ulp,max_abs,upload,download,verification"
    );
    for (case, line) in include_str!("data/normalize.txt").lines().enumerate() {
        let values: Vec<_> = line
            .split_whitespace()
            .map(|v| f64::from_bits(u64::from_str_radix(v, 16).unwrap()))
            .collect();
        let n = (values.len() - 1) / 4;
        assert_eq!(values.len(), 1 + 4 * n);
        let eps = values[0];
        let x = s.from_slice([1, n], &values[1..=n])?;
        for (i, (name, op)) in [
            ("Softmax", Op::Softmax),
            ("Layer", Op::LayerNorm { eps }),
            ("Rms", Op::RmsNorm { eps }),
        ]
        .into_iter()
        .enumerate()
        {
            let expected = &values[1 + n * (i + 1)..1 + n * (i + 2)];
            for axis in [1, 0] {
                let v = if axis == 1 { x.view() } else { x.transpose() };
                let q = if axis == 1 {
                    Schedule::auto()
                } else {
                    Schedule::auto()
                        .noc(Network::Noc1)
                        .tiles(Tiles::new([119])?)
                };
                let ((y, r), t) = s.measure_tensix(|| v.normalize_with(axis, op, q))?;
                assert_eq!((t.traffic.upload, t.traffic.download), (0, 0));
                assert_eq!(r.elapsed, t.elapsed);
                assert_eq!(y.shape(), v.shape());
                let mut max_abs = 0f64;
                let mut peak = 0;
                let mut changed = 0;
                for (&a, &b) in y.to_vec()?.iter().zip(expected) {
                    let d = if a == b {
                        0
                    } else {
                        a.to_bits().abs_diff(b.to_bits())
                    };
                    peak = peak.max(d);
                    changed += usize::from(d != 0);
                    max_abs = max_abs.max((a - b).abs());
                    assert!(
                        d <= 6,
                        "case {case} {name}, eps {eps} got {a:e} vs {b:e} ({d} ulps)"
                    );
                }
                println!(
                    "{case},{name},{eps:e},{axis},{n},{},{n},{changed},{peak},{max_abs:e},0,0,pass",
                    t.elapsed.as_nanos()
                );
            }
        }
    }
    Ok(())
}
