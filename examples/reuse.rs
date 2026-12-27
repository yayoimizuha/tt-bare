//! H01. Reuse encoded panels only inside a fixed borrow of the plan.
//! --bench runs separate experiments with one or both operands fixed.
use std::time::Instant;
use tt_bare::{Device, Layout, MatmulPlan, Mode, Report, Result, Schedule, Session, Tensor};

#[derive(Clone, Copy, Debug)]
enum Pattern {
    Dense,
    Shifted,
    Rejected,
    Edges,
    Small,
    Narrow,
    Repeat,
}
fn numbers(side: usize, outer: usize, k: usize, pattern: Pattern, variant: usize) -> Vec<f64> {
    (0..outer * k)
        .map(|i| {
            let (r, p) = if side == 0 {
                (i / k, i % k)
            } else {
                (i % outer, i / outer)
            };
            let z = (13 * r + 7 * p + 23 * variant + (r ^ p) * 3 + 17 * side) % 19;
            let f = (z + 3) as f64
                * if (r + 5 * p + variant + side + p / 3) % 7 < 2 {
                    -1.
                } else {
                    1.
                };
            let factor = if side == 0 { 1 } else { -1 };
            let delta = if p & 1 == 0 { 180 } else { -180 };
            match pattern {
                Pattern::Dense => f,
                Pattern::Shifted => f * 2f64.powi(delta * factor),
                Pattern::Rejected => {
                    if r < 16 {
                        f * 2f64.powi(delta * factor)
                    } else {
                        f
                    }
                }
                Pattern::Edges => {
                    if r == 0 {
                        match p {
                            0 => f64::from_bits(1),
                            1 => f64::from_bits(0x000f_ffff_ffff_ffff),
                            2 => f64::MIN_POSITIVE,
                            3 => {
                                if side == 0 {
                                    f64::MAX
                                } else {
                                    0.5
                                }
                            }
                            4 => {
                                if side == 0 {
                                    -f64::MAX
                                } else {
                                    0.5
                                }
                            }
                            5 => -0.,
                            _ => 0.,
                        }
                    } else if side == 1 && (p == 3 || p == 4) {
                        0.25
                    } else {
                        f
                    }
                }
                Pattern::Small => {
                    if p == 0 {
                        f * 2f64.powi(-80)
                    } else {
                        f
                    }
                }
                Pattern::Narrow => {
                    if p == 0 {
                        f
                    } else {
                        0.
                    }
                }
                Pattern::Repeat => {
                    if r < 5 && side == 0 {
                        match p {
                            0 => 2f64.powi(-90),
                            1 => 0.,
                            _ => 1.,
                        }
                    } else if r < 7 && side == 1 {
                        if p & 1 == 0 { 1. } else { -1. }
                    } else {
                        f
                    }
                }
            }
        })
        .collect()
}

struct Sample {
    plan: MatmulPlan,
    schedule: Schedule,
    mode: Mode,
    case: Pattern,
    tag: &'static str,
}
impl Sample {
    fn show(&self, strategy: &str, trial: usize, r: &Report, host_ns: u128) {
        let [m, k, n] = self.plan.shape;
        let t = r.profile.tiles().first();
        let enc = r
            .profile
            .tiles()
            .iter()
            .map(|v| v.encode)
            .max()
            .unwrap_or(0);
        let scans = r
            .profile
            .tiles()
            .iter()
            .map(|v| v.norm_scan as u64)
            .sum::<u64>();
        let [a, b] = r.reused_panels;
        println!(
            "{:?},{m},{k},{n},{:?},{},{strategy},{trial},{},{},{},{},{},{},{},{},{a},{b},{enc},{scans},{},{},{},{},{},{},{},{},pass",
            self.mode,
            self.case,
            self.tag,
            self.plan.worker_rows,
            self.plan.staged_right_per_bank > 0,
            self.plan.matrix_profile,
            r.launches,
            r.total_launches(),
            t.map_or(0, |x| x.scale_policy),
            t.map_or(0, |x| x.rejected_shift),
            t.map_or(0, |x| x.start_planes),
            r.repack[0].as_nanos(),
            r.repack[1].as_nanos(),
            r.gemm.as_nanos(),
            r.elapsed.as_nanos(),
            host_ns,
            r.corrections,
            r.tflops,
            m * n
        );
    }
    fn check(
        &self,
        s: &Session,
        x: &Tensor<'_>,
        y: &Tensor<'_>,
        out: &Tensor<'_>,
        r: &Report,
    ) -> Result<()> {
        let reference = s.prepare_matmul(x, y, self.mode, self.schedule.reuse_encoding(false))?;
        let mut other = reference.allocate_output()?;
        let before = s.traffic();
        let guard = reference.run_into(x, y, &mut other)?;
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        assert_eq!(guard.reused_panels, [0; 2]);
        assert_eq!(guard.corrections, r.corrections);
        let data = out.to_vec()?;
        let gold = other.to_vec()?;
        assert_eq!(data.len(), gold.len());
        for (i, (&a, &b)) in data.iter().zip(&gold).enumerate() {
            assert_eq!(
                a.to_bits(),
                b.to_bits(),
                "{} {:?} {:?} {i} {a} != {b}",
                self.tag,
                self.case,
                self.mode
            );
        }
        Ok(())
    }
}
fn trial(s: &Session, run: impl FnOnce() -> Result<Report>) -> Result<(Report, u128)> {
    let before = s.traffic();
    let t = Instant::now();
    let r = run()?;
    let ns = t.elapsed().as_nanos();
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    assert!(r.elapsed.as_nanos() <= ns);
    Ok((r, ns))
}
fn verify(
    s: &Session,
    mode: Mode,
    dims: [usize; 3],
    pattern: Pattern,
    tag: &'static str,
    schedule: Schedule,
) -> Result<()> {
    let [m, k, n] = dims;
    let a = s.from_slice([m, k], &numbers(0, m, k, pattern, 0))?;
    let b = s.from_slice([k, n], &numbers(1, n, k, pattern, 1))?;
    let other = if matches!(pattern, Pattern::Dense) {
        Pattern::Small
    } else {
        Pattern::Dense
    };
    let aa = s.from_slice([m, k], &numbers(0, m, k, other, 2))?;
    let bb = s.from_slice([k, n], &numbers(1, n, k, other, 3))?;
    let mut p = s.prepare_matmul(&a, &b, mode, schedule)?;
    let test = Sample {
        plan: p.plan(),
        schedule,
        mode,
        case: pattern,
        tag,
    };
    let mut u = p.allocate_output()?;
    let mut v = p.allocate_output()?;
    let mut z = p.bind(&a, &b);
    for (i, out) in [&mut u, &mut v].into_iter().enumerate() {
        let (r, ns) = trial(s, || z.run_into(out))?;
        test.check(s, &a, &b, out, &r)?;
        if test.plan.launches == 1 && test.plan.reuse_encoding && i > 0 {
            assert_eq!(
                r.reused_panels,
                [10 * m.div_ceil(1280), 12 * n.div_ceil(1536)]
            );
            assert_eq!(r.total_launches(), 1);
        }
        test.show("both", i, &r, ns);
    }
    if tag == "tall" || tag == "windows" {
        return Ok(());
    }
    let partial = b.empty_like()?;
    let mut left = p.bind_left(&a);
    for (i, y) in [&b, &bb, &b, &b, &bb].into_iter().enumerate() {
        if i == 3 {
            assert!(left.run_into(&partial, &mut u).is_err());
        }
        let (r, ns) = trial(s, || left.run_into(y, &mut u))?;
        test.check(s, &a, y, &u, &r)?;
        assert_eq!(r.reused_panels[1], 0);
        if i == 0 || i == 3 {
            assert_eq!(r.reused_panels, [0; 2]);
        }
        test.show("left", i, &r, ns);
    }
    let mut right = p.bind_right(&b);
    for (i, x) in [&a, &aa, &a, &a].into_iter().enumerate() {
        let (r, ns) = trial(s, || right.run_into(x, &mut u))?;
        test.check(s, x, &b, &u, &r)?;
        assert_eq!(r.reused_panels[0], 0);
        test.show("right", i, &r, ns);
    }
    // A regular call is independent of any previous bindings.
    let (r, ns) = trial(s, || p.run_into(&aa, &bb, &mut v))?;
    test.check(s, &aa, &bb, &v, &r)?;
    assert_eq!(r.reused_panels, [0; 2]);
    test.show("fresh", 0, &r, ns);
    Ok(())
}
fn windows(dims: [usize; 3], mode: Mode) -> Schedule {
    let [m, k, n] = dims;
    let sections = k.div_ceil(1024);
    let metadata = (10 * m.div_ceil(1280) + 12 * n.div_ceil(1536)).div_ceil(8) * 1024;
    let steps = 21 * sections + sections.div_ceil(8);
    let bytes = 22 * steps * 16384 * if mode == Mode::Exact { 2 } else { 1 };
    Schedule::auto().matmul_workspace(metadata + bytes)
}
fn benchmark(s: &Session, dims: [usize; 3], layout: bool, repeat: usize) -> Result<()> {
    let [m, k, n] = dims;
    let make = |side: usize, v: usize| {
        let (outer, shape, stored) = if side == 0 {
            (m, [m, k], Layout::Left)
        } else {
            (n, [k, n], Layout::Right)
        };
        let data = numbers(side, outer, k, Pattern::Dense, v);
        if layout {
            s.tensor(shape, stored, &data)
        } else {
            s.from_slice(shape, &data)
        }
    };
    let a = make(0, 0)?;
    let b = make(1, 1)?;
    let aa = make(0, 2)?;
    let bb = make(1, 3)?;
    let mode = Mode::Guarded;
    let schedule = Schedule::auto();
    let mut p = s.prepare_matmul(&a, &b, mode, schedule)?;
    let t = Sample {
        plan: p.plan(),
        schedule,
        mode,
        case: Pattern::Dense,
        tag: if layout { "packed" } else { "tiled" },
    };
    let mut u = p.allocate_output()?;
    let mut cold = s.prepare_matmul(&a, &b, mode, schedule.reuse_encoding(false))?;
    let mut v = cold.allocate_output()?;
    let mut fixed = p.bind(&a, &b);
    for i in 0..repeat {
        let (r, ns) = trial(s, || fixed.run_into(&mut u))?;
        let (other, tm) = trial(s, || cold.run_into(&a, &b, &mut v))?;
        assert_eq!(r.corrections, other.corrections);
        compare(&u, &v)?;
        t.show("both", i, &r, ns);
        t.show("fresh", i, &other, tm);
    }
    for side in 0..2 {
        let (name, other) = if side == 0 {
            ("left", [&b, &bb])
        } else {
            ("right", [&a, &aa])
        };
        let mut fixed = if side == 0 {
            p.bind_left(&a)
        } else {
            p.bind_right(&b)
        };
        let mut plain = if side == 0 {
            cold.bind_left(&a)
        } else {
            cold.bind_right(&b)
        };
        for i in 0..repeat {
            let partner = other[i % 2];
            let ((r, ns), (q, tm)) = if i % 2 == 0 {
                (
                    trial(s, || fixed.run_into(partner, &mut u))?,
                    trial(s, || plain.run_into(partner, &mut v))?,
                )
            } else {
                let second = trial(s, || plain.run_into(partner, &mut v))?;
                (trial(s, || fixed.run_into(partner, &mut u))?, second)
            };
            assert_eq!(r.corrections, q.corrections);
            compare(&u, &v)?;
            t.show(name, i, &r, ns);
            t.show(&format!("{name}_raw"), i, &q, tm);
        }
    }
    Ok(())
}
fn compare(x: &Tensor<'_>, y: &Tensor<'_>) -> Result<()> {
    let a = x.to_vec()?;
    let b = y.to_vec()?;
    assert_eq!(a.len(), b.len());
    assert!(a.iter().zip(&b).all(|(v, w)| v.to_bits() == w.to_bits()));
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let opt = std::env::args().nth(1);
    println!(
        "mode,m,k,n,pattern,test,strategy,trial,rows,staged,profile,windows,launches,policy,rejected,planes,reused_a,reused_b,max_encode_cycles,sum_norm_cycles,repack_a_ns,repack_b_ns,gemm_ns,elapsed_ns,host_ns,corrections,tflops,verified,verification"
    );
    use Pattern::*;
    if opt.as_deref() == Some("--bench") {
        for dims in [[1280, 1024, 1536], [15360, 1024, 256], [512, 1024, 15360]] {
            for layout in [true, false] {
                benchmark(&s, dims, layout, 6)?;
            }
        }
        return Ok(());
    }
    if opt.as_deref() == Some("--long") {
        for dims in [[172, 19456, 205], [192, 32768, 192], [2561, 4096, 1793]] {
            benchmark(&s, dims, true, 6)?;
        }
        return Ok(());
    }
    for mode in [Mode::Guarded, Mode::Accu, Mode::Fast, Mode::Exact] {
        let q = Schedule::auto().reuse_output(false);
        let patterns = if opt.as_deref() == Some("--quick") {
            &[Dense, Shifted][..]
        } else {
            &[Dense, Shifted, Rejected, Edges, Small, Narrow, Repeat][..]
        };
        for &pat in patterns {
            verify(&s, mode, [193, 1024, 173], pat, "standard", q)?;
        }
        if opt.as_deref() == Some("--quick") {
            continue;
        }
        let dims = [2561, 16, 17];
        verify(&s, mode, dims, Dense, "windows", windows(dims, mode))?;
        if mode == Mode::Exact {
            let dims = [17, 33, 3101];
            verify(&s, mode, dims, Edges, "windows", windows(dims, mode))?;
            verify(&s, mode, [3, 127, 5], Edges, "direct", q)?;
        } else {
            verify(&s, mode, [2561, 65, 33], Edges, "tall", q)?;
            verify(
                &s,
                mode,
                [2561, 1024, 33],
                Repeat,
                "tall",
                q.reuse_output(true),
            )?;
        }
    }
    if cfg!(feature = "profile") && opt.is_none() {
        for rows in [193, 2561] {
            for staged in [false, true] {
                verify(
                    &s,
                    Mode::Guarded,
                    [rows, 1024, 43],
                    Repeat,
                    "tall",
                    Schedule::auto().profile_matrix(true).reuse_output(staged),
                )?;
            }
        }
    }
    Ok(())
}
