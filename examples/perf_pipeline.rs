//! Five Blackhole banks across one three-TRISC pipeline. L1 selects one
//! group per launch. Count on TRISC1, with no host MMIO inside the window.
use tt_bare::{Device, Memory, Result, TILES, Tiles};
#[tt_bare::kernel(zba_zbb)]
fn pipeline(_: u32, hart: u32, job: u32) -> u32 {
    if hart < 2 {
        return 0;
    }
    use tt::{matrix::*, perf::*};
    let count = job >> 8;
    let group = job & 255;
    let local = |a, n| tt::Local::new(a, n).unwrap();
    let sem = |a| unsafe { tt::Semaphore::new(local(a, 64)).unwrap() };
    let gate = tt::Barrier::new(sem(0x10000), sem(0x10040), 3).unwrap();
    let layout = Tile::new(
        Format::Bf16,
        Fidelity::LoFi,
        128,
        Left::new(local(0x20000, 0x20000)),
        Right::new(local(0x40000, 0x20000)),
        Output::new(local(0x60000, 0x4000)),
    )
    .unwrap();
    let banks = [
        Bank::FPU,
        Bank::UNPACK,
        Bank::PACK,
        Bank::THREAD,
        Bank::l1(group).unwrap(),
    ];
    let active = if hart == 3 {
        Some(banks.map(|b| unsafe { b.start() }))
    } else {
        None
    };
    gate.wait();
    let dt = unsafe { layout.pipeline(hart, gate, count) };
    if let Some(active) = active {
        let [f, u, p, t, l] = active.map(Active::stop);
        let Some((fc, [matrix, sfpu])) = f.read_many([Event::MATRIX, Event::SFPU]) else {
            return 0;
        };
        let Some((uc, [u0, u1])) = u.read_many([
            Bank::UNPACK.event(7).unwrap(),
            Bank::UNPACK.event(8).unwrap(),
        ]) else {
            return 0;
        };
        let Some(pack) = p.read(Event::PACK_BUSY) else {
            return 0;
        };
        let Some((tc, [issue, stall])) =
            t.read_many([Event::issued(1).unwrap(), Event::stalled(1).unwrap()])
        else {
            return 0;
        };
        let write = |i: usize, v: u32| unsafe { (0x70000 as *mut u32).add(i).write_volatile(v) };
        for (i, v) in [
            fc,
            matrix,
            sfpu,
            uc,
            u0,
            u1,
            pack.cycles,
            pack.count,
            tc,
            issue,
            stall,
        ]
        .into_iter()
        .enumerate()
        {
            write(i, v)
        }
        for i in 0..if group == 5 { 2 } else { 8 } {
            let port = group * 8 + i;
            let Some((lc, [req, grant])) = l.read_many([
                Event::l1(port, false).unwrap(),
                Event::l1(port, true).unwrap(),
            ]) else {
                return 0;
            };
            write(11, lc);
            write(12 + 2 * i as usize, req);
            write(13 + 2 * i as usize, grant);
        }
    }
    dt
}
fn main() -> Result<()> {
    let quick = std::env::args().any(|x| x == "--quick");
    let mut dev = Device::open()?;
    let tiles = if quick {
        Tiles::new([0])?
    } else {
        Tiles::new([0, 11, 52, 67, 108, 119])?
    };
    let one = [0x80u8, 0x3f].repeat(8192);
    for i in tiles.indices() {
        unsafe {
            dev.write_memory(Memory::L1(i), 0x20000, &one)?;
            dev.write_memory(Memory::L1(i), 0x40000, &one)?;
        }
    }
    println!(
        "trial,tile,products,port,unpack_loop,matrix_loop,pack_loop,fpu_cycles,matrix,sfpu,unpack_cycles,u0,u1,pack_cycles,packer,thread_cycles,issued,stalled,l1_cycles,requests,grants"
    );
    for trial in 0..if quick { 1 } else { 5 } {
        for count in [8, 128] {
            for group in 0..6 {
                for i in tiles.indices() {
                    unsafe {
                        dev.write_memory(Memory::L1(i), 0x10000, &[0; 128])?;
                        dev.write_memory(Memory::L1(i), 0x60000, &[0; 16384])?;
                        dev.write_memory(Memory::L1(i), 0x70000, &[0xff; 112])?;
                    }
                }
                let out = pipeline_on(&mut dev, tiles, &[count << 8 | group; TILES])?;
                for i in tiles.indices() {
                    let [_, _, a, b, c] = out[i];
                    assert!(a > 0 && b > 0 && c > 0, "{i} {group} {:?}", out[i]);
                    let mut value = [0; 16384];
                    let mut raw = [0; 112];
                    unsafe {
                        dev.read_memory(Memory::L1(i), 0x60000, &mut value)?;
                        dev.read_memory(Memory::L1(i), 0x70000, &mut raw)?;
                    }
                    assert!(
                        value
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .all(|v| *v == 128f32.to_le_bytes())
                    );
                    let d: Vec<_> = raw
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .copied()
                        .map(u32::from_le_bytes)
                        .collect();
                    for j in 0..if group == 5 { 2 } else { 8 } {
                        let port = group * 8 + j;
                        let req = d[12 + 2 * j as usize];
                        let grant = d[13 + 2 * j as usize];
                        print!("{trial},{i},{count},{port},{a},{b},{c}");
                        for v in &d[..12] {
                            print!(",{v}")
                        }
                        println!(",{req},{grant}");
                        assert!(grant <= req && req <= d[11]);
                    }
                    assert!(
                        d[1] == count * 256
                            && d[1] <= d[0]
                            && d[2] == 0
                            && d[4] + d[5] > 0
                            && d[7] > 0
                            && d[9] > 0
                    );
                }
            }
        }
    }
    Ok(())
}
