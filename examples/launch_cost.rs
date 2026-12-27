//! D01. Compare the same five-hart kernel with changing inputs, exact
//! rectangle and sparse placement, full result and idle-state checks.
use std::time::Instant;
use tt_bare::{Device, Result, TILES, Tiles};
#[tt_bare::kernel]
fn echo(tile: u32, hart: u32, x: u32) -> u32 {
    x.rotate_left(hart + 3) ^ (123 + tile)
}
fn main() -> Result<()> {
    let arg = |v: &str| std::env::args().any(|s| s == v);
    let number = |key: &str, default: usize| {
        std::env::args()
            .find_map(|s| s.strip_prefix(key).map(|n| n.parse().unwrap()))
            .unwrap_or(default)
    };
    let smoke = arg("--smoke");
    let blocks = number("--blocks=", if smoke { 1 } else { 3 });
    let trials = number("--trials=", if smoke { 4 } else { 31 });
    assert!((1..=100).contains(&blocks) && (1..=100000).contains(&trials));
    let mut d = Device::open()?;
    if arg("--reload") {
        d.set_kernel_reuse(false);
    }
    if arg("--mailbox") {
        d.set_completion_mode(tt_bare::CompletionMode::Mailbox)?;
    }
    if arg("--dma") {
        d.set_completion_mode(tt_bare::CompletionMode::Dma)?;
    }
    println!(
        "shape,tiles,block,trial,option,used,mode,wc,uc,prepare_ns,setup_ns,code_ns,args_ns,release_ns,signal_ns,wait_ns,read_ns,reset_ns,total_ns,code,arguments,status"
    );
    let mut cases = Vec::new();
    for (first, h, w) in [
        (3, 1, 2),
        (42, 2, 2),
        (0, 1, 8),
        (0, 10, 12),
        (11, 1, 1),
        (24, 1, 12),
        (16, 4, 8),
        (0, 8, 8),
        (12, 8, 12),
    ] {
        cases.push((
            "rect",
            Tiles::new((0..h).flat_map(|r| (0..w).map(move |c| first + r * 12 + c)))?,
        ));
    }
    for n in [8, 32, 64, 119] {
        cases.push(("sparse", Tiles::new((0..n).map(|i| i * 37 % TILES))?));
    }
    if arg("--one") {
        cases = vec![("rect", Tiles::new([11])?)];
    }
    for (shape, tiles) in cases {
        let n = tiles.indices().count();
        let mut mask = [false; TILES];
        for i in tiles.indices() {
            mask[i] = true;
        }
        d.set_control_window_limit(0)?;
        d.set_launch_window_limit(0)?;
        d.set_control_window_limit(number("--uc=", 64))?;
        d.set_launch_window_limit(number("--wc=", TILES))?;
        d.reserve_launch_windows(tiles)?;
        d.reserve_control_windows(tiles)?;
        let wc = d.launch_windows();
        let uc = d.control_windows();
        for block in 0..blocks {
            for enable in [block % 2 == 0, block % 2 != 0] {
                d.set_launch_broadcast(enable)?;
                for prepared in [true, false] {
                    if !prepared && !arg("--direct") {
                        continue;
                    }
                    let start = Instant::now();
                    let mut direct = None;
                    let mut p = None;
                    if prepared {
                        p = Some(unsafe { d.prepare_kernel(tiles, echo_image())? });
                    } else {
                        direct = Some(&mut d);
                    }
                    let prep = start.elapsed().as_nanos();
                    let mode = if prepared { "prepared" } else { "direct" };
                    let mut values = Vec::new();
                    for t in 0..trials {
                        let input = core::array::from_fn(|i| {
                            ((i + (block * trials + t) * TILES) as u32).wrapping_mul(0x9e3779b9)
                                ^ u32::from(enable)
                        });
                        let (output, ns, s, a, b) = if let Some(image) = p.as_mut() {
                            let before = image.traffic();
                            let now = Instant::now();
                            let out = image.run(&input)?;
                            (
                                out,
                                now.elapsed().as_nanos(),
                                image.last_launch(),
                                before,
                                image.traffic(),
                            )
                        } else {
                            let dev = direct.as_deref_mut().unwrap();
                            let before = dev.traffic();
                            let now = Instant::now();
                            let out = echo_on(dev, tiles, &input)?;
                            (
                                out,
                                now.elapsed().as_nanos(),
                                dev.last_launch(),
                                before,
                                dev.traffic(),
                            )
                        };
                        for i in 0..TILES {
                            let want = if mask[i] {
                                core::array::from_fn(|h| {
                                    input[i].rotate_left(h as u32 + 3) ^ (123 + i as u32)
                                })
                            } else {
                                [0; 5]
                            };
                            assert_eq!(output[i], want, "shape {shape} n={n} tile {i} trial {t}");
                        }
                        values.push((
                            s,
                            ns,
                            b.code - a.code,
                            b.arguments - a.arguments,
                            b.status - a.status,
                        ));
                    }
                    drop(p);
                    if prepared && arg("--dma") {
                        assert!(d.dma_completion());
                    }
                    let used = d.launch_broadcast().is_some();
                    if used {
                        assert!(d.launch_broadcast().unwrap().indices().all(|i| mask[i]));
                        assert!(enable);
                    }
                    for (t, (s, ns, c, a, b)) in values.into_iter().enumerate() {
                        println!(
                            "{shape},{n},{block},{t},{enable},{used},{mode},{wc},{uc},{prep},{},{},{},{},{},{},{},{},{ns},{c},{a},{b}",
                            s.setup.as_nanos(),
                            s.code.as_nanos(),
                            s.arguments.as_nanos(),
                            s.release.as_nanos(),
                            s.signal.as_nanos(),
                            s.wait.as_nanos(),
                            s.counters.as_nanos(),
                            s.reset.as_nanos()
                        );
                    }
                    d.verify_idle(Tiles::ALL)?;
                }
            }
        }
        if smoke {
            break;
        }
    }
    Ok(())
}
