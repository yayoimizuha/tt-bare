//! M03. O_DIRECT -> coherent host slots -> GDDR6. Creates an unnamed
//! 256 MiB file in the working directory. Uses application memory at
//! 64..96 MiB in each bank. No raw device access.
use rustix::{
    fs::{Mode, OFlags, fsync, open},
    io::pwrite,
    time::{ClockId, clock_gettime},
};
use std::time::Instant;
use tt_bare::{Device, FileExtent, FileSchedule, Result, Tiles, dataflow::Dram};

const MIB: usize = 1 << 20;
const CAP: usize = 16 * MIB;
const STRIPE: usize = 32 * MIB;
const BASE: u32 = 0x4000000;
fn cpu() -> u64 {
    let t = clock_gettime(ClockId::ThreadCPUTime);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
fn disk() -> u64 {
    std::fs::read_to_string("/proc/thread-self/io")
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("read_bytes: "))
        .unwrap()
        .parse()
        .unwrap()
}
fn pattern(idx: u64) -> [u8; 8] {
    idx.wrapping_mul(0x9e3779b97f4a7c15)
        .rotate_left(13)
        .to_le_bytes()
}
fn main() -> Result<()> {
    let arg = |s: &str, d: usize| {
        std::env::args()
            .find_map(|x| x.strip_prefix(s).map(|v| v.parse().unwrap()))
            .unwrap_or(d)
    };
    let trials = arg("--trials=", 3);
    let smoke = std::env::args().any(|x| x == "--smoke");
    let sweep = std::env::args().any(|x| x == "--sweep");
    let mib = arg("--expert-mib=", if smoke { 2 } else { 32 });
    let kib = arg("--chunk-kib=", 2048);
    let top = arg("--top=", 8);
    assert!((1..=32).contains(&mib) && (1..=8).contains(&top) && (1..=256).contains(&trials));
    assert!((4..=8192).contains(&kib) && kib.is_multiple_of(4));
    let f = open(
        ".",
        OFlags::CLOEXEC | OFlags::TMPFILE | OFlags::DIRECT | OFlags::RDWR,
        Mode::RUSR | Mode::WUSR,
    )?;
    let mut d = Device::open()?;
    let paths = d.gddr_paths()?;
    let allocated = Instant::now();
    d.reserve_host_dma(CAP)?;
    let allocation_ns = allocated.elapsed().as_nanos();
    let stage = Instant::now();
    let mut q = d.prepare_host_dma(paths[0].tile, CAP)?;
    eprintln!(
        "allocation_ns={allocation_ns} stage_ns={} capacity={CAP}",
        stage.elapsed().as_nanos()
    );
    let bank_len = if smoke { 2 * MIB } else { STRIPE };
    assert!(mib * MIB <= bank_len);
    let size = 8 * bank_len;
    for pos in (0..size).step_by(CAP) {
        let buf = &mut q.buffer()?[..CAP];
        for (i, word) in buf.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            *word = pattern((pos / 8 + i) as u64);
        }
        assert_eq!(pwrite(&f, &*buf, pos as u64)?, CAP);
    }
    fsync(&f)?;
    let schedule = [FileSchedule::Serial, FileSchedule::Overlap];
    let chunks = if sweep {
        vec![64, 128, 256, 512, 1024, 2048, 4096, 8192]
    } else {
        vec![kib]
    };
    let extent = |i: usize, b: usize, n: usize| FileExtent {
        offset: (i * bank_len) as u64,
        dst: Dram::via(b as u32, paths[b].port as u32, BASE, n as u32).unwrap(),
        noc: paths[b].write,
    };
    let bad = extent(8, 0, 4096);
    let dup = extent(0, 0, 4096);
    let before = q.traffic();
    for extents in [&[bad][..], &[dup, dup][..]] {
        assert!(unsafe { q.load_file(&f, extents, 4096, schedule[1]) }.is_err());
    }
    assert_eq!(q.traffic().arguments, before.arguments);
    println!(
        "schedule,top,extent_bytes,chunk,trial,bytes,chunks,disk_bytes,read_ns,host_ns,cpu_ns,cpu_pct,gb_s"
    );
    for trial in 0..trials {
        for (j, _) in chunks.iter().enumerate() {
            let chunk = chunks[(trial * 3 + j) % chunks.len()] * 1024;
            for s in 0..2 {
                let mode = schedule[(s + trial + j) % 2];
                // Rotate and permute the requested experts and physical destinations.
                let n = if smoke { mib * MIB - 4096 } else { mib * MIB };
                let extents: Vec<_> = (0..top)
                    .map(|k| extent((5 * k + trial + s + 2 * j) % 8, (k * 3 + trial) % 8, n))
                    .collect();
                q.buffer()?.fill(0xc3);
                let before = q.traffic();
                let io = disk();
                let cpu0 = cpu();
                let start = Instant::now();
                let r = unsafe { q.load_file(&f, &extents, chunk, mode)? };
                let ns = start.elapsed().as_nanos();
                let used = cpu() - cpu0;
                let bytes = disk() - io;
                assert!(ns >= r.elapsed.as_nanos());
                assert_eq!(r.bytes as usize, n * top);
                assert_eq!(r.chunks, n.div_ceil(chunk) * top);
                assert_eq!(q.traffic().upload - before.upload, n * top);
                assert_eq!(q.traffic().download, before.download);
                assert!(
                    bytes >= r.bytes,
                    "kernel did not charge the file reads to this thread"
                );
                for e in &extents {
                    for off in (0..n).step_by(CAP) {
                        let len = (n - off).min(CAP);
                        let src = e.dst.slice(off as u32, len as u32).unwrap();
                        q.buffer()?[..len].fill(0x53);
                        unsafe {
                            q.download(src, 0, paths[src.bank() as usize].read)?;
                        }
                        let out = &q.buffer()?[..len];
                        let first = (e.offset + off as u64) / 8;
                        assert!(
                            out.as_chunks::<8>()
                                .0
                                .iter()
                                .enumerate()
                                .all(|(i, word)| *word == pattern(first + i as u64)),
                            "file offset {} bank {} pos {off}",
                            e.offset,
                            e.dst.bank()
                        );
                    }
                }
                println!(
                    "{mode:?},{top},{n},{chunk},{trial},{},{},{bytes},{},{ns},{used},{:.3},{:.6}",
                    r.bytes,
                    r.chunks,
                    r.reading.as_nanos(),
                    100. * used as f64 / ns as f64,
                    r.bytes as f64 / ns as f64
                );
            }
        }
    }
    drop(q);
    d.verify_idle(Tiles::ALL)
}
