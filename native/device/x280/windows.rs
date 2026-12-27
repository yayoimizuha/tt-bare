//! Small and large unicast windows. Strict AXI ordering, NoC 0, no posted
//! writes or multicast. Configuration is shared by the four harts.
use super::*;
const EXTERNAL: usize = 0xfffff7fefff00000;
const SMALL: u64 = 0x000430000000;
const LARGE: u64 = 0x080430000000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum X280Target {
    Tensix(usize),
    Gddr(usize),
    Cluster(usize),
}
impl X280Target {
    fn xy(self) -> Result<Coord> {
        match self {
            Self::Tensix(i) if i < TILES => Ok(tile(i)),
            Self::Gddr(i) if i < 8 => Ok(bank_xy(i)),
            Self::Cluster(i) if i < 4 => Ok(CLUSTERS[i]),
            _ => Err(Error::other("X280 window destination out of range")),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum X280Window {
    Small(u8),
    Large(u8),
}
impl X280Window {
    fn mapping(self, remote: u64) -> Result<(usize, u64, u64, bool)> {
        let (config, base, shift, index, small) = match self {
            Self::Small(i) if i < 224 => (EXTERNAL + 16 * i as usize, SMALL, 21, i, true),
            Self::Large(i) if i < 32 => (EXTERNAL + 0xe00 + 12 * i as usize, LARGE, 37, i, false),
            _ => return Err(Error::other("invalid X280 TLB index")),
        };
        let mask = (1u64 << shift) - 1;
        Ok((
            config,
            base + ((index as u64) << shift) + (remote & mask),
            remote >> shift,
            small,
        ))
    }
}
impl X280<'_> {
    /// Return an uncached X280 physical address corresponding to remote.
    /// A small TLB covers a 2 MiB aligned page, a large one 128 GiB.
    ///
    /// # Safety
    /// Remapping invalidates every previous descriptor for this window.
    /// Flush all cached aliases and drain all traffic including DMA first.
    /// The caller owns source and destination until completion. The address
    /// must not be used by a different cluster.
    pub unsafe fn map_window(
        &mut self,
        cluster: usize,
        window: X280Window,
        target: X280Target,
        remote: u64,
    ) -> Result<u64> {
        let xy = self.idle_cluster(cluster)?;
        let (x, y) = target.xy()?;
        if let X280Target::Cluster(i) = target
            && self.clusters() & (1 << i) == 0
        {
            return Err(Error::other("cannot map an unavailable X280 cluster"));
        }
        let (a, ptr, offset, small) = window.mapping(remote)?;
        let props = (x | (y << 6) | (1 << 25)) as u32;
        self.card.checked_write(xy, a, offset as u32)?;
        if small {
            self.card.checked_write(xy, a + 4, (offset >> 32) as u32)?;
        }
        let p = a + if small { 8 } else { 4 };
        self.card.checked_write(xy, p, props)?;
        self.card.checked_write(xy, p + 4, 0)?;
        Ok(ptr)
    }
    /// Per-hart L2 master's L3 allocation mask. Disabled ways may have
    /// their bit set but cannot be selected for allocation.
    pub fn way_mask(&mut self, h: usize) -> Result<u16> {
        let xy = self.coord(h)?;
        let v = self.card.read(xy, 0x02010800 + 8 * (34 + h % 4))?;
        if v > 65535 {
            return Err(Error::other("unreadable way mask"));
        }
        Ok(v as u16)
    }
    pub fn set_way_mask(&mut self, h: usize, mask: u16) -> Result<()> {
        let xy = self.coord(h)?;
        self.idle_cluster(h / 4)?;
        let ways = self.card.read(xy, WAY)?;
        if ways > 14 || mask as u32 & ((2 << ways) - 1) == 0 {
            return Err(Error::other(
                "at least one active cache way required per hart",
            ));
        }
        self.card
            .checked_write(xy, 0x02010800 + 8 * (34 + h % 4), mask as u32)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_tlb_addresses() {
        assert_eq!(
            X280Window::Small(223).mapping(0xffb121b0).unwrap(),
            (EXTERNAL + 0xdf0, 0x44bf121b0, 0x7fd, true)
        );
        assert_eq!(
            X280Window::Large(31).mapping(0x08010000).unwrap(),
            (EXTERNAL + 0xf74, 0x0be438010000, 0, false)
        );
        assert!(X280Window::Large(32).mapping(0).is_err());
        assert!(X280Window::Small(224).mapping(0).is_err());
        assert!(X280Target::Gddr(8).xy().is_err());
    }
}
