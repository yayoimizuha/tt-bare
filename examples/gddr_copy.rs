//! M02 full VRAM copy. Reserves [64, 840) MiB per bank in this example.
//! Each trial alternates two independent sources. Verify every destination
//! word and both adjacent guards after the last copy, on the host.
use std::time::Instant;
use tt_bare::{Device, GddrPath, Memory, Result, Tiles};

const MIB: usize = 1 << 20;
const SRC: [usize; 2] = [65 * MIB, 323 * MIB];
const DST: usize = 581 * MIB;
fn value(bank: usize, word: usize, source: usize) -> u32 {
    let x = word as u32 | (source as u32) << 26 | (bank as u32) << 27;
    let x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    let x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn test(d: &mut Device, paths: &[GddrPath], bytes: usize, trials: usize) -> Result<()> {
    let mut buf = vec![0; bytes + 128];
    for p in paths {
        let mem = Memory::Gddr(p.bank);
        for (s, &addr) in SRC.iter().enumerate() {
            for (i, w) in buf[..bytes].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                w.copy_from_slice(&value(p.bank, i, s).to_le_bytes());
            }
            unsafe {
                d.write_memory(mem, addr, &buf[..bytes])?;
            }
        }
        buf.fill(0xcf);
        unsafe {
            d.write_memory(mem, DST - 64, &buf)?;
        }
    }
    let total = paths.len() * bytes;
    let start = Instant::now();
    let mut plan = d.prepare_gddr_copy(paths)?;
    let setup = start.elapsed().as_nanos();
    let initial = plan.traffic();
    unsafe {
        assert!(plan.copy(DST as u32, DST as u32, 64).is_err());
        assert!(plan.copy(SRC[0] as u32, DST as u32, 63).is_err());
    }
    assert_eq!(initial.arguments, plan.traffic().arguments);
    for trial in 0..trials {
        let src = SRC[trial % 2] as u32;
        let start = Instant::now();
        let elapsed = unsafe { plan.copy(src, DST as u32, bytes as u32)? }.as_nanos();
        let host = start.elapsed().as_nanos();
        let s = plan.last_launch();
        assert_eq!(initial.upload, plan.traffic().upload);
        assert_eq!(initial.download, plan.traffic().download);
        assert_eq!(initial.code, plan.traffic().code);
        assert_eq!(
            (trial + 1) * paths.len() * 64,
            plan.traffic().arguments - initial.arguments
        );
        println!(
            "{},{trial},{total},{setup},{},{},{},{},{},{elapsed},{host},{:.6},{:.6},{:.6}",
            paths.len(),
            s.arguments.as_nanos(),
            s.release.as_nanos(),
            s.signal.as_nanos(),
            s.wait.as_nanos(),
            s.reset.as_nanos(),
            total as f64 / elapsed as f64,
            (2 * total) as f64 / elapsed as f64,
            (2 * total) as f64 / host as f64
        );
    }
    drop(plan);
    for p in paths {
        buf.fill(0);
        unsafe {
            d.read_memory(Memory::Gddr(p.bank), DST - 64, &mut buf)?;
        }
        assert!(
            buf[..64]
                .iter()
                .chain(&buf[bytes + 64..])
                .all(|&v| v == 0xcf)
        );
        for (i, w) in buf[64..64 + bytes].as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(
                u32::from_le_bytes(*w),
                value(p.bank, i, (trials - 1) % 2),
                "bank {} word {i}",
                p.bank
            );
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let arg = |s: &str, default: usize| {
        std::env::args()
            .find_map(|x| x.strip_prefix(s).map(|v| v.parse::<usize>().unwrap()))
            .unwrap_or(default)
    };
    let mib = arg("--mib=", 32);
    let trials = arg("--trials=", 21);
    let banks = arg("--banks=", 8);
    let flag = |s: &str| std::env::args().any(|a| a == s);
    assert!((1..=256).contains(&mib) && (1..=100000).contains(&trials) && (1..=8).contains(&banks));
    let mut d = Device::open()?;
    let paths = if flag("--west") {
        let tiles = Tiles::new((0..120).filter(|i| i % 6 == 5))?;
        d.topology()?.gddr_paths(tiles)?
    } else {
        d.gddr_paths()?
    };
    let paths = &paths[..banks];
    for p in paths {
        eprintln!("{p:?}");
    }
    println!(
        "banks,trial,copied_bytes,prepare_ns,arguments_ns,release_ns,signal_ns,wait_ns,reset_ns,signal_wait_ns,host_ns,copy_gb_s,traffic_gb_s,host_traffic_gb_s"
    );
    if flag("--tails") {
        for len in [
            64,
            128,
            1024,
            16320,
            16384,
            16448,
            131008,
            131072,
            131136,
            MIB - 64,
            MIB,
            MIB + 64,
            MIB * 2 + 64,
        ] {
            test(&mut d, paths, len, 2)?;
            test(&mut d, paths, len, 3)?;
        }
    } else {
        test(&mut d, paths, mib * MIB, trials)?;
    }
    Ok(())
}
