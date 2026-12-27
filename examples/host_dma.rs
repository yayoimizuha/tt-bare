//! M03. Prepared synchronous copies with the host DMA allocation as
//! endpoint. Uses 64..128 MiB of the selected GDDR6 bank.
use rustix::time::{ClockId, clock_gettime};
use std::time::Instant;
use tt_bare::{Device, Result, Tiles, dataflow::Dram};

fn cpu() -> u64 {
    let t = clock_gettime(ClockId::ThreadCPUTime);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
fn main() -> Result<()> {
    let arg = |s: &str, default: usize| {
        std::env::args()
            .find_map(|x| x.strip_prefix(s).map(|v| v.parse::<usize>().unwrap()))
            .unwrap_or(default)
    };
    let flag = |s: &str| std::env::args().any(|a| a == s);
    let mib = arg("--mib=", 16);
    let bank = arg("--bank=", 0);
    let trials = arg("--trials=", 7);
    assert!((1..=64).contains(&mib) && bank < 8 && (1..=100000).contains(&trials));
    let cap = mib << 20;
    let mut d = Device::open()?;
    let start = Instant::now();
    let actual = d.reserve_host_dma(cap)?;
    eprintln!(
        "allocation_ns={} bytes={actual}",
        start.elapsed().as_nanos()
    );
    let path = d.gddr_paths()?[bank];
    let worker = arg("--worker=", path.tile);
    let begin = Instant::now();
    let mut q = d.prepare_host_dma(worker, cap)?;
    q.set_gddr_vc1(std::env::args().any(|s| s == "--vc1"));
    eprintln!(
        "prepare_ns={} worker={worker} path={path:?}",
        begin.elapsed().as_nanos()
    );
    let mut pattern: Vec<_> = (0..(cap / 4) as u32)
        .flat_map(|i| i.wrapping_mul(0x51fc2b55).to_le_bytes())
        .collect();
    let mut configs = vec![];
    let slice = flag("--slice");
    let park = flag("--sleep");
    let margin = arg("--margin-us=", 64);
    let mut got = vec![0u8; cap];
    eprintln!("slice={slice} park={park} margin_us={margin}");
    if flag("--sweep") {
        for chunk in [4096u32, 8192, 16384, 32768, 65536, 131072] {
            for packet in [1024u32, 2048, 4096, 8192, 16384] {
                if packet <= chunk {
                    configs.push((cap, chunk, packet));
                }
            }
        }
    } else {
        let chunk = arg("--kib=", 32) as u32 * 1024;
        let packet = arg("--packet=", 16) as u32 * 1024;
        if !flag("--one") {
            for n in [
                64usize, 1024, 4096, 16384, 65536, 262144, 1048576, 4194304, 16777216,
            ] {
                if n < cap {
                    configs.push((n, chunk, packet));
                }
            }
        }
        configs.push((cap, chunk, packet));
    }
    println!(
        "direction,bytes,chunk,packet,bank,worker,trial,signal_wait_ns,wall_ns,cpu_ns,gb_s,signal_gb_s"
    );
    for trial in 0..trials {
        for j in 0..configs.len() {
            let (len, chunk, packet) = configs[(j + 5 * trial) % configs.len()];
            let span = Dram::via(bank as u32, path.port as u32, 0x4000000, len as u32).unwrap();
            q.set_sizes(chunk, packet)?;
            let key = (trial * configs.len() + j) as u32;
            pattern[..4].copy_from_slice(&key.to_le_bytes());
            pattern[len - 4..len].copy_from_slice(&(!key).to_le_bytes());
            if !slice {
                q.buffer()?[..len].copy_from_slice(&pattern[..len]);
            }
            if park {
                // At 16 GB/s a byte takes 1/16 ns. Leave an explicit
                // allowance for scheduling jitter and finish by polling.
                q.set_sleep_before_poll(std::time::Duration::from_nanos(
                    (len as u64 / 16).saturating_sub(margin as u64 * 1000),
                ));
            }
            for upload in [true, false] {
                if !upload {
                    q.buffer()?[..len].fill(0xab);
                    if slice {
                        got[..len].fill(0xcc);
                    }
                }
                let cpu0 = cpu();
                let start = Instant::now();
                unsafe {
                    if upload && slice {
                        q.upload_from(&pattern[..len], span, path.write)?;
                    } else if slice {
                        q.download_into(span, &mut got[..len], path.read)?;
                    } else if upload {
                        q.upload(0, span, path.write)?;
                    } else {
                        q.download(span, 0, path.read)?;
                    }
                }
                let wall = start.elapsed().as_nanos();
                let used = cpu() - cpu0;
                let s = q.last_launch();
                let signal = (s.signal + s.wait).as_nanos();
                println!(
                    "{},{len},{chunk},{packet},{bank},{worker},{trial},{signal},{wall},{used},{:.6},{:.6}",
                    if upload { "upload" } else { "download" },
                    len as f64 / wall as f64,
                    len as f64 / signal as f64
                );
            }
            if slice {
                assert!(got[..len] == pattern[..len]);
            }
            assert!(
                q.buffer()?[..len] == pattern[..len],
                "round trip {len} {chunk} {packet} {trial}"
            );
        }
    }
    drop(q);
    d.verify_idle(Tiles::ALL)
}
