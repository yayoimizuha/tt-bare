//! Four harts per tile, each driving one initiator on both networks.
//! Overwrites worker L1 [128,1152) KiB and 256 KiB at 64 and 65 MiB per bank.
use tt_bare::{Device, Memory, Result, TILES, Tiles, dataflow::Noc};

#[tt_bare::kernel(zba_zbb)]
fn fill_check(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart >= 4 {
        return 0;
    }
    let verify = arg >> 31 != 0;
    let lanes = arg & 7;
    let dram = arg & 8 != 0;
    let mut bad = 0;
    for net in 0..2 {
        for i in 0..16384 {
            let index = net * 65536 + hart * 16384 + i;
            let pattern = |owner: u32| (owner << 24) ^ index.wrapping_mul(0x9e3779b9);
            let a = (0x20000 + index * 4) as *mut u32;
            let b = (0xa0000 + index * 4) as *mut u32;
            let owner = if dram { tile + 128 } else { (tile + 108) % 120 };
            let expected = if hart < lanes && !(dram && net == 1) {
                pattern(owner)
            } else {
                0xdeadbeef
            };
            unsafe {
                if verify {
                    bad |= a.read_volatile() ^ pattern(tile);
                    bad |= b.read_volatile() ^ expected;
                } else {
                    a.write_volatile(pattern(tile));
                    b.write_volatile(0xdeadbeef);
                }
            }
        }
    }
    unsafe { core::arch::asm!("fence rw,rw") };
    bad
}
#[tt_bare::kernel(zba_zbb)]
fn parallel(tile: u32, hart: u32, arg: u32) -> u32 {
    // Sample sequentially. A scan is not an atomic snapshot of both NIUs.
    if hart == 4 && arg >> 31 != 0 {
        let mut peaks = 0;
        for _ in 0..1024 {
            for net in 0..2 {
                let mut mask = 0;
                for lane in 0..4 {
                    let p = (0xffb20240u32 + (net << 16) + 4 * lane) as *const u32;
                    if unsafe { p.read_volatile() } & 255 != 0 {
                        mask |= 1 << lane;
                    }
                }
                if mask == 15 {
                    peaks |= 1 << net;
                }
            }
        }
        return peaks;
    }
    if hart >= (arg & 7) {
        return 0;
    }
    let bank = arg >> 4 & 7;
    let port = arg >> 7 & 3;
    let rounds = (arg & 0x7fff_ffff) >> 9;
    let mut batch = tt::TransferBatch::new(tile).unwrap();
    for j in 0..4 {
        let off = hart * 65536 + j * 16384;
        let local = |a| tt::Local::new(a + off, 16384).unwrap();
        let dst = local(0xa0000);
        let src = local(0x60000);
        if arg & 8 != 0 {
            let mem = |a| tt::Dram::via(bank, port, a + off, 16384).unwrap();
            batch.read(tt::Noc::Zero, mem(64 << 20), dst).unwrap();
            batch.write(tt::Noc::One, src, mem(65 << 20)).unwrap();
        } else {
            batch
                .read(
                    tt::Noc::Zero,
                    tt::Peer::new((tile + 108) % 120, local(0x20000)).unwrap(),
                    dst,
                )
                .unwrap();
            batch
                .write(
                    tt::Noc::One,
                    src,
                    tt::Peer::new((tile + 12) % 120, local(0xe0000)).unwrap(),
                )
                .unwrap();
        }
    }
    for _ in 0..rounds {
        match unsafe { batch.start_on(hart as usize) } {
            Ok(f) => f.wait(),
            Err(e) => return 1000 + e as u32,
        }
    }
    rounds
}
fn main() -> Result<()> {
    let quick = std::env::args().any(|a| a == "--quick");
    let probe = std::env::args().any(|a| a == "--sample");
    let trials = if probe {
        32
    } else if quick {
        2
    } else {
        256
    };
    let rounds = if quick { 4 } else { 128 };
    let mut d = Device::open()?;
    let paths = d.gddr_paths()?;
    println!("dram,tiles,lanes,rounds,trial,bytes,active_ns");
    for dram in [false, true] {
        let tiles = if dram {
            Tiles::new(paths.iter().map(|p| p.tile))?
        } else {
            Tiles::ALL
        };
        let workers = tiles.indices().count();
        for lanes in 1..=4usize {
            eprintln!("dram={dram} lanes={lanes}");
            let mut job = [lanes as u32 | (rounds << 9); TILES];
            let mut buf = vec![0u8; 262144];
            let word = |owner: usize, i: usize| {
                (((owner as u32) << 24) ^ (i as u32).wrapping_mul(0x9e3779b9)).to_le_bytes()
            };
            if dram {
                for p in paths {
                    job[p.tile] |= 8 | ((p.bank << 4 | p.port << 7) as u32);
                    for (i, x) in buf.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        *x = word(p.tile + 128, i);
                    }
                    unsafe {
                        d.write_memory(Memory::Gddr(p.bank), 64 << 20, &buf)?;
                        buf.fill(0xab);
                        d.write_memory(Memory::Gddr(p.bank), 65 << 20, &buf)?;
                    }
                }
            }
            fill_check_on(&mut d, tiles, &job)?;
            if probe {
                for arg in &mut job {
                    *arg |= 1 << 31;
                }
            }
            let mut seen = [0u32; TILES];
            let mut before = [[[0; 8]; 2]; TILES];
            for tile in tiles.indices() {
                for n in [Noc::Zero, Noc::One] {
                    before[tile][n as usize] = d.niu_snapshot(tile, n, 0)?;
                }
            }
            {
                let mut k = unsafe { d.prepare_kernel(tiles, parallel_image())? };
                for trial in 0..trials {
                    let out = k.run(&job)?;
                    for i in tiles.indices() {
                        if probe {
                            seen[i] |= out[i][4];
                        }
                        assert_eq!(&out[i][..lanes], &[rounds; 4][..lanes], "tile {i}");
                    }
                    let s = k.last_launch();
                    let ns = (s.signal + s.wait).as_nanos();
                    let bytes = workers * lanes * 131072 * rounds as usize;
                    println!("{dram},{workers},{lanes},{rounds},{trial},{bytes},{ns}");
                }
            }
            if probe && lanes == 4 {
                for net in 0..2 {
                    let count = tiles
                        .indices()
                        .filter(|&t| seen[t] & (1 << net) != 0)
                        .count();
                    eprintln!("NoC{net} all four active in a scan on {count}/{workers} tiles");
                }
            }
            let packets = trials * rounds * 4 * lanes as u32;
            for sample in tiles.indices() {
                for n in [Noc::Zero, Noc::One] {
                    let after = d.niu_snapshot(sample, n, 0)?;
                    let diff = core::array::from_fn::<_, 6, _>(|i| {
                        after[i].wrapping_sub(before[sample][n as usize][i])
                    });
                    // Each ticket adds one NoC0 DMA completion write.
                    let expected = if n == Noc::Zero {
                        [packets, packets, packets, trials, trials, trials]
                    } else {
                        [0, 0, 0, packets, packets, packets]
                    };
                    // Optional setup_probe checks each peer before the first ticket.
                    if diff != expected && n == Noc::Zero && Some(sample) == tiles.indices().last()
                    {
                        let peers = workers as u32 - 1;
                        let r = packets + 3 * peers;
                        let w = trials + peers;
                        assert_eq!(diff, [r, r, r, w, w, w]);
                    } else {
                        assert_eq!(diff, expected, "tile {sample} {n:?}");
                    }
                    assert_eq!(after[6..], before[sample][n as usize][6..]);
                    for id in 0..4 {
                        assert_eq!(&d.niu_snapshot(sample, n, id)?[6..], &[0, 0]);
                    }
                }
            }
            eprintln!(
                "verified counters for {workers} tiles, {packets} packets per direction per tile"
            );
            let check = fill_check_on(&mut d, tiles, &job.map(|x| x | 1 << 31))?;
            for i in tiles.indices() {
                assert_eq!(&check[i][..4], &[0; 4]);
            }
            if dram {
                for p in paths {
                    unsafe {
                        d.read_memory(Memory::Gddr(p.bank), 65 << 20, &mut buf)?;
                    }
                    for (i, x) in buf.as_chunks::<4>().0.iter().enumerate() {
                        assert_eq!(
                            *x,
                            if i < lanes * 16384 {
                                word(p.tile, i + 65536)
                            } else {
                                [0xab; 4]
                            }
                        );
                    }
                }
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}
