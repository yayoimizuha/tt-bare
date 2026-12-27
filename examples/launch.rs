// D01. Timings are host elapsed nanoseconds, including PCIe protocol costs.
use tt_bare::{Device, TILES, Tiles};

#[tt_bare::kernel]
fn empty(_tile: u32, _hart: u32, _input: u32) -> u32 {
    1
}

fn main() -> tt_bare::Result<()> {
    let mut dev = Device::open()?;
    let limit = std::env::args()
        .nth(1)
        .map_or(TILES, |v| v.parse().expect("expected window count"));
    let fresh = std::env::args().nth(2).is_some_and(|v| v == "--fresh");
    dev.set_kernel_reuse(false);
    dev.set_launch_window_limit(limit)?;
    assert!(dev.set_launch_window_limit(TILES + 1).is_err());
    println!(
        "tiles,sample,setup_ns,code_ns,args_ns,release_ns,signal_ns,wait_ns,counters_ns,reset_ns,total_ns,code_bytes,args_bytes"
    );
    for (label, tiles) in [
        ("one", Tiles::new([0])?),
        ("row", Tiles::new(0..12)?),
        ("rect", Tiles::new((0..4).flat_map(|r| r * 12..r * 12 + 6))?),
        ("sparse", Tiles::new((0..TILES).step_by(5))?),
        ("all", Tiles::ALL),
    ] {
        let mut expected = [[0; 5]; TILES];
        for i in tiles.indices() {
            expected[i] = [1; 5];
        }
        for j in 0..101 {
            if fresh {
                dev.set_launch_window_limit(0)?;
                assert_eq!(dev.launch_windows(), 0);
                dev.set_launch_window_limit(limit)?;
            }
            let before = dev.traffic();
            let start = std::time::Instant::now();
            let out = empty_on(&mut dev, tiles, &[0; TILES])?;
            let total = start.elapsed();
            assert_eq!(out, expected);
            let t = dev.last_launch();
            let after = dev.traffic();
            println!(
                "{label},{j},{},{},{},{},{},{},{},{},{},{},{}",
                t.setup.as_nanos(),
                t.code.as_nanos(),
                t.arguments.as_nanos(),
                t.release.as_nanos(),
                t.signal.as_nanos(),
                t.wait.as_nanos(),
                t.counters.as_nanos(),
                t.reset.as_nanos(),
                total.as_nanos(),
                after.code - before.code,
                after.arguments - before.arguments
            );
        }
        eprintln!("{label} windows={}", dev.launch_windows());
    }
    dev.set_launch_window_limit(0)?;
    assert_eq!(dev.launch_windows(), 0);
    Ok(())
}
