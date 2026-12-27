#![cfg(not(test))]
#![no_std]
#![no_main]
extern crate alloc;
mod start;
use alloc::{format, vec, vec::Vec};
use core::ffi::{CStr, c_char};
use rustix::{
    fs::{Mode as Permissions, OFlags, fstat, open},
    io::{read, write},
};
use tt_bare::{Device, Error, Mode, Result, Trace, matmul};

fn matrix(path: &str, rows: usize, cols: usize) -> Result<Vec<f64>> {
    let f = open(path, OFlags::RDONLY, Permissions::empty())?;
    let len = rows
        .checked_mul(cols)
        .and_then(|v| v.checked_mul(8))
        .ok_or_else(|| Error::other("dimension overflow"))?;
    if len == 0 || len > 32_000_000_000 || fstat(&f)?.st_size != len as i64 {
        return Err(Error::other(format!(
            "{path}: expected {len} bytes of little-endian binary64"
        )));
    }
    let mut values = vec![0f64; len / 8];
    // All bit patterns are valid f64. matmul rejects non-finite inputs.
    let mut buf: &mut [u8] =
        unsafe { core::slice::from_raw_parts_mut(values.as_mut_ptr().cast(), len) };
    while !buf.is_empty() {
        let n = read(&f, &mut *buf)?;
        if n == 0 {
            return Err(Error::other("short input"));
        }
        buf = &mut buf[n..];
    }
    Ok(values)
}
fn trace_csv(path: &str, trace: Trace) -> Result<()> {
    let csv = trace.csv();
    save_csv(path, &csv)?;
    if trace.dropped != 0 {
        return Err(Error::other(format!(
            "telemetry overflow, {} samples dropped",
            trace.dropped
        )));
    }
    Ok(())
}
fn save_csv(path: &str, csv: &str) -> Result<()> {
    let f = open(
        path,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL,
        Permissions::from_raw_mode(0o666),
    )?;
    let mut buf = csv.as_bytes();
    while !buf.is_empty() {
        let n = write(&f, buf)?;
        if n == 0 {
            return Err(Error::other("short CSV output"));
        }
        buf = &buf[n..];
    }
    Ok(())
}
fn run(args: &[&str]) -> Result<()> {
    match args {
        ["demo"] => {
            tt_bare::demo()?;
            start::log(1, "Rust: 120 tiles x 5 harts passed\n");
        }
        [
            op @ ("matmul" | "matmul-auto"),
            mode,
            m,
            k,
            n,
            a,
            b,
            c,
            trace @ ..,
        ] if trace.len() <= 3 => {
            let mode = match *mode {
                "fast" => Mode::Fast,
                "accu" => Mode::Accu,
                "guarded" => Mode::Guarded,
                "exact" => Mode::Exact,
                _ => return Err(Error::other("unknown mode")),
            };
            match rustix::fs::stat(*c) {
                Err(rustix::io::Errno::NOENT) => {}
                Err(e) => return Err(e.into()),
                Ok(_) => return Err(Error::other("output already exists")),
            }
            let dim = |x: &str| {
                x.parse::<usize>()
                    .map_err(|_| Error::other("invalid dimension"))
            };
            let (m, k, n) = (dim(m)?, dim(k)?, dim(n)?);
            for (i, path) in trace.iter().enumerate() {
                if *path == *c || trace[..i].contains(path) || rustix::fs::stat(*path).is_ok() {
                    return Err(Error::other("CSV path exists or aliases another output"));
                }
            }
            let a = matrix(a, m, k)?;
            let b = matrix(b, k, n)?;
            let (out, report) = if *op == "matmul-auto" {
                let session = Device::open()?.into_session();
                let left = session.from_slice([m, k], &a)?;
                let right = session.from_slice([k, n], &b)?;
                let schedule = tt_bare::Schedule::auto().profile_matrix(
                    cfg!(feature = "profile") && mode == Mode::Guarded && trace.len() >= 2,
                );
                let prep = session.prepare_matmul(&left, &right, mode, schedule)?;
                let mut output = prep.allocate_output()?;
                start::log(1, &format!("{:?}\n", prep.plan()));
                let before = session.traffic();
                if !trace.is_empty() {
                    session.start_trace(core::time::Duration::from_millis(2), 16384)?;
                }
                let result = prep.run_into(&left, &right, &mut output);
                if let [path, ..] = trace {
                    trace_csv(path, session.finish_trace().unwrap())?;
                }
                let report = result?;
                let after = session.traffic();
                if (before.upload, before.download) != (after.upload, after.download) {
                    return Err(Error::other(
                        "unexpected matrix transfer during resident GEMM",
                    ));
                }
                (output.to_vec()?, report)
            } else if let [path, ..] = trace {
                let mut d = Device::open()?;
                d.start_trace(core::time::Duration::from_millis(2), 16384)?;
                let result = match (mode, trace.len()) {
                    #[cfg(feature = "profile")]
                    (Mode::Guarded, 2..=3) => d.profile_matmul(&a, &b, [m, k, n]),
                    _ => d.matmul(&a, &b, m, k, n, mode),
                };
                trace_csv(path, d.finish_trace().unwrap())?;
                result?
            } else {
                matmul(&a, &b, m, k, n, mode)?
            };
            drop((a, b));
            if let [_, stages, ..] = trace {
                save_csv(stages, &report.profile.csv())?;
            }
            if let [_, _, roofline] = trace {
                save_csv(roofline, &report.roofline_csv(1350., 512.)?)?;
            }
            let f = open(
                *c,
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL,
                Permissions::from_raw_mode(0o666),
            )?;
            let mut data =
                unsafe { core::slice::from_raw_parts(out.as_ptr().cast(), out.len() * 8) };
            while !data.is_empty() {
                let n = write(&f, data)?;
                if n == 0 {
                    return Err(Error::other("short output"));
                }
                data = &data[n..];
            }
            start::log(1, &format!("{mode:?} {m}x{k} @ {k}x{n}  {report:?}\n"));
        }
        _ => {
            return Err(Error::other(
                "usage: tt-bare demo | tt-bare matmul|matmul-auto fast|accu|guarded|exact M K N A.f64 B.f64 C.f64 [trace.csv [stages.csv [roofline.csv]]]",
            ));
        }
    }
    Ok(())
}

// Linux places argc followed by argv on the initial stack.
#[unsafe(no_mangle)]
unsafe extern "C" fn cli_entry(stack: *const usize) -> ! {
    let raw = unsafe { core::slice::from_raw_parts(stack.add(1).cast::<*const c_char>(), *stack) };
    let args: Vec<_> = raw
        .iter()
        .skip(1)
        .map(|&s| unsafe { CStr::from_ptr(s) }.to_str().unwrap_or(""))
        .collect();
    if let Err(e) = run(&args) {
        start::log(2, &format!("tt-bare: {e}\n"));
        start::exit(1)
    }
    start::exit(0)
}
