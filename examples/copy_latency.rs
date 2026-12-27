//! M02. Include automatic route discovery and image staging in the first
//! VRAM copy. Check the full final result and guards through host DMA.
//! Overwrites 64..100 and 128..164 MiB in all eight banks.
use std::time::Instant;
use tt_bare::{
    Device, Memory, Result, Tiles,
    dataflow::{Dram, Noc},
};
const SRC: u32 = 0x4000040;
const DST: u32 = 0x80000c0;
const CAP: usize = 4 << 20;
fn value(i: usize, bank: usize, round: usize) -> [u8; 4] {
    ((i as u32).wrapping_mul(0x2b7d2135) ^ (bank as u32) << 24 ^ (round as u32) << 16).to_le_bytes()
}
fn main() -> Result<()> {
    let args = |key: &str, default: usize| {
        std::env::args()
            .find_map(|s| s.strip_prefix(key).map(|v| v.parse::<usize>().unwrap()))
            .unwrap_or(default)
    };
    let rounds = args("--rounds=", 3);
    let trials = args("--trials=", 7);
    assert!((1..=128).contains(&rounds) && (1..=100000).contains(&trials));
    let lengths = [
        64usize,
        1024,
        4160,
        32768,
        131072,
        524288,
        1048640,
        4 << 20,
        (32 << 20) + 64,
    ];
    println!("round,bytes,mode,trial,open_ns,host_ns,active_ns,code,arguments,status,gb_s");
    for round in 0..rounds {
        for j in 0..lengths.len() {
            let n = lengths[(j + round * 4) % lengths.len()];
            let start = Instant::now();
            let mut d = Device::open()?;
            let open = start.elapsed().as_nanos();
            let mut buf = vec![0u8; n + 128];
            for b in 0..8 {
                for (i, w) in buf[..n].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    *w = value(i, b, round);
                }
                unsafe {
                    d.write_memory(Memory::Gddr(b), SRC as usize, &buf[..n])?;
                }
                buf.fill(0xa7);
                unsafe {
                    d.write_memory(Memory::Gddr(b), DST as usize - 64, &buf)?;
                }
            }
            drop(buf);
            let count = 8 * n;
            let show = |mode: &str,
                        t: usize,
                        host: u128,
                        active: u128,
                        start: tt_bare::Traffic,
                        end: tt_bare::Traffic| {
                assert_eq!(start.upload, end.upload);
                assert_eq!(start.download, end.download);
                println!(
                    "{round},{count},{mode},{t},{open},{host},{active},{},{},{},{:.6}",
                    end.code - start.code,
                    end.arguments - start.arguments,
                    end.status - start.status,
                    count as f64 / host as f64
                );
            };
            for t in 0..=trials {
                let before = d.traffic();
                let start = Instant::now();
                let active = unsafe { d.copy_gddr(SRC, DST, n as u32)? };
                show(
                    if t == 0 { "first" } else { "warm" },
                    t,
                    start.elapsed().as_nanos(),
                    active.as_nanos(),
                    before,
                    d.traffic(),
                );
            }
            let paths = d.gddr_paths()?;
            // The fast unicast plan must agree with the full topology audit.
            assert_eq!(paths, d.topology()?.gddr_paths(Tiles::ALL)?);
            let mut p = d.prepare_gddr_copy(&paths)?;
            for t in 0..trials {
                let before = p.traffic();
                let start = Instant::now();
                let active = unsafe { p.copy(SRC, DST, n as u32)? };
                show(
                    "prepared",
                    t,
                    start.elapsed().as_nanos(),
                    active.as_nanos(),
                    before,
                    p.traffic(),
                );
            }
            drop(p);
            let mut q = d.prepare_host_dma(0, CAP)?;
            for b in 0..8 {
                for off in (0..n + 128).step_by(CAP) {
                    let len = CAP.min(n + 128 - off);
                    let src = Dram::new(b, DST - 64 + off as u32, len as u32).unwrap();
                    q.buffer()?[..len].fill(0xb6);
                    unsafe {
                        q.download(src, 0, Noc::Zero)?;
                    }
                    for (i, word) in q.buffer()?[..len].as_chunks::<4>().0.iter().enumerate() {
                        let j = off + i * 4;
                        let expected = if (64..n + 64).contains(&j) {
                            value((j - 64) / 4, b as usize, round)
                        } else {
                            [0xa7; 4]
                        };
                        assert_eq!(*word, expected, "bank {b} byte offset {j}");
                    }
                }
            }
            drop(q);
            d.verify_idle(Tiles::ALL)?;
        }
    }
    Ok(())
}
