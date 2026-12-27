//! Per-worker KMD TLBs. Mailboxes require WC, MMIO requires UC. They have
//! distinct TLB IDs and never alias a CPU physical address.
use super::*;
use alloc::vec::Vec;

const CONTROL_END: usize = RESET + 0x8c;
pub(super) const CONTROL_BYTES: usize = ((CONTROL_END % SIZE) + 4).next_multiple_of(4096);

pub(super) struct Pinned {
    slots: Vec<Option<Window>>,
    occupied: u128,
    limit: usize,
}
impl Pinned {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            slots: Vec::new(),
            occupied: 0,
            limit,
        }
    }
    pub(super) fn get(&self, i: usize) -> Option<&Window> {
        self.slots.get(i)?.as_ref()
    }
    fn bar4_count(&self) -> usize {
        self.slots.iter().flatten().filter(|w| w.bar4()).count()
    }
    pub(super) fn return_bar4(&mut self, fd: &File) -> Result<()> {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if slot.as_ref().is_some_and(Window::bar4) {
                self.occupied &= !(1 << i);
                slot.take().unwrap().free(fd)?;
            }
        }
        Ok(())
    }
    fn goal(&self, tiles: Tiles) -> usize {
        ((self.occupied | tiles.0).count_ones() as usize).min(self.limit)
    }
    fn len(&self) -> usize {
        self.occupied.count_ones() as usize
    }
    pub(super) fn limit(&self) -> usize {
        self.limit
    }
    fn resize(&mut self, fd: &File, limit: usize, running: bool) -> Result<()> {
        if limit > TILES || running {
            return Err(Error::other("invalid window limit or active program"));
        }
        for (i, slot) in self
            .slots
            .iter_mut()
            .enumerate()
            .filter(|(_, w)| w.is_some())
            .skip(limit)
        {
            self.occupied &= !(1 << i);
            slot.take().unwrap().free(fd)?;
        }
        self.limit = limit;
        Ok(())
    }
    fn reserve(
        &mut self,
        fd: &File,
        tiles: Tiles,
        mailbox: bool,
        mut spill: usize,
    ) -> Result<usize> {
        let mut n = self.len();
        if n >= self.limit || tiles.0 & !self.occupied == 0 {
            return Ok(n);
        }
        self.slots.resize_with(TILES, || None);
        // KMD requires mmap at the start of a TLB, even for a few registers
        // near its end. Only map the prefix ending at the last needed page.
        let (address, len) = if mailbox {
            (0, LAUNCH_BYTES)
        } else {
            (RESET, CONTROL_BYTES)
        };
        for i in Tiles(tiles.0 & !self.occupied).indices() {
            let large = if spill > 0 {
                debug_assert!(mailbox);
                let candidate = Window::try_mailbox_bar4(fd)?;
                spill = if candidate.is_some() { spill - 1 } else { 0 };
                candidate
            } else {
                None
            };
            let mut w = if let Some(w) = large {
                w
            } else if let Some(w) = Window::try_allocate(fd, mailbox, len)? {
                w
            } else {
                break;
            };
            if let Err(e) = w.select(fd, tile(i), address) {
                w.free(fd)?;
                return Err(e);
            }
            self.slots[i] = Some(w);
            self.occupied |= 1 << i;
            n += 1;
            if n == self.limit {
                break;
            }
        }
        Ok(n)
    }
}

impl Device {
    /// Maximum extra WC windows for mailbox and code. A zero limit uses
    /// the shared apertures. Reset mappings have their own limit.
    pub fn set_launch_window_limit(&mut self, limit: usize) -> Result<()> {
        self.mailboxes
            .resize(&self.fd, limit, self.running.is_some())
    }
    /// Maximum extra UC windows for soft reset and boot registers.
    /// Preparing multiple workers reserves them after the WC mailboxes.
    /// The default limit is 64. Zero restores shared, retargeted MMIO.
    /// No reset is performed here.
    pub fn set_control_window_limit(&mut self, limit: usize) -> Result<()> {
        self.controls
            .resize(&self.fd, limit, self.running.is_some())
    }
    pub fn launch_windows(&self) -> usize {
        self.mailboxes.len()
    }
    /// Subset of launch_windows that use the prefix of a BAR4 TLB.
    pub fn bar4_launch_windows(&self) -> usize {
        self.mailboxes.bar4_count()
    }
    pub fn control_windows(&self) -> usize {
        self.controls.len()
    }
    fn check_reserve(&self) -> Result<()> {
        self.healthy()?;
        if self.running.is_some() {
            return Err(Error::other("program still active"));
        }
        Ok(())
    }
    /// Exhausting KMD's pool leaves the other workers on the shared TLB.
    pub fn reserve_launch_windows(&mut self, tiles: Tiles) -> Result<usize> {
        self.reserve_scatter(tiles, 0)
    }
    pub(super) fn reserve_scatter(&mut self, tiles: Tiles, groups: usize) -> Result<usize> {
        self.check_reserve()?;
        let goal = self.mailboxes.goal(tiles);
        // BAR4 can be absent or already occupied by peer mappings.
        // Try only the shortfall and keep a shared-window fallback.
        let spill = if groups == 0 {
            0
        } else {
            (goal + self.control_windows() + groups)
                .saturating_sub(FREE_SLOTS)
                .min(BAR4_COUNT)
                .saturating_sub(self.bar4_launch_windows())
        };
        let n = self.mailboxes.reserve(&self.fd, tiles, true, spill)?;
        if n < goal && self.broadcast.reclaim_unused(&self.fd)? {
            self.mailboxes.reserve(&self.fd, tiles, true, 0)
        } else {
            Ok(n)
        }
    }
    // A stable two- or three-worker set can leave its last reset target
    // on the shared UC window. Verification reads that same target last.
    pub(super) fn pin_reset_targets(&mut self, tiles: Tiles) -> Result<usize> {
        let last = 127 - tiles.0.leading_zeros() as usize;
        if (2..=3).contains(&tiles.0.count_ones()) && self.mailboxes.get(last).is_some() {
            self.reserve_control_windows(Tiles(tiles.0 & !(1 << last)))
        } else {
            self.reserve_control_windows(tiles)
        }
    }

    /// Optional for normal direct launches. The return value is the
    /// total number of pinned UC control windows on this handle.
    pub fn reserve_control_windows(&mut self, tiles: Tiles) -> Result<usize> {
        self.check_reserve()?;
        let goal = self.controls.goal(tiles);
        let n = self.controls.reserve(&self.fd, tiles, false, 0)?;
        if n < goal && self.broadcast.reclaim_unused(&self.fd)? {
            self.controls.reserve(&self.fd, tiles, false, 0)
        } else {
            Ok(n)
        }
    }
    #[inline]
    pub(super) fn mmio_word(&mut self, xy: Coord, addr: usize) -> Result<*mut u32> {
        if (RESET..=CONTROL_END).contains(&addr)
            && let Some(index) = tile_index(xy)
            && let Some(w) = self.controls.get(index)
        {
            debug_assert_eq!(w.page, Some((xy, RESET & !(SIZE - 1))));
            return Ok(w.map.word(addr % SIZE));
        }
        let off = self.uc.select(&self.fd, xy, addr)?;
        Ok(self.uc.map.word(off))
    }
}

#[cfg(test)]
#[test]
fn control_bounds() {
    assert_eq!(RESET & !(SIZE - 1), CONTROL_END & !(SIZE - 1));
    const { assert!((CONTROL_END % SIZE) + 4 <= CONTROL_BYTES) };
    const { assert!(CONTROL_BYTES <= SIZE && CONTROL_BYTES.is_multiple_of(4096)) };
}

#[test]
fn overlapping_reservations_pay_only_for_missing_tiles() {
    let mut pinned = Pinned::new(4);
    pinned.occupied = Tiles::new([1, 119]).unwrap().0;
    assert_eq!(pinned.goal(Tiles::new([119]).unwrap()), 2);
    assert_eq!(pinned.goal(Tiles::new([1, 3, 119]).unwrap()), 3);
    assert_eq!(pinned.goal(Tiles::ALL), 4);
    assert_eq!(Pinned::new(0).goal(Tiles::ALL), 0);
}
