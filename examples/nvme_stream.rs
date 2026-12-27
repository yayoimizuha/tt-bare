//! HW lane only. nvme_stream [256|512|1024] [directory [second-directory]]
//! Use mount points on the intended SSDs. O_TMPFILE, O_DIRECT and
//! STATX_DIOALIGN are required. Reserves 64..192 MiB per bank at most.
//! Diagnostics refer to the Wave 3 PCI slots, not filesystem discovery.
use rustix::{
    fd::AsFd,
    fs::{Mode, OFlags, fsync, open},
    io::pwrite,
};
use std::{
    hash::{DefaultHasher, Hasher},
    thread,
    time::Instant,
};
use tt_bare::{Device, FileExtent, FileSchedule, PciState, Result, Tiles, dataflow::Dram};
const MIB: usize = 1 << 20;
const CAP: usize = 16 * MIB;
const BASE: usize = 64 * MIB;
fn pattern(file: usize, byte: usize) -> [u8; 8] {
    ((file as u64) << 40 | (byte / 8) as u64)
        .wrapping_mul(0x9e3779b97f4a7c15)
        .rotate_left(13)
        .to_le_bytes()
}
fn main() -> Result<()> {
    for id in ["0000:01:00.0", "0000:05:00.0"] {
        eprintln!(
            "{id} -> Blackhole {:?} (host staging only)",
            PciState::nvme_topology(id, "0000:0c:00.0")
        );
    }
    let mut args = std::env::args().skip(1);
    let mib = args
        .next()
        .map_or(256, |s| s.parse::<usize>().expect("size in MiB"));
    assert!(matches!(mib, 256 | 512 | 1024));
    let mut dirs: Vec<_> = args.collect();
    if dirs.is_empty() {
        dirs.push(".".into());
    }
    assert!(dirs.len() <= 2);
    let files = dirs
        .iter()
        .map(|dir| {
            open(
                dir.as_str(),
                OFlags::CLOEXEC | OFlags::TMPFILE | OFlags::DIRECT | OFlags::RDWR,
                Mode::RUSR | Mode::WUSR,
            )
        })
        .collect::<rustix::io::Result<Vec<_>>>()?;
    let total = mib * MIB;
    let expert = total / 8;
    let mut device = Device::open()?;
    let paths = device.gddr_paths()?;
    let mut dma = device.prepare_host_dma(paths[0].tile, CAP)?;
    let mut expected = Vec::new();
    for (id, f) in files.iter().enumerate() {
        let mut hash = DefaultHasher::new();
        for pos in (0..total / files.len()).step_by(CAP) {
            let buf = &mut dma.buffer()?[..CAP];
            for (i, w) in buf.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                *w = pattern(id, pos + i * 8);
            }
            for page in buf.as_chunks::<4096>().0 {
                hash.write(page);
            }
            assert_eq!(pwrite(f, &*buf, pos as u64)?, CAP);
        }
        fsync(f)?;
        expected.push(hash.finish());
    }
    eprintln!("temporary files in {dirs:?}, eight experts of {expert} bytes");
    println!("schedule,files,bytes,chunk,chunks,read_sum_ns,wall_ns,GB_s,hashes");
    for (j, chunk) in [MIB / 2, 2 * MIB, 4 * MIB].into_iter().enumerate() {
        for (k, mode) in [
            FileSchedule::Serial,
            FileSchedule::Overlap,
            FileSchedule::Pipelined { slots: 4 },
            FileSchedule::Pipelined { slots: 8 },
        ]
        .into_iter()
        .enumerate()
        {
            if mode.dma_bytes(chunk)? > CAP {
                continue;
            }
            let sources: Vec<_> = (0..total / chunk)
                .map(|i| {
                    let bank = (i * chunk / expert * 3 + j * 4 + k) % 8;
                    let p = paths[bank];
                    (
                        files[i % files.len()].as_fd(),
                        FileExtent {
                            offset: (i / files.len() * chunk) as u64,
                            dst: Dram::via(
                                bank as u32,
                                p.port as u32,
                                (BASE + i * chunk % expert) as u32,
                                chunk as u32,
                            )
                            .unwrap(),
                            noc: p.write,
                        },
                    )
                })
                .collect();
            dma.buffer()?.fill(0xc3);
            let before = dma.traffic();
            let start = Instant::now();
            let r = unsafe {
                dma.load_experts_with(&sources, chunk, mode, |jobs| {
                    if let [one] = jobs {
                        one.execute();
                        return;
                    }
                    thread::scope(|scope| {
                        let (first, others) = jobs.split_first_mut().unwrap();
                        for job in others {
                            // On thread creation failure the missing read aborts the group.
                            if thread::Builder::new()
                                .spawn_scoped(scope, move || job.execute())
                                .is_err()
                            {
                                return;
                            }
                        }
                        first.execute();
                    });
                })?
            };
            let ns = start.elapsed().as_nanos();
            assert_eq!(r.bytes, total as u64);
            assert_eq!(r.chunks, sources.len());
            assert_eq!(dma.traffic().upload - before.upload, total);
            let mut hashes = vec![DefaultHasher::new(); files.len()];
            for (i, (_, e)) in sources.iter().enumerate() {
                let id = i % files.len();
                dma.buffer()?[..chunk].fill(0x53);
                unsafe {
                    dma.download(e.dst, 0, paths[e.dst.bank() as usize].read)?;
                }
                let buf = &dma.buffer()?[..chunk];
                for page in buf.as_chunks::<4096>().0 {
                    hashes[id].write(page);
                }
                assert!(
                    buf.as_chunks::<8>()
                        .0
                        .iter()
                        .enumerate()
                        .all(|(n, w)| *w == pattern(id, e.offset as usize + 8 * n)),
                    "bad stripe {i}"
                );
            }
            let actual: Vec<_> = hashes.iter().map(Hasher::finish).collect();
            assert_eq!(actual, expected);
            println!(
                "{mode:?},{},{total},{chunk},{},{},{ns},{:.4},\"{actual:x?}\"",
                files.len(),
                r.chunks,
                r.reading.as_nanos(),
                total as f64 / ns as f64
            );
        }
    }
    drop(dma);
    device.verify_idle(Tiles::ALL)
}
