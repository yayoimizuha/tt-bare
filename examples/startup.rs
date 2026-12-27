//! Time card acquisition separately from the first kernel and its clock.
//! The loop is a fixed cycle budget on a single BRISC. Even at low
//! clocks the loop terminates. No writes to power limits or PLL registers.
use std::time::{Duration, Instant};
use tt_bare::{AiClock, Device, Result, TILES, Tiles};

#[tt_bare::kernel]
fn ticks(_: u32, hart: u32, count: u32) -> u32 {
    if hart != 0 {
        return hart;
    }
    let clock = || {
        let x: u32;
        unsafe { core::arch::asm!("rdcycle {}",out(reg)x,options(nostack)) };
        x
    };
    let start = clock();
    loop {
        let elapsed = clock().wrapping_sub(start);
        if elapsed >= count {
            return elapsed;
        }
    }
}
fn main() -> Result<()> {
    let value = |key: &str, default: usize| {
        std::env::args()
            .find_map(|s| s.strip_prefix(key).map(|v| v.parse().unwrap()))
            .unwrap_or(default)
    };
    let opens = value("--opens=", 12);
    let samples = value("--samples=", 4);
    let gap = value("--gap-ms=", 0);
    assert!((1..=4096).contains(&opens) && (1..=512).contains(&samples) && gap <= 10000);
    let clock = if std::env::args().any(|s| s == "--minimum") {
        AiClock::Minimum
    } else {
        AiClock::Maximum
    };
    println!(
        "open,trial,open_ns,from_open_ns,call_ns,active_ns,cycles,observed_mhz,arc_mhz,limit,heartbeat,temps,trips,gddr_errors"
    );
    for i in 0..opens {
        if gap > 0 {
            std::thread::sleep(Duration::from_millis(gap as u64));
        }
        let start = Instant::now();
        let mut d = Device::open_with_clock(clock)?;
        let begin = Instant::now();
        let open = begin.duration_since(start).as_nanos();
        let tile = (i * 47) % TILES;
        let selected = Tiles::new([tile])?;
        for t in 0..samples {
            let a = Instant::now();
            let out = ticks_on(&mut d, selected, &[1_350_000; TILES])?;
            let call = a.elapsed().as_nanos();
            let pos = a.duration_since(begin).as_nanos();
            let s = d.last_launch();
            let active = (s.signal + s.wait).as_nanos();
            let ticks = out[tile][0];
            assert!(ticks >= 1_350_000 && out[tile][1..] == [1, 2, 3, 4]);
            let measured = ticks as f64 * 1000.0 / (active as f64);
            let v = d.telemetry()?;
            println!(
                "{i},{t},{open},{pos},{call},{active},{ticks},{measured:.3},{},{},{},{},{},{}",
                v.ai_mhz,
                v.ceiling_mhz,
                v.heartbeat.unwrap_or(0),
                v.asic_c,
                v.thermal_trips,
                v.uncorrectable_gddr
            );
        }
        if std::env::args().any(|s| s == "--fresh") {
            assert!(d.fresh_telemetry(Duration::ZERO).is_err());
            let before = d.telemetry()?;
            let start = Instant::now();
            let after = d.fresh_telemetry(Duration::from_millis(600))?;
            assert_ne!(before.heartbeat, after.heartbeat);
            eprintln!(
                "open={i},before={},now={},prior_mhz={},fresh_mhz={},wait_ns={}",
                before.heartbeat.unwrap(),
                after.heartbeat.unwrap(),
                before.ai_mhz,
                after.ai_mhz,
                start.elapsed().as_nanos()
            );
        }
        d.verify_idle(Tiles::ALL)?;
    }
    Ok(())
}
