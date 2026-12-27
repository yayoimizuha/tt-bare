//! Explicit transfer surface for drivers of trusted kernels.
use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    L1(usize),
    Gddr(usize),
}
impl Memory {
    pub(super) fn region(self, addr: usize, len: usize) -> Result<Coord> {
        let end = addr
            .checked_add(len)
            .ok_or_else(|| Error::other("address overflow"))?;
        if (addr | len) & 3 != 0 || len == 0 {
            return Err(Error::other("expected a nonempty word-aligned transfer"));
        }
        match self {
            Self::L1(t) if t < TILES && end <= 0x180000 && (end <= 16 || addr >= 32) => Ok(tile(t)),
            Self::Gddr(b) if b < 8 && addr >= 64 * 1024 * 1024 && end <= 4_000_000_000 => {
                Ok(bank_xy(b))
            }
            _ => Err(Error::other(
                "transfer outside application memory or in ARC reservation",
            )),
        }
    }
}
impl Device {
    /// # Safety
    /// Caller owns the destination and must not invalidate live buffers
    /// or device code. Complete all accesses by other agents first.
    pub unsafe fn write_memory(&mut self, mem: Memory, addr: usize, data: &[u8]) -> Result<()> {
        self.healthy()?;
        let xy = mem.region(addr, data.len())?;
        let start = Instant::now();
        self.put(xy, addr, data)?;
        self.traffic.upload += data.len();
        self.traffic.upload_time += start.elapsed();
        Ok(())
    }
    /// # Safety
    /// Caller owns the source. Order all earlier writes before this read.
    pub unsafe fn read_memory(
        &mut self,
        mem: Memory,
        mut addr: usize,
        mut data: &mut [u8],
    ) -> Result<()> {
        self.healthy()?;
        let xy = mem.region(addr, data.len())?;
        let start = Instant::now();
        let len = data.len();
        while !data.is_empty() {
            let n = data.len().min(SIZE - addr % SIZE);
            self.burst(xy, addr, &mut data[..n])?;
            addr += n;
            data = &mut data[n..];
        }
        self.traffic.download += len;
        self.traffic.download_time += start.elapsed();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserved_memory() {
        for (t, a, n) in [
            (0, 12, 8),
            (120, 32, 4),
            (0, 0x180000, 4),
            (0, 16, 16),
            (0, 32, 0),
            (0, 33, 4),
        ] {
            assert!(Memory::L1(t).region(a, n).is_err());
        }
        assert!(Memory::L1(119).region(32, 4).is_ok());
        assert!(Memory::Gddr(7).region(0x4000000, 4096).is_ok());
        assert!(Memory::Gddr(8).region(0x4000000, 4096).is_err());
        assert!(Memory::Gddr(7).region(usize::MAX - 3, 8).is_err());
    }
}
