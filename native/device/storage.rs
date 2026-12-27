//! Load selected file ranges in GDDR6-native order. Linux O_DIRECT reads
//! into the same coherent pages BRISC reads on PCIe. This is host staging,
//! not a peer DMA operation and does not require a storage kernel module.
use super::*;
use crate::dataflow::{Dram, Noc};
use alloc::{collections::BTreeMap, vec::Vec};
use rustix::fd::{AsRawFd, BorrowedFd};
use rustix::{
    fd::AsFd,
    fs::{AtFlags, StatxFlags, fcntl_getfl, statx},
    io::{Errno, pread},
};
const PAGE: usize = 4096;

/// A range of a direct-I/O file. Its length comes from the destination.
/// Repeated sources are allowed. Destinations must be disjoint.
#[derive(Clone, Copy, Debug)]
pub struct FileExtent {
    pub offset: u64,
    pub dst: Dram,
    pub noc: Noc,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileSchedule {
    Serial,
    #[default]
    Overlap,
    /// Two alternating groups of slots. Each group is uploaded as one
    /// contiguous scatter list per NoC run. Use load_experts_with to
    /// dispatch reads concurrently. An odd slot goes to the first group.
    Pipelined {
        slots: usize,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FileReport {
    pub bytes: u64,
    pub chunks: usize,
    /// Wall time from validation until all GDDR6 writes are acknowledged.
    pub elapsed: Duration,
    /// Sum of wall times of pread calls, including waiting for storage.
    /// Concurrent reads can sum to more than elapsed.
    pub reading: Duration,
}

impl FileSchedule {
    /// Required coherent bytes. Start tuning at 2 MiB x 4 slots for
    /// two drives, then sweep on the actual filesystem and expert sizes.
    pub fn dma_bytes(self, chunk: usize) -> Result<usize> {
        let slots = match self {
            Self::Serial => 1,
            Self::Overlap => 2,
            Self::Pipelined { slots } if (3..=512).contains(&slots) => slots,
            _ => return Err(Error::other("pipeline needs 3..=512 slots")),
        };
        if chunk == 0 || !chunk.is_multiple_of(PAGE) || chunk > (256 << 20) / slots {
            return Err(Error::other("invalid DMA slot size or capacity"));
        }
        Ok(chunk * slots)
    }
}
fn validate(
    extents: impl IntoIterator<Item = (FileExtent, u64)>,
    chunk: usize,
    capacity: usize,
    schedule: FileSchedule,
) -> Result<()> {
    if schedule.dma_bytes(chunk)? > capacity {
        return Err(Error::other("insufficient DMA capacity"));
    }
    let mut ranges = Vec::new();
    for (FileExtent { offset, dst, .. }, len) in extents {
        let bytes = dst.bytes();
        if !offset.is_multiple_of(PAGE as u64)
            || !bytes.is_multiple_of(PAGE as u32)
            || len > i64::MAX as u64
            || offset > len
            || bytes as u64 > len - offset
        {
            return Err(Error::other(
                "file extent outside file or not 4 KiB aligned",
            ));
        }
        ranges.push((dst.bank(), dst.address(), dst.address() + bytes));
    }
    if ranges.is_empty() {
        return Err(Error::other("empty expert batch"));
    }
    ranges.sort_unstable();
    if ranges
        .windows(2)
        .any(|w| w[0].0 == w[1].0 && w[0].2 > w[1].1)
    {
        return Err(Error::other("overlapping file load destinations"));
    }
    Ok(())
}

fn check_file(fd: impl AsFd) -> Result<u64> {
    let flags = fcntl_getfl(&fd)?;
    if !flags.contains(OFlags::DIRECT) || flags.contains(OFlags::WRONLY) {
        return Err(Error::other(
            "file must be readable and opened with O_DIRECT",
        ));
    }
    let mask = StatxFlags::SIZE | StatxFlags::DIOALIGN;
    let s = statx(&fd, "", AtFlags::EMPTY_PATH, mask)?;
    if s.stx_mask & mask.bits() != mask.bits()
        || s.stx_dio_mem_align == 0
        || s.stx_dio_offset_align == 0
        || !PAGE.is_multiple_of(s.stx_dio_mem_align as usize)
        || !PAGE.is_multiple_of(s.stx_dio_offset_align as usize)
    {
        return Err(Error::other(
            "file does not report compatible direct I/O alignment",
        ));
    }
    Ok(s.stx_size)
}

fn read(fd: impl AsFd, offset: u64, dst: &mut [u8], report: &mut FileReport) -> Result<()> {
    let start = Instant::now();
    let n = loop {
        match pread(&fd, &mut *dst, offset) {
            Err(Errno::INTR) => continue,
            other => break other?,
        }
    };
    report.reading += start.elapsed();
    // Never send stale bytes after truncation, I/O errors or a short read.
    complete(offset, n, dst.len())
}
fn complete(offset: u64, n: usize, expected: usize) -> Result<()> {
    if n != expected {
        return Err(Error::other(format!(
            "short direct read at {offset}, {n}/{} bytes",
            expected
        )));
    }
    Ok(())
}

/// A single-use read into an exclusive slot. The dispatcher can only
/// execute it, never change the target, descriptor or completion status.
pub struct SlotRead<'a> {
    fd: BorrowedFd<'a>,
    offset: u64,
    dst: &'a mut [u8],
    outcome: Option<Result<()>>,
    stats: FileReport,
}
impl SlotRead<'_> {
    pub fn execute(&mut self) {
        if self.outcome.is_none() {
            self.outcome = Some(read(self.fd, self.offset, self.dst, &mut self.stats));
        }
    }
}

type Source<'a> = (BorrowedFd<'a>, FileExtent);

fn fill(
    buf: &mut [u8],
    pieces: &[Source<'_>],
    report: &mut FileReport,
    dispatch: &mut impl FnMut(&mut [SlotRead<'_>]),
) -> Result<()> {
    let mut rest = buf;
    let mut jobs = Vec::with_capacity(pieces.len());
    for &(fd, e) in pieces {
        let (dst, tail) = rest
            .split_at_mut_checked(e.dst.bytes() as usize)
            .ok_or_else(|| Error::other("short DMA group buffer"))?;
        rest = tail;
        jobs.push(SlotRead {
            fd,
            offset: e.offset,
            dst,
            outcome: None,
            stats: FileReport::default(),
        });
    }
    dispatch(&mut jobs);
    for job in jobs {
        report.reading += job.stats.reading;
        job.outcome
            .ok_or_else(|| Error::other("missing direct read"))??;
    }
    Ok(())
}

// Pack tails tightly so each NoC run is a contiguous host scatter upload.
fn groups<'a>(
    sources: &[Source<'a>],
    chunk: usize,
    slots: usize,
) -> impl Iterator<Item = (usize, Vec<Source<'a>>)> {
    let mut pieces = sources.iter().flat_map(move |&(fd, e)| {
        let bytes = e.dst.bytes() as usize;
        (0..bytes).step_by(chunk).map(move |i| {
            (
                fd,
                FileExtent {
                    offset: e.offset + i as u64,
                    dst: e.dst.slice(i as u32, chunk.min(bytes - i) as u32).unwrap(),
                    ..e
                },
            )
        })
    });
    let split = slots.div_ceil(2);
    let mut base = 0;
    core::iter::from_fn(move || {
        let width = if base == 0 { split } else { slots - split };
        let group: Vec<_> = pieces.by_ref().take(width).collect();
        let pos = base;
        base = if slots > 1 && base == 0 {
            split * chunk
        } else {
            0
        };
        (!group.is_empty()).then_some((pos, group))
    })
}

// Only advance after both the upload and the entire prefetch succeed.
// Keep at most two groups of descriptors independent of total file size.
fn pipeline<'a>(
    sources: &[Source<'a>],
    chunk: usize,
    slots: usize,
    mut step: impl FnMut(usize, &[Source<'a>], bool, usize, &[Source<'a>]) -> Result<()>,
) -> Result<()> {
    let mut groups = groups(sources, chunk, slots).peekable();
    let mut ready = false;
    while let Some((base, group)) = groups.next() {
        let (next_base, next) = match groups.peek() {
            Some((pos, g)) if slots > 1 => (*pos, g.as_slice()),
            _ => (0, &[][..]),
        };
        step(base, &group, ready, next_base, next)?;
        ready = !next.is_empty();
    }
    Ok(())
}

fn group_bytes(group: &[Source<'_>]) -> usize {
    group.iter().map(|(_, e)| e.dst.bytes() as usize).sum()
}

// Adjacent stripes of one expert need no L1 scatter descriptor, even
// when their source FDs differ. The caller already separated NoCs.
fn upload_spans(run: &[Source<'_>]) -> Vec<Dram> {
    let mut spans: Vec<Dram> = Vec::with_capacity(run.len());
    for &(_, e) in run {
        let dst = e.dst;
        if let Some(prev) = spans.last_mut()
            && prev.bank() == dst.bank()
            && prev.port() == dst.port()
            && prev.address() + prev.bytes() == dst.address()
        {
            *prev = Dram::via(
                prev.bank(),
                prev.port(),
                prev.address(),
                prev.bytes() + dst.bytes(),
            )
            .unwrap();
        } else {
            spans.push(dst);
        }
    }
    spans
}

impl HostDma<'_> {
    /// Load an O_DIRECT file using positional reads. File offsets, lengths
    /// and chunk sizes must be 4 KiB multiples compatible with STATX_DIOALIGN.
    /// On error discard all destinations, even if some writes completed.
    ///
    /// # Safety
    /// Own all destination spans exclusively and keep input contents and
    /// open flags stable until return. Publish only after success.
    pub unsafe fn load_file(
        &mut self,
        fd: impl AsFd,
        extents: &[FileExtent],
        chunk: usize,
        schedule: FileSchedule,
    ) -> Result<FileReport> {
        let sources: Vec<_> = extents.iter().map(|&e| (fd.as_fd(), e)).collect();
        unsafe { self.load_experts(&sources, chunk, schedule) }
    }

    /// An expert batch in submission order. Interleave chunk-sized extents
    /// from different drives to stripe an expert. Ports alias within a bank.
    /// Uses synchronous reads during the previous group's last upload.
    ///
    /// # Safety
    /// Same ownership and publication requirements as load_file for all files.
    pub unsafe fn load_experts(
        &mut self,
        sources: &[(BorrowedFd<'_>, FileExtent)],
        chunk: usize,
        schedule: FileSchedule,
    ) -> Result<FileReport> {
        unsafe {
            self.load_experts_with(sources, chunk, schedule, |jobs| {
                jobs.iter_mut().for_each(SlotRead::execute)
            })
        }
    }

    /// Each source is a (BorrowedFd, FileExtent) pair. Dispatch every
    /// SlotRead via execute before returning, e.g. on scoped threads.
    /// Serial and Overlap dispatch one read at a time. Pipelined dispatches
    /// up to ceil(slots/2) together. No worker may outlive the callback.
    /// A short or missing read suppresses the entire affected group.
    ///
    /// # Safety
    /// Same requirements as load_file. Keep the dispatcher non-panicking
    /// and bounded by the launch timeout (3 seconds) during overlap.
    pub unsafe fn load_experts_with(
        &mut self,
        sources: &[(BorrowedFd<'_>, FileExtent)],
        chunk: usize,
        schedule: FileSchedule,
        mut dispatch: impl FnMut(&mut [SlotRead<'_>]),
    ) -> Result<FileReport> {
        let start = Instant::now();
        let mut report = FileReport::default();
        let mut lengths = BTreeMap::new();
        for &(fd, _) in sources {
            if let alloc::collections::btree_map::Entry::Vacant(v) = lengths.entry(fd.as_raw_fd()) {
                v.insert(check_file(fd)?);
            }
        }
        validate(
            sources.iter().map(|(fd, e)| (*e, lengths[&fd.as_raw_fd()])),
            chunk,
            self.buffer()?.len(),
            schedule,
        )?;
        let slots = schedule.dma_bytes(chunk)? / chunk;
        pipeline(
            sources,
            chunk,
            slots,
            |base, group, ready, next_base, next| {
                let bytes = group_bytes(group);
                if !ready {
                    fill(
                        &mut self.buffer()?[base..base + bytes],
                        group,
                        &mut report,
                        &mut dispatch,
                    )?;
                }
                let mut pos = base;
                for run in group.chunk_by(|a, b| a.1.noc == b.1.noc) {
                    let spans = upload_spans(run);
                    let noc = run[0].1.noc;
                    let end = pos + group_bytes(run);
                    if end == base + bytes && !next.is_empty() {
                        let mut io = None;
                        // Drain the active upload before propagating read errors.
                        let local = next_base..next_base + group_bytes(next);
                        let task = |buf: &mut [u8]| {
                            io = Some(fill(buf, next, &mut report, &mut dispatch));
                        };
                        unsafe {
                            if let [span] = spans.as_slice() {
                                self.transfer_while(true, pos as u32, *span, noc, local, task)?;
                            } else {
                                self.transfer_batch_while(
                                    true, pos as u32, &spans, noc, local, task,
                                )?;
                            }
                        }
                        io.ok_or_else(|| Error::other("missing prefetch"))??;
                    } else {
                        unsafe {
                            self.upload_batch(pos as u32, &spans, noc)?;
                        }
                    }
                    pos = end;
                }
                report.bytes += bytes as u64;
                report.chunks += group.len();
                Ok(())
            },
        )?;
        report.elapsed = start.elapsed();
        Ok(report)
    }
}

#[cfg(test)]
#[test]
fn file_ranges_and_aliases() {
    fn validate(r: &[FileExtent], len: u64, c: usize, cap: usize, s: FileSchedule) -> Result<()> {
        self::validate(r.iter().map(|&e| (e, len)), c, cap, s)
    }
    let base = 0x4000000;
    let extent = |bank, port, off, len| FileExtent {
        offset: 0,
        dst: Dram::via(bank, port, base + off, len).unwrap(),
        noc: Noc::Zero,
    };
    let a = extent(0, 0, 0, 8192);
    let b = extent(0, 2, 8192, 4096);
    let c = extent(1, 2, 4096, 4096);
    let check = |ranges: &[FileExtent]| validate(ranges, 8192, 4096, 8192, FileSchedule::Overlap);
    assert!(check(&[b, a, c]).is_ok());
    assert!(check(&[]).is_err());
    assert!(check(&[a, b, extent(0, 1, 4096, 4096)]).is_err());
    assert!(check(&[FileExtent { offset: 4096, ..a }]).is_err());
    assert!(
        check(&[FileExtent {
            offset: u64::MAX - 4095,
            ..b
        }])
        .is_err()
    );
    assert!(check(&[FileExtent { offset: 64, ..b }]).is_err());
    assert!(check(&[extent(0, 0, 0, 64)]).is_err());
    for chunk in [0, 64, 4097, 8192, usize::MAX] {
        assert!(validate(&[a], 8192, chunk, 8192, FileSchedule::Overlap).is_err());
    }
    assert!(validate(&[a], 8192, 8192, 8192, FileSchedule::Serial).is_ok());
    let d = c.dst.slice(64, 4032).unwrap();
    assert_eq!(
        (d.bank(), d.port(), d.address(), d.bytes()),
        (1, 2, base + 4160, 4032)
    );
    assert!(d.slice(64, 4032).is_err());
    assert!(d.slice(u32::MAX - 63, 64).is_err());
    assert!(d.slice(0, 0).is_err());
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    fn expert(bank: u32, pages: u32) -> FileExtent {
        FileExtent {
            offset: 0,
            dst: Dram::new(bank, 64 << 20, pages * 4096).unwrap(),
            noc: if bank == 0 { Noc::Zero } else { Noc::One },
        }
    }
    #[test]
    fn capacity_and_cross_file_validation() {
        for slots in [0, 1, 2, 513, usize::MAX] {
            assert!(FileSchedule::Pipelined { slots }.dma_bytes(PAGE).is_err());
        }
        let s = FileSchedule::Pipelined { slots: 4 };
        assert_eq!(s.dma_bytes(64 << 20).unwrap(), 256 << 20);
        assert!(s.dma_bytes((64 << 20) + PAGE).is_err());
        let a = expert(0, 2);
        let b = expert(1, 1);
        let check = |b, len, cap| validate([(a, 8192), (b, len)], PAGE, cap, s);
        assert!(check(b, 4096, 16384).is_ok());
        assert!(check(b, 4095, 16384).is_err());
        assert!(check(b, 4096, 16383).is_err());
        assert!(
            check(
                FileExtent {
                    dst: Dram::via(0, 2, (64 << 20) + 4096, 4096).unwrap(),
                    ..b
                },
                4096,
                16384
            )
            .is_err()
        );
    }
    #[test]
    fn alternating_groups_pack_tails() {
        let f = open("Cargo.toml", OFlags::RDONLY, Mode::empty()).unwrap();
        assert!(check_file(&f).is_err());
        let sources = [(f.as_fd(), expert(0, 17)), (f.as_fd(), expert(1, 8))];
        let chunk = 3 * PAGE;
        for slots in [1, 2, 3, 4, 5, 8, 512] {
            let mut total = 0;
            let mut count = 0;
            pipeline(&sources, chunk, slots, |base, g, ready, other, next| {
                assert_eq!(ready, total != 0 && slots > 1);
                let end = base + group_bytes(g);
                for run in g.chunk_by(|a, b| a.1.noc == b.1.noc) {
                    let spans = upload_spans(run);
                    assert_eq!(spans.len(), 1);
                    assert_eq!(spans[0].bytes() as usize, group_bytes(run));
                }
                assert!(end <= chunk * slots);
                assert!(next.is_empty() || end <= other || other + group_bytes(next) <= base);
                for (_, e) in g {
                    assert_eq!(e.dst.address() as u64, (64 << 20) + e.offset);
                    assert_eq!(e.offset as usize, total % (17 * PAGE));
                    assert!(e.dst.bytes() as usize <= chunk);
                    total += e.dst.bytes() as usize;
                    count += 1;
                }
                Ok(())
            })
            .unwrap();
            assert_eq!((total, count), (25 * PAGE, 9));
        }
    }
    #[test]
    fn failed_prefetch_stops_before_stale_upload() {
        let f = open("Cargo.toml", OFlags::RDONLY, Mode::empty()).unwrap();
        let sources = [(f.as_fd(), expert(0, 7))];
        let mut report = FileReport::default();
        let mut buf = [0xa5; PAGE * 2];
        let mut uploads = 0;
        let mut published = false;
        let result = pipeline(&sources, PAGE, 4, |_, group, _, _, next| {
            uploads += group.len();
            // Simulate a completed upload and a short second prefetch slot.
            fill(&mut buf, next, &mut report, &mut |jobs| {
                for (i, job) in jobs.iter_mut().enumerate() {
                    job.outcome = Some(complete(job.offset, PAGE - i, PAGE));
                }
            })
        })
        .map(|()| published = true);
        assert!(result.is_err() && !published);
        assert_eq!(uploads, 2);
        assert!(fill(&mut buf, &sources, &mut report, &mut |_| {}).is_err());
        let one = [(f.as_fd(), expert(0, 1))];
        assert!(
            fill(&mut buf, &one, &mut report, &mut |_| {})
                .unwrap_err()
                .to_string()
                .contains("missing direct read")
        );
        // Real pread at EOF without O_DIRECT or hardware.
        assert!(read(&f, 1 << 30, &mut buf, &mut report).is_err());
        assert!(buf.iter().all(|&v| v == 0xa5));
    }
}
