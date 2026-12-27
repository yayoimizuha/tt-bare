//! D01. Vary the UC control window count without changing WC capacity.
use std::time::Instant;
use tt_bare::{Device, Result, TILES, Tiles};

#[tt_bare::kernel]
fn echo(tile: u32, hart: u32, arg: u32) -> u32 {
    arg.rotate_left(hart + 1) ^ (tile + 1)
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    assert!(d.set_control_window_limit(TILES + 1).is_err());
    println!(
        "tiles,block,trial,limit,control,mailbox,reserve_ns,prepare_ns,arguments_ns,release_ns,signal_ns,wait_ns,read_ns,reset_ns,total_ns"
    );
    for n in [1, 8, 32, 64, 120] {
        let mut active = [false; TILES];
        for i in 0..n {
            active[i * 37 % TILES] = true;
        }
        let tiles = Tiles::new((0..TILES).filter(|&i| active[i]))?;
        d.set_launch_window_limit(0)?;
        d.set_launch_window_limit(TILES)?;
        assert_eq!(d.reserve_launch_windows(tiles)?, n);
        for block in 0..4 {
            let configs = [0, 4, 64, 120];
            for j in 0..configs.len() {
                d.set_control_window_limit(0)?;
                assert_eq!(d.control_windows(), 0);
                let limit = configs[(j + block) % configs.len()];
                d.set_control_window_limit(limit)?;
                let start = Instant::now();
                let control = d.reserve_control_windows(tiles)?;
                let reserve = start.elapsed().as_nanos();
                let mailbox = d.launch_windows();
                assert!(control <= limit.min(n));
                let start = Instant::now();
                let mut p = unsafe { d.prepare_kernel(tiles, echo_image())? };
                let prepare = start.elapsed().as_nanos();
                let before = p.traffic();
                for trial in 0..32 {
                    let args = core::array::from_fn(|i| {
                        ((i + 1) as u32).wrapping_mul(0x9e3779b9) ^ ((block * 32 + trial) as u32)
                    });
                    let start = Instant::now();
                    let out = p.run(&args)?;
                    let total = start.elapsed().as_nanos();
                    let stats = p.last_launch();
                    for (i, &v) in out.iter().enumerate() {
                        let expected = if active[i] {
                            core::array::from_fn(|h| {
                                args[i].rotate_left(h as u32 + 1) ^ (i as u32 + 1)
                            })
                        } else {
                            [0; 5]
                        };
                        assert_eq!(v, expected);
                    }
                    println!(
                        "{n},{block},{trial},{limit},{control},{mailbox},{reserve},{prepare},{},{},{},{},{},{},{total}",
                        stats.arguments.as_nanos(),
                        stats.release.as_nanos(),
                        stats.signal.as_nanos(),
                        stats.wait.as_nanos(),
                        stats.counters.as_nanos(),
                        stats.reset.as_nanos()
                    );
                }
                assert_eq!(p.traffic().code, before.code);
                drop(p);
                d.verify_idle(Tiles::ALL)?;
            }
        }
        d.set_control_window_limit(0)?;
    }
    Ok(())
}
