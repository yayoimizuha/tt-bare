//! D01. A long stream of real reset launches. Check every output from
//! every hart, including inactive rows. No user GDDR6 traffic.
use std::time::Instant;
use tt_bare::{Device, Result, TILES, Tiles};

#[tt_bare::kernel]
fn forward(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_add(11 * tile + 13 * hart)
}
#[tt_bare::kernel]
fn reverse(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_sub(13 * tile + 11 * hart)
}

fn main() -> Result<()> {
    let number = |s: &str, default: usize| {
        std::env::args()
            .find_map(|v| v.strip_prefix(s).map(|n| n.parse().unwrap()))
            .unwrap_or(default)
    };
    let rounds = number("--rounds=", 4);
    let count = number("--calls=", 4096);
    assert!((1..=1024).contains(&rounds) && (16..=65536).contains(&count));
    let layouts = number("--layouts=", 0);
    assert!(layouts <= 65536);
    let mixed = layouts > 0 || std::env::args().any(|v| v == "--mixed");
    let alternate = std::env::args().any(|v| v == "--alternate");
    let stride = |n: usize, off| Tiles::new((0..n).map(|i| (i * 43 + off) % TILES));
    let detail = std::env::args().any(|v| v == "--detail");
    let masks = if std::env::args().any(|v| v == "--unseen") {
        [
            Tiles::ALL,
            Tiles::new((0..33).map(|i| (i * 47 + 5) % TILES))?,
            Tiles::new((0..87).map(|i| (i * 37 + 13) % TILES))?,
            Tiles::new(36..84)?,
            stride(117, 36)?,
            Tiles::new([19, 88])?,
            Tiles::new([10])?,
            Tiles::new(72..96)?,
        ]
    } else {
        [
            Tiles::ALL,
            stride(43, 9)?,
            stride(81, 31)?,
            Tiles::new(12..36)?,
            stride(119, 19)?,
            Tiles::new([5, 11, 34])?,
            Tiles::new([119])?,
            Tiles::new(0..12)?,
        ]
    };
    // Deterministic but independent scatter sets. No selection or RNG
    // cost in the timing. Include masks that no PCIe cache can retain.
    let masks = if layouts == 0 {
        masks.to_vec()
    } else {
        let mut rng = number("--seed=", 937) as u64;
        let mut next = |len| {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            (rng >> 32) as usize % len
        };
        let fixed = number("--workers=", 0);
        assert!(fixed <= TILES);
        let mut out = Vec::with_capacity(layouts);
        for _ in 0..layouts {
            let n = if fixed == 0 {
                4 + next(TILES - 3)
            } else {
                fixed
            };
            let mut order = core::array::from_fn::<_, TILES, _>(|i| i);
            for i in 0..n {
                order.swap(i, i + next(TILES - i));
            }
            out.push(Tiles::new(order.into_iter().take(n))?);
        }
        out
    };
    let active: Vec<_> = masks
        .iter()
        .map(|tiles| {
            let mut a = [false; TILES];
            for i in tiles.indices() {
                a[i] = true;
            }
            a
        })
        .collect();
    let mut d = Device::open()?;
    d.set_control_window_limit(number("--uc=", 64))?;
    d.set_launch_window_limit(number("--wc=", TILES))?;
    if std::env::args().any(|s| s == "--unicast") {
        d.set_launch_broadcast(false)?;
    }
    if std::env::args().any(|s| s == "--individual") {
        d.set_argument_broadcast(false);
    }
    let mut ticks = vec![0u64; count];
    let mut total = 0u64;
    println!(
        "round,style,calls,tiles,preparations,probes,code,arguments,status,setup_ns,active_ns,host_ns,checked_ns,p50_ns,p99_ns,max_ns"
    );
    for round in 0..rounds {
        let mut participants = 0u64;
        let (_, report) = d.measure_tensix(|d| {
            for (j, v) in ticks.iter_mut().enumerate() {
                let trial = round * count + j;
                let index = if mixed { trial % masks.len() } else { 0 };
                let tiles = masks[index];
                let flip = if mixed {
                    ((trial / 8) ^ trial) & 1 == 1
                } else {
                    alternate && trial % 2 == 1
                };
                let input = core::array::from_fn(|i| {
                    (trial as u32)
                        .wrapping_mul(0x9e3779b9)
                        .rotate_left(i as u32)
                        ^ (i as u32)
                });
                let initial = d.traffic();
                let t = Instant::now();
                let result = if flip {
                    reverse_on(d, tiles, &input)?
                } else {
                    forward_on(d, tiles, &input)?
                };
                *v = t.elapsed().as_nanos() as u64;
                if detail && round+1==rounds && j+16>=count {
                    let s=d.last_launch();
                    eprintln!("shape={index} workers={} wc={} bar4={} uc={} groups={} bulk={} code={} wall={} setup={} release={} active={} read={} reset={}",
                        tiles.indices().count(),d.launch_windows(),d.bar4_launch_windows(),d.control_windows(),d.launch_rectangles(),
                        d.launch_bulk_rectangles(),d.traffic().code-initial.code,*v,s.setup.as_nanos(),
                        s.release.as_nanos(),(s.wait+s.signal).as_nanos(),s.counters.as_nanos(),s.reset.as_nanos());
                }
                for (i, row) in result.iter().enumerate() {
                    let mut expected = [0; 5];
                    if active[index][i] {
                        participants += 1;
                        for (h, r) in expected.iter_mut().enumerate() {
                            *r = if flip {
                                input[i].wrapping_sub((13 * i + 11 * h) as u32)
                            } else {
                                input[i].wrapping_add((11 * i + 13 * h) as u32)
                            };
                        }
                    }
                    assert_eq!(*row, expected, "launch {trial} tile {i}");
                }
            }
            Ok(())
        })?;
        assert_eq!(report.launches, count);
        assert_eq!((report.traffic.upload, report.traffic.download), (0, 0));
        if round > 0 && !mixed && !alternate {
            assert_eq!(
                (
                    report.preparations,
                    report.traffic.probes,
                    report.traffic.code
                ),
                (0, 0, 0)
            );
        }
        d.verify_idle(Tiles::ALL)?;
        ticks.sort_unstable();
        let wall = ticks.iter().sum::<u64>();
        let mode = if layouts > 0 {
            "scattered"
        } else if mixed {
            "mixed"
        } else if alternate {
            "alternate"
        } else {
            "reuse"
        };
        println!(
            "{round},{mode},{count},{participants},{},{},{},{},{},{},{},{wall},{},{},{},{}",
            report.preparations,
            report.traffic.probes,
            report.traffic.code,
            report.traffic.arguments,
            report.traffic.status,
            report.phases.setup.as_nanos(),
            report.active.as_nanos(),
            report.host.as_nanos(),
            ticks[(count - 1) / 2],
            ticks[(count * 99).div_ceil(100) - 1],
            ticks[count - 1]
        );
        total += participants;
    }
    eprintln!(
        "{} launches, {} active harts and {} inactive rows verified",
        rounds * count,
        5 * total,
        (rounds * count * TILES) as u64 - total
    );
    Ok(())
}
