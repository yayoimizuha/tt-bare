// ARC firmware's CSM table: tt-kmd/blackhole.c and tt-umd/types/telemetry.hpp.
use super::*;
pub(super) const ARC: Coord = (8, 0);
const CSM: core::ops::Range<usize> = 0x10000000..0x10080000;

/// ARC tag 69. Tag 66 alone can report a tied maximum even at full speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockDecision {
    MinimumRequest(u16),
    MaximumLimit(ClockLimit),
    Floor,
    Sweep,
    Forced,
    Unknown(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockLimit {
    Fmax,
    Tdp,
    FastTdc,
    Tdc,
    AsicTemperature,
    BoardPower,
    Voltage,
    GddrTemperature,
    DopplerSlow,
    DopplerCritical,
    Host,
    Unknown(u16),
}
impl ClockDecision {
    pub fn decode(raw: u32) -> Self {
        use ClockLimit::*;
        let id = raw as u16;
        match raw >> 16 {
            0 => Self::MinimumRequest(id),
            1 => Self::MaximumLimit(match id {
                0 => Fmax,
                1 => Tdp,
                2 => FastTdc,
                3 => Tdc,
                4 => AsicTemperature,
                5 => BoardPower,
                6 => Voltage,
                7 => GddrTemperature,
                8 => DopplerSlow,
                9 => DopplerCritical,
                10 => Host,
                _ => Unknown(id),
            }),
            2 => Self::Floor,
            3 => Self::Sweep,
            4 => Self::Forced,
            _ => Self::Unknown(raw),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Telemetry {
    /// Firmware update number, independent of host polling.
    pub heartbeat: Option<u32>,
    pub update_ms: Option<u32>,
    pub ppm_info: Option<u32>,
    pub enabled_limits: Option<u32>,
    pub host_limit_mhz: Option<u32>,
    pub ai_mhz: u32,
    pub core_limit_a: u32,
    pub core_a: u32,
    pub vcore_mv: u32,
    pub tdp_limit_w: u32,
    pub board_limit_w: u32,
    pub kernel_throttler: Option<u32>,
    pub nop_starts: Option<u32>,
    pub max_ai_mhz: u32,
    pub l2_mhz: [u32; 4],
    pub input_w: u32,
    pub tdp_w: u32,
    pub asic_c: f64,
    pub gddr_c: u32,
    pub fan_rpm: u32,
    pub thermal_trips: u32,
    pub uncorrectable_gddr: u32,
    pub clock_limit_id: u32,
    pub ceiling_mhz: u32,
    pub cable_fault: bool,
    pub enabled_x280: u32,
    pub enabled_columns: u32,
    pub enabled_gddr: u32,
}

impl Telemetry {
    pub fn clock_decision(&self) -> Option<ClockDecision> {
        self.ppm_info.map(ClockDecision::decode)
    }
}
#[derive(Clone)]
pub(super) struct Table([usize; 80]);
impl Table {
    pub(super) fn discover(d: &mut Device) -> Result<Self> {
        let data = d.read(ARC, 0x80030430)? as usize;
        let hdr = d.read(ARC, 0x80030434)? as usize;
        let bad = || Error::other("unsupported ARC telemetry table");
        if !CSM.contains(&data)
            || !CSM.contains(&(hdr + 4))
            || !CSM.contains(&hdr)
            || (hdr | data) & 3 != 0
        {
            return Err(bad());
        }
        let version = d.read(ARC, hdr)?;
        let count = d.read(ARC, hdr + 4)? as usize;
        if (version >> 16) & 255 > 1 || count > 512 || hdr + 8 + count * 4 > CSM.end {
            return Err(bad());
        }
        let mut table = Self([0; 80]);
        for i in 0..count {
            let tag = d.read(ARC, hdr + 8 + i * 4)? as usize;
            if let Some(dest) = table.0.get_mut(tag & 65535) {
                let addr = data + (tag >> 16) * 4;
                if !CSM.contains(&addr) {
                    return Err(bad());
                }
                *dest = addr;
            }
        }
        Ok(table)
    }
    pub(super) fn value(&self, d: &mut Device, id: usize) -> Result<u32> {
        let addr = self.0[id];
        if addr == 0 {
            return Err(Error::other(format!("missing ARC telemetry tag {id}")));
        }
        d.read(ARC, addr)
    }
    pub(super) fn clocks(&self, d: &mut Device) -> Result<[u32; 4]> {
        Ok([
            self.value(d, 17)?,
            self.value(d, 18)?,
            self.value(d, 19)?,
            self.value(d, 20)?,
        ])
    }
    fn optional(&self, d: &mut Device, id: usize) -> Result<Option<u32>> {
        (self.0[id] != 0).then(|| self.value(d, id)).transpose()
    }
    pub(super) fn sample(&self, d: &mut Device) -> Result<Telemetry> {
        let limit = self.value(d, 66)?;
        if limit == u32::MAX {
            return Err(d.transport_failure(Error::other("invalid ARC clock limit")));
        }
        Ok(Telemetry {
            ppm_info: self.optional(d, 69)?,
            enabled_limits: self.optional(d, 68)?,
            host_limit_mhz: self.optional(d, 70)?,
            update_ms: self.optional(d, 5)?,
            heartbeat: self.optional(d, 32)?,
            ai_mhz: self.value(d, 14)?,
            core_limit_a: self.value(d, 55)?,
            core_a: self.value(d, 8)?,
            vcore_mv: self.value(d, 6)?,
            tdp_limit_w: self.value(d, 64)?,
            board_limit_w: self.value(d, 53)?,
            kernel_throttler: self.optional(d, 75)?,
            nop_starts: self.optional(d, 76)?,
            max_ai_mhz: self.value(d, 63)?,
            l2_mhz: self.clocks(d)?,
            input_w: self.value(d, 54)?,
            tdp_w: self.value(d, 7)?,
            asic_c: self.value(d, 11)? as f64 / 65536.,
            gddr_c: self.value(d, 51)?,
            fan_rpm: self.value(d, 41)?,
            thermal_trips: self.value(d, 60)?,
            uncorrectable_gddr: self.value(d, 50)?,
            clock_limit_id: limit >> 16,
            ceiling_mhz: limit & 65535,
            cable_fault: d.read(ARC, 0x80030410)? & 2 != 0,
            enabled_x280: self.value(d, 37)?,
            enabled_columns: self.value(d, 34)?,
            enabled_gddr: self.value(d, 36)?,
        })
    }
}
impl Device {
    /// Read the board through the existing KMD descriptor, without a second open.
    pub fn telemetry(&mut self) -> Result<Telemetry> {
        if self.failed {
            return Err(Error::other("previous device execution failed"));
        }
        let table = self.telemetry_table()?;
        table.sample(self)
    }
    /// Wait for a newer ARC heartbeat before sampling the board. Useful
    /// just after changing clock requests. This waits for an update, not
    /// a specific frequency. A timeout does not poison the device.
    pub fn fresh_telemetry(&mut self, timeout: Duration) -> Result<Telemetry> {
        if timeout.is_zero() {
            return Err(Error::other("zero telemetry timeout"));
        }
        if self.failed {
            return Err(Error::other("previous device execution failed"));
        }
        let start = Instant::now();
        let table = self.telemetry_table()?;
        let old = table.value(self, 32)?;
        loop {
            let left = timeout.saturating_sub(start.elapsed());
            if left.is_zero() {
                return Err(Error::other("timeout waiting for the next ARC heartbeat"));
            }
            let ns = left.min(Duration::from_millis(1)).as_nanos() as i64;
            let _ = nanosleep(&Timespec {
                tv_sec: 0,
                tv_nsec: ns,
            });
            let next = table.value(self, 32)?;
            if next != old {
                // Avoid combining two updates if the heartbeat changed
                // while copying the remaining telemetry fields.
                let sample = table.sample(self)?;
                if sample.heartbeat == Some(next) && table.value(self, 32)? == next {
                    return Ok(sample);
                }
            }
        }
    }
    /// MRISC endpoints in the same port order as Dram::via. Firmware
    /// numbers the four eastern controllers' ports in reverse order.
    /// A missing tag or a harvested channel has no reported endpoint.
    pub fn gddr_mrisc_ports(&mut self) -> Result<[Option<u8>; 8]> {
        self.healthy()?;
        let Some(raw) = self.telemetry_table()?.optional(self, 72)? else {
            return Ok([None; 8]);
        };
        decode_ports(raw)
    }
    /// Sample the live ARC core 0 PC (RESET_UNIT_ARC_PC_CORE_0).
    /// Uses a NoC transaction, so only sample on a responsive card.
    /// This is distinct from the saved watchdog record in scratch 21.
    pub fn arc_live_pc(&mut self) -> Result<u32> {
        self.healthy()?;
        let pci = PciState::read()?;
        if !pci.memory_enabled() {
            return Err(Error::other(pci.describe()));
        }
        match self.read(ARC, 0x80030c00)? {
            0 | u32::MAX => Err(Error::other("ARC live PC unavailable")),
            pc => Ok(pc),
        }
    }
    /// Saved ARC program counter reported by Blackhole firmware after a
    /// watchdog reset (scratch word 21). A missing value is inconclusive:
    /// PERST can clear the record. A value may predate this handle.
    /// Never use this accessor while the PCIe BAR is disabled.
    pub fn arc_hang_pc(&mut self) -> Result<Option<u32>> {
        self.healthy()?;
        let pci = PciState::read()?;
        if !pci.memory_enabled() {
            return Err(Error::other(pci.describe()));
        }
        match self.read(ARC, 0x80030454)? {
            0 => Ok(None),
            u32::MAX => Err(Error::other("ARC scratch register unavailable")),
            pc => Ok(Some(pc)),
        }
    }
    pub(super) fn telemetry_table(&mut self) -> Result<Table> {
        if let Some(t) = &self.table {
            return Ok(t.clone());
        }
        let t = Table::discover(self)?;
        self.table = Some(t.clone());
        Ok(t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Before,
    Running,
    After,
}
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub launch: usize,
    pub phase: Phase,
    /// Relative to the first sample, on the host CLOCK_MONOTONIC clock.
    pub time: Duration,
    pub values: Telemetry,
}
#[derive(Debug, Default)]
pub struct Trace {
    pub samples: alloc::vec::Vec<Sample>,
    pub dropped: usize,
    /// Polls skipped because firmware had not published another update.
    pub unchanged: usize,
}
pub(super) struct Sampling {
    changes_only: bool,
    interval: Duration,
    limit: usize,
    launch: usize,
    first: Option<Instant>,
    last: Option<Instant>,
    data: Trace,
}
impl Device {
    /// Sample ARC telemetry on the existing descriptor while polling
    /// Tensix launches. Samples during execution are part of elapsed time.
    pub fn start_trace(&mut self, interval: Duration, limit: usize) -> Result<()> {
        self.healthy()?;
        if interval.is_zero() || !(2..=1_000_000).contains(&limit) || self.sampling.is_some() {
            return Err(Error::other(
                "invalid telemetry interval, capacity or trace already active",
            ));
        }
        self.telemetry()?;
        let mut data = Trace::default();
        data.samples
            .try_reserve_exact(limit)
            .map_err(|_| Error::other("telemetry allocation failed"))?;
        self.sampling = Some(Sampling {
            changes_only: false,
            interval,
            limit,
            launch: 0,
            first: None,
            last: None,
            data,
        });
        Ok(())
    }
    /// Poll only the ARC heartbeat between firmware updates. Keep both
    /// endpoints for every launch even if they have the same heartbeat.
    pub fn start_update_trace(&mut self, interval: Duration, limit: usize) -> Result<()> {
        self.healthy()?;
        if self.telemetry_table()?.0[32] == 0 {
            return Err(Error::other("ARC heartbeat unavailable"));
        }
        self.start_trace(interval, limit)?;
        self.sampling.as_mut().unwrap().changes_only = true;
        Ok(())
    }
    pub fn finish_trace(&mut self) -> Option<Trace> {
        self.sampling.take().map(|s| s.data)
    }
    pub(super) fn sample_phase(&mut self, phase: Phase) -> Result<()> {
        let Some(state) = self.sampling.as_mut() else {
            return Ok(());
        };
        let now = Instant::now();
        if phase == Phase::Running
            && state
                .last
                .is_some_and(|last| now.duration_since(last) < state.interval)
        {
            return Ok(());
        }
        if phase == Phase::Before {
            state.launch += 1;
        }
        state.last = Some(now);
        if state.changes_only && phase == Phase::Running {
            let previous = state.data.samples.last().and_then(|s| s.values.heartbeat);
            let addr = self.table.as_ref().unwrap().0[32];
            let heartbeat = self.read(ARC, addr)?;
            if previous == Some(heartbeat) {
                self.sampling.as_mut().unwrap().data.unchanged += 1;
                return Ok(());
            }
        }
        let state = self.sampling.as_mut().unwrap();
        if state.data.samples.len() >= state.limit {
            state.data.dropped += 1;
            return Ok(());
        }
        let launch = state.launch;
        let time = now.duration_since(*state.first.get_or_insert(now));
        let values = self.telemetry()?;
        self.sampling.as_mut().unwrap().data.samples.push(Sample {
            launch,
            phase,
            time,
            values,
        });
        Ok(())
    }
}
impl Trace {
    /// Append-only CSV schema. Missing firmware fields are empty.
    pub fn csv(&self) -> alloc::string::String {
        use alloc::string::{String, ToString};
        use core::fmt::Write;
        let mut csv = String::from(
            "launch,phase,time_us,board_w,core_w,core_a,vcore_mv,ai_mhz,ceiling_mhz,arbiter,asic_c,gddr_c,fan_rpm,thermal_trips,uncorrectable_gddr,cable_fault,kernel_throttler,nop_starts,max_mhz,board_limit_w,tdp_limit_w,current_limit_a,heartbeat,update_ms,ppm_info,decision,enabled_limits,host_limit_mhz\n",
        );
        let opt = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
        for s in &self.samples {
            let v = s.values;
            writeln!(
            csv,
            "{},{:?},{},{},{},{},{},{},{},{},{:.3},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            s.launch,
            s.phase,
            s.time.as_micros(),
            v.input_w,
            v.tdp_w,
            v.core_a,
            v.vcore_mv,
            v.ai_mhz,
            v.ceiling_mhz,
            v.clock_limit_id,
            v.asic_c,
            v.gddr_c,
            v.fan_rpm,
            v.thermal_trips,
            v.uncorrectable_gddr,
            u8::from(v.cable_fault),
            opt(v.kernel_throttler),
            opt(v.nop_starts),
            v.max_ai_mhz,
            v.board_limit_w,
            v.tdp_limit_w,
            v.core_limit_a,opt(v.heartbeat),opt(v.update_ms),opt(v.ppm_info),v.clock_decision().map(|v|format!("{v:?}")).unwrap_or_default(),opt(v.enabled_limits),opt(v.host_limit_mhz)
        )
        .unwrap();
        }

        csv
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_reasons() {
        assert_eq!(ClockDecision::decode(1), ClockDecision::MinimumRequest(1));
        assert_eq!(
            ClockDecision::decode(0x10008),
            ClockDecision::MaximumLimit(ClockLimit::DopplerSlow)
        );
        assert_eq!(
            ClockDecision::decode(0x1000b),
            ClockDecision::MaximumLimit(ClockLimit::Unknown(11))
        );
        assert_eq!(
            ClockDecision::decode(0xffffffff),
            ClockDecision::Unknown(u32::MAX)
        );
    }
}

fn decode_ports(raw: u32) -> Result<[Option<u8>; 8]> {
    let mut ports = [None; 8];
    for (i, port) in ports.iter_mut().enumerate() {
        *port = match ((raw >> (4 * i)) & 15) as u8 {
            p @ 0..=2 => Some(if i < 4 { p } else { 2 - p }),
            15 => None,
            _ => return Err(Error::other("invalid MRISC port tag")),
        };
    }
    Ok(ports)
}
#[test]
fn firmware_ports() {
    assert_eq!(decode_ports(2).unwrap(), [2, 0, 0, 0, 2, 2, 2, 2].map(Some));
    assert_eq!(
        decode_ports(0xf210_f210).unwrap(),
        [
            Some(0),
            Some(1),
            Some(2),
            None,
            Some(2),
            Some(1),
            Some(0),
            None
        ]
    );
    assert!(decode_ports(0x3000).is_err());
}
