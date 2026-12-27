//! Read only the public 64-byte PCI header. A device can remain present
//! after losing the command bits required to decode its BARs.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PciState {
    pub vendor: u16,
    pub device: u16,
    pub command: u16,
    pub status: u16,
}

impl PciState {
    fn decode(bytes: [u8; 8]) -> Self {
        let word = |i| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        Self {
            vendor: word(0),
            device: word(2),
            command: word(4),
            status: word(6),
        }
    }
    pub fn memory_enabled(self) -> bool {
        self.vendor == 0x1e52 && self.device == 0xb140 && self.command & 2 != 0
    }
    pub fn bus_master(self) -> bool {
        self.command & 4 != 0
    }
    /// A read of the kernel's PCI configuration space, not the card's BAR.
    /// Readable even when a stopped accelerator returns all ones over MMIO.
    pub fn read() -> Result<Self> {
        let file = open(
            "/sys/class/tenstorrent/tenstorrent!0/device/config",
            OFlags::RDONLY,
            Mode::empty(),
        )?;
        let mut config = [0u8; 8];
        if rustix::io::read(&file, &mut config[..])? != config.len() {
            return Err(Error::other("short PCI configuration header"));
        }
        Ok(Self::decode(config))
    }
    pub(super) fn lost() -> Option<Self> {
        Self::read().ok().filter(|s| !s.memory_enabled())
    }
    pub(super) fn describe(self) -> alloc::string::String {
        format!(
            "P150a BAR disabled or device unavailable (PCI {:04x}:{:04x}, command {:#06x}). A card reset is required before retrying",
            self.vendor, self.device, self.command
        )
    }
}
// Only on a failed protocol or I/O operation. A failed PCI config read
// also leaves no evidence that the BAR is safe to use for cleanup.
fn reset_target(
    running: Option<Tiles>,
    config: Result<PciState>,
) -> (Option<Tiles>, Option<Error>) {
    match config {
        Ok(s) if s.memory_enabled() => (running, None),
        Ok(s) => (None, Some(Error::other(s.describe()))),
        Err(e) => (
            None,
            Some(Error::other(format!(
                "cannot verify PCI BAR for cleanup ({e}), check the card before reopening"
            ))),
        ),
    }
}
impl Device {
    #[cold]
    pub(super) fn transport_failure(&mut self, error: Error) -> Error {
        self.failed = true;
        let (target, reason) = reset_target(self.running, PciState::read());
        self.running = target;
        match reason {
            Some(r) => Error::other(format!("{error}. {r}")),
            None => error,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup_requires_verified_bar() {
        let s = PciState {
            vendor: 0x1e52,
            device: 0xb140,
            command: 6,
            status: 0,
        };
        let running = Some(Tiles::ALL);
        let (target, e) = reset_target(running, Ok(s));
        assert_eq!(target, running);
        assert!(e.is_none());
        for config in [
            Ok(PciState { command: 0, ..s }),
            Ok(PciState {
                device: 0xffff,
                ..s
            }),
            Err(Error::other("short")),
        ] {
            let (target, e) = reset_target(running, config);
            assert!(target.is_none() && e.is_some());
        }
    }
    #[test]
    fn disabled_memory_is_not_an_ordinary_tile_timeout() {
        let normal = PciState::decode([0x52, 0x1e, 0x40, 0xb1, 0x06, 0x04, 0x10, 0]);
        assert!(normal.memory_enabled() && normal.bus_master());
        assert!(
            !PciState {
                command: 0,
                ..normal
            }
            .memory_enabled()
        );
        assert!(!PciState::decode([0xff; 8]).memory_enabled());
    }
}
