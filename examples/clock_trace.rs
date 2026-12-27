//! Compare fixed-rate snapshots and heartbeat polling on a single idle loop.
use std::time::{Duration, Instant};
use tt_bare::{Device, Phase, Result, TILES, Tiles};

#[tt_bare::kernel]
fn wait_cycles(_: u32, hart: u32, duration: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    fn clock() -> u32 {
        let n: u32;
        unsafe { core::arch::asm!("rdcycle {}",out(reg)n,options(nostack)) }
        n
    }
    let start = clock();
    loop {
        let dt = clock().wrapping_sub(start);
        if dt >= duration {
            return dt;
        }
    }
}
fn main() -> Result<()> {
    let mut dev = Device::open()?;
    let tiles = Tiles::new([0])?;
    let interval = Duration::from_millis(2);
    println!(
        "trial,mode,host_ns,active_ns,cycles,full_samples,heartbeat_only,unique_updates,period_ms,ppm_info,decision,ai_mhz,ceiling_mhz,arbiter"
    );
    for trial in 0..6 {
        for j in 0..3 {
            let mode = ["off", "fixed", "updates"][(j + trial) % 3];
            match mode {
                "off" => {}
                "fixed" => dev.start_trace(interval, 512)?,
                _ => dev.start_update_trace(interval, 512)?,
            }
            let start = Instant::now();
            let elapsed = wait_cycles_on(&mut dev, tiles, &[300000000; TILES])?[0][0];
            let host = start.elapsed().as_nanos();
            assert!(elapsed >= 300000000);
            let stats = dev.last_launch();
            let trace = dev.finish_trace().unwrap_or_default();
            assert_eq!(trace.dropped, 0);
            let t = &trace.samples;
            let updates = t
                .windows(2)
                .filter(|v| v[0].values.heartbeat != v[1].values.heartbeat)
                .count();
            if mode != "off" {
                assert_eq!(t.first().unwrap().phase, Phase::Before);
                assert_eq!(t.last().unwrap().phase, Phase::After);
                assert!(updates > 0);
                let csv = trace.csv();
                assert!(csv.lines().all(|row| row.split(',').count() == 28));
                if mode == "updates" {
                    assert!(trace.unchanged > 0);
                    for v in t.windows(2).filter(|v| v[1].phase == Phase::Running) {
                        assert_ne!(v[0].values.heartbeat, v[1].values.heartbeat);
                    }
                }
            }
            let v = dev.telemetry()?;
            println!(
                "{trial},{mode},{host},{},{elapsed},{},{},{updates},{},{},{:?},{},{},{}",
                (stats.signal + stats.wait).as_nanos(),
                t.len(),
                trace.unchanged,
                v.update_ms.unwrap(),
                v.ppm_info.unwrap(),
                v.clock_decision().unwrap(),
                v.ai_mhz,
                v.ceiling_mhz,
                v.clock_limit_id
            );
        }
    }
    dev.start_update_trace(interval, 2)?;
    wait_cycles_on(&mut dev, tiles, &[300000000; TILES])?;
    let truncated = dev.finish_trace().unwrap();
    assert_eq!(truncated.samples.len(), 2);
    assert!(truncated.dropped > 0);
    Ok(())
}
