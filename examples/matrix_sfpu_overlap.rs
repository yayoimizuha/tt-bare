//! Exclusive P150a. Overwrites 64–70 MiB in each bank.
//! CSV on stdout. Each group selects another set of L1 ports.
use tt_bare::{Device, Memory, Result, TILES, Tiles, matrix::Tile};
#[tt_bare::kernel(zba_zbb)]
fn stream(id: u32, hart: u32, job: u32) -> u32 {
    use tt::{matrix::*, perf::*};
    let group = job >> 8;
    let mode = [
        StreamMode::Copy,
        StreamMode::Matrix,
        StreamMode::Negate,
        StreamMode::Serial,
        StreamMode::Overlap,
        StreamMode::Resident,
    ][(job & 255) as usize];
    let local = |a, n| tt::Local::new(a, n).unwrap();
    let sem = |a| unsafe { tt::Semaphore::new(local(a, 64)).unwrap() };
    let gate = tt::Barrier::new(sem(0x10000), sem(0x10040), 5).unwrap();
    let make = |count| {
        let bytes = count * 16384;
        let t = Tile::new(
            Format::Bf16,
            Fidelity::HiFi4,
            128,
            Left::new(local(0x20000, bytes)),
            Right::new(local(0x40000, bytes)),
            Output::new(local(0x60000, bytes)),
        )
        .unwrap();
        let r = |j: u32| {
            tt::Dram::via(
                id % 8,
                (id / 8) % 3,
                0x4000000 + (id / 8 * 3 + j) * 131072,
                bytes,
            )
            .unwrap()
        };
        NegStream::new(t, local(0x10100, 256), [r(0), r(1), r(2)], count).unwrap()
    };
    #[inline(never)]
    fn execute<const H: u32>(plan: NegStream, id: u32, gate: tt::Barrier, mode: StreamMode) -> u32 {
        unsafe { plan.run(id, H, gate, mode) }
    }
    let run = |p, m| match hart {
        0 => execute::<0>(p, id, gate, m),
        1 => execute::<1>(p, id, gate, m),
        2 => execute::<2>(p, id, gate, m),
        3 => execute::<3>(p, id, gate, m),
        _ => execute::<4>(p, id, gate, m),
    };
    if mode == StreamMode::Negate {
        run(make(2), StreamMode::Matrix);
    }
    let plan = make(8);
    gate.wait();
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
    let dt = run(plan, mode);
    if let Some(active) = active {
        let [f, u, p, t, l] = active.map(Active::stop);
        let Some((fc, [matrix, sfpu, math])) =
            f.read_many([Event::MATRIX, Event::SFPU, Event::MATH])
        else {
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
        let Some((tc, [issue, stall, issue2, stall2])) = t.read_many([
            Event::issued(1).unwrap(),
            Event::stalled(1).unwrap(),
            Event::issued(2).unwrap(),
            Event::stalled(2).unwrap(),
        ]) else {
            return 0;
        };
        let write = |i: usize, v: u32| unsafe { (0x11000 as *mut u32).add(i).write_volatile(v) };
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
        write(28, math);
        write(29, issue2);
        write(30, stall2);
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
const SIZE: usize = 131072;
fn inputs(id: usize) -> [Vec<u8>; 4] {
    let mut left = vec![0; SIZE];
    let mut right = left.clone();
    let mut product = left.clone();
    let mut neg = left.clone();
    // Consecutive products use different data. On reuse of either DST
    // half the sign reverses so the SFPU-only recurrence sees the same
    // inputs as each fresh matrix product. All dot sums are exact in FP32.
    for i in 0..8 {
        let a = |r: usize, k: usize| {
            ((r * 7 + k * 3 + id + i % 2) % 5 + 1) as i32 * if i % 4 >= 2 { -1 } else { 1 }
        };
        let b = |k: usize, c: usize| {
            ((k * 5 + c * 3 + i % 2) % 7 + 1) as i32 * if c.is_multiple_of(2) { 1 } else { -1 }
        };
        for r in 0..64 {
            for k in 0..128 {
                let l = i * 16384 + 2 * (k / 16 * 1024 + r * 16 + k % 16);
                let h = i * 16384 + 2 * (k / 16 * 1024 + r / 16 * 256 + k % 16 * 16 + r % 16);
                left[l..l + 2].copy_from_slice(&(a(r, k) as f32).to_le_bytes()[2..]);
                right[h..h + 2].copy_from_slice(&(b(k, r) as f32).to_le_bytes()[2..]);
            }
            for c in 0..64 {
                let sum = (0..128).map(|k| a(r, k) * b(k, c)).sum::<i32>() as f32;
                let o = i * 16384 + 4 * Tile::output_index(r as u32, c as u32);
                product[o..o + 4].copy_from_slice(&sum.to_le_bytes());
                neg[o..o + 4].copy_from_slice(&(-sum).to_le_bytes());
            }
        }
    }
    [left, right, product, neg]
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let quick = std::env::args().any(|a| a == "--quick");
    let poison = vec![0xff; SIZE];
    let mut buf = poison.clone();
    println!(
        "tiles,group,mode,tile,cycles,reader,writer,host_active_ns,fpu_cycles,matrix,sfpu,unpack_cycles,u0,u1,pack_cycles,pack,thread_cycles,issued,stalled,l1_cycles,math,issued2,stalled2,requests,grants,mhz,watts,asic_c,limit_id,decision"
    );
    for num in [1, TILES] {
        if quick && num > 1 {
            break;
        }
        let tiles = Tiles::new(0..num)?;
        let data: Vec<_> = (0..num).map(inputs).collect();
        let addr = |i: usize, j: usize| 0x4000000 + (i / 8 * 3 + j) * SIZE;
        for (i, x) in data.iter().enumerate() {
            for (j, v) in x[..2].iter().enumerate() {
                unsafe { d.write_memory(Memory::Gddr(i % 8), addr(i, j), v)? }
            }
        }
        for group in 0..if quick { 1 } else { 6 } {
            for step in 0..6 {
                let mode = (step + group) % 6;
                let label = ["copy", "matrix", "sfpu", "serial", "overlap", "resident"][mode];
                eprintln!("{num} {group} {label}");
                let dma = matches!(mode, 0 | 3 | 4);
                for (i, x) in data.iter().enumerate() {
                    unsafe {
                        let l = Memory::L1(i);
                        d.write_memory(l, 0x10000, &[0; 512])?;
                        d.write_memory(l, 0x11000, &[255; 128])?;
                        for (j, v) in x[..2].iter().enumerate() {
                            d.write_memory(l, 0x20000 + j * SIZE, if dma { &poison } else { v })?
                        }
                        d.write_memory(l, 0x60000, &poison)?;
                        if dma {
                            d.write_memory(Memory::Gddr(i % 8), addr(i, 2), &poison)?
                        }
                    }
                }
                let out = stream_on(&mut d, tiles, &[(group * 256 + mode) as u32; TILES])?;
                let stats = d.last_launch();
                let wall = (stats.signal + stats.wait).as_nanos();
                let t = d.telemetry()?;
                for (i, x) in data.iter().enumerate() {
                    let l = Memory::L1(i);
                    let mut raw = [0; 128];
                    unsafe {
                        d.read_memory(l, 0x11000, &mut raw)?;
                    }
                    let w: [u32; 32] =
                        std::array::from_fn(|k| u32::from_le_bytes(raw.as_chunks::<4>().0[k]));
                    let mut req = 0u64;
                    let mut grant = 0u64;
                    for j in 0..if group == 5 { 2 } else { 8 } {
                        req += w[12 + 2 * j] as u64;
                        grant += w[13 + 2 * j] as u64;
                        assert!(w[13 + 2 * j] <= w[12 + 2 * j] && w[12 + 2 * j] <= w[11]);
                    }
                    let cycles = out[i][3];
                    print!(
                        "{num},{group},{label},{i},{cycles},{},{},{wall}",
                        out[i][0], out[i][1]
                    );
                    for v in &w[..12] {
                        print!(",{v}")
                    }
                    println!(
                        ",{},{},{},{req},{grant},{},{},{},{},{:?}",
                        w[28],
                        w[29],
                        w[30],
                        t.ai_mhz,
                        t.input_w,
                        t.asic_c,
                        t.clock_limit_id,
                        t.clock_decision()
                    );
                    assert!(out[i].iter().all(|&v| v > 0));
                    assert_eq!(w[1], if mode == 0 || mode == 2 { 0 } else { 8192 });
                    assert_eq!(w[2], if mode >= 2 { 3073 } else { 0 });
                    assert!((w[1].max(w[2])..=w[1] + w[2]).contains(&w[28]));
                    assert_eq!(w[7] > 0, mode != 0);
                    assert_eq!(w[4] > 0 && w[5] > 0, w[1] > 0);
                    for (j, v) in x[..2].iter().enumerate() {
                        unsafe { d.read_memory(l, 0x20000 + j * SIZE, &mut buf)? }
                        assert!(buf == *v, "input {i} {j}");
                    }
                    unsafe {
                        if dma {
                            d.read_memory(Memory::Gddr(i % 8), addr(i, 2), &mut buf)?
                        } else {
                            d.read_memory(l, 0x60000, &mut buf)?
                        }
                    }
                    let expected = &x[match mode {
                        0 => 0,
                        1 => 2,
                        _ => 3,
                    }];
                    if let Some(k) = buf.iter().zip(expected).position(|(a, b)| a != b) {
                        let p = k & !3;
                        panic!(
                            "{label} tile {i} byte {k} {:?} expected {:?}",
                            &buf[p..p + 4],
                            &expected[p..p + 4]
                        )
                    }
                }
            }
        }
    }
    Ok(())
}
