// Blackhole 64 x K x 64 pipeline. Each TRISC has its own instruction
// stream, RWC counters, MOP template and REPLAY buffer. Backend Config,
// SrcA/B, both DST halves and Sync Unit semaphores are shared.
use super::{Barrier, ReplaySpan};
const UNPACK_PAIR: ReplaySpan = ReplaySpan::new(0, 2).unwrap();
const PRODUCT: ReplaySpan = ReplaySpan::new(0, 32).unwrap();
const PHASE_PREFIX: ReplaySpan = ReplaySpan::new(0, 31).unwrap();
#[inline(always)]
fn issue<const WORD: u32>() {
    unsafe { core::arch::asm!(".4byte {word}",word=const WORD.rotate_left(2),options(nostack)) }
}
fn cfg(index: u32, value: u32) {
    unsafe { ((0xffef0000 + 4 * index) as *mut u32).write_volatile(value) }
}
fn fence() {
    unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
}
fn sync() {
    super::Dst::sync()
}
fn cycles() -> u32 {
    let t;
    unsafe { core::arch::asm!("rdcycle {}",out(reg)t,options(nostack)) }
    t
}
fn mop(span: ReplaySpan, depth: u32) {
    if depth > 16 {
        unsafe { super::configure_mop(span.play(), depth / 16 - 1) }
    }
}

struct Unpack;
struct Multiply;
struct Pack;
struct EmptyHalf(u32);
struct Accumulated;
struct ReadyHalf(u32);
struct Packed;

impl Unpack {
    fn prepare(tile: Tile) -> Self {
        let fmt = tile.format as u32;
        let alu = if tile.format == Format::I8 {
            1 << 31
        } else {
            1 << 29
        };
        let fp8 = if tile.format == Format::Fp8 {
            1 << 22
        } else {
            0
        };
        let shape = 64 | ((tile.depth / 16) << 16);
        for (i, value) in [
            (1, alu | (fmt << 17) | (fmt << 21)),
            (71, fp8),
            (119, fp8),
            (24, 0xffff),
            (28, 256),
            (50, 256),
            (56, 1 << 20),
            (59, 256),
            (84, 0x400040),
            (64, 0x100010 | fmt),
            (65, shape),
            (72, fmt),
            (73, 3),
            (86, 0x100010),
            (112, 0x100010 | fmt),
            (113, shape),
            (120, fmt),
            (121, 3),
            (76, tile.b.0.offset() / 16 - 1),
            (124, tile.a.0.offset() / 16 - 1),
        ] {
            cfg(i, value)
        }
        fence();
        issue::<0xb2010000>(); // SETC16
        issue::<0xb2050004>();
        issue::<0xb20c0000>();
        issue::<0xb21c0000>();
        issue::<0x5e2ffc00>(); // SETADCXX 1024 elements per panel
        issue::<0x5e4ffc00>();
        mop(UNPACK_PAIR, tile.depth);
        sync();
        Self
    }
    fn send(&mut self, depth: u32) {
        issue::<0xa2400006>(); // STALLWAIT for both unpackers
        issue::<0x5160000b>(); // SETADCXY, preserve X end
        issue::<0x5460000f>(); // SETADCZW
        issue::<{ UNPACK_PAIR.record() }>(); // REPLAY record and execute
        issue::<0x420080c1>(); // UNPACR SrcA
        issue::<0x428080c1>(); // UNPACR SrcB
        if depth > 16 {
            issue::<0x01800000>()
        }
    }
}
impl Multiply {
    fn prepare(tile: Tile) -> Self {
        issue::<0xb2010000>(); // half 0, fidelity phase 0
        issue::<0xb20b0000>();
        issue::<0xb21d0000>();
        issue::<0xb21e0000>();
        // Address mode 0 releases the panel and resets fidelity. Mode
        // 3 rewinds the two source counters for the next precision phase.
        issue::<0xb20c8080>();
        issue::<0xb21c8000>();
        let phases = tile.fidelity.phases();
        if phases == 1 {
            issue::<0xb21f0000>()
        } else {
            issue::<0xb21f2000>()
        }
        issue::<0xb20d0800>(); // SrcA stationary, step SrcB by 8 rows
        issue::<0xb20e8010>(); // step SrcA by 16 and reset SrcB
        issue::<0xb20f8080>(); // reset both
        issue::<0xa3200004>(); // 0 ready
        issue::<0xa3220008>(); // 2 free
        if phases == 1 {
            mop(PRODUCT, tile.depth)
        } else if tile.depth > 16 {
            // Replay the first 31 MVMULs in every phase. Override the last
            // MVMUL to advance phase or release both source banks exactly once.
            const NOP: u32 = 0x02000000;
            let config = [
                tile.depth / 16 - 1,
                phases,
                NOP,
                NOP,
                NOP,
                PHASE_PREFIX.play(),
                0x2600c0f8,
                0x26c000f8,
                0x26c000f8,
            ];
            sync();
            for (i, v) in config.into_iter().enumerate() {
                unsafe { ((0xffb80000 + 4 * i as u32) as *mut u32).write_volatile(v) }
            }
            fence();
        }
        sync();
        Self
    }
    fn acquire(&mut self, half: u32) -> EmptyHalf {
        issue::<0xa6010009>();
        issue::<0xa5000008>();
        EmptyHalf(half)
    }
    fn commit(&mut self, _done: Accumulated) {
        issue::<0xa2010010>(); // wait until final MVMUL has retired
        issue::<0xa4000004>();
    }
}
impl EmptyHalf {
    fn multiply(self, depth: u32, phases: u32, release: bool) -> Accumulated {
        self.accumulate(depth, phases, release, true)
    }
    fn accumulate(self, depth: u32, phases: u32, release: bool, clear: bool) -> Accumulated {
        if !clear {
            // Continue SUMMA with the same destination and restored Src counters.
        } else if self.0 == 0 {
            issue::<0xb2010000>();
            issue::<0x10140000>();
        } else {
            issue::<0xb2010100>();
            issue::<0x10140001>();
        }
        macro_rules! column {
            ($col:literal) => {
                issue::<{ 0x26004000 + $col }>();
                issue::<{ 0x26004020 + $col }>();
                issue::<{ 0x26004040 + $col }>();
                issue::<{ 0x26004060 + $col }>();
                issue::<{ 0x26004080 + $col }>();
                issue::<{ 0x260040a0 + $col }>();
                issue::<{ 0x260040c0 + $col }>();
            };
        }
        if phases == 1 {
            issue::<{ PRODUCT.record() }>()
        } else {
            issue::<{ PHASE_PREFIX.record() }>()
        }
        column!(0);
        issue::<0x260080e0>();
        column!(8);
        issue::<0x260080e8>();
        column!(16);
        issue::<0x260080f0>();
        column!(24);
        if phases == 1 {
            if release {
                issue::<0x26c0c0f8>()
            } else {
                issue::<0x2600c0f8>()
            }
        } else {
            // Record with execution even on the first panel. A non-executing
            // load cannot be fused safely by the TRISC instruction cache.
            for _ in 1..phases {
                issue::<0x2600c0f8>();
                issue::<{ PHASE_PREFIX.play() }>();
            }
            if release {
                issue::<0x26c000f8>()
            } else {
                issue::<0x260000f8>()
            }
        }
        if depth > 16 {
            issue::<0x01800000>()
        }
        Accumulated
    }
}
impl Pack {
    fn prepare(tile: Tile) -> Self {
        cfg(12, 64 << 16);
        cfg(18, 1);
        cfg(68, 0);
        // INT32 uses sign-magnitude, all FP variants accumulate to FP32.
        cfg(70, if tile.format == Format::I8 { 0x881 } else { 1 });
        cfg(40, 0);
        cfg(69, tile.c.0.offset() / 16 - 1);
        fence();
        issue::<0x5e803c00>(); // 16 32-bit values per packed row
        issue::<0x5480000f>();
        sync();
        Self
    }
    fn wait(&mut self, half: u32) -> ReadyHalf {
        issue::<0xa6010005>();
        issue::<0xa5000004>();
        sync();
        ReadyHalf(half)
    }
    fn release(&mut self, _done: Packed) {
        issue::<0xa4000008>()
    }
}
impl ReadyHalf {
    fn pack(self) -> Packed {
        macro_rules! rows {
            ($base:literal,$($row:literal),+) => {
                $(issue::<{0x50840000+$base+$row}>();issue::<0x41000000>();)+
                issue::<{0x50840000+$base+252}>();issue::<0x41000001>();
            }
        }
        macro_rules! half {
            ($base:literal) => {
                rows!(
                    $base, 0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 72,
                    76, 80, 84, 88, 92, 96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140,
                    144, 148, 152, 156, 160, 164, 168, 172, 176, 180, 184, 188, 192, 196, 200, 204,
                    208, 212, 216, 220, 224, 228, 232, 236, 240, 244, 248
                );
            };
        }
        if self.0 == 0 {
            half!(0);
        } else {
            half!(256);
        }
        sync();
        Packed
    }
}

impl Tile {
    /// Profile each stage separately, without waiting on a downstream
    /// consumer. K=16 fits in a single pair of source banks. Hold the
    /// banks for repeated matrix operations and hold DST during packing.
    /// The final pass releases each resource and the result remains in L1.
    /// # Safety
    /// Same as pipeline, but the descriptor must have depth 16.
    pub unsafe fn isolated(self, hart: u32, gate: Barrier, count: u32) -> u32 {
        assert!(self.depth == 16 && count != 0 && (2..=4).contains(&hart));
        let mut unpack = (hart == 2).then(|| Unpack::prepare(self));
        let mut multiply = (hart == 3).then(|| Multiply::prepare(self));
        gate.wait();
        let mut pack = (hart == 4).then(|| Pack::prepare(self));
        gate.wait();
        let mut elapsed = 0;
        if let Some(u) = &mut unpack {
            let start = cycles();
            for _ in 1..count {
                issue::<0xa2400006>();
                issue::<0x5160000b>();
                issue::<0x5460000f>();
                issue::<0x42008081>();
                issue::<0x42808081>();
            }
            u.send(16);
            sync();
            elapsed = cycles().wrapping_sub(start);
        }
        gate.wait();
        if let Some(m) = &mut multiply {
            let dst = m.acquire(0);
            let start = cycles();
            for _ in 1..count {
                let _ = EmptyHalf(0).multiply(16, self.fidelity.phases(), false);
            }
            m.commit(dst.multiply(16, self.fidelity.phases(), true));
            sync();
            elapsed = cycles().wrapping_sub(start);
        }
        gate.wait();
        if let Some(p) = &mut pack {
            let dst = p.wait(0);
            let start = cycles();
            for _ in 1..count {
                let _ = ReadyHalf(0).pack();
            }
            p.release(dst.pack());
            sync();
            elapsed = cycles().wrapping_sub(start);
        }
        gate.wait();
        elapsed
    }
    /// Run the same L1 product one or more times for steady-state profiling.
    /// Returns TRISC cycles including waits but excluding initial setup.
    /// # Safety
    /// Each of TRISC0/1/2 calls exactly once with its own id 2/3/4, the
    /// same descriptor, a three-party barrier and the same iteration count.
    /// The three threads collectively own the Tensix backend and these
    /// regions. Only the unpacker reads A/B and only the packer writes C.
    /// The caller must initialize the input payloads, including exponents,
    /// and keep all DMA away from these ranges until all three calls return.
    pub unsafe fn pipeline(self, hart: u32, gate: Barrier, count: u32) -> u32 {
        assert!((2..=4).contains(&hart) && count != 0);
        let mut unpack = (hart == 2).then(|| Unpack::prepare(self));
        let mut multiply = (hart == 3).then(|| Multiply::prepare(self));
        gate.wait();
        let mut pack = (hart == 4).then(|| Pack::prepare(self));
        gate.wait();
        let begin = cycles();
        if let Some(u) = &mut unpack {
            for _ in 0..count {
                u.send(self.depth)
            }
        } else if let Some(m) = &mut multiply {
            for i in 0..count {
                let dst = m.acquire(i & 1);
                m.commit(dst.multiply(self.depth, self.fidelity.phases(), true));
            }
        } else if let Some(p) = &mut pack {
            for i in 0..count {
                let dst = p.wait(i & 1);
                p.release(dst.pack());
            }
        }
        sync();
        let elapsed = cycles().wrapping_sub(begin);
        gate.wait();
        elapsed
    }
}

impl Gddr {
    /// Run once on all five harts. BRISC reads both operands and waits for
    /// the final GDDR6 write acknowledgement. NCRISC remains available.
    /// Returns BRISC completion cycles or the local TRISC stage duration.
    /// # Safety
    /// Requires exclusive access as for Tile::pipeline and tt::transfers.
    /// All four participants must agree on the descriptors, barriers and
    /// tile number. The two barriers must be disjoint and initialized.
    pub unsafe fn run(self, tile: u32, hart: u32, math: Barrier, io: Barrier) -> u32 {
        assert!(math.parties == 3 && io.parties == 4 && hart < 5);
        if hart == 1 {
            return 0;
        }
        if hart != 0 {
            io.wait();
            let dt = unsafe { self.local.pipeline(hart, math, 1) };
            io.wait();
            return dt;
        }
        let a = self.local.a.0.slice(0, self.a.0.bytes).unwrap();
        let b = self.local.b.0.slice(0, self.b.0.bytes).unwrap();
        let c = self.local.c.0.slice(0, self.c.0.bytes).unwrap();
        let t = cycles();
        unsafe {
            super::transfers(tile, |q| {
                let x = q.read(self.noc[0], self.a, a).unwrap();
                let y = q.read(self.noc[1], self.b, b).unwrap();
                q.wait(x).unwrap();
                q.wait(y).unwrap();
                {
                    let _reservation = q.local3(a, b, c).unwrap();
                    io.wait();
                    io.wait();
                }
                let z = q.write(self.noc[2], c, self.c).unwrap();
                q.wait(z).unwrap();
                let counts = q.counters();
                assert!(counts.reads == 2 && counts.writes == 1 && counts.waited == 3);
            })
        }
        cycles().wrapping_sub(t)
    }
}

impl NegStream {
    /// Five-hart stream. Copy forwards A after fetching both operands.
    /// Matrix consumes resident inputs. Negate repeatedly negates the two
    /// existing DST halves, starting at half zero (no matrix or DMA).
    /// Resident fuses both engines on initialized L1 inputs.
    /// Serial and Overlap compute -(A B) with acknowledged writeback.
    /// # Safety
    /// All five harts must agree on tile ID, descriptors, mode and an
    /// independent five-party barrier. Exclusively own both NoCs, backend,
    /// zeroed control slots and all buffers. Initialize resident operands
    /// for Matrix, both DST halves for Negate, GDDR inputs otherwise.
    #[inline(always)]
    pub unsafe fn run(self, id: u32, hart: u32, gate: Barrier, mode: StreamMode) -> u32 {
        use StreamMode::*;
        assert!(id < 120 && hart < 5 && gate.parties == 5);
        let sem =
            |i: u32| unsafe { Semaphore::new(self.control.slice(i * 64, 64).unwrap()).unwrap() };
        let (loaded, packed, written) = (sem(0), sem(1), sem(2));
        let t = self.tile;
        let n = Tile::OUTPUT_BYTES;
        let slot = |r: Local, i: u32| r.slice(i * n, n).unwrap();
        let remote = |j: usize, i: u32| self.buffers[j].slice(i * n, n).unwrap();
        let dma = matches!(mode, Copy | Serial | Overlap);
        let math = !matches!(mode, Copy | Negate);
        let mut u = (math && hart == 2).then(|| Unpack::prepare(t));
        let mut m = (math && hart == 3).then(|| Multiply::prepare(t));
        gate.wait();
        let mut p = (hart == 4 && mode != Copy).then(|| {
            let p = Pack::prepare(t);
            issue::<0xb2010000>();
            issue::<0xb2050000>();
            issue::<0xb20c0000>();
            issue::<0xb21c0000>();
            issue::<0x3700000f>();
            if mode != Matrix {
                issue::<0x8a00300a>();
            }
            sync();
            p
        });
        gate.wait();
        let start = cycles();
        if dma && hart == 0 {
            unsafe {
                super::transfers_on(id, Noc::Zero, |q| {
                    for i in 0..self.count {
                        if mode == Serial {
                            written.wait(i)
                        }
                        let a = q.read(Noc::Zero, remote(0, i), slot(t.a.0, i)).unwrap();
                        let b = q.read(Noc::Zero, remote(1, i), slot(t.b.0, i)).unwrap();
                        q.wait(a).unwrap();
                        q.wait(b).unwrap();
                        loaded.swap(i + 1);
                    }
                })
            }
        } else if dma && hart == 1 {
            unsafe {
                super::transfers_on(id, Noc::One, |q| {
                    for i in 0..self.count {
                        let src = if mode == Copy {
                            loaded.wait(i + 1);
                            t.a.0
                        } else {
                            packed.wait(i + 1);
                            t.c.0
                        };
                        let e = q.write(Noc::One, slot(src, i), remote(2, i)).unwrap();
                        q.wait(e).unwrap();
                        written.swap(i + 1);
                    }
                })
            }
        } else if let Some(u) = &mut u {
            for i in 0..self.count {
                if dma {
                    // Keep the next pair available so the second MVMUL can
                    // issue during the first epilogue even on a slow link.
                    loaded.wait(if mode == Overlap {
                        (i | 1).min(self.count - 1) + 1
                    } else {
                        i + 1
                    })
                }
                cfg(76, slot(t.b.0, i).offset() / 16 - 1);
                cfg(124, slot(t.a.0, i).offset() / 16 - 1);
                fence();
                u.send(t.depth);
                issue::<0xa2400006>();
                sync();
            }
        } else if let Some(m) = &mut m {
            for i in 0..self.count {
                if mode == Serial {
                    loaded.wait(i + 1)
                }
                let dst = m.acquire(i & 1);
                m.commit(dst.multiply(t.depth, t.fidelity.phases(), true));
            }
            sync();
        } else if let Some(p) = &mut p {
            for i in 0..self.count {
                let dst = if math {
                    p.wait(i & 1)
                } else {
                    ReadyHalf(i & 1)
                };
                cfg(69, slot(t.c.0, i).offset() / 16 - 1);
                fence();
                // Drain the entire epilogue before starting the Pack sequence.
                // A sync in the middle of a non-final PACK sequence can deadlock.
                if mode != Matrix {
                    super::Dst::negate_half(dst.0 != 0)
                }
                let done = dst.pack();
                if math {
                    p.release(done)
                }
                packed.swap(i + 1);
            }
            sync();
        }
        let local = cycles().wrapping_sub(start);
        gate.wait();
        if hart < 2 {
            local
        } else {
            cycles().wrapping_sub(start)
        }
    }
}
