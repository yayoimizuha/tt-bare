//! P02. Time all conversions on the critical path and check both copies
//! and repeated uses of the same plan. The CPU reference is exact here.
use tt_bare::{Device, Layout, MatmulPlan, Mode, Schedule, Session};

fn run(s: &Session, [m, k, n]: [usize; 3], mode: Mode, height: usize) -> tt_bare::Result<()> {
    let av: Vec<_> = (0..m * k)
        .map(|i| ((i * 7 + i / k * 3) % 23) as f64 - 11.)
        .collect();
    let bv: Vec<_> = (0..k * n)
        .map(|i| ((i * 3 + i / n * 7) % 19) as f64 - 9.)
        .collect();
    let a = s.from_slice([m, k], &av)?;
    let b = s.from_slice([k, n], &bv)?;
    let mw = m.div_ceil(1280);
    let nw = n.div_ceil(1536);
    let sections = k.div_ceil(1024);
    let metadata = (mw * 10 + nw * 12).div_ceil(8) * 1024;
    let steps = sections * 21 + sections.div_ceil(8);
    let bytes = (10 * height + 12 * nw) * steps * 16384 + metadata;
    let schedule = if height == 0 {
        Schedule::auto()
    } else {
        Schedule::auto().matmul_workspace(bytes)
    };
    let plan = s.prepare_matmul(&a, &b, mode, schedule)?;
    let p = plan.plan();
    assert_eq!(
        p,
        MatmulPlan::inspect_layouts([m, k, n], [a.layout(), b.layout()], mode, schedule)?
    );
    if height != 0 {
        assert!(p.scratch_per_bank <= bytes);
        assert_eq!(p.window_waves, [height, nw]);
        assert_eq!(p.launches, mw.div_ceil(height));
    }
    let mut out = plan.allocate_output()?;
    assert!(out.to_vec().is_err());
    let partial = b.empty_like()?;
    let before = s.traffic();
    assert!(plan.run_into(&a, &partial, &mut out).is_err());
    if b.layout() != Layout::Right {
        let packed = b.repack(Layout::Right)?;
        assert!(plan.run_into(&a, &packed, &mut out).is_err());
    }
    assert!(out.to_vec().is_err());
    assert_eq!(before.upload, s.traffic().upload);
    let mut prev = None;
    for step in 0..3 {
        let before = s.traffic();
        let report = plan.run_into(&a, &b, &mut out)?;
        let after = s.traffic();
        assert_eq!(
            (after.upload, after.download),
            (before.upload, before.download)
        );
        assert_eq!(report.launches, p.launches);
        assert_eq!(
            report.repack.map(|d| !d.is_zero()),
            p.repack_per_bank.map(|n| n != 0)
        );
        assert!(report.elapsed >= report.gemm + report.repack[0] + report.repack[1]);
        assert_eq!(
            report.tflops,
            2. * (m * k * n) as f64 / report.elapsed.as_secs_f64() / 1e12
        );
        let data = out.to_vec()?;
        if let Some(old) = &prev {
            assert_eq!(&data, old)
        } else {
            for (i, v) in data.iter().enumerate() {
                let reference: f64 = (0..k).map(|j| av[i / n * k + j] * bv[j * n + i % n]).sum();
                assert_eq!(
                    *v,
                    reference,
                    "{m}x{k}x{n} {mode:?} h={height} ({},{})",
                    i / n,
                    i % n
                );
            }
            prev = Some(data);
        }
        println!(
            "{mode:?},{m},{k},{n},{height},{step},{},{},{},{},{},{},{},{},{},{},{},{},{},{},0,0,pass",
            p.worker_rows,
            p.window_waves[0],
            p.window_waves[1],
            p.scratch_per_bank,
            p.repack_per_bank[0],
            p.repack_per_bank[1],
            report.repack[0].as_nanos(),
            report.repack[1].as_nanos(),
            report.gemm.as_nanos(),
            report.elapsed.as_nanos(),
            report.launches,
            report.total_launches(),
            report.corrections,
            report.tflops
        );
    }
    assert_eq!(a.to_vec()?, av);
    assert_eq!(b.to_vec()?, bv);
    Ok(())
}
fn main() -> tt_bare::Result<()> {
    let s = Device::open()?.into_session();
    println!(
        "mode,m,k,n,requested_height,trial,worker_rows,height,width,scratch_bank,left_bank,right_bank,left_ns,right_ns,gemm_ns,elapsed_ns,gemm_launches,total_launches,corrections,tflops,upload,download,verification"
    );
    for mode in [Mode::Guarded, Mode::Fast, Mode::Accu, Mode::Exact] {
        for dims in [
            [17, 129, 13],
            [1280, 1024, 17],
            [1153, 897, 1],
            [3, 1, 1],
            [1, 129, 133],
        ] {
            run(&s, dims, mode, 0)?;
        }
        if mode != Mode::Exact {
            for (dims, h) in [
                ([2561, 64, 17], 2),
                ([1281, 1, 1537], 1),
                ([6401, 33, 65], 3),
            ] {
                run(&s, dims, mode, 0)?;
                run(&s, dims, mode, h)?;
            }
        }
    }
    Ok(())
}
