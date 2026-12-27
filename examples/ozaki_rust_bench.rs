//! With no arguments run small comparisons. See tools/ozaki-inputs.py for
//! the --accuracy and --large input files. All transfers and hashes are
//! outside the device interval.
use std::{
    fs::{self, File},
    io::{BufWriter, Read, Write},
    process::{Command, Stdio},
    time::Duration,
};
use tt_bare::{Device, Layout, Mode, Schedule};
#[path = "../device/exact_dot.rs"]
mod dot;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn load(f: &mut File, n: usize) -> Result<Vec<f64>> {
    let mut x = vec![0.; n];
    // Every bit pattern is a valid f64.
    f.read_exact(unsafe { std::slice::from_raw_parts_mut(x.as_mut_ptr().cast(), 8 * n) })?;
    Ok(x)
}
fn hash(x: &[f64], blocked: bool) -> Result<String> {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut f = BufWriter::with_capacity(1024 * 1024, child.stdin.take().unwrap());
    // Native little-endian binary64 on the x86-64 host.
    let bytes = unsafe { std::slice::from_raw_parts(x.as_ptr().cast::<u8>(), x.len() * 8) };
    if blocked {
        for i in 0..18 {
            for j in 0..15 {
                for t in 0..120 {
                    for row in 0..128 {
                        let p =
                            (((i * 10 + t / 12) * 128 + row) * 23040 + (j * 12 + t % 12) * 128) * 8;
                        f.write_all(&bytes[p..p + 1024])?
                    }
                }
            }
        }
    } else {
        f.write_all(bytes)?
    }
    f.flush()?;
    drop(f);
    let out = child.wait_with_output()?;
    assert!(out.status.success());
    Ok(String::from_utf8(out.stdout)?[..64].to_owned())
}
fn check(d: &mut Device, name: &str, [m, k, n]: [usize; 3], a: &[f64], b: &[f64]) -> Result<()> {
    let (x, old) = d.matmul(a, b, m, k, n, Mode::Guarded)?;
    let (y, new) = d.matmul_rust_ozaki(a, b, m, k, n)?;
    let mut matches = 0;
    let mut exact = Vec::new();
    let mut ulps = 0;
    for i in 0..m {
        for j in 0..n {
            let mut sum = dot::ExactDot::ZERO;
            for l in 0..k {
                assert!(sum.product(a[i * k + l].to_bits(), b[l * n + j].to_bits()))
            }
            let v = f64::from_bits(sum.finish());
            let ord = |f: f64| {
                if f.is_sign_negative() {
                    !f.to_bits()
                } else {
                    f.to_bits() ^ (1 << 63)
                }
            };
            ulps = ulps.max(ord(v).abs_diff(ord(y[i * n + j])));
            matches += usize::from(v.to_bits() == y[i * n + j].to_bits());
            exact.push(v)
        }
    }
    let diffs = x
        .iter()
        .zip(&y)
        .filter(|(a, b)| a.to_bits() != b.to_bits())
        .count();
    println!(
        "{name},{m},{k},{n},{},{},{diffs},{ulps},{matches},{},{},{}",
        old.corrections,
        new.corrections,
        hash(&x, false)?,
        hash(&y, false)?,
        hash(&exact, false)?
    );
    assert_eq!((diffs, new.corrections), (0, old.corrections));
    Ok(())
}
fn large(count: usize) -> Result<()> {
    let (m, k, n) = (23040, 19456, 23040);
    let a = load(&mut File::open("A")?, m * k)?;
    let b = load(&mut File::open("B")?, n * k)?;
    let s = Device::open()?.into_session();
    println!("layout,trial,backend,elapsed_ms,gemm_ms,tflops,corrections,sha256");
    for packed in [true, false] {
        let layout = if packed { "packed" } else { "tiled" };
        let a = s.tensor(
            [m, k],
            if packed { Layout::Left } else { Layout::Tiled },
            &a,
        )?;
        let b = s.tensor(
            [k, n],
            if packed { Layout::Right } else { Layout::Tiled },
            &b,
        )?;
        let p = s.prepare_matmul(&a, &b, Mode::Guarded, Schedule::auto())?;

        for trial in 1..=count {
            for rust in [trial % 2 == 1, trial % 2 == 0] {
                let backend = if rust { "rust" } else { "sfpi" };
                // Poison a fresh output before every sample, outside the trace.
                let mut c = p.allocate_output()?;
                let path = format!("{layout}-{trial}-{backend}");
                s.start_trace(Duration::from_millis(2), 16384)?;
                let result = if rust {
                    p.run_rust_ozaki_into(&a, &b, &mut c)
                } else {
                    p.run_into(&a, &b, &mut c)
                };
                let trace = s.finish_trace().unwrap();
                assert_eq!(trace.dropped, 0);
                fs::write(format!("{path}-arc.csv"), trace.csv())?;
                let r = result?;
                fs::write(format!("{path}-cycles.csv"), r.profile.csv())?;
                eprintln!("{path} {:?} {} {}", r.elapsed, r.tflops, r.corrections);
                let digest = hash(&c.to_vec()?, true)?;
                println!(
                    "{layout},{trial},{backend},{},{},{},{},{digest}",
                    r.elapsed.as_secs_f64() * 1000.,
                    r.gemm.as_secs_f64() * 1000.,
                    r.tflops,
                    r.corrections
                );
                assert_eq!(r.corrections, 1);
                assert_eq!(
                    digest,
                    "0281ddf294f2d1cf3f15a3e6466f8d97c53901509870d3216a9b5cf6ea54f149"
                );
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--large" {
        return large(std::env::args().nth(2).unwrap_or("3".into()).parse()?);
    }
    let mut d = Device::open()?;
    println!(
        "case,m,k,n,sfpi_repairs,rust_repairs,bit_differences,max_ulp,cpu_matches,sfpi_sha256,rust_sha256,cpu_sha256"
    );
    for [m, k, n] in [[3, 17, 5], [17, 1024, 19], [129, 1025, 7], [2561, 1024, 3]] {
        let a: Vec<_> = (0..m * k).map(|i| (i % 13) as f64 - 6.1).collect();
        let b: Vec<_> = (0..k * n).map(|i| (i % 7) as f64 - 3.4).collect();
        check(&mut d, "tail", [m, k, n], &a, &b)?
    }
    // Subnormal ties, exact cancellation at high scale, signed underflow.
    let tiny = f64::from_bits(1);
    let a = [tiny, 0., -tiny, 0., f64::MAX, -f64::MAX];
    let b = [0.5, 1., 1.5, 0.5, 1., 1.5];
    check(&mut d, "edges", [3, 2, 3], &a, &b)?;
    check(
        &mut d,
        "cancel",
        [1, 1024, 1],
        &vec![f64::MAX; 1024],
        &(0..1024)
            .map(|i| if i % 2 == 0 { f64::MAX } else { -f64::MAX })
            .collect::<Vec<_>>(),
    )?;
    if arg == "--accuracy" {
        let mut f = File::open("inputs")?;
        for line in fs::read_to_string("names")?.lines() {
            let (k, name) = line.split_once(' ').unwrap();
            let k = k.parse()?;
            check(
                &mut d,
                name,
                [16, k, 16],
                &load(&mut f, 16 * k)?,
                &load(&mut f, 16 * k)?,
            )?
        }
    }
    Ok(())
}
