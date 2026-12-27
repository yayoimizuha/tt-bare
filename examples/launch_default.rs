//! D01. Start with a fresh handle per shape and no reserved windows.
//! First use, repeated calls and switching between two kernels use the
//! same inputs. Count completed launches and check all five return words.
use std::time::Instant;
use tt_bare::{Device, Result, TILES, Tiles};
#[tt_bare::kernel]
fn inc(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_add(tile * 5 + hart + 1)
}
#[tt_bare::kernel]
fn dec(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_sub(tile * 5 + hart + 1)
}
fn main() -> Result<()> {
    let number = |key: &str, default: usize| {
        std::env::args()
            .find_map(|s| s.strip_prefix(key).map(|n| n.parse().unwrap()))
            .unwrap_or(default)
    };
    let rounds = number("--rounds=", 4);
    let trials = number("--trials=", 13);
    let flag = |key: &str| std::env::args().any(|v| v == key);
    assert!((1..=500).contains(&rounds) && (2..=10000).contains(&trials));
    let mut cases = Vec::new();
    let sample = if flag("--unseen") {
        &[(2, 1, 3), (3, 3, 5), (12, 7, 9), (24, 8, 11), (0, 10, 11)][..]
    } else {
        &[
            (1, 1, 1),
            (0, 1, 2),
            (17, 2, 2),
            (0, 1, 8),
            (12, 1, 12),
            (0, 4, 8),
            (0, 8, 8),
            (12, 8, 12),
            (0, 10, 12),
        ]
    };
    for &(start, h, w) in sample {
        cases.push((
            "rect",
            Tiles::new((0..h).flat_map(|r| (0..w).map(move |c| start + r * 12 + c)))?,
        ));
    }
    let subset = if flag("--unseen") {
        [5, 21, 43, 81, 99, 117]
    } else {
        [8, 32, 48, 64, 96, 119]
    };
    for n in subset {
        let shift = if flag("--unseen") { 43 } else { 37 };
        cases.push((
            "scatter",
            Tiles::new((0..n).map(|i| (i * shift + 19) % TILES))?,
        ));
    }
    if flag("--permuted") {
        cases.clear();
        // Distinct permutations for fitting and checking the cold path.
        // Each prefix of a permutation has a unique set of workers.
        let mut ids: [usize; TILES] = core::array::from_fn(|i| i);
        let mut state = if flag("--unseen") {
            0xa8315d6bu32
        } else {
            0x2143043d
        };
        for i in (1..TILES).rev() {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ids.swap(i, ((u64::from(state) * (i + 1) as u64) >> 32) as usize);
        }
        for n in [
            4, 6, 8, 12, 16, 21, 24, 29, 32, 36, 43, 48, 55, 60, 64, 72, 81, 90, 99, 106, 113, 117,
        ] {
            cases.push(("permuted", Tiles::new(ids[..n].iter().copied())?));
        }
    }
    if flag("--small") {
        cases.clear();
        for (j, (h, w)) in [
            (1, 1),
            (1, 2),
            (1, 3),
            (1, 4),
            (1, 5),
            (1, 6),
            (1, 7),
            (1, 8),
            (1, 10),
            (1, 12),
            (2, 2),
            (3, 2),
            (2, 5),
            (5, 3),
            (2, 8),
            (3, 6),
            (4, 5),
            (3, 8),
            (3, 9),
            (5, 6),
            (6, 6),
        ]
        .into_iter()
        .enumerate()
        {
            let start = ((j * 3) % (11 - h)) * 12 + (j * 5) % (13 - w);
            cases.push((
                if h == 1 { "line" } else { "block" },
                Tiles::new((0..h).flat_map(|r| (0..w).map(move |c| start + r * 12 + c)))?,
            ));
        }
    }
    println!(
        "shape,n,round,mode,trial,open_ns,host_ns,code,arguments,status,wc,uc,rectangles,dma,setup_ns,release_ns,signal_ns,wait_ns,read_ns,reset_ns,windows_ns,routing_ns,code_ns,args_ns,completion_ns,probes,probe_code"
    );
    for r in 0..rounds {
        for j in 0..cases.len() {
            let (shape, tiles) = cases[(j + r * 7) % cases.len()];
            let n = tiles.indices().count();
            let mut active = [false; TILES];
            for i in tiles.indices() {
                active[i] = true
            }
            let before = Instant::now();
            let mut d = Device::open()?;
            let open = before.elapsed().as_nanos();
            d.set_argument_broadcast(!flag("--direct-args"));
            d.set_receiver_scan(!flag("--host-scan"));
            d.set_launch_window_limit(number("--wc=", TILES))?;
            d.set_control_window_limit(number("--uc=", 64))?;
            if flag("--unicast") {
                d.set_launch_broadcast(false)?
            }
            if flag("--baseline") {
                d.set_launch_broadcast(false)?;
                d.set_kernel_reuse(false);
                d.set_completion_mode(tt_bare::CompletionMode::Mailbox)?;
            }
            if flag("--dma") {
                d.set_completion_mode(tt_bare::CompletionMode::Dma)?;
            }
            if flag("--mailbox") {
                d.set_completion_mode(tt_bare::CompletionMode::Mailbox)?;
            }
            let mut logs = Vec::new();
            for t in 0..=2 * trials {
                let alternate = t > trials;
                let is_sub = alternate && (t - trials) % 2 == 1;
                let mode = if t == 0 {
                    "first"
                } else if alternate {
                    "switch"
                } else {
                    "repeat"
                };
                let input = core::array::from_fn(|i| {
                    (i as u32).wrapping_mul(0x7feb352d) ^ (r as u32) << 20 ^ t as u32
                });
                let initial = d.traffic();
                let start = Instant::now();
                let out = if is_sub {
                    dec_on(&mut d, tiles, &input)
                } else {
                    inc_on(&mut d, tiles, &input)
                }?;
                let host = start.elapsed().as_nanos();
                let s = d.last_launch();
                let a = d.traffic();
                assert_eq!(a.upload, initial.upload);
                assert_eq!(a.download, initial.download);
                for i in 0..TILES {
                    let want = if active[i] {
                        core::array::from_fn(|h| {
                            let delta = (i * 5 + h + 1) as u32;
                            if is_sub {
                                input[i].wrapping_sub(delta)
                            } else {
                                input[i].wrapping_add(delta)
                            }
                        })
                    } else {
                        [0; 5]
                    };
                    assert_eq!(out[i], want, "n={n}, trial {t}, worker {i}");
                }
                logs.push((
                    mode,
                    t,
                    host,
                    a.code - initial.code,
                    a.arguments - initial.arguments,
                    a.status - initial.status,
                    d.launch_windows(),
                    d.control_windows(),
                    d.launch_rectangles(),
                    d.dma_completion(),
                    s,
                    a.probes - initial.probes,
                    a.probe_code - initial.probe_code,
                ));
            }
            d.verify_idle(Tiles::ALL)?;
            for (mode, t, host, code, args, status, wc, uc, rect, dma, s, probes, probe_code) in
                logs
            {
                println!(
                    "{shape},{n},{r},{mode},{t},{open},{host},{code},{args},{status},{wc},{uc},{rect},{dma},{},{},{},{},{},{},{},{},{},{},{},{probes},{probe_code}",
                    s.setup.as_nanos(),
                    s.release.as_nanos(),
                    s.signal.as_nanos(),
                    s.wait.as_nanos(),
                    s.counters.as_nanos(),
                    s.reset.as_nanos(),
                    s.windows.as_nanos(),
                    s.routing.as_nanos(),
                    s.code.as_nanos(),
                    s.arguments.as_nanos(),
                    s.completion.as_nanos(),
                );
            }
        }
    }
    Ok(())
}
