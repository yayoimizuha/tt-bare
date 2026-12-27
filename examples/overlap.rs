//! T03. BRISC fetches independent next input while TRISC1 computes on DST.
//! The same two rendezvous after the start gate occur in all four modes.
//! Writes 128 KiB at 64 MiB in each participating bank.
use tt_bare::{Device, Memory, Result, TILES, Tiles};

#[tt_bare::tile]
mod overlap {
    #[brisc]
    fn transfer(tile: u32, job: u32) -> u32 {
        fn now() -> u32 {
            let v: u32;
            unsafe { core::arch::asm!("rdcycle {}",out(reg)v,options(nostack)) }
            v
        }
        let sem = |a| unsafe { tt::Semaphore::new(tt::Local::new(a, 64).unwrap()).unwrap() };
        let gate = tt::Barrier::new(sem(0x10000), sem(0x10040), 2).unwrap();
        let bank = job & 7;
        let network = if (0x18 >> bank) & 1 == 0 {
            tt::Noc::Zero
        } else {
            tt::Noc::One
        };
        let mode = (job >> 4) & 3;
        let mut batch = tt::TransferBatch::new(tile).unwrap();
        batch
            .read(
                network,
                tt::Dram::new(bank, 0x4000000, 131072).unwrap(),
                tt::Local::new(0x20000, 131072).unwrap(),
            )
            .unwrap();
        unsafe {
            tt::transfers(tile, |q| {
                gate.wait();
                let active = tt::perf::Bank::FPU.start();
                let start = now();
                gate.wait();
                if mode != 1 {
                    for _ in 0..(job >> 8) {
                        q.submit(&batch).unwrap()
                    }
                }
                gate.wait();
                gate.wait();
                let elapsed = now().wrapping_sub(start);
                let v = active.stop().read(tt::perf::Event::SFPU).unwrap();
                (0x50000 as *mut u32).write_volatile(v.cycles);
                (0x50004 as *mut u32).write_volatile(v.count);
                (0x50008 as *mut u32).write_volatile(q.counters().reads);
                elapsed
            })
        }
    }
    #[trisc1]
    fn compute(_: u32, job: u32) -> u32 {
        let sem = |a| unsafe { tt::Semaphore::new(tt::Local::new(a, 64).unwrap()).unwrap() };
        let gate = tt::Barrier::new(sem(0x10000), sem(0x10040), 2).unwrap();
        let mode = (job >> 4) & 3;
        let mut dst = unsafe { tt::Dst::acquire() };
        for i in 0..32 {
            for j in 0..6 {
                dst.write(2 * j, i, 0x3f800000)
            }
        }
        dst.publish();
        gate.wait();
        gate.wait();
        if mode == 2 {
            gate.wait();
        }
        if mode != 0 {
            for _ in 0..(job >> 8) {
                sfpu_loop! {
                    let x=load(0);let y=load(2);let a=load(4);let b=load(6);let c=load(8);let d=load(10);
                    auto(1024){a=mad(x,y,a);b=mad(x,y,b);c=mad(x,y,c);d=mad(x,y,d);};
                    store(4,a);store(6,b);store(8,c);store(10,d);
                }
            }
        }
        dst.wait();
        if mode != 2 {
            gate.wait();
        }
        gate.wait();
        let expected = if mode == 0 { 0x3f800000 } else { 0x48000040 };
        for i in 0..32 {
            for j in 2..6 {
                if dst.read(2 * j, i) != expected {
                    return 0;
                }
            }
        }
        1
    }
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let workers = [0, 11, 24, 35, 60, 71, 96, 107];
    let source: Vec<_> = (0..8)
        .map(|bank: u32| {
            (0..32768u32)
                .flat_map(|i| ((i * 65537) ^ bank).to_le_bytes())
                .collect::<Vec<u8>>()
        })
        .collect();
    let poison = vec![0xfe; 131072];
    let mut data = poison.clone();
    println!("banks,trial,mode,tile,cycles,period,sfpu,reads,host_active_ns");
    for banks in [1, 8] {
        let active = &workers[..banks];
        let tiles = Tiles::new(active.iter().copied())?;
        for (b, src) in source.iter().take(banks).enumerate() {
            unsafe { d.write_memory(Memory::Gddr(b), 0x4000000, src)? }
        }
        for trial in 0..12 {
            for j in 0..4 {
                let mode = (trial + j) % 4;
                let label = ["read", "compute", "serial", "overlap"][mode];
                let mut args = [0; TILES];
                for (bank, &tile) in active.iter().enumerate() {
                    args[tile] = (128 << 8 | mode << 4 | bank) as u32;
                    unsafe {
                        d.write_memory(Memory::L1(tile), 0x10000, &[0; 128])?;
                        d.write_memory(Memory::L1(tile), 0x20000, &poison)?;
                    }
                }
                let out = overlap_on(&mut d, tiles, &args)?;
                let stats = d.last_launch();
                let wall = (stats.signal + stats.wait).as_nanos();
                for (b, &t) in active.iter().enumerate() {
                    assert_eq!(out[t][3], 1);
                    let mut counters = [0; 12];
                    unsafe {
                        d.read_memory(Memory::L1(t), 0x20000, &mut data)?;
                        d.read_memory(Memory::L1(t), 0x50000, &mut counters)?;
                    }
                    assert!(&data == if mode == 1 { &poison } else { &source[b] });
                    let word = |i: usize| u32::from_le_bytes(counters.as_chunks::<4>().0[i]);
                    let (period, sfpu, reads) = (word(0), word(1), word(2));
                    let cycles = out[t][0];
                    assert_eq!(reads, if mode == 1 { 0 } else { 128 });
                    assert_eq!(sfpu, if mode == 0 { 0 } else { 128 * 4106 });
                    assert!(period >= cycles && cycles >= sfpu);
                    println!("{banks},{trial},{label},{t},{cycles},{period},{sfpu},{reads},{wall}");
                }
            }
        }
    }
    Ok(())
}
