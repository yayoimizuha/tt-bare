//! Retain immutable five-hart images per worker across direct reset launches.
use super::*;
use crate::Kernel;
use alloc::vec::Vec;

mod residency;
pub(super) mod table;
mod updates;
pub(super) use residency::Residency;
const MAILBOX: usize = 0xb000;
enum Request<'a> {
    Scalar,
    Single,
    Direct,
    Batch,
    Table {
        kind: u32,
        signatures: &'a [u32; TILES],
        columns: Option<table::Columns<'a>>,
    },
}
fn tag(code: &[u8]) -> u32 {
    u32::from_le_bytes(code.last_chunk::<4>().copied().unwrap_or_default())
}

/// Only known transfer images and read-only images from the generated
/// entry point can be retained after the exclusive borrow ends. Never
/// infer a raw image's capabilities from its address or size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RetainedImage {
    Gddr,
    Host,
    Generated(&'static [u8]),
}
impl RetainedImage {
    fn kernel(self) -> Kernel {
        match self {
            Self::Gddr => gddr::transfer_image(),
            Self::Host => host_dma::transfer_image(),
            // A Generated entry is only built for a verified readonly image.
            Self::Generated(bytes) => unsafe { Kernel::from_readonly_bytes(bytes) },
        }
    }
}
/// Borrows the whole card so no other launch can replace this image.
/// The harts remain in reset between calls. No polling worker is installed.
pub struct PreparedKernel<'a> {
    pub(super) device: &'a mut Device,
    boxes: Vec<[u32; 16]>,
    tiles: Tiles,
    pub(super) extra_arguments: Duration,
    extra_code: Duration,
    extra_routing: Duration,
    cold: bool,
    capable: bool,
}
impl Device {
    /// Allow automatic reuse of read-only generated kernel images.
    /// Disable for self-modifying code or to measure a full reload.
    /// This does not affect explicitly held PreparedKernel values.
    pub fn set_kernel_reuse(&mut self, enabled: bool) {
        self.retained = None;
        self.reuse_generated = enabled;
    }
    /// # Safety
    /// The supplied kernel was compiled with the matching entry point.
    /// Readonly images preserve their own code, argument descriptors and
    /// boot configuration on every selected tile.
    #[doc(hidden)]
    pub unsafe fn run_generated(
        &mut self,
        tiles: Tiles,
        kernel: Kernel,
        input: &[u32; TILES],
    ) -> Result<[[u32; 5]; TILES]> {
        if self.legacy_launch(kernel) {
            return unsafe { crate::run_kernel_on(self, tiles, kernel.bytes(), input) };
        }
        let (mut image, key, prep) = unsafe { self.begin_generated(tiles, kernel)? };
        let values = image.run(input)?;
        image.finish_generated(key, prep);
        Ok(values)
    }
    fn legacy_launch(&self, kernel: Kernel) -> bool {
        !kernel.ticketed || ((!kernel.readonly || !self.reuse_generated) && self.force_legacy())
    }
    // A mutable image can still use the DMA ABI. Always restage it
    // before the single invocation and never retain it afterwards.
    unsafe fn begin_generated(
        &mut self,
        tiles: Tiles,
        kernel: Kernel,
    ) -> Result<(
        PreparedKernel<'_>,
        Option<RetainedImage>,
        Option<LaunchStats>,
    )> {
        let key = (kernel.readonly && self.reuse_generated)
            .then_some(RetainedImage::Generated(kernel.bytes()));
        let (image, reused) = if let Some(k) = key {
            self.prepare_retained(tiles, k)?
        } else {
            (unsafe { self.prepare_kernel(tiles, kernel)? }, false)
        };
        let prep = (!reused).then(|| image.last_launch());
        Ok((image, key, prep))
    }
    pub(super) fn prepare_retained(
        &mut self,
        tiles: Tiles,
        image: RetainedImage,
    ) -> Result<(PreparedKernel<'_>, bool)> {
        self.healthy()?;
        if self.running.is_some() {
            return Err(Error::other("program still active"));
        }
        let last = self.retained.take();
        let mut extra_code = Duration::ZERO;
        let mut extra_routing = Duration::ZERO;
        let mut reuse = last.is_some_and(|(old, prior)| {
            prior == tiles
                && match (old, image) {
                    (RetainedImage::Generated(a), RetainedImage::Generated(b)) => {
                        core::ptr::eq(a, b) || a == b
                    }
                    _ => old == image,
                }
        });
        if last.is_none() {
            self.residency.clear();
        } else if !reuse {
            let begin = Instant::now();
            let code = image.kernel().bytes();
            let dma = self.select_completion(tiles, true, false)?;
            if let Some(change) = self.residency.change(tiles, code, dma) {
                if !matches!(last,Some((_,prior)) if prior==tiles) {
                    self.plan_broadcast(tiles, 0, dma)?;
                    let fixed = if dma && self.use_argument_table(tiles) {
                        if self.broadcast.scan {
                            tiles.last()
                        } else {
                            Tiles(self.broadcast.tails())
                        }
                    } else {
                        tiles
                    };
                    self.reserve_launch_windows(fixed)?;
                    if tiles.0.count_ones() > 1 && !self.broadcast.controls(tiles) {
                        self.pin_reset_targets(tiles)?;
                    }
                }
                self.completions.disarm();
                if dma {
                    self.arm_completion();
                }
                self.completions.tag = tag(code);
                extra_routing = begin.elapsed();
                if change.workers != 0 {
                    let upload = Instant::now();
                    let targets = if self.broadcast.matches(tiles) {
                        tiles
                    } else {
                        Tiles(change.workers)
                    };
                    self.replace_code(targets, &change, code)?;
                    extra_code = upload.elapsed();
                }
                reuse = true;
            }
        }
        if reuse {
            // The boot registers and the verified return descriptor stay
            // valid. Each hart checks its own image tag and input again.
            return Ok((
                PreparedKernel {
                    device: self,
                    boxes: Vec::new(),
                    tiles,
                    extra_arguments: Duration::ZERO,
                    extra_code,
                    extra_routing,
                    cold: false,
                    capable: true,
                },
                true,
            ));
        }
        let kernel = image.kernel();
        // The transfer entry points check bounds. The generated path
        // requires a matching entry and an immutable image.
        Ok((unsafe { self.prepare_kernel(tiles, kernel)? }, false))
    }
    // A generated function change on the same idle workers. Keep the
    // per-worker return descriptor and boot registers. Preserve 0x10..0x20
    // even when replacing the entry stubs. Each new image includes a
    // checked trailer and validates the launch guard independently.
    fn replace_code(
        &mut self,
        tiles: Tiles,
        change: &residency::Change,
        code: &'static [u8],
    ) -> Result<()> {
        if !(0x410..=MAILBOX).contains(&code.len())
            || !code.len().is_multiple_of(4)
            || code[16..32].iter().any(|&b| b != 0)
        {
            return Err(Error::other("invalid generated program"));
        }
        let stubs = change.stubs;
        let update = self
            .residency
            .patches
            .plan(change.stubs, change.sources(), code);
        let count = update.bytes();
        let tails = if self.broadcast.matches(tiles) {
            let sent = self
                .broadcast
                .stage_code(change.workers, code, update.runs());
            self.traffic.code += sent * count;
            if self.broadcast.scan && !stubs {
                tiles.last().0
            } else {
                self.broadcast.tails()
            }
        } else {
            let complete = updates::Updates::full(stubs, code.len());
            for i in tiles.indices() {
                if let Some(w) = self.mailboxes.get(i) {
                    for r in update.runs() {
                        w.stage(r.start, &code[r.clone()]);
                    }
                    self.traffic.code += count;
                } else {
                    // A shared aperture pays for a readback on every put.
                    for r in complete.runs() {
                        self.put(tile(i), r.start, &code[r.clone()])?;
                    }
                    self.traffic.code += complete.bytes();
                }
            }
            unsafe { _mm_mfence() };
            1u128 << (127 - tiles.0.leading_zeros())
        };
        // Default PCIe TLB ordering waits for every recipient's ACK
        // before a later PCIe read completes. The DMA ABI additionally
        // checks the installed trailer and input guard on every hart.
        let checks = if self.dma_completion() {
            Tiles(tails)
        } else {
            tiles
        };
        for i in checks.indices() {
            if stubs
                && unsafe { self.mailbox_word(i, 12)?.read_volatile() }.to_le_bytes()
                    != code[12..16]
            {
                return Err(
                    self.transport_failure(Error::other(format!("tile {i} entry mismatch")))
                );
            }
            if unsafe { self.mailbox_word(i, code.len() - 4)?.read_volatile() } != tag(code) {
                return Err(self
                    .transport_failure(Error::other(format!("tile {i} image trailer mismatch"))));
            }
        }
        Ok(())
    }
    /// Run a sequence of independent calls and return every hart's
    /// result. For caller-provided result storage use PreparedKernel::run_batch.
    ///
    /// # Safety
    /// As for prepare_kernel and PreparedKernel::run_batch. No call
    /// depends on an intervening reset or a barrier across workers.
    pub unsafe fn run_batch(
        &mut self,
        tiles: Tiles,
        kernel: Kernel,
        requests: &[[u32; TILES]],
    ) -> Result<Vec<[[u32; 5]; TILES]>> {
        self.healthy()?;
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = alloc::vec![[[0u32;5];TILES];requests.len()];
        let (mut k, key, prep) = unsafe { self.begin_generated(tiles, kernel)? };
        unsafe {
            k.run_batch(requests, &mut out)?;
        }
        k.finish_generated(key, prep);
        Ok(out)
    }
    /// Stage a tt-bare kernel once and keep its tile and entry point settings.
    ///
    /// # Safety
    /// Every invocation must be safe with retained L1, including static
    /// data. The kernel must leave the image, boot configuration and peer
    /// images intact, honor the 0xb000 mailbox protocol and drain writes.
    /// All inputs subsequently passed to run must be safe for this kernel.
    pub unsafe fn prepare_kernel(
        &mut self,
        tiles: Tiles,
        kernel: Kernel,
    ) -> Result<PreparedKernel<'_>> {
        const EMPTY: [[u32; 16]; TILES] = [[0; 16]; TILES];
        // run_during initializes and checks every mailbox before the
        // first release. Avoid writing an extra zero-filled row here.
        self.stage_image(
            tiles,
            kernel.bytes(),
            MAILBOX,
            &EMPTY,
            Some(kernel.ticketed),
        )?;
        self.completions.tag = tag(kernel.bytes());
        for scope in &mut self.sequences {
            scope.prepared(&self.stats);
        }
        Ok(PreparedKernel {
            device: self,
            boxes: Vec::new(),
            tiles,
            extra_arguments: Duration::ZERO,
            extra_code: Duration::ZERO,
            extra_routing: Duration::ZERO,
            cold: true,
            capable: kernel.ticketed,
        })
    }
}
impl PreparedKernel<'_> {
    fn finish_generated(&mut self, key: Option<RetainedImage>, prep: Option<LaunchStats>) {
        if let Some(image) = key {
            self.retain_image(image);
        } else {
            self.recycle_rows();
        }
        // prepare_kernel already counted staging once in the sequence.
        let Some(prep) = prep else { return };
        let s = &mut self.device.stats;
        s.setup += prep.setup;
        s.code += prep.code;
        s.arguments += prep.arguments;
        s.windows += prep.windows;
        s.routing += prep.routing;
        s.completion += prep.completion;
    }
    // Only after all harts have acknowledged and the return words match.
    pub(super) fn retain_image(&mut self, image: RetainedImage) {
        debug_assert!(self.device.running.is_none() && !self.device.failed);
        self.device.residency.remember(
            self.tiles,
            image.kernel().bytes(),
            self.device.dma_completion(),
        );
        self.device.retained = Some((image, self.tiles));
        self.recycle_rows();
    }
    fn recycle_rows(&mut self) {
        // A transfer handle can issue more calls after retaining an image.
        // The next publish borrows these rows back, even on the same handle.
        self.device.return_rows = core::mem::take(&mut self.boxes);
    }
    pub fn traffic(&self) -> Traffic {
        self.device.traffic()
    }
    pub fn last_launch(&self) -> LaunchStats {
        self.device.last_launch()
    }
    /// Clear all five ready flags and results, then release the staged image.
    /// As for a regular direct launch the timeout is three seconds.
    pub fn run(&mut self, inputs: &[u32; TILES]) -> Result<[[u32; 5]; TILES]> {
        self.run_with_timeout(inputs, Duration::from_secs(3))
    }
    /// As for run, with an explicit deadline for the completion poll.
    /// A zero timeout is rejected before any device writes.
    pub fn run_with_timeout(
        &mut self,
        inputs: &[u32; TILES],
        timeout: Duration,
    ) -> Result<[[u32; 5]; TILES]> {
        if timeout.is_zero() {
            return Err(Error::other("zero completion timeout"));
        }
        self.publish(
            |i| [inputs[i], 0, 0],
            During::IDLE,
            timeout,
            Request::Scalar,
        )?;
        Ok(self.results())
    }
    /// Execute a sequence, returning a separate five-hart row per call
    /// and tile. Groups of up to 16 calls share a direct launch. Without
    /// the DMA protocol this runs one reset launch per item. Empty input
    /// succeeds. On failure earlier work may have completed.
    ///
    /// # Safety
    /// Each call must be safe with or without a reset between calls.
    /// Do not access the launch area at 0xb000..0x10000. The five harts
    /// on each tile rendezvous between items. Synchronization across
    /// tiles is the kernel's responsibility. Drain all transfers.
    pub unsafe fn run_batch(
        &mut self,
        requests: &[[u32; TILES]],
        output: &mut [[[u32; 5]; TILES]],
    ) -> Result<()> {
        self.device.healthy()?;
        if requests.len() != output.len() {
            return Err(Error::other("batch output length mismatch"));
        }
        if requests.len() > 1 && !self.device.dma_completion() && self.capable {
            let start = Instant::now();
            self.device.prepare_batch_completion(self.tiles)?;
            self.extra_arguments += start.elapsed();
            self.cold = true;
        }
        if !self.device.dma_completion() || requests.len() < 2 {
            for (input, out) in requests.iter().zip(output) {
                *out = self.run(input)?;
            }
            return Ok(());
        }
        // A batch has a different input array on each tile, so pin
        // the individual windows lazily when this mode is first used.
        if self.device.use_argument_table(self.tiles) {
            let start = Instant::now();
            self.device.reserve_launch_windows(self.tiles)?;
            self.extra_arguments += start.elapsed();
        }
        for (chunk, rows) in requests
            .chunks(completion::BATCH_COUNT)
            .zip(output.chunks_mut(completion::BATCH_COUNT))
        {
            let begin = Instant::now();
            let mut guards = [0; TILES];
            for i in self.tiles.indices() {
                let mut args = [0u32; completion::BATCH_COUNT];
                let mut g = 0x31fb2071u32;
                for (v, item) in args.iter_mut().zip(chunk) {
                    *v = item[i];
                    g = g.rotate_left(5) ^ *v;
                }
                guards[i] = g;
                let d = &mut self.device;
                if let Some(w) = d.mailboxes.get(i) {
                    unsafe {
                        core::ptr::copy_nonoverlapping(
                            args.as_ptr(),
                            w.map.word(0xb400),
                            args.len(),
                        );
                    }
                } else {
                    d.put(tile(i), 0xb400, bytes(&args))?;
                }
                d.traffic.arguments += 64;
            }
            unsafe { _mm_mfence() };
            self.extra_arguments += begin.elapsed();
            let n = chunk.len();
            self.publish(
                |i| [n as u32, guards[i], !guards[i]],
                During::IDLE,
                Duration::from_secs(3 * n as u64),
                Request::Batch,
            )?;
            if self.tiles != Tiles::ALL {
                rows.fill([[0; 5]; TILES]);
            }
            for i in self.tiles.indices() {
                let d = &mut self.device;
                d.completions.read_batch(i, rows);
                d.traffic.status += n * 20;
                if rows[n - 1][i] != self.boxes[i][4..9] {
                    return Err(d.transport_failure(Error::other(format!(
                        "tile {i} batch result mismatch"
                    ))));
                }
            }
        }
        Ok(())
    }
    // The two trailing words of the 64-byte direct-launch mailbox are
    // available to internal images. Session bindings use a different ABI.
    pub(super) fn run_bank_words(
        &mut self,
        input: impl Fn(usize) -> [u32; 3],
        timeout: Duration,
    ) -> Result<[[u32; 5]; TILES]> {
        self.publish(input, During::IDLE, timeout, Request::Direct)?;
        Ok(self.results())
    }
    pub(super) fn run_during(
        &mut self,
        input: impl Fn(usize) -> [u32; 3],
        during: During<'_>,
        timeout: Duration,
    ) -> Result<[[u32; 5]; TILES]> {
        self.publish(input, during, timeout, Request::Single)?;
        Ok(self.results())
    }
    fn publish(
        &mut self,
        input: impl Fn(usize) -> [u32; 3],
        during: During<'_>,
        timeout: Duration,
        request: Request<'_>,
    ) -> Result<()> {
        let d = &mut *self.device;
        d.healthy()?;
        // Reuse one scratch allocation across generated and transfer handles.
        // execute overwrites every active row. Never expose inactive rows.
        if self.boxes.is_empty() {
            self.boxes = core::mem::take(&mut d.return_rows);
            self.boxes.resize(TILES, [0; 16]);
        }
        let begin = Instant::now();
        d.stats = LaunchStats::default();
        // For sufficiently dense rectangles one multicast table costs
        // less than touching a separate WC window for every input. Each
        // hart checks its own table row, ticket, trailer and ready flag.
        let first = self.tiles.0.trailing_zeros() as usize;
        let last = 127 - self.tiles.0.leading_zeros() as usize;
        let batch = matches!(request, Request::Batch);
        let (kind, extra, columns) = match request {
            Request::Table {
                kind,
                signatures,
                columns,
            } if d.dma_completion() => (kind, Some(signatures), columns),
            _ => (0, None, None),
        };
        let grouped = !matches!(request, Request::Batch | Request::Direct)
            && d.dma_completion()
            && d.use_argument_table(self.tiles)
            && (kind != 0
                || matches!(request, Request::Scalar)
                || self
                    .tiles
                    .indices()
                    .all(|i| input(i)[1..] == input(first)[1..]));
        debug_assert!(columns.is_none() || grouped);
        let ticket = d.completions.next(batch, grouped, kind);
        let tag = d.completions.tag;
        let check =
            |i: usize, args| completion::guard(ticket, i, args) ^ tag ^ extra.map_or(0, |s| s[i]);
        if grouped {
            let [_, a, b] = input(first);
            let mut header = [0u32; 16];
            header[1] = !ticket;
            header[2] = u32::MAX;
            if columns.is_some() {
                header[4] = completion::command::PROJECTED;
            }
            header[14] = a;
            header[15] = b;
            let mut table = [0u32; TILES * 4];
            let stride = if kind == 0 { 2 } else { 4 };
            for i in self.tiles.indices() {
                let args = input(i);
                let base = i * stride;
                if let Some(c) = columns {
                    table[base] = args[0];
                    table[base + 1..base + 3].copy_from_slice(&c.values(i));
                } else {
                    table[base..base + stride - 1].copy_from_slice(&args[..stride - 1]);
                }
                table[base + stride - 1] = check(i, args) ^ header[4];
            }
            let sent = d.broadcast.input_table(&table, stride);
            d.broadcast.payload(MAILBOX, bytes(&header));
            d.traffic.arguments += sent + d.launch_rectangles() * 64;
            let mut got = [0u32; 16];
            d.burst(tile(last), MAILBOX, &mut got)?;
            if got != header {
                return Err(d.transport_failure(Error::other("multicast mailbox mismatch")));
            }
        } else {
            for i in self.tiles.indices() {
                let row = &mut self.boxes[i];
                *row = [0; 16];
                row[2] = if kind == 0 { i as u32 } else { u32::MAX };
                let [arg, a, b] = input(i);
                row[3] = arg;
                row[14] = a;
                row[15] = b;
                if ticket != 1 {
                    row[1] = !ticket;
                    row[4..9].fill(check(i, [arg, a, b]));
                }
                // A fixed WC mapping won't be retargeted before the readback.
                // Coalesce all 64-byte writes before paying for the first read.
                if let Some(w) = d.mailboxes.get(i) {
                    unsafe {
                        core::ptr::copy_nonoverlapping(row.as_ptr(), w.map.word(MAILBOX), 16);
                    }
                } else {
                    d.put(tile(i), MAILBOX, bytes(row))?;
                }
                d.traffic.arguments += 64;
            }
            unsafe { _mm_mfence() };
            // Ticketed workers also check the command before calling user
            // code. Drain the last WC aperture once across the whole launch.
            let checks = if !self.cold && ticket != 1 {
                self.tiles.last()
            } else {
                self.tiles
            };
            for i in checks.indices() {
                let mut got = [0u32; 16];
                d.burst(tile(i), MAILBOX, &mut got)?;
                if got != self.boxes[i] {
                    return Err(d.transport_failure(Error::other(format!(
                        "tile {i} prepared mailbox mismatch"
                    ))));
                }
            }
        }
        self.cold = false;
        d.stats.arguments = begin.elapsed() + core::mem::take(&mut self.extra_arguments);
        d.stats.code = core::mem::take(&mut self.extra_code);
        d.stats.routing = core::mem::take(&mut self.extra_routing);
        d.stats.setup = d.stats.arguments + d.stats.code + d.stats.routing;
        d.run_staged(
            self.tiles,
            MAILBOX,
            &mut self.boxes,
            timeout,
            LaunchPacing::IMMEDIATE,
            during,
        )?;
        for i in self.tiles.indices() {
            let r = &self.boxes[i];
            let [arg, a, b] = input(i);
            if r[..4] != [u32::from(ticket == 1), ticket, i as u32, arg]
                || r[9..14] != [ticket; 5]
                || r[14..] != [a, b]
            {
                return Err(d.transport_failure(Error::other(format!(
                    "tile {i} invalid prepared completion"
                ))));
            }
        }
        Ok(())
    }

    fn results(&self) -> [[u32; 5]; TILES] {
        results(self.tiles, &self.boxes)
    }
}

fn results(tiles: Tiles, rows: &[[u32; 16]]) -> [[u32; 5]; TILES] {
    if tiles == Tiles::ALL {
        return core::array::from_fn(|i| rows[i][4..9].try_into().unwrap());
    }
    let mut out = [[0; 5]; TILES];
    for i in tiles.indices() {
        out[i].copy_from_slice(&rows[i][4..9]);
    }
    out
}

#[test]
fn inactive_scratch_is_private() {
    let mut rows = [[99; 16]; TILES];
    rows[7][4..9].copy_from_slice(&[1, 2, 3, 4, 5]);
    let out = results(Tiles(1 << 7), &rows);
    assert_eq!(out[7], [1, 2, 3, 4, 5]);
    assert!(out.iter().enumerate().all(|(i, r)| i == 7 || *r == [0; 5]));
}
