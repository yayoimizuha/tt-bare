//! M02. Compare the same sequence of disjoint and dependent copies.
//! Overwrites [64, 68) MiB per bank. Checks holes, edges and untouched
//! banks, as well as the final contents of every copy destination.
use std::time::{Duration, Instant};
use tt_bare::{
    Device, GddrCopy, Result, Tiles,
    dataflow::{Dram, Noc},
};

const BASE: u32 = 0x04000000;
const CAP: usize = 4 << 20;
fn check(d: &mut Device, banks: usize, n: usize, len: usize, trials: usize) -> Result<()> {
    let stride = len + 64;
    let size = stride * (n + 2) + 128;
    assert!(size <= CAP);
    let at = |i: usize| BASE + 64 + (i * stride) as u32;
    let jobs = [0, 1].map(|variant| {
        (0..n)
            .map(|i| {
                let from = if i % 5 != 0 { i + 1 } else { (i + variant) % 2 };
                GddrCopy {
                    src: at(from),
                    dst: at(i + 2),
                    bytes_per_bank: (len - 64 * (i % 4).min(len / 64 - 1)) as u32,
                }
            })
            .collect::<Vec<_>>()
    });
    let mut expected = (0..8u32)
        .map(|b| {
            let mut bytes = vec![0u8; size];
            for (i, w) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *w = (b << 29 | i as u32).wrapping_mul(0x7f4a7c15).to_le_bytes();
            }
            bytes
        })
        .collect::<Vec<_>>();
    let region = |bank| Dram::new(bank, BASE, size as u32).unwrap();
    {
        let mut q = d.prepare_host_dma(0, CAP)?;
        for (b, v) in expected.iter().enumerate() {
            unsafe {
                q.upload_from(v, region(b as u32), Noc::Zero)?;
            }
        }
    }
    let paths = d.gddr_paths()?;
    let mut bad = jobs[0].clone();
    bad.push(GddrCopy {
        src: at(1),
        dst: at(1),
        bytes_per_bank: 64,
    });
    let before = d.traffic();
    unsafe {
        assert!(d.copy_gddr_batch(&[]).is_err());
        assert!(d.copy_gddr_batch(&bad).is_err());
        assert!(d.copy_gddr_batch(&vec![bad[0]; 1025]).is_err());
    }
    assert_eq!(before.code, d.traffic().code);
    assert_eq!(before.arguments, d.traffic().arguments);
    for mode in ["single", "changed", "cached"] {
        // Compare the same input on every run. Even when list order and
        // length are unchanged, the two variants differ in their sources.
        let mut p = d.prepare_gddr_copy(&paths[..banks])?;
        let prior = p.traffic();
        unsafe {
            assert!(p.copy_batch(&bad).is_err());
        }
        assert_eq!(prior.arguments, p.traffic().arguments);
        let mut logs = Vec::with_capacity(trials + 1);
        for trial in 0..=trials {
            let variant = if mode == "cached" { 0 } else { trial % 2 };
            let commands = &jobs[variant];
            let before = p.traffic();
            let begin = Instant::now();
            let active = unsafe {
                if mode == "single" {
                    let mut time = Duration::ZERO;
                    for x in commands {
                        time += p.copy(x.src, x.dst, x.bytes_per_bank)?;
                    }
                    time
                } else {
                    // "changed" is fully refreshed. "cached" uses the
                    // identical table for all calls after the first.
                    p.copy_batch(commands)?
                }
            };
            let host = begin.elapsed().as_nanos();
            let traffic = p.traffic();
            assert_eq!(
                (before.upload, before.download, before.code),
                (traffic.upload, traffic.download, traffic.code)
            );
            let table = if n > 1 && mode != "single" && (mode != "cached" || trial == 0) {
                n.next_multiple_of(4) * 16
            } else {
                0
            };
            let launches = if mode == "single" { n } else { 1 };
            assert_eq!(
                traffic.arguments - before.arguments,
                launches * banks * 64 + table
            );
            logs.push((trial, host, active.as_nanos(), table, launches));
        }
        drop(p);
        for (trial, host, active, table, launches) in logs {
            println!(
                "{banks},{n},{len},{mode},{trial},{host},{active},{table},{launches},{}",
                host as f64 / n as f64
            );
        }
        // Every command completely overwrites its own destination interval.
        // Unwritten tails retain the initial data across all trials.
        let last = &jobs[if mode == "cached" { 0 } else { trials % 2 }];
        for p in &paths[..banks] {
            let v = &mut expected[p.bank];
            for j in last {
                let offset = (j.src - BASE) as usize;
                v.copy_within(
                    offset..offset + j.bytes_per_bank as usize,
                    (j.dst - BASE) as usize,
                );
            }
        }
        let mut q = d.prepare_host_dma(0, CAP)?;
        for (b, v) in expected.iter().enumerate() {
            unsafe {
                q.download(region(b as u32), 0, Noc::One)?;
            }
            let data = &q.buffer()?[..size];
            if let Some(off) = data.iter().zip(v).position(|(x, y)| x != y) {
                panic!(
                    "bank {b} job count {n}, {mode}, byte {off}: {} != {}",
                    data[off], v[off]
                );
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}
// Exercise the ordinary Device entry point as well as explicitly held
// plans. Verify immediately after each source change, including a chain
// across the 2 MiB aperture boundary and an invalid final descriptor.
fn automatic(d: &mut Device) -> Result<()> {
    let input = BASE + 2 * 1024 * 1024 - 128;
    let output = input + 0x40000;
    for n in [1usize, 2, 7, 65, 257, 1024] {
        let mut q = d.prepare_host_dma(0, CAP)?;
        let mut initial = Vec::new();
        for b in 0..8 {
            let mut v = vec![0xb3u8; 0x40000 + 64 * (n + 2)];
            for (i, word) in v[64..192].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *word = ((i as u32 + 1) ^ (b << 18) ^ (n as u32).wrapping_mul(0xb79d1351))
                    .to_le_bytes();
            }
            unsafe {
                q.upload_from(
                    &v,
                    Dram::new(b, input - 64, v.len() as u32).unwrap(),
                    Noc::Zero,
                )?;
            }
            initial.push(v);
        }
        drop(q);
        for phase in 0..4 {
            let mut jobs: Vec<_> = (0..n as u32)
                .map(|i| GddrCopy {
                    src: if i == 0 {
                        input + (phase % 2) * 64
                    } else {
                        output + (i - 1) * 64
                    },
                    dst: output + i * 64,
                    bytes_per_bank: 64,
                })
                .collect();
            if phase == 0 {
                jobs[n - 1].bytes_per_bank = 63;
            }
            let before = d.traffic();
            let start = Instant::now();
            let result = unsafe { d.copy_gddr_batch(&jobs) };
            let elapsed = start.elapsed().as_nanos();
            if phase == 0 {
                assert!(result.is_err());
                assert_eq!(d.traffic().arguments, before.arguments);
            } else {
                let active = result?.as_nanos();
                println!(
                    "8,{n},64,automatic,{phase},{elapsed},{active},{},1,{}",
                    if n == 1 {
                        0
                    } else {
                        n.next_multiple_of(4) * 16
                    },
                    elapsed as f64 / n as f64
                );
            }
            assert_eq!(
                (d.traffic().upload, d.traffic().download),
                (before.upload, before.download)
            );
            let mut q = d.prepare_host_dma(0, CAP)?;
            for (b, want) in initial.iter_mut().enumerate() {
                if phase != 0 {
                    let src = 64 + (phase as usize % 2) * 64;
                    for i in 0..n {
                        want.copy_within(src..src + 64, 0x40000 + 64 + i * 64);
                    }
                }
                unsafe {
                    q.download(
                        Dram::new(b as u32, input - 64, want.len() as u32).unwrap(),
                        0,
                        Noc::One,
                    )?;
                }
                if let Some(off) = q.buffer()?[..want.len()]
                    .iter()
                    .zip(want)
                    .position(|(a, b)| *a != *b)
                {
                    panic!("automatic {n} jobs, phase {phase}, bank {b}, byte {off}");
                }
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}
fn main() -> Result<()> {
    let quick = std::env::args().any(|x| x == "--quick");
    let mut d = Device::open()?;
    println!(
        "banks,jobs,max_bytes_per_bank,mode,trial,host_ns,active_ns,table_bytes,launches,host_per_job_ns"
    );
    if std::env::args().any(|x| x == "--automatic") {
        return automatic(&mut d);
    }
    for (n, len) in [
        (1, 64),
        (2, 64),
        (7, 256),
        (16, 1024),
        (65, 4160),
        (256, 1024),
        (1024, 64),
        (16, 32832),
        (7, 262208),
    ] {
        for b in [8, 3, 1] {
            if quick && (b != 8 || n > 16) {
                continue;
            }
            check(
                &mut d,
                b,
                n,
                len,
                if quick {
                    2
                } else if n > 128 {
                    8
                } else {
                    20
                },
            )?;
        }
    }
    Ok(())
}
