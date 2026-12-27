//! M02. Overwrites 64..65.5 MiB of each selected bank. Verify every byte
//! of the last batch outside the timed interval, using separate input/output.
use tt_bare::{Device, Memory, Result, TILES, Tiles};
#[tt_bare::kernel(zba_zbb)]
fn traffic(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    use tt::{Dram, Local, Noc, TransferBatch};
    fn tick() -> u32 {
        let t: u32;
        unsafe { core::arch::asm!("rdcycle {}",out(reg)t,options(nostack)) }
        t
    }
    let b = arg & 7;
    let read = arg & 8 != 0;
    let write = arg & 16 != 0;
    let plan = arg & 32 != 0;
    let network = if arg & 64 == 0 { Noc::Zero } else { Noc::One };
    let output = if read && network == Noc::Zero {
        Noc::One
    } else if read {
        Noc::Zero
    } else {
        network
    };
    let n = (arg >> 8) & 15;
    let size = 1 << ((arg >> 12) & 31);
    let repeat = (arg >> 17) & 8191;
    let port = arg >> 30;
    let a = |j| Dram::via(b, port, 0x4000000 + j * size, size).unwrap();
    let z = |j| Dram::via(b, port, 0x4100000 + j * size, size).unwrap();
    let x = |j| Local::new(0x20000 + j * size, size).unwrap();
    let y = |j| Local::new(0xa0000 + j * size, size).unwrap();
    let mut batch = TransferBatch::new(tile).unwrap();
    if plan {
        for j in 0..n {
            if read {
                batch.read(network, a(j), x(j)).unwrap()
            }
            if write {
                batch.write(output, y(j), z(j)).unwrap()
            }
        }
    }
    unsafe {
        tt::transfers(tile, |q| {
            let start = tick();
            for _ in 0..repeat {
                if arg & 128 != 0 {
                    q.submit_windowed::<2>(&batch).unwrap()
                } else if plan {
                    q.submit(&batch).unwrap()
                } else {
                    for j in 0..n {
                        if read {
                            let _r = q.read(network, a(j), x(j)).unwrap();
                        }
                        if write {
                            let _w = q.write(output, y(j), z(j)).unwrap();
                        }
                    }
                    q.barrier();
                }
            }
            let elapsed = tick().wrapping_sub(start);
            let stats = q.counters();
            assert_eq!(stats.reads, u32::from(read) * n * repeat);
            assert_eq!(stats.writes, u32::from(write) * n * repeat);
            assert_eq!(stats.waited, stats.reads + stats.writes);
            (0x130000 as *mut u32).write_volatile(stats.wait_cycles);
            elapsed
        })
    }
}
fn main() -> Result<()> {
    let quick = std::env::args().any(|a| a == "--quick");
    let ports = std::env::args().any(|a| a == "--ports");
    let window = ports || std::env::args().any(|a| a == "--window");
    let tune = std::env::args().any(|a| a == "--routes");
    let mut d = Device::open()?;
    let workers = [0, 11, 24, 35, 60, 71, 96, 107];
    let pattern: Vec<Vec<u8>> = (0..16)
        .map(|b: u32| {
            (0..131072u32)
                .flat_map(|i| (i.wrapping_mul(0x9e3779b9) ^ (b << 20)).to_le_bytes())
                .collect()
        })
        .collect();
    let poison = vec![0xba; 524288];
    let mut got = poison.clone();
    println!(
        "banks,direction,bytes,depth,rounds,trial,batch,payload,signal_wait_ns,host_ns,slow_cycles,wait_cycles,gb_s,mask,slow_bank,windowed,port,delay_us"
    );
    for banks in [1, 8] {
        if (ports || tune) && banks == 1 {
            continue;
        }
        let active = &workers[..banks];
        let tiles = Tiles::new(active.iter().copied())?;
        for (b, &i) in active.iter().enumerate() {
            unsafe {
                d.write_memory(Memory::Gddr(b), 0x4000000, &pattern[b])?;
                d.write_memory(Memory::L1(i), 0xa0000, &pattern[b + 8])?;
            }
        }
        let shapes = if ports {
            &[(17, 4), (16, 3)][..]
        } else if window {
            &[(14, 2), (14, 4), (15, 3), (16, 4), (17, 4)][..]
        } else if tune {
            &[
                (14, 1),
                (14, 2),
                (14, 3),
                (14, 4),
                (14, 5),
                (14, 6),
                (15, 2),
            ][..]
        } else {
            &[(6, 1), (12, 4), (14, 1), (14, 4), (16, 4), (17, 4)]
        };
        for &(power, depth) in shapes {
            if quick && power != 14 {
                continue;
            }
            let size = 1usize << power;
            let len = size * depth;
            let rounds = if quick {
                8
            } else {
                (32 * 1024 * 1024 / len).min(4096)
            };
            for mode in [1usize, 2, 3] {
                if (tune || window) && mode != 2 {
                    continue;
                }
                let name = ["", "read", "write", "both"][mode];
                let payload = len * rounds * banks * mode.count_ones() as usize;
                for trial in 0..if quick { 1 } else { 6 } {
                    let masks = if ports {
                        &[0xe7, 0x18, 0x55, 0xaa][..]
                    } else if window {
                        &[0x18, 0xe7][..]
                    } else if tune {
                        &[0x18, 0xe7, 0, 255, 0x55, 0xaa, 0x0f, 0xf0][..]
                    } else {
                        &[0x18][..]
                    };
                    for id in 0..masks.len() {
                        let mask = masks[(id + trial) % masks.len()];
                        for idx in 0..if ports { 3 } else { 1 } {
                            let port = (idx + trial) % if ports { 3 } else { 1 };
                            for compare in [trial % 2 == 0, trial % 2 != 0] {
                                let delay = if ports && compare { 600 } else { 0 };
                                d.set_poll_delay(std::time::Duration::from_micros(delay));
                                let batch = window || compare;
                                let windowed = ports || (window && compare);
                                let mut args = [0; TILES];
                                for (b, &i) in active.iter().enumerate() {
                                    args[i] = (b
                                        | mode << 3
                                        | (batch as usize) << 5
                                        | ((mask >> b) & 1) << 6
                                        | (windowed as usize) << 7
                                        | depth << 8
                                        | power << 12
                                        | port << 30
                                        | rounds << 17)
                                        as u32;
                                    unsafe {
                                        if mode & 1 != 0 {
                                            d.write_memory(Memory::L1(i), 0x20000, &poison[..len])?;
                                        }
                                        if mode & 2 != 0 {
                                            d.write_memory(
                                                Memory::Gddr(b),
                                                0x4100000,
                                                &poison[..len],
                                            )?;
                                        }
                                    }
                                }
                                let begin = std::time::Instant::now();
                                let out = traffic_on(&mut d, tiles, &args)?;
                                let host = begin.elapsed().as_nanos();
                                let stats = d.last_launch();
                                let wall = (stats.signal + stats.wait).as_nanos();
                                let mut slow = (0, 0, 0);
                                for (b, &i) in active.iter().enumerate() {
                                    let mut wait = [0; 4];
                                    unsafe {
                                        d.read_memory(Memory::L1(i), 0x130000, &mut wait)?;
                                        if mode & 1 != 0 {
                                            d.read_memory(Memory::L1(i), 0x20000, &mut got[..len])?;
                                            assert!(got[..len] == pattern[b][..len]);
                                        }
                                        if mode & 2 != 0 {
                                            d.read_memory(
                                                Memory::Gddr(b),
                                                0x4100000,
                                                &mut got[..len],
                                            )?;
                                            assert!(got[..len] == pattern[b + 8][..len]);
                                        }
                                    }
                                    let t = u32::from_le_bytes(wait);
                                    assert!(out[i][0] >= t && out[i][0] > 0);
                                    slow = slow.max((out[i][0], t, b));
                                }
                                println!(
                                    "{banks},{name},{size},{depth},{rounds},{trial},{batch},{payload},{wall},{host},{},{},{},{mask},{},{windowed},{port},{delay}",
                                    slow.0,
                                    slow.1,
                                    payload as f64 / wall as f64,
                                    slow.2
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
