//! P02. Overlay the packed B image with C only after the archive barrier.
//! Exercise corrections with a different B base on a reused plan.
use tt_bare::{Device, Mode, Schedule, Session};
fn check(s: &Session, [m, k, n]: [usize; 3], mode: Mode, hostile: bool) -> tt_bare::Result<()> {
    let src = |i: usize| ((i.wrapping_mul(0x249bd93d) ^ (i * 2677 + 101)) % 31) as f64 - 15.;
    let av: Vec<_> = (0..m * k).map(|x| src(x + 17)).collect();
    let mut bv: Vec<_> = (0..k * n).map(|x| src(x + 251)).collect();
    if hostile {
        // A wide column forces correction. Keep the tail of K nonzero.
        bv[n - 1] = f64::from_bits(1);
        bv[(k - 1) * n + n - 1] = 2f64.powi(900);
    }
    let alt: Vec<_> = bv
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            if hostile && (i + 1) % n == 0 {
                -x
            } else {
                3. - x
            }
        })
        .collect();
    let a = s.from_slice([m, k], &av)?;
    let b = s.from_slice([k, n], &bv)?;
    let different = s.from_slice([k, n], &alt)?;
    let profile = mode == Mode::Guarded && std::env::args().any(|arg| arg == "--profile");
    let request = Schedule::auto().reuse_output(true).profile_matrix(profile);
    if mode == Mode::Exact {
        assert!(s.prepare_matmul(&a, &b, mode, request).is_err());
        return Ok(());
    }
    let plan = s.prepare_matmul(&a, &b, mode, request)?;
    let desc = plan.plan();
    assert_eq!(desc.matrix_profile, profile);
    assert_eq!(desc.launches, 1);
    assert_eq!(desc.repack_per_bank[1], 0);
    assert!(desc.staged_right_per_bank > 0 && desc.staged_right_per_bank <= desc.output_per_bank);
    let mut result = plan.allocate_output()?;
    for (trial, target) in [&b, &different, &b].into_iter().enumerate() {
        let baseline = s.prepare_matmul(&a, target, mode, Schedule::auto().reuse_output(false))?;
        let mut regular = baseline.allocate_output()?;
        let expected = baseline.run_into(&a, target, &mut regular)?;
        let before = s.traffic();
        let got = plan.run_into(&a, target, &mut result)?;
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        assert!(got.repack[1].as_nanos() != 0);
        assert_eq!(got.corrections, expected.corrections);
        if hostile {
            assert!(got.corrections > 0);
        }
        let exact = regular.to_vec()?;
        let values = result.to_vec()?;
        for (i, (&v, &r)) in values.iter().zip(&exact).enumerate() {
            assert_eq!(
                v.to_bits(),
                r.to_bits(),
                "{m}x{k}x{n} {mode:?} {trial} {:?} entry ({},{}) {v} versus {r}",
                got,
                i / n,
                i % n
            );
        }
        println!(
            "{mode:?},{m},{k},{n},{hostile},{trial},{},{},{},{},{},{},{},{},pass",
            desc.worker_rows,
            desc.staged_right_per_bank,
            got.corrections,
            expected.gemm.as_nanos(),
            got.gemm.as_nanos(),
            got.repack[1].as_nanos(),
            got.elapsed.as_nanos(),
            m * n
        );
    }
    assert_eq!(a.to_vec()?, av);
    assert_eq!(b.to_vec()?, bv);
    assert_eq!(different.to_vec()?, alt);
    Ok(())
}
fn main() -> tt_bare::Result<()> {
    let s = Device::open()?.into_session();
    println!(
        "mode,m,k,n,hostile,trial,worker_rows,saved_bank,corrections,standard_ns,gemm_ns,transpose_ns,elapsed_ns,elements,verification"
    );
    for shape in [
        [3, 7, 13],
        [17, 129, 133],
        [5, 1024, 1541],
        [129, 1023, 131],
    ] {
        check(&s, shape, Mode::Guarded, true)?;
    }
    for mode in [Mode::Fast, Mode::Accu, Mode::Exact] {
        check(&s, [33, 37, 133], mode, false)?;
    }
    for shape in [[1281, 2047, 7], [2561, 2049, 13], [2561, 1024, 129]] {
        check(&s, shape, Mode::Guarded, true)?;
    }
    Ok(())
}
