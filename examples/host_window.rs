//! M03 baseline. PIO through existing TLBs. Writes 64..80 MiB on bank 0.
use rustix::time::{ClockId, clock_gettime};
use std::time::Instant;
use tt_bare::{Device, Memory, Result};
fn cpu() -> u64 {
    let t = clock_gettime(ClockId::ThreadCPUTime);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let mem = Memory::Gddr(0);
    let base = 0x4000000;
    println!("direction,bytes,trial,wall_ns,cpu_ns,gb_s");
    for n in [
        64usize, 1024, 4096, 16384, 65536, 262144, 1048576, 4194304, 16777216,
    ] {
        let mut source: Vec<_> = (0..(n / 4) as u32)
            .flat_map(|i| i.wrapping_mul(0x9e3779b9).to_le_bytes())
            .collect();
        let mut got = vec![0; n];
        for trial in 0..if n >= 1048576 { 7 } else { 31 } {
            source[0] = trial;
            source[n - 1] = !trial;
            got.fill(0xab);
            for write in [true, false] {
                let start_cpu = cpu();
                let start = Instant::now();
                unsafe {
                    if write {
                        d.write_memory(mem, base, &source)?
                    } else {
                        d.read_memory(mem, base, &mut got)?
                    }
                }
                let ns = start.elapsed().as_nanos();
                let used = cpu() - start_cpu;
                println!(
                    "{},{n},{trial},{ns},{used},{:.6}",
                    if write { "upload" } else { "download" },
                    n as f64 / ns as f64
                );
            }
            assert!(source == got);
        }
    }
    Ok(())
}
