//! Stream pointwise products from two GDDR6 arrays to a third.
//! Overwrites 64..70 MiB in each participating bank on a dedicated card.
use tt_bare::{Device, Memory, TILES, Tiles};

#[tt_bare::kernel(zba_zbb)]
fn pipeline(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    use tt::{
        Dram, L1Layout,
        Noc::{One, Zero},
    };
    fn cycle() -> u32 {
        let v;
        unsafe {
            core::arch::asm!("rdcycle {}",out(reg)v,options(nostack));
        }
        v
    }
    let depth = (arg & 3) as usize;
    let bank = (arg >> 2) & 7;
    let network = if arg & 32 == 0 { Zero } else { One };
    let output = if arg & 64 == 0 { One } else { Zero };
    let steps = (arg >> 8) & 0xffff;
    let bytes = 1 << (arg >> 24);
    let src = |id, n| Dram::new(bank, 0x4000000u32 + 0x200000u32 * id + n * bytes, bytes).unwrap();
    let mut plan = L1Layout::new();
    let a = plan.circular::<3>(bytes).unwrap();
    let b = plan.circular::<3>(bytes).unwrap();
    let c = plan.circular::<3>(bytes).unwrap();
    // All unicast queues and the declared scratch space belong to this BRISC.
    unsafe {
        tt::transfers(tile, |q| {
            let mut ra = [const { None }; 3];
            let mut rb = [const { None }; 3];
            let mut wc = [const { None }; 3];
            let start = cycle();
            for i in 0..depth {
                ra[i] = Some(q.read(network, src(0, i as u32), a.at(i).unwrap()).unwrap());
                rb[i] = Some(q.read(network, src(1, i as u32), b.at(i).unwrap()).unwrap());
            }
            assert!(q.local(a.at(0).unwrap()).is_err());
            assert!(q.read(output, src(1, 0), a.at(0).unwrap()).is_err());
            for step in 0..steps {
                let i = step as usize % depth;
                q.wait(ra[i].take().unwrap()).unwrap();
                q.wait(rb[i].take().unwrap()).unwrap();
                if let Some(w) = wc[i].take() {
                    q.wait(w).unwrap();
                }
                let (x, y, z) = (a.at(i).unwrap(), b.at(i).unwrap(), c.at(i).unwrap());
                {
                    let (mut ax, mut by, mut cz) = q.local3(x, y, z).unwrap();
                    for ((a, b), c) in ax.words().iter().zip(by.words().iter()).zip(cz.words()) {
                        *c = a.wrapping_mul(*b).wrapping_add(step);
                    }
                }
                let w = q.write(output, z, src(2, step)).unwrap();
                let next = step + depth as u32;
                if depth == 1 {
                    q.wait(w).unwrap();
                } else {
                    wc[i] = Some(w);
                }
                if next < steps {
                    ra[i] = Some(q.read(network, src(0, next), x).unwrap());
                    rb[i] = Some(q.read(network, src(1, next), y).unwrap());
                }
            }
            q.barrier();
            let elapsed = cycle().wrapping_sub(start);
            let counts = q.counters();
            assert_eq!(counts.reads, 2 * steps);
            assert_eq!(counts.writes, steps);
            assert_eq!(counts.waited, 3 * steps);
            (0x17ffc0 as *mut u32).write_volatile(counts.wait_cycles);
            elapsed
        })
    }
}

fn pattern(bank: usize, i: usize, id: usize) -> u32 {
    (i as u32)
        .wrapping_mul(0x93422457)
        .rotate_left(7 + id as u32)
        ^ ((bank as u32 + 1) * 0x04922853)
        ^ (id as u32 * 0x45634211)
}

fn main() -> tt_bare::Result<()> {
    let mut d = Device::open()?;
    let quick = std::env::args().any(|a| a == "--quick");
    let all = [0, 11, 24, 35, 60, 71, 96, 107];
    let selected = &all[..if quick { 1 } else { 8 }];
    let tiles = Tiles::new(selected.iter().copied())?;
    println!("tiles,depth,noc_in,noc_out,bytes,steps,sample,cycles,max_wait_cycles,signal_wait_ns");
    for (power, steps) in if quick {
        &[(12, 8)][..]
    } else {
        &[(6, 513), (12, 320), (15, 63), (17, 15)]
    } {
        let bytes = 1usize << power;
        let size = bytes * steps;
        let mut references = Vec::new();
        for bank in 0..selected.len() {
            let mut data = vec![0u8; size];
            let mut expected = Vec::with_capacity(size);
            for id in 0..2 {
                for (i, x) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    x.copy_from_slice(&pattern(bank, i, id).to_le_bytes());
                }
                unsafe {
                    d.write_memory(Memory::Gddr(bank), 0x4000000 + id * 0x200000, &data)?;
                }
            }
            for i in 0..size / 4 {
                expected.extend_from_slice(
                    &pattern(bank, i, 0)
                        .wrapping_mul(pattern(bank, i, 1))
                        .wrapping_add((i * 4 / bytes) as u32)
                        .to_le_bytes(),
                );
            }
            references.push(expected);
        }
        for sample in 0..if quick { 1 } else { 5 } {
            for index in 0..3 {
                let depth = 1 + (index + sample) % 3;
                for (input, output) in [(0, 1), (1, 0), (0, 0)] {
                    let mut args = [0; TILES];
                    let mut out = vec![0xa5; size + 64];
                    for (bank, tile) in selected.iter().enumerate() {
                        args[*tile] = depth
                            | (bank as u32) << 2
                            | input << 5
                            | (1 - output) << 6
                            | (*steps as u32) << 8
                            | power << 24;
                        unsafe {
                            d.write_memory(Memory::Gddr(bank), 0x4400000, &out)?;
                        }
                    }
                    let result = pipeline_on(&mut d, tiles, &args)?;
                    let stats = d.last_launch();
                    let mut max_wait = 0;
                    for (bank, &tile) in selected.iter().enumerate() {
                        let mut wait = [0u8; 4];
                        out.fill(0);
                        unsafe {
                            d.read_memory(Memory::Gddr(bank), 0x4400000, &mut out)?;
                            d.read_memory(Memory::L1(tile), 0x17ffc0, &mut wait)?;
                        }
                        assert!(result[tile][0] > 0);
                        max_wait = max_wait.max(u32::from_le_bytes(wait));
                        if let Some(i) = out.iter().zip(&references[bank]).position(|(x, y)| x != y)
                        {
                            panic!(
                                "bank={bank} offset={i} depth={depth} got={} expected={}",
                                out[i], references[bank][i]
                            );
                        }
                        assert!(out[size..].iter().all(|b| *b == 0xa5));
                    }
                    println!(
                        "{},{depth},{input},{output},{bytes},{steps},{sample},{},{max_wait},{}",
                        selected.len(),
                        result.iter().map(|row| row[0]).max().unwrap(),
                        (stats.signal + stats.wait).as_nanos()
                    );
                }
            }
        }
    }
    Ok(())
}
