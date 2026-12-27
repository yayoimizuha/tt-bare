//! VRAM-to-VRAM copies on one to eight independent memory channels.
use super::*;
use crate::dataflow::Dram;
use alloc::vec::Vec;
use prepared::RetainedImage;

pub(super) fn transfer_image() -> crate::Kernel {
    bank_copy_image()
}

#[tt_bare_macros::kernel(zba_zbb)]
fn bank_copy(tile: u32, hart: u32, job: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    use tt::{Dram, Local, Noc};
    let bank = job & 7;
    let port = job >> 3 & 3;
    let read = if job & 32 == 0 { Noc::Zero } else { Noc::One };
    let dst = unsafe { (0xb038 as *const u32).read_volatile() };
    let len = unsafe { (0xb03c as *const u32).read_volatile() };
    let write = if dst & 1 == 0 { Noc::Zero } else { Noc::One };
    let scratch = Local::new(0x20000, 1048576).unwrap();
    unsafe {
        tt::transfers(tile, |q| {
            // A legal GDDR6 destination always starts above 64 MiB.
            // A zero address encodes a list held in the leader's L1.
            let list = dst & !63 == 0;
            if list {
                assert!(len > 1 && len <= 1024);
                let leader = job >> 6;
                if leader != tile {
                    let area = Local::new(0x10000, (len * 16 + 63) & !63).unwrap();
                    let peer = tt::Peer::new(leader, area).unwrap();
                    let e = q.read(read, peer, area).unwrap();
                    q.wait(e).unwrap();
                }
            }
            let count = if list { len } else { 1 };
            for i in 0..count {
                let (from, to, n) = if list {
                    let row = (0x10000 + i * 16) as *const u32;
                    let a = row.read_volatile();
                    let b = row.add(1).read_volatile();
                    let n = row.add(2).read_volatile();
                    assert_eq!(row.add(3).read_volatile(), !(a ^ b ^ n ^ i));
                    (a, b, n)
                } else {
                    (job & !63, dst & !63, len)
                };
                let src = Dram::via(bank, port, from, n).unwrap();
                let dest = Dram::via(bank, port, to, n).unwrap();
                q.copy_gddr(read, src, write, dest, scratch).unwrap();
            }
            len
        })
    }
}

/// A same-bank copy. Apply the same byte offsets and length to every
/// selected bank. The source and destination of this operation must be
/// disjoint. A later operation can depend on an earlier destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GddrCopy {
    pub src: u32,
    pub dst: u32,
    pub bytes_per_bank: u32,
}
impl GddrCopy {
    /// L1 space for 1024 16-byte commands on each participating worker.
    pub const MAX_BATCH: usize = 1024;
}
fn check_batch(jobs: &[GddrCopy]) -> Result<u64> {
    if !(1..=GddrCopy::MAX_BATCH).contains(&jobs.len()) {
        return Err(Error::other("expected 1..=1024 GDDR6 copies"));
    }
    let mut bytes = 0u64;
    for job in jobs {
        check_bounds(job.src, job.dst, job.bytes_per_bank)?;
        bytes += u64::from(job.bytes_per_bank);
    }
    Ok(bytes)
}
fn table(jobs: &[GddrCopy]) -> Vec<u32> {
    let mut words = Vec::with_capacity(jobs.len().next_multiple_of(4) * 4);
    for (
        i,
        &GddrCopy {
            src,
            dst,
            bytes_per_bank: n,
        },
    ) in jobs.iter().enumerate()
    {
        words.extend([src, dst, n, !(src ^ dst ^ n ^ i as u32)]);
    }
    words.resize(words.len().next_multiple_of(16), 0);
    words
}

fn check_bounds(src: u32, dst: u32, len: u32) -> Result<()> {
    if Dram::new(0, src, len).is_err() || Dram::new(0, dst, len).is_err() || src.abs_diff(dst) < len
    {
        return Err(Error::other(
            "expected disjoint 64-byte-aligned GDDR6 ranges",
        ));
    }
    Ok(())
}
fn encode(paths: &[GddrPath]) -> Result<(Tiles, [[u32; 2]; TILES])> {
    let tiles = Tiles::new(paths.iter().map(|p| p.tile))?;
    let mut flags = [[0; 2]; TILES];
    let mut mask = 0u32;
    for p in paths {
        if p.port >= 3 || p.bank >= 8 || mask & (1 << p.bank) != 0 {
            return Err(Error::other("invalid GDDR6 port or duplicate/invalid bank"));
        }
        mask |= 1 << p.bank;
        flags[p.tile] = [
            p.bank as u32 | (p.port as u32) << 3 | (p.read as u32) << 5,
            p.write as u32,
        ];
    }
    Ok((tiles, flags))
}

/// One staged kernel with a fixed set of banks. No persistent firmware.
/// The per-bank addresses and byte count can change at every call.
pub struct PreparedGddrCopy<'a> {
    image: PreparedKernel<'a>,
    flags: [[u32; 2]; TILES],
    tiles: Tiles,
    cached: Vec<GddrCopy>,
}
impl Device {
    /// Cache the measured default mapping for this handle. Reopening the
    /// device (including after a reset) always discards the mapping.
    pub fn gddr_paths(&mut self) -> Result<[GddrPath; 8]> {
        self.healthy()?;
        if let Some(paths) = self.bank_paths {
            return Ok(paths);
        }
        let paths = self.discover_gddr_paths()?;
        self.bank_paths = Some(paths);
        Ok(paths)
    }

    /// Use a subset or custom placement by passing explicit paths. Each
    /// worker and each bank may occur only once. The image uses the selected
    /// tiles' boot and mailbox areas and 0x20000..0x120000 in L1.
    /// Lists also reserve 0x10000..0x14000 on each selected worker.
    pub fn prepare_gddr_copy(&mut self, paths: &[GddrPath]) -> Result<PreparedGddrCopy<'_>> {
        let (tiles, flags) = encode(paths)?;
        // A sparse bank map can span several extra table lines per
        // rectangle. Use one 64-byte mailbox per bank in both modes.
        self.reserve_launch_windows(tiles)?;
        // Both launch methods check bounds and require exclusive ranges.
        let (image, _) = self.prepare_retained(tiles, RetainedImage::Gddr)?;
        Ok(PreparedGddrCopy {
            image,
            flags,
            tiles,
            cached: Vec::new(),
        })
    }

    /// Copy a list in one launch with automatic placement. Check every
    /// command before staging. Each bank observes the given order.
    ///
    /// # Safety
    /// Own all ranges on all eight banks, with no concurrent accesses.
    /// The selected workers' L1, including the list, must be disposable.
    pub unsafe fn copy_gddr_batch(&mut self, jobs: &[GddrCopy]) -> Result<Duration> {
        let total = check_batch(jobs)?;
        let paths = self.gddr_paths()?;
        self.prepare_gddr_copy(&paths)?.checked_batch(jobs, total)
    }

    /// Copy the same byte range in all eight banks, preserving placement.
    /// Return the time from the first start signal through completion.
    ///
    /// # Safety
    /// Own the ranges and synchronize other agents before this call.
    /// The chosen workers' L1 scratch and code must be disposable.
    pub unsafe fn copy_gddr(
        &mut self,
        src: u32,
        dst: u32,
        bytes_per_bank: u32,
    ) -> Result<Duration> {
        check_bounds(src, dst, bytes_per_bank)?;
        let paths = self.gddr_paths()?;
        unsafe {
            self.prepare_gddr_copy(&paths)?
                .copy(src, dst, bytes_per_bank)
        }
    }
}
impl PreparedGddrCopy<'_> {
    pub fn last_launch(&self) -> LaunchStats {
        self.image.last_launch()
    }
    pub fn traffic(&self) -> Traffic {
        self.image.traffic()
    }

    /// Copy 1 to 1024 regions per bank with one direct reset launch.
    /// All commands are checked before any are sent. A write completes
    /// before the next read on that bank. There is no cross-bank barrier
    /// within a list. Repeating a list reuses its verified L1 table.
    ///
    /// # Safety
    /// Own the specified ranges and all selected workers' scratch, including
    /// 0x10000..0x14000. Synchronize any other agents first.
    pub unsafe fn copy_batch(&mut self, jobs: &[GddrCopy]) -> Result<Duration> {
        self.checked_batch(jobs, check_batch(jobs)?)
    }
    fn checked_batch(&mut self, jobs: &[GddrCopy], bytes: u64) -> Result<Duration> {
        if let [x] = jobs {
            return unsafe { self.copy(x.src, x.dst, x.bytes_per_bank) };
        }
        let leader = self.tiles.0.trailing_zeros() as usize;
        if self.cached != jobs {
            self.cached.clear();
            let begin = Instant::now();
            let expected = table(jobs);
            let mut got = alloc::vec![0u32;expected.len()];
            let d = &mut self.image.device;
            d.healthy()?;
            d.put(tile(leader), 0x10000, super::bytes(&expected))?;
            d.traffic.arguments += expected.len() * 4;
            d.burst(tile(leader), 0x10000, &mut got)?;
            if got != expected {
                return Err(d.transport_failure(Error::other("GDDR6 copy list mismatch")));
            }
            self.cached.extend_from_slice(jobs);
            self.image.extra_arguments = begin.elapsed();
        }
        let flags = &self.flags;
        let n = jobs.len() as u32;
        // Even a valid list can move more than a terabyte per bank.
        let timeout = Duration::from_secs(3 + bytes / (8 << 30));
        let out = self.image.run_bank_words(
            |i| [(leader as u32) << 6 | flags[i][0], flags[i][1], n],
            timeout,
        )?;
        self.finish(&out, n)
    }

    /// Both offsets and the byte count must be multiples of 64. A count
    /// of zero and overlapping ranges fail before any data transfer.
    ///
    /// # Safety
    /// Own the ranges on all selected banks, with no concurrent access
    /// by other agents. The source must be ready before launch.
    pub unsafe fn copy(&mut self, src: u32, dst: u32, bytes_per_bank: u32) -> Result<Duration> {
        check_bounds(src, dst, bytes_per_bank)?;
        let flags = &self.flags;
        let out = self.image.run_bank_words(
            |i| [src | flags[i][0], dst | flags[i][1], bytes_per_bank],
            Duration::from_secs(3),
        )?;
        self.finish(&out, bytes_per_bank)
    }
    fn finish(&mut self, out: &[[u32; 5]; TILES], expected: u32) -> Result<Duration> {
        for i in self.tiles.indices() {
            if out[i] != [expected, 0, 0, 0, 0] {
                return Err(self
                    .image
                    .device
                    .transport_failure(Error::other("GDDR6 copy completion mismatch")));
            }
        }
        self.image.retain_image(RetainedImage::Gddr);
        let stats = self.last_launch();
        Ok(stats.signal + stats.wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataflow::Noc;
    #[test]
    fn validate_entire_list_and_table() {
        let job = GddrCopy {
            src: 1 << 26,
            dst: 1 << 30,
            bytes_per_bank: 1 << 23,
        };
        let mut jobs = [job; GddrCopy::MAX_BATCH + 1];
        assert!(check_batch(&[]).is_err());
        assert!(check_batch(&jobs).is_err());
        assert_eq!(check_batch(&jobs[1..]).unwrap(), 8u64 << 30);
        for n in [1, 2, 3, 4, 5, 63, 65, 1024] {
            let v = table(&jobs[..n]);
            assert_eq!(v.len(), n.next_multiple_of(4) * 4);
            assert!(v[n * 4..].iter().all(|&x| x == 0));
            for (i, r) in v.as_chunks::<4>().0.iter().take(n).enumerate() {
                assert_eq!(
                    r,
                    &[
                        job.src,
                        job.dst,
                        job.bytes_per_bank,
                        !(job.src ^ job.dst ^ job.bytes_per_bank ^ i as u32)
                    ]
                );
            }
        }
        jobs[1023].src = job.dst;
        assert!(check_batch(&jobs[..1024]).is_err());
    }
    #[test]
    fn copy_checks_before_launch() {
        let a = 64 * 1024 * 1024;
        for (src, dst, n) in [
            (a, a + 64, 0),
            (a - 64, a, 64),
            (a, a + 64, 128),
            (a + 64, a, 128),
            (a, a, 64),
            (a, a + 65, 64),
            (a, a + 128, 65),
            (a, u32::MAX - 63, 64),
            (a, 4_000_000_000 - 64, 128),
        ] {
            assert!(check_bounds(src, dst, n).is_err());
        }
        check_bounds(a, a + 64, 64).unwrap();
        check_bounds(4_000_000_000 - 64, a, 64).unwrap();
        let p = GddrPath {
            tile: 119,
            bank: 7,
            port: 2,
            read: Noc::One,
            write: Noc::Zero,
        };
        assert_eq!(encode(&[p]).unwrap().1[119], [55, 0]);
        assert!(encode(&[]).is_err());
        for other in [
            GddrPath { tile: 12, ..p },
            GddrPath { bank: 0, ..p },
            GddrPath {
                tile: 11,
                bank: 0,
                port: 3,
                ..p
            },
            GddrPath {
                tile: 11,
                bank: 8,
                ..p
            },
        ] {
            assert!(encode(&[p, other]).is_err());
        }
    }
}
