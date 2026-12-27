//! M02. Verify arbitrary tails, partial windows and both NoCs. Uses
//! 64..65.5 MiB in banks 0 and 1. Only two tiles issue requests.
use tt_bare::{Device, Memory, Result, TILES, Tiles};
#[tt_bare::kernel(zba_zbb)]
fn copy(tile: u32, hart: u32, job: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    use tt::{Dram, Local, Noc, TransferBatch, perf::*};
    let bank = u32::from(tile != 0);
    let size = job & 0xfffff;
    let network = if job >> 31 == 0 { Noc::Zero } else { Noc::One };
    let mut b = TransferBatch::new(tile).unwrap();
    for j in 0..4 {
        let off = j * size;
        b.read(
            network,
            Dram::new(bank, 0x4000000 + off, size).unwrap(),
            Local::new(0x20000 + off, size).unwrap(),
        )
        .unwrap();
        b.write(
            network,
            Local::new(0xa0000 + off, size).unwrap(),
            Dram::new(bank, 0x4100000 + off, size).unwrap(),
        )
        .unwrap();
    }
    unsafe {
        tt::transfers(tile, |q| {
            let mux = network as u32;
            let active = Bank::l1(mux).unwrap().start();
            match (job >> 20) & 7 {
                0 => q.submit(&b),
                1 => q.submit_windowed::<1>(&b),
                2 => q.submit_windowed::<2>(&b),
                3 => q.submit_windowed::<3>(&b),
                4 => q.submit_windowed::<4>(&b),
                _ => q.submit_windowed::<7>(&b),
            }
            .unwrap();
            let frozen = active.stop();
            assert_eq!(q.counters().waited, 8);
            for p in 0..4 {
                let port = 8 * mux + 4 + p;
                let (period, [req, grant]) = frozen
                    .read_many([
                        Event::l1(port, false).unwrap(),
                        Event::l1(port, true).unwrap(),
                    ])
                    .unwrap();
                let dst = (0x130000 + 12 * p) as *mut u32;
                dst.write_volatile(period);
                dst.add(1).write_volatile(req);
                dst.add(2).write_volatile(grant);
            }
            1
        })
    }
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let quiet = std::env::args().any(|x| x == "--quiet");
    if quiet {
        d.set_poll_delay(std::time::Duration::from_micros(250));
    }
    let mut scratch = vec![0; 524288];
    let poison = vec![0xee; 524288];
    let tiles = Tiles::new([0, 119])?;
    println!("bank,noc,bytes,window,port,period,requests,grants");
    for (i, &size) in [64usize, 16320, 16384, 16448, 32832, 65600, 131072]
        .iter()
        .enumerate()
    {
        let len = 4 * size;
        for network in 0..2 {
            for (selector, w) in [0, 1, 2, 3, 4, 7].into_iter().enumerate() {
                let data: Vec<Vec<u8>> = (0..4)
                    .map(|m| {
                        (0..size as u32)
                            .flat_map(|j| {
                                (j.wrapping_mul(73856093)
                                    ^ (i as u32) << 24
                                    ^ m << 20
                                    ^ w << 16
                                    ^ network << 31)
                                    .to_le_bytes()
                            })
                            .collect()
                    })
                    .collect();
                for (b, t) in [0, 119].into_iter().enumerate() {
                    unsafe {
                        d.write_memory(Memory::Gddr(b), 0x4000000, &data[2 * b])?;
                        d.write_memory(Memory::L1(t), 0xa0000, &data[2 * b + 1])?;
                        d.write_memory(Memory::Gddr(b), 0x4100000, &poison[..len])?;
                        d.write_memory(Memory::L1(t), 0x20000, &poison[..len])?;
                    }
                }
                let arg = size as u32 | (selector as u32) << 20 | network << 31;
                let result = copy_on(&mut d, tiles, &[arg; TILES])?;
                for (b, t) in [0, 119].into_iter().enumerate() {
                    assert_eq!(result[t][0], 1);
                    let mut buf = [0; 48];
                    unsafe {
                        d.read_memory(Memory::L1(t), 0x20000, &mut scratch[..len])?;
                        assert!(scratch[..len] == data[2 * b]);
                        d.read_memory(Memory::Gddr(b), 0x4100000, &mut scratch[..len])?;
                        assert!(scratch[..len] == data[2 * b + 1]);
                        d.read_memory(Memory::L1(t), 0x130000, &mut buf)?;
                    }
                    for (p, chunk) in buf.as_chunks::<12>().0.iter().enumerate() {
                        let word = |j: usize| u32::from_le_bytes(chunk.as_chunks::<4>().0[j]);
                        let (period, r, g) = (word(0), word(1), word(2));
                        assert!(g <= r && r <= period && period > 0);
                        assert!(g >= size as u32 / 16);
                        println!(
                            "{b},{network},{size},{w},{},{period},{r},{g}",
                            network * 8 + 4 + p as u32
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
