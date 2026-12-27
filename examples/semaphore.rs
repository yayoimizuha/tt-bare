//! Test local hart barriers and cross-tile unicast atomics, including rollover.
use tt_bare::{Device, Memory, TILES, Tiles};

#[tt_bare::kernel(zba_zbb)]
fn local_sync(_tile: u32, hart: u32, rounds: u32) -> u32 {
    let sem = |i: u32| unsafe {
        tt::Semaphore::new(tt::Local::new(0x10000 + i * 64, 64).unwrap()).unwrap()
    };
    let gate = tt::Barrier::new(sem(0), sem(1), 5).unwrap();
    let mut wins = 0;
    let mut good = true;
    for i in 1..=rounds {
        let seq = sem(2).fetch_add(1);
        good &= seq / 5 == i - 1;
        sem(3 + hart).swap(i);
        wins += gate.wait() as u32;
        for j in 3..8 {
            good &= sem(j).load() == i;
        }
        wins += gate.wait() as u32;
    }
    if hart == 0 {
        let a = sem(3);
        good &= a.swap(0) == rounds;
        good &= a.fetch_max(100) == 0;
        good &= a.fetch_min(5) == 100;
        good &= a.fetch_or(32) == 5;
        good &= a.fetch_xor(6) == 37;
        good &= a.fetch_and(3) == 35;
        good &= a.load() == 3;
        good &= !a.wait_cycles(4, 128);
    }
    if good { wins } else { u32::MAX }
}

#[tt_bare::kernel(zba_zbb)]
fn ring(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    let count = arg & 255;
    let steps = (arg >> 8) & 0xffff;
    let delay = arg >> 26;
    let (prev, next) = if count == 2 {
        (119 - tile, 119 - tile)
    } else {
        ((tile + count - 1) % count, (tile + 1) % count)
    };
    let network = match (arg >> 24) & 3 {
        0 => 0,
        1 => 1,
        _ => tile & 1,
    };
    let (send, back) = if network == 0 {
        (tt::Noc::Zero, tt::Noc::One)
    } else {
        (tt::Noc::One, tt::Noc::Zero)
    };
    let slot = |i: u32| tt::Local::new(0x10000 + 64 * i, 64).unwrap();
    let dest = |t, i| tt::Peer::new(t, slot(i)).unwrap();
    let tick = || {
        let now;
        unsafe {
            core::arch::asm!("rdcycle {}",out(reg)now,options(nostack));
        }
        now
    };
    let pattern = |t: u32, step: u32, j: usize| 0xda000000u32 ^ (t << 18) ^ (step << 4) ^ j as u32;
    unsafe {
        let ready = tt::Semaphore::new(slot(0)).unwrap();
        let ack = tt::Semaphore::new(slot(1)).unwrap();
        let reply = slot(2);
        tt::transfers(tile, |q| {
            use tt::AtomicOp::{Add, AddLow, CompareSwap};
            let mut good = true;
            for (op, expected) in [
                (
                    CompareSwap {
                        expected: 0,
                        value: 13,
                    },
                    0,
                ),
                (
                    CompareSwap {
                        expected: 11,
                        value: 1,
                    },
                    13,
                ),
                (
                    AddLow {
                        bits: 4,
                        increment: 5,
                    },
                    13,
                ),
                (Add(u32::MAX), 2),
                (Add(0x1200), 1),
                (
                    AddLow {
                        bits: 4,
                        increment: 15,
                    },
                    0x1201,
                ),
                (Add(0), 0x1200),
            ] {
                good &= q.atomic(send, dest(next, 3), reply, op).unwrap() == expected;
            }
            let start: u32 = tick();
            for step in 0..steps {
                let seq = 0xfffffff0u32.wrapping_add(step);
                for (j, x) in q.local(slot(4)).unwrap().words().iter_mut().enumerate() {
                    *x = pattern(tile, step, j);
                }
                let _event = q.write(send, slot(4), dest(next, 5)).unwrap();
                // notify drains the data write before publishing its sequence.
                good &= q.notify(send, dest(next, 0), reply).unwrap() == seq;
                if !ready.wait_cycles(seq.wrapping_add(1), 200_000_000) {
                    return u32::MAX - 1;
                }
                if delay != 0 && tile == 119 && step % 8 == 0 {
                    let t = tick();
                    while tick().wrapping_sub(t) < (1 << delay) {}
                }
                for (j, &x) in q.local(slot(5)).unwrap().words().iter().enumerate() {
                    good &= x == pattern(prev, step, j);
                }
                good &= q.notify(back, dest(prev, 1), reply).unwrap() == seq;
                if !ack.wait_cycles(seq.wrapping_add(1), 200_000_000) {
                    return u32::MAX - 2;
                }
            }
            if !good {
                u32::MAX
            } else {
                tick().wrapping_sub(start)
            }
        })
    }
}

fn setup(dev: &mut Device, tiles: Tiles, local: bool) -> tt_bare::Result<()> {
    let mut init = [0u8; 512];
    init[64..68].copy_from_slice(&0xfffffff0u32.to_le_bytes());
    if !local {
        init[0..4].copy_from_slice(&0xfffffff0u32.to_le_bytes());
    }
    for t in tiles.indices() {
        unsafe {
            dev.write_memory(Memory::L1(t), 0x10000, &init)?;
        }
    }
    Ok(())
}

fn main() -> tt_bare::Result<()> {
    let quick = std::env::args().any(|s| s == "--quick");
    let mut dev = Device::open()?;
    let active = if quick {
        Tiles::new([119])?
    } else {
        Tiles::ALL
    };
    let steps = if quick { 33u32 } else { 513u32 };
    setup(&mut dev, active, true)?;
    let scores = local_sync_on(&mut dev, active, &[steps; TILES])?;
    for t in active.indices() {
        assert!(
            !scores[t].contains(&u32::MAX),
            "local synchronization error on tile {t}"
        );
        assert_eq!(scores[t].iter().sum::<u32>(), steps * 2);
    }
    eprintln!(
        "{} tiles x 5 harts x {} local barriers passed",
        active.indices().count(),
        steps * 2
    );
    println!("tiles,network,extra_cycles,steps,sample,min_cycles,max_cycles,signal_wait_ns");
    for count in if quick { &[2][..] } else { &[2, 120] } {
        let tiles = if *count == 2 {
            Tiles::new([0, 119])?
        } else {
            Tiles::ALL
        };
        for rep in 0..if quick { 1 } else { 5 } {
            for net in 0..3 {
                for delay in [0, 13] {
                    setup(&mut dev, tiles, false)?;
                    let a = *count | steps << 8 | net << 24 | delay << 26;
                    let result = ring_on(&mut dev, tiles, &[a; TILES])?;
                    let s = dev.last_launch();
                    let mut min = u32::MAX;
                    let mut max = 0;
                    for t in tiles.indices() {
                        let v = result[t][0];
                        assert!(v < u32::MAX - 2, "tile {t} status {v}, net={net}");
                        min = min.min(v);
                        max = max.max(v);
                        let mut buf = [0u8; 256];
                        unsafe {
                            dev.read_memory(Memory::L1(t), 0x10000, &mut buf)?;
                        }
                        for offset in [0, 64, 192] {
                            let want = if offset == 192 {
                                0x1200
                            } else {
                                0xfffffff0u32.wrapping_add(steps)
                            };
                            assert_eq!(&buf[offset..offset + 4], &want.to_le_bytes());
                            assert!(buf[offset + 4..offset + 64].iter().all(|&v| v == 0));
                        }
                    }
                    let extra = if delay == 0 { 0 } else { 1 << delay };
                    println!(
                        "{count},{net},{extra},{steps},{rep},{min},{max},{}",
                        (s.signal + s.wait).as_nanos()
                    );
                }
            }
        }
    }
    Ok(())
}
