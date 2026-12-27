// Exercise disjoint allocations, including a live sentinel, changed operands
// with the same plan, and output reuse across all GEMM modes.
use tt_bare::{Device, Layout, Mode, Schedule};
fn main() -> tt_bare::Result<()> {
    let s = Device::open()?.into_session();
    let x = s.tensor([1, 1], Layout::Left, &[3.])?;
    let y = s.tensor([1, 1], Layout::Right, &[7.])?;
    let sentinel = x.matmul(&y)?;
    for (m, k, n, mode) in [
        (17, 129, 13, Mode::Guarded),
        (17, 129, 13, Mode::Fast),
        (17, 129, 13, Mode::Accu),
        (17, 129, 13, Mode::Exact),
        (192, 1025, 181, Mode::Exact),
        (2561, 64, 17, Mode::Guarded),
    ] {
        let av: Vec<_> = (0..m * k).map(|i| (i % 23) as f64 - 11.).collect();
        let bv: Vec<_> = (0..k * n).map(|i| (i % 19) as f64 - 8.).collect();
        let b = s.tensor([k, n], Layout::Right, &bv)?;
        let a = s.tensor([m, k], Layout::Left, &av)?;
        let alt = s.tensor(
            [m, k],
            Layout::Left,
            &av.iter().map(|x| -x).collect::<Vec<_>>(),
        )?;
        let p = s.prepare_matmul(&a, &b, mode, Schedule::auto())?;
        let mut out = p.allocate_output()?;
        assert!(out.to_vec().is_err());
        for (src, sign) in [(&a, 1.), (&alt, -1.), (&a, 1.)] {
            let before = s.traffic();
            let report = p.run_into(src, &b, &mut out)?;
            let after = s.traffic();
            assert_eq!(
                (before.upload, before.download),
                (after.upload, after.download)
            );
            let values = out.to_vec()?;
            for (i, &v) in values.iter().enumerate() {
                let expected = (0..k)
                    .map(|j| av[i / n * k + j] * bv[j * n + i % n])
                    .sum::<f64>();
                assert_eq!(v, sign * expected, "{mode:?} at {i}");
            }
            println!(
                "{mode:?} {m}x{k}x{n} rows={} scratch={} elapsed={:?} matrix_bytes=0",
                p.rows(),
                p.scratch_bytes_per_bank(),
                report.elapsed
            );
        }
        assert_eq!(sentinel.to_vec()?, [21.]);
    }
    Ok(())
}
