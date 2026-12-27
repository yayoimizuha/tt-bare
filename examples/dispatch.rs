//! D02. Independent, numbered jobs. Result checking is outside the timed
//! dispatch interval for all staged methods.
use std::time::Instant;
use tt_bare::{Device, Error, Publication as Pub, Result, TILES, Tiles, WorkerMode as Mode};

#[tt_bare::worker]
fn echo(_: u32, _: u32, input: u32) -> u32 {
    input
}
#[tt_bare::worker]
fn mix(_: u32, _: u32, mut input: u32) -> u32 {
    for _ in 0..64 {
        input = input.rotate_left(7).wrapping_mul(0x9e3779b9) ^ 93;
    }
    input
}
#[tt_bare::kernel(zba_zbb)]
fn cold(_: u32, hart: u32, mut input: u32) -> u32 {
    if hart == 0 && input & 1 != 0 {
        for _ in 0..64 {
            input = input.rotate_left(7).wrapping_mul(0x9e3779b9) ^ 93;
        }
    }
    input
}
fn main() -> Result<()> {
    let mut card = Device::open()?;
    let tiles = Tiles::new([0])?;
    let mut samples = String::from(
        "job,method,repeat,count,prepare_ns,delegate_setup_ns,run_ns,check_stop_ns,device_ticks,verification\n",
    );
    let mut latency = String::from("job,method,repeat,index,host_ns,verification\n");
    for (job, image, short) in [("echo", echo(), false), ("mix", mix(), true)] {
        println!("{job} code={} bytes", image.bytes().len());
        for n in [1, 10, 100, 1000] {
            let inputs: Vec<u32> = (1..=n as u32).map(|s| (s * 2) | u32::from(short)).collect();
            let expected: Vec<_> = inputs
                .iter()
                .map(|&v| {
                    if short {
                        (0..64).fold(v, |s, _| s.rotate_left(7).wrapping_mul(0x9e3779b9) ^ 93)
                    } else {
                        v
                    }
                })
                .collect();
            for method in [
                "cold",
                "host-direct",
                "x-direct",
                "host-resident",
                "x-resident",
                "host-batch",
                "x-batch",
                "x-single",
            ] {
                let direct = method.ends_with("-direct");
                let mode = if direct { Mode::Direct } else { Mode::Resident };
                let policy = if method.ends_with("batch") {
                    Pub::Batch
                } else {
                    Pub::Individual
                };
                let mut runs = vec![];
                for rep in 0..7 {
                    let mut per_job = Vec::with_capacity(n);
                    let start = Instant::now();
                    let (mut prep, mut delegate, mut ticks) = (0, 0, 0);
                    let run;
                    let check = if method == "cold" {
                        let mut values = Vec::with_capacity(n);
                        let mut a = [0u32; TILES];
                        for &v in &inputs {
                            a[0] = v;
                            let t = Instant::now();
                            let result = cold_on(&mut card, tiles, &a)?;
                            per_job.push(t.elapsed().as_nanos());
                            values.push(result[0][0]);
                        }
                        run = start.elapsed().as_nanos();
                        let c = Instant::now();
                        assert_eq!(values, expected);
                        c.elapsed().as_nanos()
                    } else {
                        let mut w = unsafe { card.worker(0, image, mode, &inputs)? };
                        prep = start.elapsed().as_nanos();
                        if method.starts_with("x-") {
                            let t = Instant::now();
                            let mut q = unsafe { w.delegate(0)? };
                            delegate = t.elapsed().as_nanos();
                            if n == 1 && rep == 0 && method == "x-direct" {
                                println!("producer code={} bytes", q.code_bytes());
                            }
                            let t = Instant::now();
                            if method == "x-single" {
                                for _ in 0..n {
                                    let begin = Instant::now();
                                    ticks += q.run(1, policy)?;
                                    per_job.push(begin.elapsed().as_nanos());
                                }
                            } else {
                                ticks = q.run(n, policy)?;
                            }
                            run = t.elapsed().as_nanos();
                        } else {
                            let t = Instant::now();
                            if policy == Pub::Individual {
                                for _ in 0..n {
                                    let begin = Instant::now();
                                    w.run(1, policy)?;
                                    per_job.push(begin.elapsed().as_nanos());
                                }
                            } else {
                                w.run(n, policy)?;
                            }
                            run = t.elapsed().as_nanos();
                        }
                        let c = Instant::now();
                        assert_eq!(w.completed(), n);
                        assert_eq!(w.results()?, expected);
                        assert!(w.run(1, policy).is_err());
                        w.finish()?;
                        c.elapsed().as_nanos()
                    };
                    runs.push(run);
                    samples.push_str(&format!(
                        "{job},{method},{rep},{n},{prep},{delegate},{run},{check},{ticks},pass\n"
                    ));
                    if n == 1000 && rep == 1 {
                        for (index, ns) in per_job.into_iter().enumerate() {
                            latency.push_str(&format!("{job},{method},{rep},{index},{ns},pass\n"));
                        }
                    }
                }
                runs.sort_unstable();
                if n == 1000 {
                    println!(
                        "{method} {n} jobs median {:.3} us/job",
                        runs[3] as f64 / 1e3 / n as f64
                    );
                }
            }
        }
    }
    if let Some(dir) = std::env::args().nth(1) {
        for (name, text) in [("samples", samples), ("latency", latency)] {
            std::fs::write(format!("{dir}/{name}.csv"), text)
                .map_err(|e| Error::other(e.to_string()))?;
        }
    }
    Ok(())
}
