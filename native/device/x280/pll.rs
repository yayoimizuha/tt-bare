//! PLL4 is shared by all L2CPU tiles. Follow Blackhole's small-step sequence
//! (tt-metal, fabric/experimental/x280/src/device/x280_pll.cpp).
use super::*;
use rustix::{fs::inotify, thread::NanosleepRelativeResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pll {
    low: u32,
    feedback: u16,
    post: [u8; 4],
}
impl Pll {
    fn decode(ctrl1: u32, ctrl5: u32) -> Result<Self> {
        let p = Self {
            low: ctrl1 & 0xffff,
            feedback: (ctrl1 >> 16) as u16,
            post: ctrl5.to_le_bytes(),
        };
        // Refuse a broken transport, different reference, or unknown PLL shape.
        if p.low != 0x102
            || !(64..=140).contains(&p.feedback)
            || p.post.iter().any(|v| !(1..=15).contains(v))
        {
            return Err(Error::other(format!(
                "unrecognized PLL4 {ctrl1:x}/{ctrl5:x}"
            )));
        }
        Ok(p)
    }
    fn read(d: &mut Device) -> Result<Self> {
        Self::decode(d.read(ARC, PLL1)?, d.read(ARC, PLL5)?)
    }
    fn mhz(self) -> Result<u32> {
        match (self.feedback, self.post) {
            (64, [1, 1, 1, 1]) => Ok(800),
            (80, [1, 1, 1, 1]) => Ok(1000),
            (140, [1, 1, 1, 1]) => Ok(1750),
            (128, [15, 15, 15, 15]) => Ok(200),
            _ => Err(Error::other("unsupported or unstable PLL4")),
        }
    }
    // Increase divisors before raising feedback, decrease only afterwards.
    fn slew(mut self, target: Self, mut step: impl FnMut(usize, u32) -> Result<()>) -> Result<()> {
        for i in 0..4 {
            while self.post[i] < target.post[i] {
                self.post[i] += 1;
                step(PLL5, u32::from_le_bytes(self.post))?;
            }
        }
        while self.feedback != target.feedback {
            if self.feedback < target.feedback {
                self.feedback += 1;
            } else {
                self.feedback -= 1;
            }
            step(PLL1, self.low | ((self.feedback as u32) << 16))?;
        }
        for i in 0..4 {
            while self.post[i] > target.post[i] {
                self.post[i] -= 1;
                step(PLL5, u32::from_le_bytes(self.post))?;
            }
        }
        Ok(())
    }
    fn establish(self, d: &mut Device, table: &telemetry::Table, enabled: u8) -> Result<()> {
        let mhz = self.mhz()?;
        Pll::read(d)?.slew(self, |a, v| d.checked_write(ARC, a, v))?;
        let start = Instant::now();
        loop {
            let clocks = table.clocks(d)?;
            if clocks
                .iter()
                .enumerate()
                .all(|(i, &v)| enabled & (1 << i) == 0 || v == mhz)
                && Pll::read(d)? == self
            {
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(4) {
                return Err(Error::other(format!(
                    "PLL4 wanted {mhz} MHz, got {clocks:?}"
                )));
            }
            pause(10)?;
        }
    }
}

fn pause(ms: i64) -> Result<()> {
    let mut t = Timespec {
        tv_sec: ms / 1000,
        tv_nsec: (ms % 1000) * 1_000_000,
    };
    loop {
        match nanosleep(&t) {
            NanosleepRelativeResult::Ok => return Ok(()),
            NanosleepRelativeResult::Interrupted(r) => t = r,
            NanosleepRelativeResult::Err(e) => return Err(e.into()),
        }
    }
}
fn quiet(watch: &File) -> Result<()> {
    let mut buf = [0u8; 64];
    match rustix::io::read(watch, &mut buf[..]) {
        Err(rustix::io::Errno::WOULDBLOCK) => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => Err(Error::other(
            "other opens/closes of card 0 detected, stop hardware monitoring before X280 setup",
        )),
    }
}
impl Device {
    /// Check for regular competing access over 2.5 seconds, without
    /// programming PLL4. Cannot exclude future opens or pre-existing handles.
    pub fn check_x280_setup(&mut self) -> Result<()> {
        let initial = self.x280_status()?;
        self.preflight(initial).map(|_| ())
    }
    // flock excludes other tt-bare owners but a management tool can still
    // race us. Detect regular opens before the first write. The caller must
    // independently guarantee exclusive access for the entire operation.
    fn preflight(&mut self, initial: X280Status) -> Result<(File, Pll, telemetry::Table)> {
        if initial.running != 0 || initial.enabled == 0 || self.running.is_some() {
            return Err(Error::other(
                "cold operation requires all X280 and Tensix tiles held in reset",
            ));
        }
        let watch = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?;
        inotify::add_watch(
            &watch,
            "/dev/tenstorrent/0",
            inotify::WatchFlags::OPEN
                | inotify::WatchFlags::CLOSE_WRITE
                | inotify::WatchFlags::CLOSE_NOWRITE,
        )?;
        let saved = Pll::decode(initial.pll1, initial.pll5)?;
        let mhz = saved.mhz()?;
        if initial
            .mhz
            .iter()
            .enumerate()
            .any(|(i, &v)| initial.enabled & (1 << i) != 0 && v != mhz)
        {
            return Err(Error::other("PLL4 and L2CPU telemetry disagree"));
        }
        pause(2500)?;
        let t = telemetry::Table::discover(self)?;
        let current = self.x280_status()?;
        if current != initial {
            return Err(Error::other("X280 setup changed during preflight"));
        }
        quiet(&watch)?;
        Ok((watch, saved, t))
    }
    pub(super) fn cold<T>(
        &mut self,
        initial: X280Status,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let (watch, saved, t) = self.preflight(initial)?;
        let slow = Pll {
            feedback: 128,
            post: [15; 4],
            ..saved
        };
        let result = slow.establish(self, &t, initial.enabled).and_then(|()| {
            quiet(&watch)?;
            let release = self.read(ARC, RELEASE)?;
            if release & 0xf0 != 0 {
                return Err(Error::other("X280 already released"));
            }
            f(self)
        });
        // Restore even if an MMIO write failed or startup timed out.
        if let Err(e) = saved.establish(self, &t, initial.enabled) {
            self.failed = true;
            return Err(Error::other(format!(
                "could not restore PLL4: {e}, card reset required"
            )));
        }
        quiet(&watch)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_and_restore() {
        for fb in [64, 80, 140] {
            let old = Pll::decode((fb << 16) | 0x102, 0x01010101).unwrap();
            let slow = Pll {
                feedback: 128,
                post: [15; 4],
                ..old
            };
            for (a, b) in [(old, slow), (slow, old)] {
                let mut c = a;
                a.slew(b, |addr, v| {
                    let p = if addr == PLL1 {
                        Pll::decode(v, u32::from_le_bytes(c.post))?
                    } else {
                        Pll::decode(((c.feedback as u32) << 16) | c.low, v)?
                    };
                    assert_eq!(
                        c.feedback.abs_diff(p.feedback) as usize
                            + (0..4)
                                .map(|i| c.post[i].abs_diff(p.post[i]) as usize)
                                .sum::<usize>(),
                        1
                    );
                    for post in p.post {
                        assert!(25 * p.feedback as u32 <= old.mhz()? * (post as u32 + 1));
                    }
                    c = p;
                    Ok(())
                })
                .unwrap();
                assert_eq!(b, c);
            }
        }
        assert!(Pll::decode(0xffffffff, 0xffffffff).is_err());
    }
}
