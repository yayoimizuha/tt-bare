//! Observe card 0 from a separate process, without opening a tt-bare Device.
//! Use before starting a workload. The first PCI failure disables heartbeat
//! sampling for the rest of the trace, even if the device reappears.
use std::io::{self, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tt_bare::PciState;

const SYS: &str = "/sys/class/tenstorrent/tenstorrent!0";

fn total(kind: &str) -> String {
    std::fs::read_to_string(format!("{SYS}/device/aer_dev_{kind}"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|x| x.starts_with("TOTAL_ERR_"))?
                .split_whitespace()
                .nth(1)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let seconds = args.next().unwrap_or_else(|| "60".into()).parse::<u64>()?;
    if args.next().is_some() || !(1..=86400).contains(&seconds) {
        return Err("usage: pci_watch [seconds, 1..86400]".into());
    }
    // Resolve the parent once, before an endpoint reset can break the symlink.
    let endpoint = std::fs::canonicalize(format!("{SYS}/device"))?;
    let port = endpoint.parent().ok_or("missing upstream port")?;
    let link = |name: &str| {
        std::fs::read_to_string(port.join(name))
            .ok()
            .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
            .map(|v| v.to_string())
            .unwrap_or_default()
    };
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "unix_us,elapsed_us,vendor,device,command,status,heartbeat,aer_cor,aer_nonfatal,aer_fatal,upstream_width,upstream_gt_s,sample_us"
    )?;
    let start = Instant::now();
    let mut heartbeat = true;
    while start.elapsed() < Duration::from_secs(seconds) {
        let t = Instant::now();
        let unix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros();
        let width = link("current_link_width");
        let speed = link("current_link_speed");
        let pci = PciState::read();
        heartbeat &= pci.as_ref().is_ok_and(|p| p.memory_enabled());
        let header = match pci {
            Ok(p) => format!(
                "{:04x},{:04x},{:04x},{:04x}",
                p.vendor, p.device, p.command, p.status
            ),
            Err(_) => ",,,".into(),
        };
        // This telemetry read goes through the KMD. Never retry on failure.
        let mut beat = String::new();
        if heartbeat {
            match std::fs::read_to_string(format!("{SYS}/tt_heartbeat")) {
                Ok(v) if v.trim().parse::<u32>().is_ok() => beat = v,
                _ => heartbeat = false,
            }
        }
        writeln!(
            out,
            "{unix},{},{header},{},{},{},{},{width},{speed},{}",
            t.duration_since(start).as_micros(),
            beat.trim(),
            total("correctable"),
            total("nonfatal"),
            total("fatal"),
            t.elapsed().as_micros()
        )?;
        out.flush()?;
        std::thread::sleep(Duration::from_millis(100).saturating_sub(t.elapsed()));
    }
    Ok(())
}
