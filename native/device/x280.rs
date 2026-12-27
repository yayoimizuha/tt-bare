// Blackhole L2CPU host interface. No accesses in Device::open or Drop.
use super::{telemetry::ARC, *};
const CLUSTERS: [Coord; 4] = [(8, 3), (8, 9), (8, 5), (8, 7)];
const RELEASE: usize = 0x80030014;
const PLL1: usize = 0x80020504;
const PLL5: usize = 0x80020514;
const WAY: usize = 0x02010008;
const ABI: u64 = 0x54544202;
const MAIL: usize = LIM + 0x1000;
const QUARANTINE: usize = LIM + 0x1104;
const LIM: usize = 0x08000000;
const VECTOR: usize = 0xfffff7fefff10000;
const MARKER: u64 = 0xecc17e57c0ded00d;
const EXTENT: u64 = 128 * 1024;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct X280Status {
    pub enabled: u8,
    pub running: u8,
    pub pll1: u32,
    pub pll5: u32,
    pub mhz: [u32; 4],
    pub cache_ways: [u8; 4],
    pub primed: u8,
    pub vectors: [u64; 4],
}
impl Device {
    fn pair(&mut self, xy: Coord, addr: usize) -> Result<u64> {
        Ok(self.read(xy, addr)? as u64 | ((self.read(xy, addr + 4)? as u64) << 32))
    }
    // A disconnected producer may have left stores in flight. Do not
    // permit unrelated Tensix launches or GDDR reuse during recovery.
    pub(super) fn x280_active(&mut self) -> Result<bool> {
        let r = self.read(ARC, RELEASE)?;
        if r == u32::MAX {
            return Err(Error::other("reset register unavailable"));
        }
        if r & 0xf0 == 0 {
            return Ok(false);
        }
        let s = self.x280_status()?;
        if s.running & !s.primed != 0 {
            return Ok(true);
        }
        for (i, xy) in CLUSTERS.into_iter().enumerate() {
            if s.running & (1 << i) != 0 {
                if self.read(xy, QUARANTINE)? != 0 {
                    return Ok(true);
                }
                for h in 0..4 {
                    let p = MAIL + h * 64;
                    if self.pair(xy, p + 8)? != ABI
                        || self.pair(xy, p + 16)? == 0
                        || self.pair(xy, p)? != 1
                    {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }
    pub fn x280_status(&mut self) -> Result<X280Status> {
        if self.failed {
            return Err(Error::other("device unavailable until reset"));
        }
        // After KMD wakes the L2CPU clocks the first ARC sample may
        // still describe the idle card. Never infer an unprimed LIM
        // from disabled clocks. Wait for a new publication and read
        // the full status again before making a setup decision.
        let mut telemetry = self.telemetry()?;
        let start = Instant::now();
        while telemetry
            .l2_mhz
            .iter()
            .enumerate()
            .any(|(i, &v)| telemetry.enabled_x280 & (1 << i) != 0 && v == 0)
        {
            let left = Duration::from_secs(2).saturating_sub(start.elapsed());
            if left.is_zero() {
                return Err(Error::other("enabled X280 clocks remain gated"));
            }
            telemetry = self.fresh_telemetry(left)?;
        }
        let release = self.read(ARC, RELEASE)?;
        let mut status = X280Status {
            enabled: (telemetry.enabled_x280 & 15) as u8,
            running: ((release >> 4) & 15) as u8,
            pll1: self.read(ARC, PLL1)?,
            pll5: self.read(ARC, PLL5)?,
            mhz: telemetry.l2_mhz,
            cache_ways: [0; 4],
            primed: 0,
            vectors: [0; 4],
        };
        if release == u32::MAX
            || status.pll1 == u32::MAX
            || status.pll5 == u32::MAX
            || telemetry.enabled_x280 == u32::MAX
        {
            return Err(Error::other("ARC clock or reset register unavailable"));
        }
        for (i, xy) in CLUSTERS.into_iter().enumerate() {
            if status.enabled & (1 << i) == 0 || status.mhz[i] == 0 {
                continue;
            }
            let ways = self.read(xy, WAY)?;
            if ways == u32::MAX {
                return Err(Error::other(format!("L2CPU {i}: unreadable WayEnable")));
            }
            status.cache_ways[i] = (ways & 15) as u8 + 1;
            if status.cache_ways[i] < 16
                && self.pair(xy, LIM + 0x800)? == MARKER
                && self.pair(xy, LIM + 0x808)? == EXTENT
            {
                status.primed |= 1 << i;
            }
            status.vectors[i] = self.pair(xy, VECTOR)?;
        }
        Ok(status)
    }
}

mod pll;
impl Device {
    fn checked_write(&mut self, xy: Coord, addr: usize, v: u32) -> Result<()> {
        self.write(xy, addr, v)?;
        let got = self.read(xy, addr)?;
        if got != v {
            return Err(Error::other(format!(
                "readback at {xy:?}/{addr:x}: wrote {v:x}, got {got:x}"
            )));
        }
        Ok(())
    }
    fn ways(&mut self, xy: Coord, ways: u8) -> Result<()> {
        self.checked_write(xy, WAY, (ways - 1) as u32)
    }
    /// Initialize the first 128 KiB of LIM on all enabled X280 tiles via
    /// the zero device. A nonzero return mask means a warm ASIC reset is
    /// required before boot. Does not perform that reset.
    ///
    /// # Safety
    /// Exclusive card ownership including monitoring tools is mandatory.
    /// Consumes all L3 ways until reset. Do not interrupt this operation.
    pub unsafe fn prime_x280(&mut self) -> Result<u8> {
        let s = self.x280_status()?;
        let mask = s.enabled & !s.primed;
        if mask == 0 && s.enabled != 0 {
            return Ok(0);
        }
        if s.cache_ways.contains(&16) {
            return Err(Error::other("no LIM, warm reset required"));
        }
        self.cold(s, |d| {
            for (i, xy) in CLUSTERS.into_iter().enumerate() {
                if mask & (1 << i) == 0 {
                    continue;
                }
                d.ways(xy, 16)?;
                for m in 0..38 {
                    d.checked_write(xy, 0x02010800 + 8 * m, 0x8000)?;
                }
                // Partial writes allocate zero-filled lines with valid ECC.
                const ZERO: usize = 0x0a000000;
                for line in (0..EXTENT as usize).step_by(64) {
                    d.write(xy, ZERO + line, 0)?;
                }
                for (off, v) in [(0x808, EXTENT), (0x800, MARKER)] {
                    d.write(xy, ZERO + off, v as u32)?;
                    d.write(xy, ZERO + off + 4, (v >> 32) as u32)?;
                }
                if d.read(xy, WAY)? != 15 {
                    return Err(Error::other("WayEnable changed during ECC prime"));
                }
            }
            Ok(mask)
        })
    }
}
#[cfg(feature = "x280")]
mod monitor;
#[cfg(feature = "x280")]
pub use monitor::*;

#[cfg(feature = "x280")]
mod windows;
#[cfg(feature = "x280")]
pub use windows::{X280Target, X280Window};

#[cfg(feature = "x280")]
mod dma;
#[cfg(feature = "x280")]
pub use dma::{X280Address, X280CopyMethod, X280CopyPlan, X280CopyReport, X280CopyTicket};
