//! Tensor metadata follows the 16-word launch header. Synchronization
//! flags in the reduction ABI may already be live when its parent starts.
use super::*;
use completion::command;

const START: usize = MAILBOX + 64;
const MAX: usize = (command::REDUCTION as usize - 1) * 16;

// For two known layout variants, the 16-byte argument row can carry
// all worker-specific values without opening a WC window per worker.
// Borrow the validated source until publish has constructed the table.
#[derive(Clone, Copy)]
pub(super) struct Columns<'a> {
    rows: &'a [u32],
    stride: usize,
    indices: [usize; 2],
}
impl<'a> Columns<'a> {
    fn select<const N: usize>(tiles: Tiles, args: &'a [[u32; N]], kind: u32) -> Option<Self> {
        let [x, y] = command::columns(kind);
        if N <= y {
            return None;
        }
        let first = &args[tiles.0.trailing_zeros() as usize];
        if !tiles.indices().all(|i| {
            let r = &args[i];
            r[14..x] == first[14..x]
                && r[x + 1..y] == first[x + 1..y]
                && r[y + 1..] == first[y + 1..]
        }) {
            return None;
        }
        Some(Self {
            rows: args.as_flattened(),
            stride: N,
            indices: [x, y],
        })
    }
    pub(super) fn values(self, i: usize) -> [u32; 2] {
        self.indices.map(|j| self.rows[i * self.stride + j])
    }
}

impl Device {
    /// # Safety
    /// All arguments must be valid for this image. The code must use
    /// mailbox words 16..N as its entire argument and flag area.
    pub(crate) unsafe fn launch_table<const N: usize>(
        &mut self,
        tiles: Tiles,
        kernel: Kernel,
        args: &mut [[u32; N]],
        timeout: Duration,
    ) -> Result<Duration> {
        if !(17..=16 + MAX).contains(&N) {
            return Err(Error::other("invalid extension length"));
        }
        unsafe { self.table_impl(tiles, kernel, args, timeout, (N - 16).div_ceil(16) as u32) }
    }
    /// # Safety
    /// Requires the reduction ABI with per-stage signals in 32..88.
    pub(crate) unsafe fn launch_reduction(
        &mut self,
        tiles: Tiles,
        kernel: Kernel,
        args: &mut [[u32; 96]],
        timeout: Duration,
    ) -> Result<Duration> {
        unsafe { self.table_impl(tiles, kernel, args, timeout, command::REDUCTION) }
    }
    unsafe fn table_impl<const N: usize>(
        &mut self,
        tiles: Tiles,
        kernel: Kernel,
        args: &mut [[u32; N]],
        timeout: Duration,
        kind: u32,
    ) -> Result<Duration> {
        if timeout.is_zero()
            || args.len() != TILES
            || tiles.indices().any(|i| args[i][..3] != [0, 0, i as u32])
        {
            return Err(Error::other("invalid session mailbox"));
        }
        if self.legacy_launch(kernel) {
            return unsafe { self.launch_on(tiles, kernel.bytes(), MAILBOX, args, timeout) };
        }
        let (mut image, key, prep) = unsafe { self.begin_generated(tiles, kernel)? };
        let mut signatures = [0; TILES];
        let columns = image.write_extension(args, kind, &mut signatures)?;
        image.publish(
            |i| [args[i][3], args[i][14], args[i][15]],
            During::IDLE,
            timeout,
            Request::Table {
                kind,
                signatures: &signatures,
                columns,
            },
        )?;
        for i in tiles.indices() {
            args[i][..16].copy_from_slice(&image.boxes[i]);
        }
        image.finish_generated(key, prep);
        let s = self.last_launch();
        Ok(s.signal + s.wait)
    }
}

impl PreparedKernel<'_> {
    fn write_extension<'b, const N: usize>(
        &mut self,
        args: &'b [[u32; N]],
        kind: u32,
        signatures: &mut [u32; TILES],
    ) -> Result<Option<Columns<'b>>> {
        let start = Instant::now();
        let d = &mut *self.device;
        let tiles = self.tiles;
        let first = tiles.0.trailing_zeros() as usize;
        let count = (N - 16).next_multiple_of(16);
        let row = &args[first][16..];
        let same = d.broadcast.matches(tiles) && tiles.indices().all(|i| &args[i][16..] == row);
        let columns = if !same && d.dma_completion() && d.use_argument_table(tiles) {
            Columns::select(tiles, args, kind)
        } else {
            None
        };
        let mut line = [0u32; MAX];
        let line = &mut line[..count];
        if same || columns.is_some() {
            line[..N - 16].copy_from_slice(row);
            d.broadcast.payload(START, bytes(line));
            d.traffic.arguments += d.launch_rectangles() * count * 4;
            if same {
                let check = command::signature(kind, |i| line[i - 16]);
                signatures.fill(check);
            } else {
                for i in tiles.indices() {
                    signatures[i] =
                        command::signature(kind, |j| args[i].get(j).copied().unwrap_or(0));
                }
            }
        } else {
            if d.use_argument_table(tiles) {
                d.reserve_launch_windows(tiles)?;
            }
            for i in tiles.indices() {
                line[..N - 16].copy_from_slice(&args[i][16..]);
                signatures[i] = command::signature(kind, |j| line[j - 16]);
                if let Some(w) = d.mailboxes.get(i) {
                    unsafe {
                        core::ptr::copy_nonoverlapping(line.as_ptr(), w.map.word(START), count);
                    }
                } else {
                    d.put(tile(i), START, bytes(line))?;
                }
                d.traffic.arguments += count * 4;
            }
            unsafe { _mm_mfence() };
        }
        if !d.dma_completion() {
            // Legacy status has no descriptor checksum. Read back every
            // extended row before releasing a single worker.
            for i in tiles.indices() {
                d.burst(tile(i), START, line)?;
                if line[..N - 16] != args[i][16..] || line[N - 16..].iter().any(|&x| x != 0) {
                    return Err(d.transport_failure(Error::other(format!(
                        "tile {i} tensor arguments mismatch"
                    ))));
                }
            }
        }
        self.extra_arguments += start.elapsed();
        Ok(columns)
    }
}

#[cfg(test)]
pub(in crate::device) fn reject_corrupt_extension() {
    use alloc::string::ToString;
    for tiles in [
        Tiles::new([0, 10, 117]).unwrap(),
        Tiles::new(0..12).unwrap(),
    ] {
        let mut d = Device::open().unwrap();
        d.set_completion_mode(CompletionMode::Dma).unwrap();
        let mut p = unsafe { d.prepare_kernel(tiles, crate::scale_image()).unwrap() };
        let args = [[0u32; 32]; TILES];
        let mut signatures = [0; TILES];
        p.write_extension(&args, 1, &mut signatures).unwrap();
        // A changed descriptor must fail before user code. scale does
        // not use its contents and cannot access any remote memory.
        p.device.put(tile(0), START, &1u32.to_le_bytes()).unwrap();
        let err = p
            .publish(
                |_| [0, 0, 0],
                During::IDLE,
                Duration::from_secs(3),
                Request::Table {
                    kind: 1,
                    signatures: &signatures,
                    columns: None,
                },
            )
            .unwrap_err();
        assert!(err.to_string().contains("kernel fault"), "{err}");
        assert!(p.run(&[0; TILES]).is_err());
        assert!(p.device.running.is_none());
    }
}

#[cfg(test)]
#[test]
fn projection_needs_identical_remaining_words() {
    let tiles = Tiles::new([1, 4, 9, 111]).unwrap();
    for kind in [1, 3, 14, command::REDUCTION] {
        let mut args = [[0u32; 96]; TILES];
        let [a, b] = command::columns(kind);
        for i in tiles.indices() {
            args[i][3] = i as u32;
            args[i][a] = i as u32 + 10;
            args[i][b] = i as u32 + 11;
        }
        let c = Columns::select(tiles, &args, kind).unwrap();
        for i in tiles.indices() {
            assert_eq!(c.values(i), [i as u32 + 10, i as u32 + 11]);
        }
        for j in 14..96 {
            args[9][j] ^= 1234;
            assert_eq!(
                Columns::select(tiles, &args, kind).is_some(),
                j == a || j == b
            );
            args[9][j] ^= 1234;
        }
    }
    assert!(Columns::select(tiles, &[[0u32; 17]; TILES], 1).is_none());
}

#[cfg(test)]
pub(in crate::device) fn check_columns() -> Result<()> {
    use alloc::string::ToString;
    let tiles = Tiles::new(0..12)?;
    // Exercise the real BRISC unpacker without using the resulting words
    // for addressing. The dummy kernel touches no remote storage.
    for kind in [5, command::REDUCTION] {
        let mut d = Device::open()?;
        d.set_completion_mode(CompletionMode::Dma)?;
        let mut p = unsafe { d.prepare_kernel(tiles, crate::scale_image())? };
        let [a, b] = command::columns(kind);
        for trial in 0..4 {
            let mut args = [[0u32; 96]; TILES];
            for i in tiles.indices() {
                let row = &mut args[i];
                row[2] = i as u32;
                row[3] = 7;
                row[14..].fill(trial);
                row[a] = (i as u32).wrapping_mul(0x9e37_79b9);
                row[b] = !(i as u32);
                // Require unicast when a third column varies.
                if trial == 1 {
                    row[16] = i as u32;
                }
            }
            let mut signatures = [0; TILES];
            let before = p.traffic();
            let mut columns = p.write_extension(&args, kind, &mut signatures)?;
            assert_eq!(columns.is_some(), trial != 1);
            let mut corrupt = args;
            if trial == 3 {
                // A corrupt value in the compact row must be detected even
                // when the common extension and launch header are intact.
                corrupt[4][b] ^= 1;
                columns = Columns::select(tiles, &corrupt, kind);
            }
            let result = p.publish(
                |i| [args[i][3], args[i][14], args[i][15]],
                During::IDLE,
                Duration::from_secs(3),
                Request::Table {
                    kind,
                    signatures: &signatures,
                    columns,
                },
            );
            if trial == 3 {
                let e = result.unwrap_err();
                assert!(e.to_string().contains("kernel fault"), "{e}");
                assert!(p.device.running.is_none());
                assert!(p.run(&[1; TILES]).is_err());
                break;
            }
            result?;
            let results = p.results();
            let sent = p.traffic().arguments - before.arguments;
            assert_eq!(sent, 64 + 12 * 16 + if trial == 1 { 12 * 320 } else { 320 });
            for i in tiles.indices() {
                assert_eq!(
                    results[i],
                    core::array::from_fn(|h| (i as u32 + 7) * (h as u32 + 1))
                );
                let mut saved = [0u32; 96];
                p.device.burst(tile(i), MAILBOX, &mut saved)?;
                assert_eq!(saved[14..], args[i][14..]);
            }
        }
    }
    Ok(())
}
