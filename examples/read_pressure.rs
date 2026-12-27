//! Diagnostic only. Use an idle card. Uses [64, 81) MiB
//! per bank. Increasing --workers beyond 48 can require a card reset.
use std::time::{Duration, Instant};
use tt_bare::{CompletionMode, Device, Memory, PciState, Result, TILES, Tiles};
#[tt_bare::kernel(zba_zbb)]
fn readers(tile: u32, hart: u32, arg: u32) -> u32 {
    use tt::{Dram, Local, Noc};
    if hart != 0 {
        return 0;
    }
    let bank = arg & 7;
    let port = (arg >> 3) & 3;
    let net = if arg & 32 == 0 { Noc::Zero } else { Noc::One };
    let write_net = if arg & 2048 == 0 {
        net
    } else if arg & 32 != 0 {
        Noc::Zero
    } else {
        Noc::One
    };
    let depth = ((arg >> 6) & 7) + 1;
    let repeats = (arg >> 12) & 2047;
    let copy = arg & 512 != 0;
    // Codes 0..4 select packet length, 5..7 drain one or both
    // directions packet by packet without changing the payload size.
    let mode = (arg >> 26) & 7;
    let packet = if mode < 5 { 16384 >> mode } else { 16384 };
    let size = packet * depth;
    let write_port = (arg >> 24) & 3;
    let write_vc = (arg >> 29) & 3;
    let local = Local::new(0x20000, size).unwrap();
    unsafe {
        tt::transfers(tile, |q| {
            let policy = if arg & (1 << 23) != 0 {
                tt::GddrVc::UNICAST_VC1
            } else if arg & 1024 != 0 {
                tt::GddrVc::DYNAMIC
            } else {
                tt::GddrVc::AUTO
            };
            q.set_gddr_vc(policy);
            let mut bad = 0;
            let before = q.niu_counts(net).unwrap();
            let write_before = q.niu_counts(write_net).unwrap();
            for j in 0..repeats {
                let offset = (j & 1) * 131072;
                let src = Dram::via(bank, port, 0x4000000 + offset, size).unwrap();
                if matches!(mode, 5 | 7) {
                    for i in 0..depth {
                        let e = q
                            .read(
                                net,
                                src.slice(i * packet, packet).unwrap(),
                                local.slice(i * packet, packet).unwrap(),
                            )
                            .unwrap();
                        q.wait(e).unwrap();
                    }
                } else {
                    let e = q.read(net, src, local).unwrap();
                    q.wait(e).unwrap();
                }
                let mut view = q.local(local).unwrap();
                let block = view.words();
                for k in 0..depth {
                    for i in [k * (packet / 4), (k + 1) * (packet / 4) - 1] {
                        bad |= block[i as usize] ^ ((bank << 28) | (offset / 4 + i));
                    }
                }
                if copy {
                    if arg >> 31 != 0 {
                        q.set_gddr_vc(tt::GddrVc::fixed(write_vc).unwrap());
                    }
                    let dst = Dram::via(bank, write_port, 0x4100000 + tile * 131072, size).unwrap();
                    if matches!(mode, 6 | 7) {
                        for i in 0..depth {
                            let e = q
                                .write(
                                    write_net,
                                    local.slice(i * packet, packet).unwrap(),
                                    dst.slice(i * packet, packet).unwrap(),
                                )
                                .unwrap();
                            q.wait(e).unwrap();
                        }
                    } else {
                        let e = q.write(write_net, local, dst).unwrap();
                        q.wait(e).unwrap();
                    }
                    if arg >> 31 != 0 {
                        q.set_gddr_vc(policy);
                    }
                }
            }
            let expected = size.div_ceil(16384) * repeats;
            let diff = q.niu_counts(net).unwrap().since(before);
            let w = q.niu_counts(write_net).unwrap().since(write_before);
            if bad != 0
                || diff.reads != expected
                || diff.read_responses != diff.reads
                || w.writes != u32::from(copy) * expected
                || w.write_acks != w.writes
            {
                u32::MAX
            } else {
                diff.reads
            }
        })
    }
}
fn run() -> Result<()> {
    let flag = |s: &str| std::env::args().any(|x| x == s);
    let param = |s: &str, n: usize| {
        std::env::args()
            .find_map(|x| x.strip_prefix(s).map(|v| v.parse::<usize>().unwrap()))
            .unwrap_or(n)
    };
    assert!(!(flag("--vc1") && flag("--dynamic")));
    let n = param("--workers=", 48);
    let depth = param("--depth=", 1);
    let kib = param("--packet-kib=", 16);
    assert!(kib.is_power_of_two() && kib <= 16 && (kib == 16 || depth == 1));
    let write_vc = param("--write-vc=", 4);
    assert!(write_vc <= 4);
    let drain = usize::from(flag("--drain-reads")) | (usize::from(flag("--drain-writes")) << 1);
    assert!(drain == 0 || (kib == 16 && depth > 1 && flag("--copy")));
    let mode = if drain == 0 {
        (16 / kib).ilog2() as usize
    } else {
        4 + drain
    };
    let pair = flag("--pair");
    assert!(
        !pair
            || !["--port0", "--avoid", "--mrisc", "--spare"]
                .iter()
                .any(|s| flag(s))
    );
    let rounds = param("--rounds=", 10);
    let reads = param("--reads=", 32);
    assert!(
        (1..=120).contains(&n)
            && (1..=8).contains(&depth)
            && (1..=1024).contains(&rounds)
            && (1..=1024).contains(&reads)
    );
    let mut d = Device::open()?;
    eprintln!("saved ARC PC before test: {:x?}", d.arc_hang_pc()?);
    if flag("--live-pc") {
        let start = Instant::now();
        println!("elapsed_us,arc_pc");
        for _ in 0..rounds {
            let pc = d.arc_live_pc()?;
            println!("{},0x{pc:08x}", start.elapsed().as_micros());
            std::thread::sleep(Duration::from_micros(997));
        }
        return Ok(());
    }
    let ports = d.gddr_mrisc_ports()?;
    eprintln!("MRISC ports {ports:?}");
    if flag("--banks") {
        let net = if flag("--noc0") {
            tt_bare::dataflow::Noc::Zero
        } else {
            tt_bare::dataflow::Noc::One
        };
        println!("pass,bank,port,read_recv,responses,write_recv,acks,write_started");
        for pass in 0..2 {
            if pass > 0 {
                std::thread::sleep(Duration::from_millis(100));
            }
            for b in 0..8 {
                for p in 0..3 {
                    let [a, c, e, f, g] = d.gddr_niu_snapshot(b, p, net)?;
                    println!("{pass},{b},{p},{a},{c},{e},{f},{g}");
                }
            }
        }
        return Ok(());
    }
    if flag("--snapshot") {
        println!(
            "pass,tile,read_started,read_sent,responses,write_started,write_sent,acks,pending,outgoing"
        );
        let net = if flag("--noc0") {
            tt_bare::dataflow::Noc::Zero
        } else {
            tt_bare::dataflow::Noc::One
        };
        for pass in 0..2 {
            if pass > 0 {
                std::thread::sleep(Duration::from_millis(100));
            }
            for tile in 0..TILES {
                let [a, b, c, e, f, g, h, i] = d.niu_snapshot(tile, net, 1)?;
                println!("{pass},{tile},{a},{b},{c},{e},{f},{g},{h},{i}");
            }
        }
        return Ok(());
    }
    if flag("--status") {
        return Ok(());
    }
    d.set_completion_mode(CompletionMode::Dma)?;
    let tiles = Tiles::new(0..n)?;
    d.verify_idle(tiles)?;
    for bank in 0..8 {
        let data: Vec<u8> = (0..65536u32)
            .flat_map(|i| ((bank as u32) << 28 | i).to_le_bytes())
            .collect();
        unsafe {
            d.write_memory(Memory::Gddr(bank), 0x4000000, &data)?;
        }
    }
    let copy = flag("--copy");
    let mut args = [0u32; TILES];
    for (i, v) in args.iter_mut().enumerate().take(n) {
        let bank = if flag("--bank0") { 0 } else { i % 8 };
        let port = if pair {
            (ports[bank].unwrap() as usize + 1) % 3
        } else if flag("--port0") {
            0
        } else if flag("--mrisc") || flag("--spare") || flag("--avoid") {
            let mr = ports[bank].expect("firmware port tag required") as usize;
            if flag("--mrisc") {
                mr
            } else if flag("--spare") {
                (mr + 1) % 3
            } else {
                (mr + 1 + (i / 8) % 2) % 3
            }
        } else {
            i / 12 % 3
        };
        let noc = if flag("--noc0") {
            0
        } else if flag("--noc1") {
            1
        } else {
            i % 2
        };
        let write_port = if pair { (port + 1) % 3 } else { port };
        *v = (bank
            | (write_port << 24)
            | (mode << 26)
            | (if write_vc == 4 {
                0
            } else {
                (write_vc << 29) | (1 << 31)
            })
            | (port << 3)
            | (noc << 5)
            | ((depth - 1) << 6)
            | (usize::from(copy) << 9)
            | (usize::from(flag("--dynamic")) << 10)
            | (usize::from(flag("--split")) << 11)
            | (usize::from(flag("--vc1")) << 23)
            | (reads << 12)) as u32;
    }
    eprintln!(
        "packet_kib={kib} drain={drain} pair={pair} write_vc_override={}",
        write_vc < 4
    );
    eprintln!("copy={copy} arg0={:#x}", args[0]);
    assert_eq!(args[0] & 512 != 0, copy);
    let start = Instant::now();
    println!("workers,depth,reads,trial,elapsed_us,active_ns,gb_s");
    let mut image = unsafe { d.prepare_kernel(tiles, readers_image())? };
    for j in 0..rounds {
        let pci = PciState::read()?;
        assert!(pci.memory_enabled() && pci.bus_master());
        let launch = Instant::now();
        let result = image.run_with_timeout(&args, Duration::from_secs(13));
        let out = result.inspect_err(|e| {
            eprintln!(
                "trial={j} elapsed={:?} pci={:?} error={e}",
                launch.elapsed(),
                PciState::read()
            )
        })?;
        let stats = image.last_launch();
        let elapsed = (stats.signal + stats.wait).as_nanos();
        for row in &out[..n] {
            assert_eq!(*row, [(depth * reads) as u32, 0, 0, 0, 0]);
        }
        let bytes = n * depth * reads * kib * 1024;
        println!(
            "{n},{depth},{reads},{j},{},{elapsed},{:.3}",
            start.elapsed().as_micros(),
            bytes as f64 / elapsed as f64
        );
    }
    drop(image);
    if copy {
        let mut buf = vec![0; depth * kib * 1024];
        for (tile, &arg) in args.iter().enumerate().take(n) {
            let bank = arg & 7;
            unsafe {
                d.read_memory(
                    Memory::Gddr(bank as usize),
                    0x4100000 + tile * 131072,
                    &mut buf,
                )?;
            }
            for (i, w) in buf.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(
                    u32::from_le_bytes(*w),
                    (bank << 28) | ((((reads - 1) & 1) * 32768 + i) as u32)
                );
            }
        }
    }
    d.verify_idle(tiles)?;
    eprintln!("{:?}", d.telemetry()?);
    Ok(())
}
fn main() -> Result<()> {
    let start = Instant::now();
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut last = None;
            while !done.load(std::sync::atomic::Ordering::Acquire) {
                let cur = PciState::read().ok();
                if cur != last {
                    eprintln!("pci {:?} {cur:?}", start.elapsed());
                    last = cur;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        let r = std::panic::catch_unwind(run);
        done.store(true, std::sync::atomic::Ordering::Release);
        r.unwrap_or_else(|p| std::panic::resume_unwind(p))
    })
}
