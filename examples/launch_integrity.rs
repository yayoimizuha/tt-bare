//! D01. Change inputs, worker sets and images. Read the guard word of
//! every unselected tile too. Overwrites L1 at 0x18000..0x18004.
use std::time::{Duration, Instant};
use tt_bare::{CompletionMode, Device, LaunchPacing, Memory, Result, TILES, Tiles};

#[tt_bare::kernel]
fn mark(tile: u32, hart: u32, x: u32) -> u32 {
    let v = x ^ (hart + 1).wrapping_mul(0x7feb352d) ^ tile;
    if hart == 0 {
        unsafe {
            (0x18000 as *mut u32).write_volatile(v);
            core::arch::asm!("fence rw,rw");
        }
    }
    v
}

#[tt_bare::kernel]
fn stateful(_tile: u32, hart: u32, x: u32) -> u32 {
    static mut VALUE: u32 = 0xa503f3e4;
    if hart != 0 {
        return 0;
    }
    unsafe {
        let ptr = &raw mut VALUE;
        let v = ptr.read_volatile();
        ptr.write_volatile(x);
        v
    }
}

#[tt_bare::kernel]
fn bad(_tile: u32, hart: u32, x: u32) -> u32 {
    if hart == x {
        panic!()
    }
    0
}

fn main() -> Result<()> {
    let mut d = Device::open()?;
    let mut expected = [0x483bce79u32; TILES];
    for (i, v) in expected.iter().enumerate() {
        unsafe {
            d.write_memory(Memory::L1(i), 0x18000, &v.to_le_bytes())?;
        }
    }
    let mut cases = Vec::new();
    for hole in 0..TILES {
        cases.push(Tiles::new((0..TILES).filter(|&i| i != hole))?);
    }
    for n in 1..=TILES {
        cases.push(Tiles::new((0..n).map(|i| (i * 47 + n * 13) % TILES))?);
    }
    for i in 0..60 {
        cases.push(Tiles::new(
            (0..TILES).filter(|&t| t % 7 != i % 7 && t / 12 != i % 10),
        )?);
    }
    println!("case,mode,tiles,rectangles,trials,setup_ns,repeat_ns,code");
    let mut runs = 0u32;
    for (id, tiles) in cases.into_iter().enumerate() {
        let n = tiles.indices().count();
        let mut active = [false; TILES];
        for i in tiles.indices() {
            active[i] = true;
        }
        let mode = if id % 23 == 17 {
            CompletionMode::Mailbox
        } else {
            CompletionMode::Auto
        };
        d.set_completion_mode(mode)?;
        if id % 5 == 0 {
            d.set_launch_pacing(Some(LaunchPacing::new(7, Duration::from_nanos(200))?));
        } else {
            d.set_launch_pacing(None);
        }
        let trials = if id % 23 == 17 { 3 } else { 19 };
        let mut times = Vec::new();
        let before = d.traffic();
        for t in 0..trials {
            runs += 1;
            let input = core::array::from_fn(|i| match t {
                0 => 0,
                1 => u32::MAX,
                _ => runs.wrapping_mul(0x9e3779b9).rotate_left(i as u32) ^ (i as u32),
            });
            let start = Instant::now();
            let out = mark_on(&mut d, tiles, &input)?;
            times.push(start.elapsed().as_nanos());
            for i in 0..TILES {
                let values = if active[i] {
                    core::array::from_fn(|h| {
                        input[i] ^ (h as u32 + 1).wrapping_mul(0x7feb352d) ^ (i as u32)
                    })
                } else {
                    [0; 5]
                };
                assert_eq!(out[i], values, "trial {t} tile {i}");
                if active[i] {
                    expected[i] = values[0];
                }
            }
        }
        let after = d.traffic();
        let sent = after.code - before.code - (after.probe_code - before.probe_code);
        let groups = d.launch_bulk_rectangles();
        if let Some(used) = d.launch_broadcast() {
            assert!(used.indices().all(|i| active[i]));
            if groups > 0 {
                assert_eq!(used, tiles);
            }
            if used != tiles {
                assert_eq!(groups, 0);
            }
        }
        let copies = if groups == 0 { n } else { groups };
        assert_eq!(sent, (mark_image().bytes().len() - 16) * copies);
        for (i, v) in expected.iter().enumerate() {
            let mut got = [0; 4];
            unsafe {
                d.read_memory(Memory::L1(i), 0x18000, &mut got)?;
            }
            assert_eq!(
                got,
                v.to_le_bytes(),
                "unselected tile or lost write, {id} tile {i}"
            );
        }
        d.verify_idle(Tiles::ALL)?;
        times[1..].sort_unstable();
        println!(
            "{id},{mode:?},{n},{},{trials},{},{},{sent}",
            d.launch_rectangles(),
            times[0],
            times[1 + trials / 2]
        );
    }
    for mode in [CompletionMode::Dma, CompletionMode::Mailbox] {
        d.set_completion_mode(mode)?;
        for block in 0..3 {
            let before = d.traffic();
            let out = stateful_on(&mut d, Tiles::new([0, 15, 91, 119])?, &[block + 1; TILES])?;
            for i in [0, 15, 91, 119] {
                assert_eq!(out[i], [0xa503f3e4, 0, 0, 0, 0]);
            }
            assert_eq!(d.dma_completion(), mode == CompletionMode::Dma);
            assert!(
                d.traffic().code > before.code,
                "writable section was reused"
            );
        }
    }
    d.verify_idle(Tiles::ALL)?;
    drop(d);
    // A faulting hart does not commit. Never accept the preceding ticket.
    for h in 0..5 {
        let mut d = Device::open()?;
        d.set_completion_mode(CompletionMode::Dma)?;
        let set = Tiles::new(0..12)?;
        let mut inp = [5; TILES];
        assert_eq!(bad_on(&mut d, set, &inp)?, [[0; 5]; TILES]);
        inp[3] = h;
        let err = bad_on(&mut d, set, &inp).unwrap_err();
        assert!(err.to_string().contains("kernel fault"), "{err}");
        assert!(bad_on(&mut d, set, &[5; TILES]).is_err());
        eprintln!("hart {h} fault detected, subsequent call rejected");
    }
    Device::open()?.verify_idle(Tiles::ALL)?;
    eprintln!("{runs} checked, 6 mutable image resets, 5 fault cases");
    Ok(())
}
