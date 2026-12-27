//! M02. Sequential, nonposted GDDR6 transfers. Overwrites a region of
//! each bank starting at 64 MiB. The CLI bounds it to 256 MiB per bank.
use std::time::Instant;
use tt_bare::{Device, GddrPath, Memory, Result, TILES, Tiles};
const MIB: usize = 1 << 20;
const BASE: usize = 64 * MIB;

#[tt_bare::kernel(zba_zbb)]
fn sweep(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    use tt::{Dram, Local, Noc};
    fn cycle() -> u32 {
        let c;
        unsafe { core::arch::asm!("rdcycle {}",out(reg)c,options(nostack)) }
        c
    }
    let bank = arg & 7;
    let port = arg >> 3 & 3;
    let noc = if arg & 32 == 0 { Noc::Zero } else { Noc::One };
    let output = arg & 64 != 0;
    let all = arg & 128 != 0;
    let salt = (arg >> 8 & 0x1ffff).wrapping_mul(0xa511e9b3) ^ (bank << 28);
    let len = unsafe { (0x10000 as *const u32).read_volatile() };
    let size = unsafe { (0x10004 as *const u32).read_volatile() };
    let dram = Dram::via(bank, port, 0x4000000, len).unwrap();
    let bufs = [0x20000, 0x40000].map(|a| Local::new(a, size).unwrap());
    unsafe {
        tt::transfers_on(tile, noc, |q| {
            q.set_gddr_vc(match arg >> 25 {
                0 => tt::GddrVc::AUTO,
                1 => tt::GddrVc::DYNAMIC,
                vc => tt::GddrVc::fixed(vc - 2).unwrap(),
            });
            let before = q.niu_counts(noc).unwrap();
            let mut bad = 0;
            let start = cycle();
            if output {
                q.write_stream(noc, bufs, dram, |off, mut view| {
                    // The body has an initialized two-chunk pattern. Stamp
                    // the first word of every chunk for *each* timed pass.
                    view.words()[0] = salt ^ off;
                })
                .unwrap();
            } else {
                q.read_stream(noc, dram, bufs, |off, mut view| {
                    let block = view.words();
                    bad |= block[0] ^ (salt ^ off);
                    if all {
                        let base = off / size % 2 * size / 4;
                        for (i, &word) in block.iter().enumerate().skip(1) {
                            bad |=
                                word ^ ((base + i as u32).wrapping_mul(0x9e3779b9) ^ (bank << 28));
                        }
                    }
                })
                .unwrap();
            }
            let cycles = cycle().wrapping_sub(start);
            let counts = q.niu_counts(noc).unwrap().since(before);
            let packets = len / size * size.div_ceil(16384) + (len % size).div_ceil(16384);
            let r = if output { 0 } else { packets };
            let w = if output { packets } else { 0 };
            assert!(counts.reads == r && counts.read_responses == r);
            assert!(counts.writes == w && counts.write_acks == w);
            assert_eq!(counts.write_flits, if output { len / 64 } else { 0 });
            assert_eq!(q.counters().waited, len.div_ceil(size));
            if bad != 0 { u32::MAX } else { cycles }
        })
    }
}

fn initialize(
    d: &mut Device,
    paths: &[GddrPath],
    len: usize,
    size: usize,
    audit: bool,
) -> Result<()> {
    let args = [(len as u32).to_le_bytes(), (size as u32).to_le_bytes()].concat();
    for p in paths {
        let b = p.bank;
        let bytes: Vec<_> = (0..(size / 2) as u32)
            .flat_map(|i| (i.wrapping_mul(0x9e3779b9) ^ ((b as u32) << 28)).to_le_bytes())
            .collect();
        unsafe {
            d.write_memory(Memory::L1(p.tile), 0x10000, &args)?;
            d.write_memory(Memory::L1(p.tile), 0x20000, &bytes[..size])?;
            d.write_memory(Memory::L1(p.tile), 0x40000, &bytes[size..])?;
            if audit {
                d.write_memory(Memory::Gddr(b), BASE, &vec![0xcd; len + 64])?;
            }
        }
    }
    Ok(())
}
fn check_host(
    d: &mut Device,
    paths: &[GddrPath],
    len: usize,
    size: usize,
    seed: u32,
) -> Result<()> {
    let mut buf = vec![0u8; len + 64];
    for p in paths {
        let b = p.bank as u32;
        unsafe {
            d.read_memory(Memory::Gddr(p.bank), BASE, &mut buf)?;
        }
        for (j, v) in buf[..len].as_chunks::<4>().0.iter().enumerate() {
            let off = 4 * j;
            let expected = if off.is_multiple_of(size) {
                seed.wrapping_mul(0xa511e9b3) ^ off as u32
            } else {
                ((j % (size / 2)) as u32).wrapping_mul(0x9e3779b9)
            };
            assert_eq!(
                u32::from_le_bytes(*v),
                expected ^ (b << 28),
                "bank {b} offset {off}"
            );
        }
        assert!(buf[len..].iter().all(|&v| v == 0xcd));
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Options {
    trials: u32,
    audit: bool,
    mixed: bool,
    channel: u32,
}

fn run(
    d: &mut Device,
    paths: &[GddrPath],
    len: usize,
    size: usize,
    options: Options,
) -> Result<()> {
    let Options {
        trials,
        audit,
        mixed,
        channel,
    } = options;
    let tiles = Tiles::new(paths.iter().map(|p| p.tile))?;
    initialize(d, paths, len, size, audit)?;
    let bytes = len * paths.len();
    let begin = Instant::now();
    let mut prepared = unsafe { d.prepare_kernel(tiles, sweep_image())? };
    let setup = begin.elapsed().as_nanos();
    for trial in 0..trials {
        for direction in [
            "prime",
            "write",
            "read",
            "mixed_even",
            "mixed_odd",
            "verify",
        ] {
            let full = direction == "verify";
            if !(match direction {
                "prime" => mixed && trial == 0,
                "write" | "read" => !mixed,
                "mixed_even" | "mixed_odd" => mixed,
                _ => audit || trial + 1 == trials,
            }) {
                continue;
            }
            let mut args = [0u32; TILES];
            for p in paths {
                let output = match direction {
                    "prime" | "write" => true,
                    "mixed_even" => p.bank.is_multiple_of(2),
                    "mixed_odd" => !p.bank.is_multiple_of(2),
                    _ => false,
                };
                // In the first half of a mixed pair the odd banks are
                // still on the previous generation. Then swap directions.
                let seed = if direction == "prime" || direction == "mixed_even" && !output {
                    trial
                } else {
                    trial + 1
                };
                let n = if output { p.write } else { p.read };
                args[p.tile] = p.bank as u32
                    | (p.port as u32) << 3
                    | (n as u32) << 5
                    | u32::from(output) << 6
                    | u32::from(full) << 7
                    | seed << 8
                    | channel << 25;
            }
            let start = Instant::now();
            let out = prepared.run(&args)?;
            let host = start.elapsed().as_nanos();
            let s = prepared.last_launch();
            let wall = (s.signal + s.wait).as_nanos();
            let mut slow = (0, 0);
            for p in paths {
                let c = out[p.tile][0];
                assert!(
                    c != 0 && c != u32::MAX,
                    "{direction} trial {trial} bank {} length {len} size {size}",
                    p.bank
                );
                slow = slow.max((c, p.bank));
            }
            println!(
                "{},{direction},{size},{trial},{bytes},{setup},{},{},{},{},{},{wall},{host},{},{},{:.6},{:.6}",
                paths.len(),
                s.arguments.as_nanos(),
                s.release.as_nanos(),
                s.signal.as_nanos(),
                s.wait.as_nanos(),
                s.reset.as_nanos(),
                slow.0,
                slow.1,
                bytes as f64 / wall as f64,
                bytes as f64 / host as f64
            );
        }
    }
    drop(prepared);
    if audit {
        check_host(d, paths, len, size, trials)?;
    }
    Ok(())
}
fn main() -> Result<()> {
    let flag = |s: &str| std::env::args().any(|a| a == s);
    let arg = |s: &str, default: usize| {
        std::env::args()
            .find_map(|x| x.strip_prefix(s).map(|v| v.parse::<usize>().unwrap()))
            .unwrap_or(default)
    };
    let mib = arg("--mib=", 32);
    let trials = arg("--trials=", 11);
    let banks = arg("--banks=", 8);
    let chunk = arg("--kib=", 32);
    let channel = arg("--channel=", 0);
    let options = Options {
        trials: trials as u32,
        audit: flag("--audit"),
        mixed: flag("--mixed"),
        channel: channel as u32,
    };
    assert!(channel <= 5 && (!options.mixed || banks.is_multiple_of(2)));
    let trace = std::env::args().find_map(|a| a.strip_prefix("--trace=").map(String::from));
    let mut trace = trace.map(|name| std::fs::File::create_new(name).expect("new telemetry CSV"));
    assert!(
        (1..=256).contains(&mib)
            && (1..=100000).contains(&trials)
            && (1..=8).contains(&banks)
            && (1..=128).contains(&chunk)
    );
    let mut d = Device::open()?;
    let begin = Instant::now();
    let map = d.topology()?;
    let probe = begin.elapsed();
    let plan = Instant::now();
    let allowed = if flag("--west") {
        Tiles::new((0..TILES).filter(|i| i % 6 == 5))?
    } else {
        Tiles::ALL
    };
    let paths = map.gddr_paths(allowed)?;
    let cost = plan.elapsed();
    eprintln!(
        "topology_ns={} plan_ns={}",
        probe.as_nanos(),
        cost.as_nanos()
    );
    let paths = &paths[..banks];
    for p in paths {
        eprintln!("{p:?}");
    }
    println!(
        "banks,direction,chunk,trial,payload,prepare_ns,arguments_ns,release_ns,signal_ns,wait_ns,reset_ns,signal_wait_ns,host_ns,slow_cycles,slow_bank,gb_s,host_gb_s"
    );
    if trace.is_some() {
        d.start_update_trace(std::time::Duration::from_millis(1), 65536)?;
    }
    if flag("--tails") {
        for size in [64, 4032, 16384, 16448, 65472, 65536, 131072] {
            for len in [64, size, size + 64, 2 * size, 3 * size - 64, 4 * size + 64] {
                run(
                    &mut d,
                    paths,
                    len,
                    size,
                    Options {
                        trials: 2,
                        audit: true,
                        ..options
                    },
                )?;
            }
        }
    } else {
        let sizes = if flag("--sweep") {
            &[4, 8, 16, 32, 48, 64, 80, 96, 112, 128][..]
        } else {
            core::slice::from_ref(&chunk)
        };
        for &size in sizes {
            run(&mut d, paths, mib * MIB, size * 1024, options)?;
        }
    }
    if let Some(f) = &mut trace {
        use std::io::Write;
        let t = d.finish_trace().unwrap();
        assert_eq!(t.dropped, 0);
        f.write_all(t.csv().as_bytes())
            .expect("write telemetry CSV");
    }
    d.verify_idle(Tiles::ALL)?;
    Ok(())
}
