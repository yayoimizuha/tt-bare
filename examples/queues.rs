//! D03. The same typed graph can be submitted to a host or X280 producer.
use std::time::Instant;
use tt_bare::{CommandGraph, Controller, Device, GraphRun, Memory, Result, Until};

#[tt_bare::worker]
fn inc(_: u32, _: u32, x: u32) -> u32 {
    x.wrapping_add(1)
}
#[tt_bare::worker]
fn halve(_: u32, _: u32, x: u32) -> u32 {
    x / 2
}
#[tt_bare::worker]
fn slow(tile: u32, _: u32, x: u32) -> u32 {
    let time = || {
        let t: u32;
        unsafe {
            core::arch::asm!("rdcycle {}",out(reg)t,options(nostack));
        }
        t
    };
    let t = time();
    while time().wrapping_sub(t) < 100000 {}
    unsafe {
        tt::transfers(tile, |q| {
            let slot = tt::Local::new(0x10000, 64).unwrap();
            core::ptr::write_bytes(slot.offset() as *mut u32, 0, 16);
            q.local(slot).unwrap().words()[0] = x;
            let target = tt::Peer::new(0, slot).unwrap();
            let _e = q.write(tt::Noc::One, slot, target).unwrap();
        });
    }
    x
}
#[tt_bare::worker]
fn observed(_: u32, _: u32, x: u32) -> u32 {
    unsafe {
        core::arch::asm!("fence rw,rw", options(nostack));
        (0x10000 as *const u32).read_volatile() ^ x
    }
}

fn check(dev: &mut Device, controller: Controller) -> Result<()> {
    let mut g = CommandGraph::new();
    let left = g.queue(119, slow())?;
    let right = g.queue(0, observed())?;
    let a = g.queue(42, inc())?;
    let b = g.queue(81, halve())?;
    let started = g.submit(left, 0x12345678u32)?;
    let first = g.submit(a, 1u32)?;
    g.wait_for(right, started)?;
    let done = g.submit(right, 0x100u32)?;
    let stable = g.repeat_until(b, u32::MAX, 64, Until::FixedPoint)?;
    let target = g.repeat_until(a, stable, 10, Until::Equal(7))?;
    let capped = g.repeat_until(a, target, 3, Until::Equal(1234))?;
    let bits = g.repeat_until(
        a,
        capped,
        8,
        Until::Masked {
            mask: 15,
            value: 13,
        },
    )?;
    let read = g.submit(b, bits)?;
    unsafe {
        dev.write_memory(Memory::L1(0), 0x10000, &[0u8; 64])?;
    }
    let r = unsafe { dev.run_graph(&g, controller)? };
    assert_eq!(r.result(first)?.value, 2);
    assert_eq!(r.result(done)?.value, 0x12345778);
    for (event, v, steps, ok) in [
        (stable, 0, 33, true),
        (target, 7, 7, true),
        (capped, 10, 3, false),
        (bits, 13, 3, true),
    ] {
        let c = r.result(event)?;
        assert_eq!((c.value, c.iterations, c.converged), (v, steps, Some(ok)));
    }
    assert_eq!(r.result(read)?.value, 6);
    assert_eq!(r.values(b)?.len(), 34);
    assert_eq!(r.values(a)?, [2, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]);
    assert_eq!(r.values(left)?, [0x12345678]);
    assert_eq!(r.values(right)?, [0x12345778]);
    Ok(())
}

fn report(
    r: &GraphRun,
    controller: Controller,
    description: (&str, usize, usize, usize),
    rep: usize,
    wall: u128,
) {
    let (case, count, queues, size) = description;
    let t = r.timing;
    let ticks = t.controller_ticks.unwrap_or(0);
    println!(
        "{case},{controller:?},{count},{queues},{size},{rep},{},{},{},{},{ticks},{wall}",
        t.prepare.as_nanos(),
        t.run.as_nanos(),
        t.collect.as_nanos(),
        t.stop.as_nanos()
    );
}
fn measure(
    dev: &mut Device,
    controller: Controller,
    case: &str,
    count: usize,
    queues: usize,
    reps: usize,
) -> Result<()> {
    let mut g = CommandGraph::new();
    let qs = (0..queues)
        .map(|i| g.queue(i * 37 % 120, inc()))
        .collect::<Result<Vec<_>>>()?;
    let mut events = Vec::new();
    if case == "repeat" {
        events.push(g.repeat(qs[0], 0u32, count)?);
    } else if case == "until" {
        events.push(g.repeat_until(qs[0], 0u32, count, Until::Equal(count as u32))?);
    } else {
        for i in 0..count {
            let q = qs[i % queues];
            events.push(if i == 0 || case == "independent" {
                g.submit(q, i as u32)?
            } else {
                g.submit(q, events[i - 1])?
            });
        }
    }
    for rep in 0..reps {
        let begin = Instant::now();
        let r = unsafe { dev.run_graph(&g, controller)? };
        let wall = begin.elapsed().as_nanos();
        for (i, &e) in events.iter().enumerate() {
            let c = r.result(e)?;
            if case == "repeat" {
                assert_eq!(
                    (c.value, c.iterations, c.converged),
                    (count as u32, count, None)
                );
                assert!(r.values(qs[0])?.iter().copied().eq(1..=count as u32));
            } else if case == "until" {
                assert_eq!(
                    (c.value, c.iterations, c.converged),
                    (count as u32, count, Some(true))
                );
            } else {
                assert_eq!(c.value, i as u32 + 1);
            }
        }
        let mut actual = 0;
        for (i, &q) in qs.iter().enumerate() {
            for (seq, v) in r.values(q)?.iter().enumerate() {
                assert_eq!(*v as usize, seq * queues + i + 1);
                actual += 1;
            }
        }
        assert_eq!(actual, count);
        report(
            &r,
            controller,
            (case, count, queues, g.program_bytes()),
            rep,
            wall,
        );
    }
    Ok(())
}
fn main() -> Result<()> {
    let mut dev = Device::open()?;
    let quick = std::env::args().any(|a| a == "--quick");
    #[cfg(feature = "x280")]
    let controllers = if std::env::args().any(|a| a == "--host") {
        vec![Controller::Host]
    } else {
        vec![Controller::Host, Controller::X280(0)]
    };
    #[cfg(not(feature = "x280"))]
    let controllers = [Controller::Host];
    println!(
        "case,controller,jobs,queues,program_bytes,rep,prepare_ns,run_ns,collect_ns,stop_ns,controller_ticks,wall_ns"
    );
    for ctl in controllers {
        for _ in 0..if quick { 1 } else { 15 } {
            check(&mut dev, ctl)?;
        }
        eprintln!("{ctl:?} dependency, delayed producer, fixed point and budget tests passed");
        for n in if quick {
            &[32][..]
        } else {
            &[1, 10, 100, 1000, 1024]
        } {
            for (case, queues) in [
                ("repeat", 1),
                ("until", 1),
                ("chain", 1),
                ("chain", 2),
                ("independent", 4),
                ("independent", 32),
            ] {
                if queues > *n {
                    continue;
                }
                measure(&mut dev, ctl, case, *n, queues, if quick { 1 } else { 11 })?;
            }
        }
    }
    Ok(())
}
