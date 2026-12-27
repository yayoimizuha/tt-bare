//! N04. Dissemination barriers, in-place broadcasts, gathers and exact
//! wrapping u32 reductions. Validate every defined word on the host.
use tt_bare::{
    Device, Memory, TILES, Tiles,
    dataflow::{GROUP_BYTES, Mesh},
};

#[tt_bare::kernel(zba_zbb)]
fn exchange(tile: u32, h: u32, arg: u32) -> u32 {
    if h != 4 {
        return 0;
    }
    use tt::{Axis::*, Broadcast as B, Combine as C, Gather as G, Group, Local, Mesh, Noc};
    let mesh = match arg & 7 {
        0 => Mesh::new(0, 1, 1).unwrap(),
        1 => Mesh::new(5, 1, 2).unwrap(),
        2 => Mesh::new(16, 3, 6).unwrap(),
        3 => Mesh::row(tile).unwrap(),
        4 => Mesh::column(tile).unwrap(),
        _ => Mesh::ALL,
    };
    let n = if arg & 128 == 0 { Noc::Zero } else { Noc::One };
    let method = (arg >> 3) & 15;
    let root = ((arg >> 20) & 127) % mesh.size();
    let bytes = ((arg >> 8) & 4095) * 64;
    let len = if method < 4 {
        bytes
    } else {
        bytes * mesh.size()
    };
    let ctrl = Local::new(0x10000, tt::GROUP_BYTES).unwrap();
    let data = Local::new(0x20000, len).unwrap();
    let inbox = Local::new(0xd0000, len).unwrap();
    let op = match (arg >> 27) & 7 {
        0 => C::WrappingAdd,
        1 => C::Xor,
        2 => C::And,
        3 => C::Or,
        4 => C::Max,
        _ => C::Min,
    };
    let tick = || {
        let c: u32;
        unsafe { core::arch::asm!("rdcycle {}",out(reg)c) }
        c
    };
    unsafe {
        tt::transfers(tile, |q| {
            let mut g = Group::new(tile, mesh, ctrl).unwrap();
            let mut view = q.local(data).unwrap();
            let v = view.words();
            for (j, w) in v.iter_mut().enumerate() {
                let idx = j as u32;
                *w = 0xfedcba98u32.wrapping_mul(tile + 1)
                    ^ idx.wrapping_mul(0x12345)
                    ^ (arg & 0x07ff_ff07);
            }
            for b in [data, inbox] {
                for a in [b.offset() - 64, b.offset() + len] {
                    q.local(Local::new(a, 64).unwrap())
                        .unwrap()
                        .words()
                        .fill(0xcab005e5)
                }
            }
            // Also exercise skew before data publication.
            if tile % 13 == 0 {
                for i in 0..200 {
                    core::hint::black_box(i);
                }
            }
            g.barrier(q, n).unwrap();
            let begin = tick();
            let gather = match method {
                8 => G::Pairwise,
                9 => G::Ring,
                _ => G::Multicast(X),
            };
            match method {
                0..=3 => g.broadcast(
                    q,
                    n,
                    root,
                    data,
                    match method {
                        0 => B::Multicast(X),
                        1 => B::Multicast(Y),
                        2 => B::Unicast,
                        _ => B::Ring,
                    },
                ),
                4..=6 => g.all_gather(
                    q,
                    n,
                    data,
                    match method {
                        4 => G::Pairwise,
                        5 => G::Ring,
                        _ => G::Multicast(X),
                    },
                ),
                7 if arg >> 31 != 0 => g.reduce_scatter(q, n, data, inbox, op.vector()),
                7 => g.reduce_scatter(q, n, data, inbox, op),
                _ if arg >> 31 != 0 => g.all_reduce(q, n, data, inbox, op.vector(), gather),
                _ => g.all_reduce(q, n, data, inbox, op, gather),
            }
            .unwrap();
            let cycles = tick().wrapping_sub(begin);
            for b in [data, inbox] {
                for a in [b.offset() - 64, b.offset() + len] {
                    if !q
                        .local(Local::new(a, 64).unwrap())
                        .unwrap()
                        .words()
                        .iter()
                        .all(|&x| x == 0xcab005e5)
                    {
                        return u32::MAX;
                    }
                }
            }
            cycles
        })
    }
}

fn main() -> tt_bare::Result<()> {
    let mut card = Device::open()?;
    card.topology()?;
    let args: Vec<_> = std::env::args().collect();
    let quick = args.iter().any(|v| v == "--quick");
    let first = args.iter().any(|v| v == "--first");
    let vector = args.iter().any(|a| a == "--vector");
    let reduce = args.iter().any(|a| a == "--reduce");
    let reps = if quick || first { 1 } else { 6 };
    let labels = [
        "mcast_x",
        "mcast_y",
        "unicast",
        "broadcast_ring",
        "gather_pair",
        "gather_ring",
        "gather_mcast",
        "reduce_scatter",
        "reduce_pair",
        "reduce_ring",
        "reduce_mcast",
    ];
    println!(
        "shape,groups,peers,noc,algorithm,shard_bytes,rep,root,operation,tile,cycles,verification"
    );
    for (shape, label) in ["single", "pair", "part", "rows", "columns", "grid"]
        .into_iter()
        .enumerate()
    {
        if first && shape != 1 {
            continue;
        }
        let mesh = |tile: u32| match shape {
            0 => Mesh::new(0, 1, 1).unwrap(),
            1 => Mesh::new(5, 1, 2).unwrap(),
            2 => Mesh::new(16, 3, 6).unwrap(),
            3 => Mesh::row(tile).unwrap(),
            4 => Mesh::column(tile).unwrap(),
            _ => Mesh::ALL,
        };
        let group = mesh(0);
        let p = group.size();
        let all = if shape < 3 {
            Tiles::new((0..p).map(|r| group.at(r).unwrap() as usize))?
        } else {
            Tiles::ALL
        };
        let groups = all.indices().count() / (p as usize);
        let mut buf = Vec::new();
        for (mode, algorithm) in labels.iter().enumerate() {
            if reduce && mode < 7 {
                continue;
            }
            for bytes in if quick || first || shape < 3 {
                vec![64u32]
            } else if mode < 4 {
                vec![64, 16384, 131072]
            } else {
                vec![64, 1024, 4096]
            } {
                for rep in 0..if shape < 3 { 1 } else { reps } {
                    for noc in 0..=1u32 {
                        let root = if noc == 0 { 0 } else { p - 1 };
                        let op = if mode < 7 { 0 } else { rep % 6 };
                        let arg = ((vector as u32) << 31)
                            | shape as u32
                            | (mode as u32) << 3
                            | noc << 7
                            | (bytes / 64) << 8
                            | root << 20
                            | op << 27;
                        let len = if mode < 4 { bytes } else { bytes * p };
                        buf.resize(len as usize, 0u8);
                        for tile in all.indices() {
                            unsafe {
                                card.write_memory(
                                    Memory::L1(tile),
                                    0x10000,
                                    &[0; GROUP_BYTES as usize],
                                )?
                            }
                        }
                        let times = exchange_on(&mut card, all, &[arg; TILES])?;
                        let mut expect = vec![0; len as usize / 4];
                        let mut cached = None;
                        for tile in all.indices() {
                            assert!(times[tile][4] != 0 && times[tile][4] != u32::MAX);
                            let set = mesh(tile as u32);
                            let rank = set.rank(tile as u32).unwrap();
                            if cached != Some(set) {
                                for (j, v) in expect.iter_mut().enumerate() {
                                    let word = |r| {
                                        0xfedcba98u32.wrapping_mul(set.at(r).unwrap() + 1)
                                            ^ (j as u32).wrapping_mul(0x12345)
                                            ^ (arg & 0x07ff_ff07)
                                    };
                                    *v = if mode < 4 {
                                        word(root)
                                    } else if mode < 7 {
                                        word(j as u32 * 4 / bytes)
                                    } else {
                                        (0..p)
                                            .map(word)
                                            .reduce(|a, b| match op {
                                                0 => a.wrapping_add(b),
                                                1 => a ^ b,
                                                2 => a & b,
                                                3 => a | b,
                                                4 => a.max(b),
                                                _ => a.min(b),
                                            })
                                            .unwrap()
                                    };
                                }
                                cached = Some(set);
                            }
                            let (offset, size) = if mode == 7 {
                                (rank * bytes, bytes)
                            } else {
                                (0, len)
                            };
                            let data = &mut buf[..size as usize];
                            unsafe {
                                card.read_memory(Memory::L1(tile), 0x20000 + offset as usize, data)?
                            }
                            for (j, x) in data.as_chunks::<4>().0.iter().enumerate() {
                                let actual = u32::from_le_bytes(*x);
                                assert_eq!(
                                    actual,
                                    expect[offset as usize / 4 + j],
                                    "{label} {algorithm} {noc} tile={tile} word={j}"
                                );
                            }
                            println!(
                                "{label},{groups},{p},{noc},{algorithm},{bytes},{rep},{root},{op},{tile},{},pass",
                                times[tile][4]
                            );
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
