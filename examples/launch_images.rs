//! D01. Alternate immutable kernels, verify all five results and read
//! back complete images in both modified and untouched worker L1s.
use std::time::Instant;
use tt_bare::{CompletionMode, Device, Memory, Result, TILES, Tiles};

#[tt_bare::kernel]
fn add(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_add(5 * tile + hart + 1)
}
#[tt_bare::kernel]
fn sub(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_sub(5 * tile + hart + 1)
}
#[tt_bare::kernel]
fn product(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_mul(7 * tile + hart + 3)
}
#[tt_bare::kernel]
fn fold(tile: u32, hart: u32, mut x: u32) -> u32 {
    for i in 0..(5 + hart) {
        x = x
            .rotate_left(tile + i)
            .wrapping_add(i)
            .wrapping_mul(123456789);
    }
    x
}
#[tt_bare::kernel]
fn bits(tile: u32, hart: u32, x: u32) -> u32 {
    (x ^ (0xfca6_5395u32.rotate_right(7 * tile + hart))).count_ones()
}

fn expected(which: usize, tile: u32, hart: u32, x: u32) -> u32 {
    match which {
        0 => x.wrapping_add(5 * tile + hart + 1),
        1 => x.wrapping_sub(5 * tile + hart + 1),
        2 => x.wrapping_mul(7 * tile + hart + 3),
        3 => (0..5 + hart).fold(x, |v, i| {
            v.rotate_left(tile + i)
                .wrapping_add(i)
                .wrapping_mul(123456789)
        }),
        4 => (x ^ (0xfca6_5395u32.rotate_right(7 * tile + hart))).count_ones(),
        _ => unreachable!(),
    }
}
fn main() -> Result<()> {
    let flag = |s: &str| std::env::args().any(|v| v == s);
    let rounds = std::env::args()
        .find_map(|v| {
            v.strip_prefix("--rounds=")
                .map(|n| n.parse::<usize>().unwrap())
        })
        .unwrap_or(7);
    assert!((1..=1000).contains(&rounds));
    let kernels = [
        add_image(),
        sub_image(),
        product_image(),
        fold_image(),
        bits_image(),
    ];
    let mut buf = vec![0; kernels.iter().map(|k| k.bytes().len()).max().unwrap()];
    let scattered = Tiles::new((0..43).map(|i| (43 * i + 9) % TILES))?;
    let cases = [
        Tiles::ALL,
        scattered,
        Tiles::new(0..4)?,
        Tiles::new(19..82)?,
        Tiles::new((0..TILES).filter(|&i| i != 53))?,
    ];
    let mut d = Device::open()?;
    if flag("--mailbox") {
        d.set_completion_mode(CompletionMode::Mailbox)?;
    }
    if flag("--reload") {
        d.set_kernel_reuse(false);
    }
    if flag("--shared") {
        d.set_control_window_limit(0)?;
        d.set_launch_window_limit(0)?;
    }
    let verify_all = flag("--verify");
    let mut owner = [0usize; TILES];
    let mut checked = 0;
    std::println!(
        "layout,round,step,previous_call,program,bytes,workers,host_ns,code,code_ns,setup_ns,active_ns,verified"
    );
    for layout in 0..=cases.len() {
        let mut prior = 0;
        for round in 0..rounds {
            for (step, &which) in [0, 1, 0, 2, 3, 4, 1, 2, 4, 3, 0].iter().enumerate() {
                let tiles = if layout < cases.len() {
                    cases[layout]
                } else {
                    cases[[0, 1, 2, 0, 3, 4, 1, 0, 2, 4, 0][step]]
                };
                let seed = ((round * 13 + step) as u32).wrapping_mul(0x91ba4083);
                let input = std::array::from_fn(|i| seed.rotate_left(i as u32) ^ (i as u32));
                let before = d.traffic();
                let now = Instant::now();
                let result = unsafe { d.run_generated(tiles, kernels[which], &input)? };
                let elapsed = now.elapsed();
                let s = d.last_launch();
                let traffic = d.traffic().code - before.code;
                let mut active = [false; TILES];
                for i in tiles.indices() {
                    owner[i] = which;
                    active[i] = true;
                }
                let verify = round == 0 || verify_all;
                for (i, out) in result.iter().enumerate() {
                    let want = if active[i] {
                        std::array::from_fn(|h| expected(which, i as u32, h as u32, input[i]))
                    } else {
                        [0; 5]
                    };
                    assert_eq!(*out, want, "result layout {layout} step {step} worker {i}");
                    if verify {
                        let bytes = kernels[owner[i]].bytes();
                        for r in [0..16, 32..bytes.len()] {
                            unsafe {
                                d.read_memory(Memory::L1(i), r.start, &mut buf[r.clone()])?;
                            }
                            assert!(
                                buf[r.clone()] == bytes[r],
                                "code layout {layout} step {step} worker {i}"
                            );
                        }
                        checked += 1;
                    }
                }
                std::println!(
                    "{layout},{round},{step},{prior},{which},{},{},{},{traffic},{},{},{},{}",
                    kernels[which].bytes().len(),
                    tiles.indices().count(),
                    elapsed.as_nanos(),
                    s.code.as_nanos(),
                    s.setup.as_nanos(),
                    (s.signal + s.wait).as_nanos(),
                    u32::from(verify)
                );
                prior = which;
            }
        }
        d.verify_idle(Tiles::ALL)?;
    }
    eprintln!(
        "{} calls, {checked} L1 images checked (excluding ARC scratch)",
        rounds * 66
    );
    Ok(())
}
