//! N04. Compare BRISC fan-out, all acknowledgements included.
use tt_bare::{Device, Memory, TILES, dataflow::Mesh};

#[tt_bare::kernel(zba_zbb)]
fn send_rect(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 || arg == 0 {
        return 0;
    }
    let cfg = arg >> 28;
    let set = tt::Mesh::new(arg & 127, (arg >> 7) & 15, (arg >> 11) & 15).unwrap();
    let bytes = ((arg >> 15) & 4095) * 64;
    let n = if cfg & 1 == 0 {
        tt::Noc::Zero
    } else {
        tt::Noc::One
    };
    let axis = if cfg & 2 == 0 {
        tt::Axis::X
    } else {
        tt::Axis::Y
    };
    let include = cfg & 4 != 0;
    let src = tt::Local::new(0x10000, bytes).unwrap();
    let dst = tt::Local::new(0x40000, bytes).unwrap();
    unsafe {
        tt::transfers(tile, |q| {
            let mut s = q.local(src).unwrap();
            for (i, v) in s.words().iter_mut().enumerate() {
                *v = 0xde000000 ^ tile << 16 ^ i as u32;
            }
            let t0: u32;
            core::arch::asm!("rdcycle {}",out(reg)t0);
            if cfg & 8 == 0 {
                q.multicast(n, src, set, dst, include, axis).unwrap();
            } else {
                for i in 0..set.size() {
                    let other = set.at(i).unwrap();
                    if other != tile || include {
                        if i != 0 && i % 12 == 0 {
                            q.barrier()
                        }
                        let _ = q.write(n, src, tt::Peer::new(other, dst).unwrap()).unwrap();
                    }
                }
                q.barrier();
            }
            let t1: u32;
            core::arch::asm!("rdcycle {}",out(reg)t1);
            t1.wrapping_sub(t0)
        })
    }
}

fn main() -> tt_bare::Result<()> {
    let mut d = Device::open()?;
    let _topology = d.topology()?;
    let short = std::env::args().any(|a| a == "--first");
    println!(
        "shape,root,first,rows,cols,bytes,noc,axis,include,method,cycles,recipients,verification"
    );
    let configs = [
        ("pair", 0, Mesh::new(0, 1, 2).unwrap()),
        ("gap", 5, Mesh::new(5, 1, 2).unwrap()),
        ("row", 0, Mesh::row(0).unwrap()),
        ("column", 119, Mesh::column(119).unwrap()),
        ("part", 119, Mesh::new(16, 4, 7).unwrap()),
        ("all", 0, Mesh::ALL),
        ("middle", 53, Mesh::ALL),
    ];
    for (name, root, set) in configs {
        for len in [64usize, 16384, 16448, 32704, 131072] {
            let empty = vec![0x5a; len + 128];
            let mut read = empty.clone();
            for flags in 0..16u32 {
                if flags >= 8 && flags & 2 != 0 {
                    continue;
                }
                let mut args = [0; TILES];
                args[root] = set.first()
                    | set.rows() << 7
                    | set.cols() << 11
                    | (len as u32 / 64) << 15
                    | flags << 28;
                for t in 0..TILES {
                    unsafe { d.write_memory(Memory::L1(t), 0x40000 - 64, &empty)? };
                }
                let result = send_rect(&mut d, &args)?;
                let mut count = 0;
                for t in 0..TILES {
                    unsafe { d.read_memory(Memory::L1(t), 0x40000 - 64, &mut read)? };
                    let receive = set.rank(t as u32).is_ok() && (t != root || flags & 4 != 0);
                    count += receive as usize;
                    for (i, w) in read.as_chunks::<4>().0.iter().enumerate() {
                        let want = if receive && (16..len / 4 + 16).contains(&i) {
                            0xde000000u32 ^ (root as u32) << 16 ^ (i as u32 - 16)
                        } else {
                            0x5a5a5a5a
                        };
                        assert_eq!(
                            u32::from_le_bytes(*w),
                            want,
                            "{name} {flags} tile={t} word={i}"
                        );
                    }
                }
                println!(
                    "{name},{root},{},{},{},{len},{},{},{},{},{},{count},pass",
                    set.first(),
                    set.rows(),
                    set.cols(),
                    flags & 1,
                    if flags & 2 != 0 { "Y" } else { "X" },
                    flags & 4 != 0,
                    if flags & 8 != 0 {
                        "unicast"
                    } else {
                        "multicast"
                    },
                    result[root][0]
                );
                if short {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}
