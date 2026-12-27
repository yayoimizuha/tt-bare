//! H1: vary cancellation density while keeping the matrix dimensions fixed.
//! Usage: cargo run --release --example corrections -- <directory> [--quick|--long]
use std::{fmt::Write, path::PathBuf, time::Duration};
use tt_bare::{Device, Layout, Mode, Phase, Result, Schedule, Session};

#[derive(Clone, Copy, Debug)]
struct Case {
    rows: usize,
    cols: usize,
    spread: bool,
    k: usize,
    sparse: bool,
}
const M: usize = 1280;
const N: usize = 1536;
fn selected(i: usize, count: usize, n: usize, spread: bool) -> bool {
    let index = if spread {
        i % 128 * (n / 128) + i / 128
    } else {
        i
    };
    index < count
}
fn left(i: usize) -> f64 {
    (1 + i % 7) as f64
}
fn right(j: usize) -> f64 {
    (1 + j % 11) as f64
}
impl Case {
    fn a(self, i: usize) -> bool {
        selected(i, self.rows, M, self.spread)
    }
    fn b(self, j: usize) -> bool {
        selected(j, self.cols, N, self.spread)
    }
    fn inputs(self) -> (Vec<f64>, Vec<f64>) {
        let k = self.k;
        let mut a = vec![0.; M * k];
        let mut b = vec![0.; k * N];
        for i in 0..M {
            let l = left(i);
            for p in 0..k {
                a[i * k + p] = l * if self.a(i) {
                    if self.sparse {
                        if p == 0 { 1. } else { 0. }
                    } else {
                        match p {
                            0 => 2f64.powi(-90),
                            1 => 0.,
                            _ => 1.,
                        }
                    }
                } else if p & 1 == 0 {
                    2.
                } else {
                    1.
                };
            }
        }
        for j in 0..N {
            let r = right(j);
            for p in 0..k {
                b[p * N + j] = if self.b(j) && p & 1 == 1 { -r } else { r };
            }
        }
        (a, b)
    }
    fn reference(self, i: usize, j: usize) -> f64 {
        // With an alternating column the matched pairs cancel and leave
        // precisely 2^-90 times the two small integer factors. With a
        // positive column the same term is strictly below half an ulp.
        let x = match (self.a(i), self.b(j)) {
            (true, _) if self.sparse => 1.,
            (true, true) => 2f64.powi(-90),
            (true, false) => (self.k - 2) as f64,
            (false, true) => (self.k / 2) as f64,
            (false, false) => (self.k / 2 * 3) as f64,
        };
        left(i) * right(j) * x
    }
    fn run(
        self,
        s: &Session,
        dir: &std::path::Path,
        rep: usize,
        samples: &mut String,
    ) -> Result<()> {
        let (av, bv) = self.inputs();
        let a = s.tensor([M, self.k], Layout::Left, &av)?;
        let b = s.tensor([self.k, N], Layout::Right, &bv)?;
        drop((av, bv));
        let p = s.prepare_matmul(&a, &b, Mode::Guarded, Schedule::auto())?;
        let mut out = p.allocate_output()?;
        let before = s.traffic();
        s.start_trace(Duration::from_millis(2), 16384)?;
        let result = p.run_into(&a, &b, &mut out);
        let t = s.finish_trace().unwrap();
        let r = result?;
        let after = s.traffic();
        assert_eq!(before.upload, after.upload);
        assert_eq!(before.download, after.download);
        assert_eq!(t.dropped, 0);
        assert!(t.samples.iter().all(|x| x.values.thermal_trips == 0
            && !x.values.cable_fault
            && x.values.uncorrectable_gddr == 0));
        let samples_in: Vec<_> = t
            .samples
            .iter()
            .filter(|s| s.phase == Phase::Running)
            .map(|s| s.values)
            .collect();
        let mean = |get: fn(tt_bare::Telemetry) -> u32| {
            samples_in.iter().map(|&v| get(v) as f64).sum::<f64>() / samples_in.len() as f64
        };
        let maximum = samples_in.iter().map(|c| c.input_w).max().unwrap_or(0);
        let got = out.to_vec()?;
        let mut errors = 0;
        for (idx, &v) in got.iter().enumerate() {
            let expected = self.reference(idx / N, idx % N);
            if v.to_bits() != expected.to_bits() {
                if errors == 0 {
                    eprintln!("first mismatch {self:?} index={idx} got={v} expected={expected}");
                }
                errors += 1;
            }
        }
        assert_eq!(errors, 0);
        let label = if self.sparse {
            "sparse"
        } else if self.spread {
            "spread"
        } else {
            "cluster"
        };
        let stem = format!("{label}-{}-{}-{}-{rep}", self.k, self.rows, self.cols);
        let timing = r.profile.tiles();
        assert_eq!(timing.len(), 120);
        assert_eq!(
            timing.iter().map(|s| s.corrected as u64).sum::<u64>(),
            r.corrections
        );
        let max = |f: fn(&tt_bare::GemmCounters) -> u32| timing.iter().map(f).max().unwrap();
        let expected = if self.sparse {
            self.rows * N
        } else {
            self.rows * self.cols
        };
        std::fs::write(dir.join(format!("{stem}.csv")), r.profile.csv()).unwrap();
        let mut trace = String::from(
            "phase,time_us,mhz,ceiling_mhz,input_w,asic_c,arbiter,thermal_trips,cable_fault,gddr_ue\n",
        );
        for event in t.samples {
            let v = event.values;
            writeln!(
                trace,
                "{:?},{},{},{},{},{:.2},{},{},{},{}",
                event.phase,
                event.time.as_micros(),
                v.ai_mhz,
                v.ceiling_mhz,
                v.input_w,
                v.asic_c,
                v.clock_limit_id,
                v.thermal_trips,
                v.cable_fault as u8,
                v.uncorrectable_gddr
            )
            .unwrap();
        }
        std::fs::write(dir.join(format!("{stem}-trace.csv")), trace).unwrap();
        writeln!(samples,"{stem},{M},{},{N},{label},{},{},{rep},{expected},{},{},{:.9},{},{},{},{},{:.2},{:.2},{maximum},{},{errors}",self.k,self.rows,self.cols,r.corrections,
            r.elapsed.as_nanos(),r.tflops,max(|x|x.found),max(|x|x.corrected),max(|x|x.repair),max(|x|x.may_wrap as u32),
            mean(|v|v.ai_mhz),mean(|v|v.input_w),samples_in.len()).unwrap();
        std::fs::write(dir.join("samples.csv"), samples.as_bytes()).unwrap();
        println!(
            "{stem} {expected} candidates {} corrected, {:.3} ms, {} max cycles, all values checked",
            r.corrections,
            r.elapsed.as_secs_f64() * 1000.,
            max(|x| x.repair)
        );
        Ok(())
    }
}
fn main() -> Result<()> {
    let dir = PathBuf::from(std::env::args().nth(1).expect("output directory"));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(
        !dir.join("samples.csv").exists(),
        "select an unused output directory"
    );
    let quick = std::env::args().any(|a| a == "--quick");
    let long = std::env::args().any(|a| a == "--long");
    let k = if long { 19456 } else { 1024 };
    let s = Device::open()?.into_session();
    let mut all = Vec::new();
    for (rows, cols) in [
        (0, 0),
        (1, 1),
        (4, 8),
        (16, 32),
        (64, 128),
        (256, 384),
        (640, 768),
        (M, N),
    ] {
        if quick && ![0, 1, 16, 64].contains(&rows) || long && rows > 64 {
            continue;
        }
        for spread in [false, true] {
            if spread && (rows <= 1 || rows == M || quick) {
                continue;
            }
            all.push(Case {
                rows,
                cols,
                k,
                spread,
                sparse: false,
            });
        }
    }
    for rows in if long || quick {
        &[1][..]
    } else {
        &[1, 16, 128]
    } {
        all.push(Case {
            rows: *rows,
            cols: 0,
            k,
            spread: true,
            sparse: true,
        });
    }
    let mut samples = String::from(
        "id,m,k,n,pattern,rows,cols,rep,expected,corrections,ns,tflops,max_found,max_assigned,max_repair_cycles,may_wrap,mean_mhz,mean_w,max_w,samples,errors\n",
    );
    for rep in 0..if quick { 1 } else { 3 } {
        for c in &all {
            c.run(&s, &dir, rep, &mut samples)?;
        }
        let n = all.len();
        all.rotate_left(n / 3);
    }
    Ok(())
}
