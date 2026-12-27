//! Direct L1-to-L1 traffic. Uses [0x20000,0x150040) in each worker.
//! --mixed also copies independent GDDR6 regions in [64, 354) MiB per bank.
//! No GDDR staging for the L1 paths. A logical edge counts its payload exactly once.
use std::time::Instant;
use tt_bare::{Device, Result, TILES, Tiles, dataflow::Noc};

#[tt_bare::kernel(zba_zbb)]
fn patterns(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart > 1 {
        return 0;
    }
    let len = 1u32 << ((arg >> 14) & 31);
    let verify = arg >> 31 != 0;
    let from = (arg >> (hart * 7)) & 127;
    let src = 0x20000 + hart * 0x50000;
    let dst = src + 0xa0000;
    let poison = 0xfeedabcd;
    let mut diff = 0;
    unsafe {
        if !verify {
            ((dst - 4) as *mut u32).write_volatile(poison);
            ((dst + len) as *mut u32).write_volatile(poison);
        }
        for i in 0..len / 4 {
            let value = |owner: u32| (owner << 20) ^ (hart << 19) ^ i.wrapping_mul(0x9e3779b9);
            let a = (src + i * 4) as *mut u32;
            let b = (dst + i * 4) as *mut u32;
            if verify {
                diff |= a.read_volatile() ^ value(tile);
                diff |= b.read_volatile() ^ (if from == 127 { poison } else { value(from) });
            } else {
                a.write_volatile(value(tile));
                b.write_volatile(poison);
            }
        }
        if verify {
            diff |= ((dst - 4) as *const u32).read_volatile() ^ poison;
            diff |= ((dst + len) as *const u32).read_volatile() ^ poison;
        }
        core::arch::asm!("fence rw,rw");
    }
    diff
}
#[tt_bare::kernel(zba_zbb)]
fn links(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart > 1 {
        return 0;
    }
    // 126 is outside the logical grid and reserved for a bank worker.
    if arg & 127 == 126 {
        if hart != 0 {
            return 0;
        }
        let bank = arg >> 7 & 7;
        let port = arg >> 10 & 3;
        let len = 96 << 20;
        let src = tt::Dram::via(bank, port, (64 << 20) + (arg >> 12 & 1) * len, len).unwrap();
        let dst = tt::Dram::via(bank, port, 257 << 20, len).unwrap();
        let buf = tt::Local::new(0x20000, 1 << 20).unwrap();
        return unsafe {
            tt::transfers(tile, |q| {
                use tt::Noc::{One, Zero};
                let a = q.niu_counts(Zero).unwrap();
                let b = q.niu_counts(One).unwrap();
                let start = tick();
                q.copy_gddr(Zero, src, One, dst, buf).unwrap();
                let elapsed = tick().wrapping_sub(start);
                let x = q.niu_counts(Zero).unwrap().since(a);
                let y = q.niu_counts(One).unwrap().since(b);
                assert!(x.reads == len / 16384 && x.read_responses == x.reads);
                assert!(
                    y.writes == len / 16384
                        && y.write_acks == y.writes
                        && y.write_flits == len / 64
                );
                elapsed
            })
        };
    }
    let peer = (arg >> (hart * 7)) & 127;
    if peer == 127 {
        return 0;
    }
    let len = 1u32 << ((arg >> 14) & 31);
    let rounds = (arg >> 19) & 2047;
    let pipeline = arg & (1 << 30) != 0;
    let pull = arg >> 31 != 0;
    let noc = if hart == 0 {
        tt::Noc::Zero
    } else {
        tt::Noc::One
    };
    let src = 0x20000 + hart * 0x50000;
    let dst = src + 0xa0000;
    let mut plan = tt::TransferBatch::new(tile).unwrap();
    let chunk = len.min(131072);
    for j in 0..len / chunk {
        let a = tt::Local::new(src + j * chunk, chunk).unwrap();
        let b = tt::Local::new(dst + j * chunk, chunk).unwrap();
        if pull {
            plan.read(noc, tt::Peer::new(peer, a).unwrap(), b).unwrap();
        } else {
            plan.write(noc, a, tt::Peer::new(peer, b).unwrap()).unwrap();
        }
    }
    fn tick() -> u32 {
        let v;
        unsafe { core::arch::asm!("rdcycle {}",out(reg)v,options(nostack)) }
        v
    }
    // Each hart owns one NIU and separate source and destination buffers.
    unsafe {
        tt::transfers_on(tile, noc, |q| {
            let before = q.niu_counts(noc).unwrap();
            let start = tick();
            if pipeline {
                // Keep one transfer in flight when recycling the other half.
                assert!(len == 2 * chunk);
                let mut pending = None;
                for i in 0..2 * rounds {
                    let off = (i & 1) * chunk;
                    let a = tt::Local::new(src + off, chunk).unwrap();
                    let b = tt::Local::new(dst + off, chunk).unwrap();
                    let e = if pull {
                        q.read(noc, tt::Peer::new(peer, a).unwrap(), b).unwrap()
                    } else {
                        q.write(noc, a, tt::Peer::new(peer, b).unwrap()).unwrap()
                    };
                    if let Some(prev) = pending.replace(e) {
                        q.wait(prev).unwrap();
                    }
                }
                q.wait(pending.unwrap()).unwrap();
            } else {
                for _ in 0..rounds {
                    q.submit(&plan).unwrap();
                }
            }
            let cycles = tick().wrapping_sub(start);
            let delta = q.niu_counts(noc).unwrap().since(before);
            let count = len.div_ceil(16384) * rounds;
            if pull {
                assert!(delta.reads == count && delta.read_responses == count);
            } else {
                assert!(
                    delta.writes == count
                        && delta.write_acks == count
                        && delta.write_flits == rounds * (len / 64)
                );
            }
            cycles
        })
    }
}

fn main() -> Result<()> {
    let pipeline = std::env::args().any(|x| x == "--pipeline");
    let quick = std::env::args().any(|x| x == "--quick");
    let mut d = Device::open()?;
    if std::env::args().any(|a| a == "--mixed") {
        return mixed(&mut d, quick);
    }
    let topo = d.topology()?;
    d.verify_idle(Tiles::ALL)?;
    println!(
        "case,operation,edges,bytes_per_edge,rounds,trial,payload,model_cycles,slow_cycles,active_ns,host_ns,active_gb_s,host_gb_s"
    );
    for (name, count, nets, stride) in [
        ("single", 1, 1, 1),
        ("return", 1, 2, 1),
        ("duplex", 1, 3, 1),
        ("pairs", 60, 1, 1),
        ("exchange", 60, 3, 1),
        ("east", 120, 1, 1),
        ("west", 120, 2, 1),
        ("row", 120, 3, 1),
        ("column", 120, 3, 12),
        ("two_hops", 120, 3, 2),
        ("six_hops", 120, 3, 6),
    ] {
        if quick && !matches!(name, "single" | "pairs" | "row") {
            continue;
        }
        for pull in [false, true] {
            let sizes: &[u32] = if !pipeline && !quick && matches!(name, "single" | "row") {
                &[6, 10, 14, 16, 17, 18]
            } else {
                &[18]
            };
            for &shift in sizes {
                let len = 1u32 << shift;
                let rounds = if quick { 32 } else { 1024 };
                let mut job = [0x3fffu32
                    | (shift << 14)
                    | (rounds << 19)
                    | (u32::from(pipeline) << 30)
                    | (u32::from(pull) << 31); TILES];
                let mut expected = [0x3fffu32 | (shift << 14) | (1 << 31); TILES];
                let mut peak = 0;
                let mut edges = 0u64;
                for h in 0..2 {
                    if nets & (1 << h) == 0 {
                        continue;
                    }
                    let mut route = topo.routes(if h == 0 { Noc::Zero } else { Noc::One });
                    for j in 0..count {
                        let a = if count < 120 { j * 2 } else { j };
                        let b = if stride == 12 {
                            (a + 12) % 120
                        } else {
                            a / 12 * 12 + (a % 12 + stride) % 12
                        };
                        let (from, to) = if h == 0 { (a, b) } else { (b, a) };
                        let (owner, other) = if pull { (to, from) } else { (from, to) };
                        let put = |arg: &mut u32, id: usize| {
                            let mask = 127 << (7 * h);
                            assert_eq!(*arg & mask, mask);
                            *arg = (*arg & !mask) | ((id as u32) << (7 * h));
                        };
                        put(&mut job[owner], other);
                        put(&mut expected[to], from);
                        // Reads return the same payload over the same links,
                        // with a request in place of the write ACK.
                        route.write(from, to, len)?;
                        edges += 1;
                    }
                    peak = peak.max(route.min_cycles());
                }
                let tiles = Tiles::new((0..TILES).filter(|&i| job[i] & 0x3fff != 0x3fff))?;
                let init = [shift << 14; TILES];
                let check = |v: [[u32; 5]; TILES]| {
                    for (i, row) in v.iter().enumerate() {
                        assert_eq!(*row, [0; 5], "{name} tile {i}");
                    }
                };
                check(patterns_on(&mut d, Tiles::ALL, &init)?);
                {
                    let mut k = unsafe { d.prepare_kernel(tiles, links_image())? };
                    for trial in 0..if quick { 3 } else { 12 } {
                        let start = Instant::now();
                        let out = k.run(&job)?;
                        let host = start.elapsed().as_nanos();
                        let s = k.last_launch();
                        let active = (s.signal + s.wait).as_nanos();
                        let mut slow = 0;
                        for i in tiles.indices() {
                            for (h, &cycles) in out[i][..2].iter().enumerate() {
                                let engaged = (job[i] >> (7 * h)) & 127 != 127;
                                assert_eq!(cycles != 0, engaged);
                                slow = slow.max(cycles);
                            }
                        }
                        let payload = edges * u64::from(rounds) * u64::from(len);
                        let op = if pull { "read" } else { "write" };
                        println!(
                            "{name},{op},{edges},{len},{rounds},{trial},{payload},{},{slow},{active},{host},{:.4},{:.4}",
                            peak * u64::from(rounds),
                            payload as f64 / active as f64,
                            payload as f64 / host as f64
                        );
                    }
                }
                check(patterns_on(&mut d, Tiles::ALL, &expected)?);
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}

fn mixed(d: &mut Device, quick: bool) -> Result<()> {
    use tt_bare::Memory;
    const LEN: usize = 96 << 20;
    const DST: usize = 257 << 20;
    let paths = d.gddr_paths()?;
    d.verify_idle(Tiles::ALL)?;
    let bank_tile = |i| paths.iter().any(|p| p.tile == i);
    let peers = Tiles::new((0..TILES).filter(|&i| !bank_tile(i)))?;
    let mut data = vec![0u8; LEN + 128];
    let word = |bank: usize, src: usize, i: usize| {
        ((bank as u32) << 28) ^ ((src as u32) << 27) ^ (i as u32).wrapping_mul(0x9e3779b9)
    };
    for p in paths {
        for src in 0..2 {
            for (i, v) in data[..LEN].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                v.copy_from_slice(&word(p.bank, src, i).to_le_bytes());
            }
            unsafe {
                d.write_memory(Memory::Gddr(p.bank), (64 << 20) + src * LEN, &data[..LEN])?;
            }
        }
    }
    println!(
        "operation,trial,l1_bytes,copy_bytes,active_ns,host_ns,l1_cycles,copy_cycles,l1_gb_s,copy_gb_s"
    );
    for pull in [false, true] {
        let mut job =
            [0x3fffu32 | (18 << 14) | (1024 << 19) | (1 << 30) | (u32::from(pull) << 31); TILES];
        let mut expected = [0x3fffu32 | (18 << 14) | (1 << 31); TILES];
        for col in 0..12 {
            let ring: Vec<_> = peers.indices().filter(|t| t % 12 == col).collect();
            assert!(ring.len() >= 2);
            for (i, &a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                for (h, from, to) in [(0, a, b), (1, b, a)] {
                    let (owner, other) = if pull { (to, from) } else { (from, to) };
                    let put = |arg: &mut u32, id: usize| {
                        let mask = 127 << (7 * h);
                        assert_eq!(*arg & mask, mask);
                        *arg = (*arg & !mask) | ((id as u32) << (7 * h));
                    };
                    put(&mut job[owner], other);
                    put(&mut expected[to], from);
                }
            }
        }
        data.fill(0x5a);
        for p in paths {
            unsafe {
                d.write_memory(Memory::Gddr(p.bank), DST - 64, &data)?;
            }
        }
        let init = patterns_on(d, peers, &[18 << 14; TILES])?;
        assert!(init.iter().flatten().all(|&x| x == 0));
        let trials: usize = if quick { 4 } else { 2048 };
        {
            let mut k = unsafe { d.prepare_kernel(Tiles::ALL, links_image())? };
            for trial in 0..trials {
                for p in paths {
                    job[p.tile] =
                        (126 | (p.bank << 7) | (p.port << 10) | ((trial % 2) << 12)) as u32;
                }
                let t = Instant::now();
                let out = k.run(&job)?;
                let host = t.elapsed().as_nanos();
                let s = k.last_launch();
                let active = (s.signal + s.wait).as_nanos();
                let mut lc = 0;
                let mut gc = 0;
                for (i, row) in out.iter().enumerate() {
                    assert!(row[0] > 0);
                    if bank_tile(i) {
                        gc = gc.max(row[0]);
                    } else {
                        assert!(row[1] > 0);
                        lc = lc.max(row[0]).max(row[1]);
                    }
                }
                let l1 = peers.indices().count() as u64 * 2 * 1024 * 262144;
                let g = LEN * 8;
                let op = if pull { "read" } else { "write" };
                println!(
                    "{op},{trial},{l1},{g},{active},{host},{lc},{gc},{:.4},{:.4}",
                    l1 as f64 / active as f64,
                    g as f64 / active as f64
                );
            }
        }
        let result = patterns_on(d, peers, &expected)?;
        assert!(result.iter().flatten().all(|&x| x == 0));
        for p in paths {
            data.fill(0);
            unsafe {
                d.read_memory(Memory::Gddr(p.bank), DST - 64, &mut data)?;
            }
            assert!(
                data[..64]
                    .iter()
                    .chain(&data[64 + LEN..])
                    .all(|&x| x == 0x5a)
            );
            for (i, v) in data[64..64 + LEN].as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(u32::from_le_bytes(*v), word(p.bank, (trials - 1) % 2, i));
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}
