//! X280 boot and mailbox validation. Exclusive use of P150a card 0.
use std::time::{Duration, Instant};
use tt_bare::{Device, Error, Result, X280, X280Config};

#[tt_bare::x280]
fn inc(x: u64) -> u64 {
    x.wrapping_add(1)
}
#[tt_bare::x280]
fn twice(x: u64) -> u64 {
    x.wrapping_mul(2)
}
#[tt_bare::x280]
fn empty(x: u64) -> u64 {
    x
}
#[tt_bare::x280]
fn spin(_: u64) -> u64 {
    loop {
        core::hint::spin_loop()
    }
}
#[tt_bare::x280]
fn trap(_: u64) -> u64 {
    unsafe { core::arch::asm!("ebreak", options(noreturn)) }
}

fn jobs(x: &mut X280<'_>, dir: Option<&String>) -> Result<()> {
    let start = x.ticket(0)?;
    let mut csv = String::from("kind,iteration,sequence,ns\n");
    for kind in ["alternate", "empty"] {
        let mut times = Vec::new();
        if kind == "empty" {
            x.load(0, empty())?;
        }
        for i in 0u64..1000 {
            let arg = i.wrapping_mul(0x9e3779b97f4a7c15);
            let (job, want) = match kind {
                "empty" => (empty(), arg),
                _ if i % 2 == 0 => (inc(), arg.wrapping_add(1)),
                _ => (twice(), arg.wrapping_mul(2)),
            };
            let t = Instant::now();
            let result = unsafe { x.run(0, job, arg)? };
            let ns = t.elapsed().as_nanos();
            let ticket = x.ticket(0)?;
            assert_eq!(result, want);
            assert_eq!(ticket.generation, start.generation);
            assert_eq!(
                ticket.sequence,
                start.sequence + 1 + i + if kind == "empty" { 1000 } else { 0 }
            );
            times.push(ns);
            csv.push_str(&format!("{kind},{i},{},{ns}\n", ticket.sequence));
        }
        times.sort_unstable();
        println!(
            "{kind} n={} min={} median={} p99={} max={} ns",
            times.len(),
            times[0],
            (times[499] + times[500]) / 2,
            times[989],
            times[999]
        );
    }
    if let Some(path) = dir {
        std::fs::write(path, csv).map_err(|e| Error::other(e.to_string()))?;
    }
    let mut submitted = Vec::new();
    for h in x.harts() {
        submitted.push(unsafe { x.submit(h, inc(), h as u64)? });
        assert!(unsafe { x.submit(h, inc(), 0) }.is_err());
        assert!(x.load(h / 4, twice()).is_err());
    }
    for t in submitted.into_iter().rev() {
        assert_eq!(x.wait(t, Duration::from_secs(1))?, t.hart as u64 + 1);
        assert!(x.wait(t, Duration::ZERO).is_err());
    }
    println!("concurrent jobs passed");
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("status");
    let mut d = Device::open()?;
    println!("{:?}", d.telemetry()?);
    println!("{:x?}", d.x280_status()?);
    let mut x = match cmd {
        "status" => return Ok(()),
        "idle" => {
            let mut samples =
                String::from("time_us,board_w,core_w,ai_mhz,x280_mhz,asic_c,gddr_c\n");
            let t = Instant::now();
            for _ in 0..300 {
                let v = d.telemetry()?;
                samples.push_str(&format!(
                    "{},{},{},{},{},{:.2},{}\n",
                    t.elapsed().as_micros(),
                    v.input_w,
                    v.tdp_w,
                    v.ai_mhz,
                    v.l2_mhz[0],
                    v.asic_c,
                    v.gddr_c
                ));
                std::thread::sleep(Duration::from_millis(10));
            }
            return std::fs::write(
                args.get(2)
                    .ok_or_else(|| Error::other("idle requires CSV path"))?,
                samples,
            )
            .map_err(|e| Error::other(e.to_string()));
        }
        "check" => return d.check_x280_setup(),
        "prime" => {
            let mask = unsafe { d.prime_x280()? };
            println!("ECC initialized mask={mask:x} (warm reset required if nonzero)");
            println!("{:x?}", d.x280_status()?);
            return Ok(());
        }
        "boot" => unsafe {
            d.boot_x280(X280Config {
                clusters: args
                    .get(2)
                    .map_or(Ok(1), |s| s.parse())
                    .map_err(|_| Error::other("invalid cluster mask"))?,
                wfi: args.iter().any(|a| a == "wfi"),
                cache_ways: [if args.iter().any(|a| a == "l3-15") {
                    15
                } else {
                    1
                }; 4],
            })?
        },
        "attach" | "jobs" | "recover" | "disconnect" | "collect" | "undrained" => {
            d.attach_x280()?
        }
        _ => {
            return Err(Error::other(
                "expected status, check, prime, boot, attach, jobs, recover, disconnect, collect or undrained",
            ));
        }
    };
    println!(
        "monitor {} bytes, clusters={} wfi={} pending={}",
        X280::monitor_bytes(),
        x.clusters(),
        x.wfi_clusters(),
        x.pending()
    );
    match cmd {
        "jobs" => jobs(&mut x, args.get(2))?,
        "recover" | "undrained" => {
            for job in [spin(), trap()] {
                let t = unsafe { x.submit(0, job, 0)? };
                let error = x.wait(t, Duration::from_millis(10)).unwrap_err();
                println!("expected {error}");
                let start = Instant::now();
                let info = unsafe { x.recover(0, cmd == "recover")? };
                assert!(x.wait(t, Duration::ZERO).is_err());
                println!(
                    "RNMI {info:x?} resumed {:?} {:?}",
                    x.ticket(0)?,
                    start.elapsed()
                );
                assert_eq!(unsafe { x.run(0, inc(), 10)? }, 11);
            }
        }
        "disconnect" => {
            let t = unsafe { x.submit(0, twice(), 77)? };
            println!("exiting with {t:?} outstanding");
            std::process::exit(0);
        }
        "collect" => {
            let t = x.ticket(0)?;
            assert_eq!(x.wait(t, Duration::from_secs(1))?, 154);
            println!("collected {t:?}");
        }
        _ => (),
    }
    for h in x.harts() {
        println!("{:?} stack={:?}", x.ticket(h)?, x.stack_watermark(h));
    }
    println!("{:?}", x.telemetry()?);
    Ok(())
}
