//! M02. Payload per bank is 30 MiB, evenly divided over 1, 6 or 15
//! independent workers. Overwrites [64, 128) MiB in all eight banks.
//! All workers read on NoC 0 and write on NoC 1.
use std::time::Instant;
use tt_bare::{Device, Memory, Result, TILES, Tiles};

const LEN: usize = 30 << 20;
#[tt_bare::kernel(zba_zbb)]
fn window(tile: u32, hart: u32, job: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    use tt::{Dram, Local, Noc};
    let bank = job & 7;
    let src_port = job >> 3 & 3;
    let dst_port = job >> 5 & 3;
    let workers = job >> 7 & 15;
    let rank = job >> 11 & 15;
    let r = job >> 15 & 15;
    let w = job >> 19 & 15;
    let chunk = 1 << (job >> 23 & 31);
    let len = (30 << 20) / workers;
    let off = len * rank;
    let src = Dram::via(bank, src_port, (64 << 20) + off, len).unwrap();
    let dst = Dram::via(bank, dst_port, (96 << 20) + off, len).unwrap();
    let buf = Local::new(0x20000, chunk).unwrap();
    unsafe {
        tt::transfers(tile, |q| {
            // Hold the VC policy constant even for a one-packet limit.
            q.set_gddr_vc(if job >> 28 != 0 {
                tt::GddrVc::UNICAST_VC1
            } else {
                tt::GddrVc::BANK
            });
            let a = q.niu_counts(Noc::Zero).unwrap();
            let b = q.niu_counts(Noc::One).unwrap();
            q.copy_gddr_windowed(Noc::Zero, src, Noc::One, dst, buf, [r, w])
                .unwrap();
            let x = q.niu_counts(Noc::Zero).unwrap().since(a);
            let y = q.niu_counts(Noc::One).unwrap().since(b);
            let n = len / 16384;
            assert!(
                x.reads == n
                    && x.read_responses == n
                    && y.writes == n
                    && y.write_acks == n
                    && y.write_flits == len / 64
            );
            len
        })
    }
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    use tt_bare::dataflow::Noc;
    let paths = d.gddr_paths()?;
    let topo = d.topology()?;
    let compare = std::env::args().any(|a| a == "--routes");
    // A read response on NoC 0 and write data on NoC 1 traverse
    // opposite paths. Score both by forward distance from port to worker.
    let distance = |i, bank, p| {
        let a = topo.port(bank, p, Noc::Zero).unwrap();
        let b = topo.worker(i, Noc::Zero).unwrap();
        (b.x + 17 - a.x) % 17 + (b.y + 12 - a.y) % 12
    };
    // Swap read/write assignments on the nearest pair per bank.
    // Only 2^8 candidates. Exclude planning from the transfer timer.
    let balance = std::env::args().any(|a| a == "--balance");
    let mut choice = (u64::MAX, u64::MAX, 0usize);
    if balance {
        for mask in 0usize..256 {
            let mut rx = topo.routes(Noc::Zero);
            let mut tx = topo.routes(Noc::One);
            for p in paths {
                let mut order = [0, 1, 2];
                order.sort_by_key(|&j| distance(p.tile, p.bank, j));
                let flip = (mask >> p.bank) & 1;
                rx.gddr(p.tile, p.bank, order[flip], LEN as u32, false)?;
                tx.gddr(p.tile, p.bank, order[1 - flip], LEN as u32, true)?;
            }
            let (a, b) = (rx.min_cycles(), tx.min_cycles());
            choice = choice.min((a.max(b), a + b, mask));
        }
        eprintln!("selected mask {:#04x}", choice.2);
    }
    d.verify_idle(Tiles::ALL)?;
    let mut data = vec![0u8; LEN];
    let mut got = vec![0u8; LEN + 128];
    for (i, w) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        w.copy_from_slice(&(i as u32).wrapping_mul(0x9e3779b9).to_le_bytes());
    }
    for bank in 0..8 {
        data[0] = bank as u8;
        unsafe {
            d.write_memory(Memory::Gddr(bank), 64 << 20, &data)?;
        }
    }
    println!(
        "workers,ports,vc1,chunk_kib,reads,writes,trial,bytes,active_ns,host_ns,copy_gb_s,host_copy_gb_s"
    );
    for workers in [8usize, 48, 120] {
        let per = workers / 8;
        let tiles = if workers == 8 {
            Tiles::new(paths.iter().map(|p| p.tile))?
        } else {
            Tiles::new(0..workers)?
        };
        let mut configs = vec![
            ("shared", 8, 8, 20, false),
            ("shared", 8, 1, 20, false),
            ("shared", 1, 1, 20, false),
            ("shared", 4, 4, 16, false),
            ("shared", 1, 1, 16, false),
            ("shared", 8, 8, 20, true),
            ("pair", 8, 8, 20, false),
        ];
        if workers == 8 {
            configs.extend([
                ("shared", 1, 8, 20, false),
                ("shared", 2, 2, 20, false),
                ("shared", 4, 4, 20, false),
                ("shared", 8, 8, 17, false),
                ("shared", 1, 1, 14, false),
            ]);
        } else {
            configs.extend([
                ("striped", 4, 4, 16, false),
                ("striped", 1, 1, 16, false),
                ("striped", 8, 8, 20, false),
            ]);
        }
        if compare {
            configs = vec![
                ("shared", 8, 8, 20, false),
                ("pair", 8, 8, 20, false),
                ("near_pair", 8, 8, 20, false),
            ];
            if workers > 8 {
                for placement in ["striped", "near", "near_pair"] {
                    configs.push((placement, 4, 4, 16, false));
                    configs.push((placement, 1, 1, 16, false));
                }
            }
        }
        if balance {
            if workers != 8 {
                break;
            }
            configs = vec![
                ("shared", 8, 8, 20, false),
                ("pair", 8, 8, 20, false),
                ("near_pair", 8, 8, 20, false),
                ("balanced", 8, 8, 20, false),
                ("balanced", 4, 4, 20, false),
            ];
        }
        for (ports, r, w, shift, vc) in configs {
            let mut rx = topo.routes(Noc::Zero);
            let mut tx = topo.routes(Noc::One);
            let mut args = [0u32; TILES];
            got.fill(0x5a);
            for p in &paths {
                unsafe {
                    d.write_memory(Memory::Gddr(p.bank), (96 << 20) - 64, &got)?;
                }
                for lane in 0..per {
                    let tile = if workers == 8 {
                        p.tile
                    } else {
                        lane * 8 + p.bank
                    };
                    let mut order = [0, 1, 2];
                    order.sort_by_key(|&j| distance(tile, p.bank, j));
                    let flip = (choice.2 >> p.bank) & 1;
                    let a = match ports {
                        "balanced" => order[flip],
                        "striped" => lane % 3,
                        "near" | "near_pair" => order[0],
                        _ => p.port,
                    };
                    let b = match ports {
                        "balanced" => order[1 - flip],
                        "pair" => (a + 1) % 3,
                        "near_pair" => order[1],
                        _ => a,
                    };
                    rx.gddr(tile, p.bank, a, (LEN / per) as u32, false)?;
                    tx.gddr(tile, p.bank, b, (LEN / per) as u32, true)?;
                    args[tile] = (p.bank
                        | a << 3
                        | b << 5
                        | per << 7
                        | lane << 11
                        | r << 15
                        | w << 19
                        | shift << 23
                        | usize::from(vc) << 28) as u32;
                }
            }
            {
                // Busiest directed link, assuming one 64-byte flit per cycle.
                // Ignore turnaround, arbitration and dependencies.
                eprintln!(
                    "route,{workers},{ports},{},{},{},{},{}",
                    rx.min_cycles(),
                    tx.min_cycles(),
                    rx.link_bytes(),
                    tx.link_bytes(),
                    LEN * 8
                );
                let mut k = unsafe { d.prepare_kernel(tiles, window_image())? };
                for trial in 0..33 {
                    let start = Instant::now();
                    let out = k.run(&args)?;
                    let host = start.elapsed().as_nanos();
                    let s = k.last_launch();
                    let active = (s.signal + s.wait).as_nanos();
                    for i in tiles.indices() {
                        assert_eq!(out[i], [(LEN / per) as u32, 0, 0, 0, 0]);
                    }
                    let bytes = LEN * 8;
                    println!(
                        "{workers},{ports},{vc},{},{r},{w},{trial},{bytes},{active},{host},{:.5},{:.5}",
                        1 << (shift - 10),
                        bytes as f64 / active as f64,
                        bytes as f64 / host as f64
                    );
                }
            }
            for bank in 0..8 {
                data[0] = bank as u8;
                got.fill(0);
                unsafe {
                    d.read_memory(Memory::Gddr(bank), (96 << 20) - 64, &mut got)?;
                }
                assert!(got[..64].iter().chain(&got[64 + LEN..]).all(|&b| b == 0x5a));
                assert!(got[64..64 + LEN] == data, "bank {bank}");
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}
