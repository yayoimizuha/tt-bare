//! P05. Batched guard/fast/accu/exact using the same input values for
//! comparisons with and without persistent panel reuse.
use tt_bare::{Device, Mode, Result, Schedule, Session};

fn check(s: &Session, [m, k, n]: [usize; 3], mode: Mode, staged: bool) -> Result<()> {
    let value = |i: usize, seed: usize| ((i * 53 + (i / 23) * 7 + seed * 37) % 31) as f64 - 15.;
    let a: Vec<Vec<_>> = (0..4)
        .map(|seed| (0..m * k).map(|i| value(i, seed)).collect())
        .collect();
    let b: Vec<Vec<_>> = (5..9)
        .map(|seed| (0..k * n).map(|i| value(i, seed)).collect())
        .collect();
    let x = a
        .iter()
        .map(|a| s.from_slice([m, k], a))
        .collect::<Result<Vec<_>>>()?;
    let y = b
        .iter()
        .map(|b| s.from_slice([k, n], b))
        .collect::<Result<Vec<_>>>()?;
    let repeat = s.from_slice([k, n], &b[0])?;
    let schedule = Schedule::auto().reuse_output(staged);
    let mut p =
        s.prepare_batched_matmul(&[&x[0]], &[&y[0], &y[1], &y[2], &y[3]], mode, schedule)?;
    assert!(p.outputs().iter().all(|t| t.to_vec().is_err()));
    assert!(p.run(&[&x[0], &x[1]], &[&y[0]]).is_err());
    for (test, ai, bi, skips) in [
        ("left", &[1usize][..], &[0usize, 1, 2, 3][..], [3, 0]),
        ("right", &[1, 2, 3, 0], &[0], [0, 3]),
        ("same_data", &[1, 2, 3, 0], &[0, 4, 0, 4], [0, 0]),
        ("pairs", &[0, 0, 1, 1], &[3, 3, 3, 0], [2, 2]),
        ("different", &[0, 1, 2, 3], &[0, 1, 2, 3], [0, 0]),
        ("changed", &[1, 2, 3, 0], &[1], [0, 3]),
    ] {
        let left: Vec<_> = ai.iter().map(|&i| &x[i]).collect();
        let right: Vec<_> = bi
            .iter()
            .map(|&i| if i == 4 { &repeat } else { &y[i] })
            .collect();
        let before = s.traffic();
        let r = p.run(&left, &right)?;
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        assert_eq!(r.items.len(), 4);
        assert_eq!(
            r.reused,
            [
                skips[0],
                if staged {
                    usize::from(test == "pairs")
                } else {
                    skips[1]
                }
            ]
        );
        assert_eq!(r.launches, 12 - r.reused[0] - r.reused[1]);
        assert!(
            r.elapsed
                >= r.items
                    .iter()
                    .map(|r| r.elapsed)
                    .sum::<std::time::Duration>()
        );
        assert_eq!(
            r.tflops,
            2. * (m * k * n) as f64 * 4. / r.elapsed.as_secs_f64() / 1e12
        );
        let partial = x[0].empty_like()?;
        assert!(p.run(&[&partial], &[&y[0], &y[1], &y[2], &y[3]]).is_err());
        for (i, t) in p.outputs().iter().enumerate() {
            let (a, b) = (&a[ai[i % ai.len()]], &b[bi[i % bi.len()] % 4]);
            let data = t.to_vec()?;
            for (j, &v) in data.iter().enumerate() {
                let want: f64 = (0..k).map(|u| a[j / n * k + u] * b[u * n + j % n]).sum();
                assert_eq!(v, want, "{test} {mode:?} output {i} at {j}");
            }
        }
        println!(
            "{mode:?},{m},{k},{n},{staged},{test},4,{},{},{},{},{},{},{},0,0,{},{},pass",
            r.reused[0],
            r.reused[1],
            r.launches,
            r.elapsed.as_nanos(),
            r.corrections,
            r.tflops,
            4 * m * n,
            r.reused_panels[0],
            r.reused_panels[1]
        );
    }
    assert_eq!(p.into_outputs().len(), 4);
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    println!(
        "mode,m,k,n,staged,pattern,batch,reused_a,reused_b,launches,ns,corrections,tflops,verified,upload,download,panels_a,panels_b,verification"
    );
    for mode in [Mode::Guarded, Mode::Accu, Mode::Fast, Mode::Exact] {
        check(&s, [17, 135, 19], mode, false)?;
    }
    for reuse in [false, true] {
        check(&s, [133, 1024, 71], Mode::Guarded, reuse)?;
    }
    let a = s.from_slice([2, 1], &[2., 3.])?;
    let b = s.from_slice([1, 2], &[5., 7.])?;
    let c = s.batched_matmul(&[&a, &a], &[&b])?;
    for t in c {
        assert_eq!(t.to_vec()?, vec![10., 14., 15., 21.]);
    }
    Ok(())
}
