//! Full clean initialization of Blackhole Tensix tiles, NIUs, L1 SRAM, and GDDR6.
//!
//! Run automatically by [`Device::open`] / [`Device::open_with_clock`] whenever
//! X280 is inactive so that residual state from prior runtimes (such as TTNN
//! multicast counters, stale NIU command lanes, dirty Tensix backend/thread
//! configs, SFPU state, L1 firmware, or GDDR6 buffers) is completely scrubbed
//! without requiring an external ASIC reset.
use super::*;

const NOC0_BASE: usize = 0xffb2_0000;
const NOC1_BASE: usize = 0xffb3_0000;

// RISCV_DEBUG_REG_SOFT_RESET_0 (0xffb1_21b0) bits 0..23 EXCEPT bit 10.
// Bit 10 (Matrix Unit / FPU soft reset) must NEVER be pulsed on Blackhole:
// hardware erratum can leave FPU discarding writes to some Dst columns until
// a full chip reset. Matrix/SFPU/Dst state is scrubbed in-band by the kernel.
const SAFE_TENSIX_RESET: u32 = 0x00ff_fbff;
const TRISC_PC_BUF_OVERRIDE: usize = 0xffb1_2090;
const DEST_CG_CTRL: usize = 0xffb1_2240;
const DEST_CG_CTRL_DEFAULT: u32 = 0xffff_ff01;
const FIFO_ALL_EMPTY: u32 = 0x1010_1010;

// Application GDDR6 bounds (0..64 MiB and 4_000_000_000.. are ARC-reserved).
const DRAM_START: u32 = 64 * 1024 * 1024;
const DRAM_END: u32 = 4_000_000_000;
// 1250 MiB per port for ports 0 and 1; port 2 covers the remaining ~1250.7 MiB.
const DRAM_THIRD: u32 = 1250 * 1024 * 1024;
#[cfg(test)]
const DRAM_CHUNK: u32 = 128 * 1024;

const SCRUB_OK: u32 = 0x5343_5242;

const fn gddr_slice(port: u32) -> (u32, u32) {
    match port {
        0 => (DRAM_START, DRAM_START + DRAM_THIRD),
        1 => (DRAM_START + DRAM_THIRD, DRAM_START + 2 * DRAM_THIRD),
        _ => (DRAM_START + 2 * DRAM_THIRD, DRAM_END),
    }
}

#[tt_bare_macros::kernel(zba_zbb)]
fn scrub_device(tile: u32, hart: u32, clear_gddr: u32) -> u32 {
    use core::ptr::{read_volatile, write_volatile};
    use tt::{Dram, Local, Noc, fence, tensix};

    const TENSIX_CFG_BASE: u32 = 0xffef_0000;
    const STATE_RESET_EN_CFG0: u32 = TENSIX_CFG_BASE + 4 * 4;
    const STATE_RESET_EN_CFG1: u32 = TENSIX_CFG_BASE + (224 + 4) * 4;
    const SYNC_CFG: *mut u32 = 0xb040 as *mut u32;
    const SYNC_L1_LO: *mut u32 = 0xb044 as *mut u32;
    const SYNC_L1_HI: *mut u32 = 0xb048 as *mut u32;
    const SCRUB_OK_DEV: u32 = 0x5343_5242;

    #[inline(always)]
    unsafe fn clear_niu_lanes() {
        let mut noc = 0u32;
        while noc < 2 {
            let base = 0xffb2_0000u32 + (noc << 16);
            let mut lane = 0u32;
            while lane < 4 {
                let lb = base + (lane << 11);
                let mut r = 0u32;
                while r < 12 {
                    unsafe { write_volatile((lb + (r << 2)) as *mut u32, 0) };
                    r += 1;
                }
                lane += 1;
            }
            noc += 1;
        }
    }

    #[inline(always)]
    unsafe fn zero_l1_words(mut addr: u32, end: u32) {
        while addr < end {
            let p = addr as *mut u32;
            unsafe {
                p.write_volatile(0);
                p.add(1).write_volatile(0);
                p.add(2).write_volatile(0);
                p.add(3).write_volatile(0);
                p.add(4).write_volatile(0);
                p.add(5).write_volatile(0);
                p.add(6).write_volatile(0);
                p.add(7).write_volatile(0);
            }
            addr += 32;
        }
    }

    match hart {
        0 => unsafe {
            // Wipe stale initiator fields before any transfer uses the NIU.
            clear_niu_lanes();
            fence();

            while read_volatile(SYNC_L1_LO) == 0 || read_volatile(SYNC_L1_HI) == 0 {
                fence();
            }
            fence();

            let mut total_written = 0u32;
            if clear_gddr != 0 && tile < 24 {
                let bank = tile & 7;
                let port = tile >> 3;
                let noc = if tile & 1 == 0 { Noc::Zero } else { Noc::One };
                let dram_start = 64u32 * 1024 * 1024;
                let dram_end = 4_000_000_000u32;
                let third = 1250u32 * 1024 * 1024;
                let (mut off, end) = if port == 0 {
                    (dram_start, dram_start + third)
                } else if port == 1 {
                    (dram_start + third, dram_start + 2 * third)
                } else {
                    (dram_start + 2 * third, dram_end)
                };
                let full_src = Local::new(0x20000, 128 * 1024).unwrap();
                tt::transfers(tile, |q| {
                    let mut inflight: [Option<tt::Event<'_>>; 8] =
                        [None, None, None, None, None, None, None, None];
                    let mut slot = 0usize;
                    while off < end {
                        if let Some(ev) = inflight[slot].take() {
                            q.wait(ev).unwrap();
                        }
                        let rem = end - off;
                        let chunk = if rem > 128 * 1024 { 128 * 1024 } else { rem };
                        let src = if chunk == 128 * 1024 {
                            full_src
                        } else {
                            full_src.slice(0, chunk).unwrap()
                        };
                        let dst = Dram::via(bank, port, off, chunk).unwrap();
                        inflight[slot] = Some(q.write(noc, src, dst).unwrap());
                        slot = (slot + 1) & 7;
                        off += chunk;
                        total_written += chunk;
                    }
                    q.barrier();
                });
            }

            // Leave zero NIU lane or counter residue after GDDR6 scrub.
            clear_niu_lanes();
            write_volatile(0xffb2_0060 as *mut u32, 0xffff);
            write_volatile(0xffb3_0060 as *mut u32, 0xffff);
            write_volatile(0xffb2_017c as *mut u32, 0xffff);
            write_volatile(0xffb3_017c as *mut u32, 0xffff);
            fence();
            if clear_gddr != 0 && tile < 24 {
                total_written
            } else {
                SCRUB_OK_DEV
            }
        },
        1 => unsafe {
            zero_l1_words(0x10000, 0x98000);
            fence();
            write_volatile(SYNC_L1_LO, 1);
            SCRUB_OK_DEV
        },
        2 => unsafe {
            // Instantaneously zero Config[0][0..180] and Config[1][0..180].
            write_volatile(STATE_RESET_EN_CFG0 as *mut u32, 0);
            write_volatile(STATE_RESET_EN_CFG1 as *mut u32, 0);
            // Zero global config registers 180..=222, skipping 186 (PRNG reseed).
            let mut idx = 180u32;
            while idx <= 222 {
                if idx != 186 {
                    write_volatile((TENSIX_CFG_BASE + idx * 4) as *mut u32, 0);
                }
                idx += 1;
            }
            fence();
            write_volatile(SYNC_CFG, 1);

            let mut reg = 0u32;
            while reg < 68 {
                tensix::op(0xb200_0000 | (reg << 16)); // SETC16(reg, 0)
                reg += 1;
            }
            tensix::op(0xa300_03fc); // SEMINIT(max=0, init=0, mask=0xff)
            tensix::op(0x51e0_000f); // SETADCXY(all=7, 0,0,0,0, mask=0xf)
            tensix::op(0x54e0_000f); // SETADCZW(all=7, 0,0,0,0, mask=0xf)
            tensix::op(0x5ee0_0000); // SETADCXX(all=7, 0, 0)
            tensix::op(0x2100_0000); // CLREXPHIST
            tensix::drain();
            SCRUB_OK_DEV
        },
        3 => unsafe {
            while read_volatile(SYNC_CFG) == 0 {
                fence();
            }
            fence();

            let mut reg = 0u32;
            while reg < 68 {
                tensix::op(0xb200_0000 | (reg << 16)); // SETC16(reg, 0)
                reg += 1;
            }
            tensix::op(0x1018_0000); // ZEROACC(mode=ALL_OF_DST)
            tensix::op(0x1100_0007); // ZEROSRC(both banks, SrcA + SrcB)
            tensix::op(0x3700_003f); // SETRWC(0, 0, 0, 0, 0, mask=0x3f)

            // Clean SFPU without pulsing SOFT_RESET_0 bit 10.
            tensix::op(0x8a00_0002); // SFPENCC: unconditional, all lanes enabled
            let mut r = 0u32;
            while r < 8 {
                tensix::op(0x7102_0000 | (r << 20)); // SFPLOADI(r, uint16, 0)
                r += 1;
            }
            tensix::op(0x9100_00f0); // SFPCONFIG(0, LaneConfig=15, from LReg[0]=0)
            let mut vd = 0u32;
            while vd <= 8 {
                tensix::op(0x9100_0000 | (vd << 4)); // LoadMacroConfig = 0
                vd += 1;
            }
            let mut c = 11u32;
            while c <= 14 {
                tensix::op(0x9100_0001 | (c << 4)); // Restore LReg[11..14] defaults
                c += 1;
            }
            tensix::drain();
            SCRUB_OK_DEV
        },
        _ => unsafe {
            let mut reg = 0u32;
            while reg < 68 {
                tensix::op(0xb200_0000 | (reg << 16)); // SETC16(reg, 0)
                reg += 1;
            }
            tensix::drain();
            zero_l1_words(0x98000, 0x180000);
            fence();
            write_volatile(SYNC_L1_HI, 1);
            SCRUB_OK_DEV
        },
    }
}

impl Device {
    /// Scrub all 120 Tensix tiles (NIU counters & command lanes, safe Tensix
    /// soft reset, backend/thread configs, semaphores, SrcA/SrcB/Dst/SFPU),
    /// all application L1 SRAM (`0..0x10` and `0x20..0x180000`, preserving the
    /// ARC reservation at `0x10..0x20`), and all 8 GDDR6 banks (`64 MiB .. 4 GB`).
    pub fn clean(&mut self) -> Result<()> {
        self.healthy()?;
        if self.running.is_some() {
            return Err(Error::other("program still active"));
        }
        self.clean_all()
    }

    pub(super) fn clean_all(&mut self) -> Result<()> {
        if self.x280_busy {
            return Ok(());
        }

        // Phase 1: Verify every worker is idle and no NIU DMA is in flight,
        // clear NIU counters/RTZ state, and pulse safe Tensix soft reset.
        for i in 0..TILES {
            let xy = tile(i);
            if self.read(xy, RESET)? != STOP {
                return Err(Error::other(format!("worker {i} is not idle")));
            }
            for (noc, base) in [(0usize, NOC0_BASE), (1usize, NOC1_BASE)] {
                let cfg = self.read(xy, base + 0x100)?;
                if cfg == u32::MAX || cfg & (1 << 14) == 0 || cfg & (1 << 12) != 0 {
                    return Err(Error::other(format!(
                        "worker {i} NoC {noc} NIU_CFG_0 invalid ({cfg:#x})"
                    )));
                }
                if cfg & (1 << 16) != 0 {
                    let avail = self.read(xy, base + 0x64)?;
                    if avail != FIFO_ALL_EMPTY {
                        return Err(Error::other(format!(
                            "worker {i} NoC {noc} request FIFO not empty ({avail:#x})"
                        )));
                    }
                    self.write(xy, base + 0x100, cfg & !(1 << 16))?;
                    self.write(xy, base + 0x174, 1 << 4)?;
                }
                for lane in 0..4 {
                    if self.read(xy, base + lane * 0x800 + 0x40)? != 0 {
                        return Err(Error::other(format!(
                            "worker {i} NoC {noc} lane {lane} command active"
                        )));
                    }
                }
                for id in 0..16 {
                    if self.read(xy, base + 0x280 + id * 4)? != 0 {
                        return Err(Error::other(format!(
                            "worker {i} NoC {noc} ID {id} outgoing write active"
                        )));
                    }
                }
                self.write(xy, base + 0x60, 0xffff)?;
                self.write(xy, base + 0x178, 0)?;
                self.write(xy, base + 0x17c, 0xffff)?;
                for id in 0..16 {
                    if self.read(xy, base + 0x240 + id * 4)? != 0 {
                        return Err(Error::other(format!(
                            "worker {i} NoC {noc} ID {id} outstanding counter did not clear"
                        )));
                    }
                }
            }
            self.write(xy, RESET, SAFE_TENSIX_RESET)?;
            self.write(xy, TRISC_PC_BUF_OVERRIDE, 0)?;
            self.write(xy, DEST_CG_CTRL, DEST_CG_CTRL_DEFAULT)?;
            self.write(xy, RESET, STOP)?;
            if self.read(xy, RESET)? != STOP {
                return Err(Error::other(format!(
                    "worker {i} soft reset restore failed"
                )));
            }
        }

        // Phase 1b: Restore all 24 GDDR6 endpoint NIUs (8 banks x 3 ports).
        // Cold-boot firmware sets NIU_CFG_0 bit 15 (AXI subordinate enable =
        // GDDR6 address space) on every DRAM port; prior runtimes (TTNN/UMD)
        // can leave bit 15 cleared on a subset of ports, routing accesses to
        // DRAM-tile internal space instead of GDDR6.
        for bank in 0..8usize {
            let (bx, by) = bank_xy(bank);
            for port in 0..3usize {
                let xy = (bx, by + port);
                for (noc, base) in [(0usize, NOC0_BASE), (1usize, NOC1_BASE)] {
                    let cfg = self.read(xy, base + 0x100)?;
                    if cfg == u32::MAX || cfg & (1 << 14) == 0 || cfg & (1 << 12) != 0 {
                        return Err(Error::other(format!(
                            "GDDR bank {bank} port {port} NoC {noc} NIU_CFG_0 invalid ({cfg:#x})"
                        )));
                    }
                    let mut target = cfg | (1 << 15);
                    if cfg & (1 << 16) != 0 {
                        let avail = self.read(xy, base + 0x64)?;
                        if avail != FIFO_ALL_EMPTY {
                            return Err(Error::other(format!(
                                "GDDR bank {bank} port {port} NoC {noc} FIFO not empty ({avail:#x})"
                            )));
                        }
                        target &= !(1 << 16);
                        self.write(xy, base + 0x174, 1 << 4)?;
                    }
                    if target != cfg {
                        self.write(xy, base + 0x100, target)?;
                        if self.read(xy, base + 0x100)? & (1 << 15) == 0 {
                            return Err(Error::other(format!(
                                "GDDR bank {bank} port {port} NoC {noc} failed to restore GDDR mode"
                            )));
                        }
                    }
                    for lane in 0..4 {
                        if self.read(xy, base + lane * 0x800 + 0x40)? != 0 {
                            return Err(Error::other(format!(
                                "GDDR bank {bank} port {port} NoC {noc} lane {lane} active"
                            )));
                        }
                    }
                    for id in 0..16 {
                        if self.read(xy, base + 0x280 + id * 4)? != 0 {
                            return Err(Error::other(format!(
                                "GDDR bank {bank} port {port} NoC {noc} ID {id} outgoing active"
                            )));
                        }
                    }
                    self.write(xy, base + 0x60, 0xffff)?;
                    self.write(xy, base + 0x178, 0)?;
                    self.write(xy, base + 0x17c, 0xffff)?;
                }
            }
        }

        // Phase 2: Run the on-device scrub kernel on all 120 tiles in parallel
        // using mailbox completion (no coherent DMA buffer allocated, no extra
        // NIU writes on exit) and zero pinned launch windows so caller window
        // budgets remain pristine.
        let prev_launch_limit = self.mailboxes.limit();
        let prev_control_limit = self.controls.limit();
        self.set_launch_window_limit(0)?;
        self.set_control_window_limit(0)?;

        let code = scrub_device_image().bytes();
        let mut args = [[0u32; 20]; TILES];
        for (i, row) in args.iter_mut().enumerate() {
            row[2] = i as u32;
            row[3] = 1; // clear GDDR6 as well
        }
        let launch_res = unsafe { self.launch(code, 0xb000, &mut args, Duration::from_secs(10)) };

        // Restore default window limits regardless of outcome.
        let _ = self.set_launch_window_limit(prev_launch_limit);
        let _ = self.set_control_window_limit(prev_control_limit);

        launch_res?;

        for (i, row) in args.iter().enumerate() {
            let expected0 = if i < 24 {
                let (s, e) = gddr_slice((i >> 3) as u32);
                e - s
            } else {
                SCRUB_OK
            };
            if row[4] != expected0
                || row[5] != SCRUB_OK
                || row[6] != SCRUB_OK
                || row[7] != SCRUB_OK
                || row[8] != SCRUB_OK
            {
                return Err(Error::other(format!(
                    "worker {i} scrub verification mismatch: {:x?}",
                    &row[4..9]
                )));
            }
        }

        // Phase 3: Wipe remaining low L1 (0..0x10 and 0x20..0x10000, preserving
        // the ARC reservation at 0x10..0x20) and reset host-side PC overrides.
        let zeros = alloc::vec![0u8; 0x10000];
        if self.broadcast.matches(Tiles::ALL) {
            self.broadcast.payload(0, &zeros[..16]);
            self.broadcast.payload(32, &zeros[32..]);
            unsafe { _mm_mfence() };
            let last = tile(TILES - 1);
            for addr in [0usize, 32, 0xb000, 0xb040, 0xfffc] {
                if self.read(last, addr)? != 0 {
                    return Err(self.transport_failure(Error::other(
                        "low L1 wipe readback mismatch",
                    )));
                }
            }
        } else {
            for i in 0..TILES {
                let xy = tile(i);
                self.put(xy, 0, &zeros[..16])?;
                self.put(xy, 32, &zeros[32..])?;
            }
        }

        const COLD_PCS: [(usize, u32); 6] = [
            (0x78, 0x6000),
            (0x7c, 0),
            (0x80, 0),
            (0x84, 0),
            (0x88, 0),
            (0x8c, 0),
        ];
        if self.broadcast.controls(Tiles::ALL) {
            for (off, value) in COLD_PCS {
                self.broadcast.control(RESET + off, value);
            }
            unsafe { _mm_mfence() };
            let _ = self.read(tile(TILES - 1), RESET)?;
        } else {
            for i in 0..TILES {
                let xy = tile(i);
                for (off, value) in COLD_PCS {
                    self.write(xy, RESET + off, value)?;
                }
            }
        }

        // Leave bookkeeping and KMD TLB pools completely clean for the caller.
        self.broadcast.reset(&self.fd)?;
        self.retained = None;
        self.traffic = Traffic::default();
        self.stats = LaunchStats::default();
        self.interval = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataflow::Dram;

    #[test]
    fn safe_soft_reset_excludes_fpu_bit10() {
        assert_eq!(SAFE_TENSIX_RESET & (1 << 10), 0);
        assert_eq!(SAFE_TENSIX_RESET & STOP, STOP);
        // Unpackers (0,1,7), Packers (2..5), Mover (6), Glue/TDMA (8), THCON (9),
        // SrcA/B AllowedClient+data (15,16,19..22), Packer Dst/ZEROACC (17), AutoTTSync (23).
        assert_eq!(SAFE_TENSIX_RESET | (1 << 10), 0x00ff_ffff);
    }

    #[test]
    fn gddr_slices_partition_application_memory_cleanly() {
        let (s0, e0) = gddr_slice(0);
        let (s1, e1) = gddr_slice(1);
        let (s2, e2) = gddr_slice(2);
        assert_eq!(s0, DRAM_START);
        assert_eq!(e0, s1);
        assert_eq!(e1, s2);
        assert_eq!(e2, DRAM_END);
        for (s, e) in [(s0, e0), (s1, e1), (s2, e2)] {
            assert!(s < e);
            assert_eq!(s % 64, 0);
            assert_eq!((e - s) % 64, 0);
            assert!(Dram::new(0, s, DRAM_CHUNK).is_ok());
            let tail = (e - s) % DRAM_CHUNK;
            if tail != 0 {
                assert!(Dram::new(0, e - tail, tail).is_ok());
            }
        }
    }

    #[test]
    fn scrub_kernel_fits_below_mailbox() {
        let img = scrub_device_image();
        let bytes = img.bytes();
        assert!(bytes.len() <= 0xb000, "scrub image too large: {}", bytes.len());
        assert!(bytes[16..32].iter().all(|&b| b == 0));
    }

    #[test]
    #[ignore = "requires exclusive access to P150a"]
    fn hardware_clean_scrub() {
        let _card = crate::tests::CARD.lock().unwrap();
        let t0 = Instant::now();
        let mut dev = Device::open().expect("Device::open after ttnn/dirty state failed");
        let open_ms = t0.elapsed().as_secs_f64() * 1e3;
        std::eprintln!("Device::open() full clean init: {open_ms:.2} ms");

        // Verify NIU counters & lanes are completely clean on all 120 tiles.
        for i in 0..TILES {
            let xy = tile(i);
            assert_eq!(dev.read(xy, RESET).unwrap(), STOP);
            assert_eq!(dev.read(xy, DEST_CG_CTRL).unwrap(), DEST_CG_CTRL_DEFAULT);
            for base in [NOC0_BASE, NOC1_BASE] {
                for id in 0..16 {
                    assert_eq!(dev.read(xy, base + 0x240 + id * 4).unwrap(), 0);
                    assert_eq!(dev.read(xy, base + 0x280 + id * 4).unwrap(), 0);
                }
                for lane in 0..4 {
                    for r in 0..12 {
                        assert_eq!(dev.read(xy, base + lane * 0x800 + r * 4).unwrap(), 0);
                    }
                }
            }
        }

        // Verify sampled L1 (low + high) across all 120 tiles and GDDR6 across all 8 banks are zero.
        let mut buf = [0xdead_beefu32; 16];
        for i in 0..TILES {
            for addr in [0x0usize, 0x20, 0xb000, 0x10000, 0x98000, 0x17ffc0] {
                unsafe {
                    dev.read_memory(
                        Memory::L1(i),
                        addr,
                        core::slice::from_raw_parts_mut(buf.as_mut_ptr().cast(), if addr == 0 { 16 } else { 64 }),
                    )
                    .unwrap();
                }
                let n = if addr == 0 { 4 } else { 16 };
                assert!(
                    buf[..n].iter().all(|&w| w == 0),
                    "tile {i} L1@{addr:#x} not zero: {:x?}",
                    &buf[..n]
                );
            }
        }
        for bank in 0..8 {
            for off in [
                DRAM_START as usize,
                (DRAM_START + DRAM_THIRD - 64) as usize,
                (DRAM_START + DRAM_THIRD) as usize,
                (DRAM_START + 2 * DRAM_THIRD) as usize,
                (DRAM_END - 64) as usize,
            ] {
                unsafe {
                    dev.read_memory(
                        Memory::Gddr(bank),
                        off,
                        core::slice::from_raw_parts_mut(buf.as_mut_ptr().cast(), 64),
                    )
                    .unwrap();
                }
                assert!(
                    buf.iter().all(|&w| w == 0),
                    "bank {bank} GDDR@{off:#x} not zero: {:x?}",
                    buf
                );
            }
        }

        // Dirty L1 and GDDR6 explicitly, call clean(), and verify everything returns to zero.
        let pattern = [0xa55a_1234u32; 16];
        let pbytes = bytes(&pattern);
        unsafe {
            dev.write_memory(Memory::L1(0), 0x20000, pbytes).unwrap();
            dev.write_memory(Memory::L1(119), 0x17ffc0, pbytes).unwrap();
            dev.write_memory(Memory::Gddr(0), DRAM_START as usize, pbytes)
                .unwrap();
            dev.write_memory(Memory::Gddr(7), (DRAM_END - 64) as usize, pbytes)
                .unwrap();
        }
        let t1 = Instant::now();
        dev.clean().expect("Device::clean failed");
        let clean_ms = t1.elapsed().as_secs_f64() * 1e3;
        std::eprintln!("Device::clean() full scrub: {clean_ms:.2} ms");

        for (mem, addr) in [
            (Memory::L1(0), 0x20000usize),
            (Memory::L1(119), 0x17ffc0),
            (Memory::Gddr(0), DRAM_START as usize),
            (Memory::Gddr(7), (DRAM_END - 64) as usize),
        ] {
            unsafe {
                dev.read_memory(
                    mem,
                    addr,
                    core::slice::from_raw_parts_mut(buf.as_mut_ptr().cast(), 64),
                )
                .unwrap();
            }
            assert!(buf.iter().all(|&w| w == 0), "{mem:?}@{addr:#x} survived clean: {buf:x?}");
        }
    }
}
