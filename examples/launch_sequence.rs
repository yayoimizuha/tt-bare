//! D01. Switch workers on every call, with and without a kernel change.
//! All five outputs depend on the current launch. Overwrites one word at
//! 0x18000 for an explicit raw L1 invalidation between sequences.
use std::time::Instant;
use tt_bare::{CompletionMode, Device, Memory, Result, TILES, Tiles};

#[tt_bare::kernel]
fn left(tile: u32, hart: u32, x: u32) -> u32 {
    x.rotate_left(tile) ^ hart
}
#[tt_bare::kernel]
fn right(tile: u32, hart: u32, x: u32) -> u32 {
    x.rotate_right(tile) ^ hart
}
fn main() -> Result<()> {
    let flag = |key: &str| std::env::args().any(|s| s == key);
    let trials = std::env::args()
        .find_map(|s| {
            s.strip_prefix("--trials=")
                .map(|x| x.parse::<usize>().unwrap())
        })
        .unwrap_or(129);
    assert!((1..=10000).contains(&trials));
    let mut d = Device::open()?;
    if flag("--shared") {
        d.set_launch_window_limit(0)?;
        d.set_control_window_limit(0)?;
    }
    if flag("--few") {
        d.set_launch_window_limit(3)?;
        d.set_control_window_limit(2)?;
    }
    if flag("--reload") {
        d.set_kernel_reuse(false);
    }
    if flag("--unicast") {
        d.set_launch_broadcast(false)?;
    }
    let policy = if flag("--mailbox") {
        CompletionMode::Mailbox
    } else if flag("--dma") {
        CompletionMode::Dma
    } else {
        CompletionMode::Auto
    };
    println!(
        "case,step,trial,n,rectangles,wc,uc,dma,host_ns,setup_ns,routing_ns,active_ns,code,arguments,status"
    );
    let prefix = |n| Tiles::new(0..n).unwrap();
    let stride =
        |n: usize, shift: usize| Tiles::new((0..n).map(|i| (i * 43 + shift) % TILES)).unwrap();
    let a = prefix(60);
    let b = Tiles::new(60..TILES)?;
    let cases = [
        ("disjoint", a, b, true, true),
        ("half", Tiles::ALL, a, false, true),
        ("subset", prefix(16), prefix(32), false, true),
        ("sub_switch", prefix(16), prefix(32), true, false),
        ("rows", prefix(24), prefix(48), false, true),
        ("holes", stride(119, 19), stride(117, 26), false, true),
        ("irregular", stride(43, 9), stride(81, 31), true, false),
        ("single", prefix(1), prefix(1), true, false),
        ("two", prefix(2), prefix(3), true, false),
        (
            "corners",
            Tiles::new([0, 11, 108, 119])?,
            Tiles::new([1, 2, 117, 118])?,
            true,
            true,
        ),
    ];
    for (name, a, b, switch, identical) in cases {
        d.set_completion_mode(policy)?;
        let mut samples = Vec::new();
        for t in 0..=trials {
            for (j, active) in [a, b].into_iter().enumerate() {
                let flip = switch && j == 1;
                let mut selected = [false; TILES];
                for i in active.indices() {
                    selected[i] = true;
                }
                let input = core::array::from_fn(|i| {
                    ((2 * t + j) as u32).wrapping_mul(0x9e3779b9) ^ (i as u32 + 7)
                });
                let prior = d.traffic();
                let start = Instant::now();
                let got = if flip {
                    right_on(&mut d, active, &input)?
                } else {
                    left_on(&mut d, active, &input)?
                };
                let host = start.elapsed().as_nanos();
                let s = d.last_launch();
                let end = d.traffic();
                for (i, values) in got.iter().enumerate() {
                    let x = if flip {
                        input[i].rotate_right(i as u32)
                    } else {
                        input[i].rotate_left(i as u32)
                    };
                    assert_eq!(
                        *values,
                        if selected[i] {
                            core::array::from_fn(|h| x ^ h as u32)
                        } else {
                            [0; 5]
                        },
                        "{name}, {t}, {j}, tile {i}"
                    );
                }
                if identical && t > 1 && !flag("--reload") {
                    assert_eq!(prior.code, end.code, "{name}, {t}, {j}");
                }
                samples.push((
                    j,
                    t,
                    active.indices().count(),
                    d.launch_rectangles(),
                    d.launch_windows(),
                    d.control_windows(),
                    d.dma_completion(),
                    host,
                    s.setup.as_nanos(),
                    s.routing.as_nanos(),
                    (s.signal + s.wait).as_nanos(),
                    end.code - prior.code,
                    end.arguments - prior.arguments,
                    end.status - prior.status,
                ));
            }
        }
        for (j, t, n, r, w, c, dma, host, setup, routing, active, code, arguments, status) in
            samples
        {
            println!(
                "{name},{j},{t},{n},{r},{w},{c},{dma},{host},{setup},{routing},{active},{code},{arguments},{status}"
            );
        }
        unsafe {
            d.write_memory(Memory::L1(0), 0x18000, &[0; 4])?;
        }
        let before = d.traffic();
        let _ = left_on(&mut d, a, &[1; TILES])?;
        assert!(d.traffic().code > before.code);
        d.verify_idle(Tiles::ALL)?;
    }
    Ok(())
}
