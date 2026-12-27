//! Write-only PCIe multicast TLBs. The coordinates are translated on
//! NoC 0. Harvested columns are accounted for by the receiver masks.
use super::*;
use crate::dataflow::Mesh;

#[cfg(test)]
mod destinations;
#[cfg(all(test, ttbare_ttsim))]
mod ttsim;

fn config(id: u64, mesh: Mesh, address: usize) -> [u64; 6] {
    let first = tile(mesh.first() as usize);
    let last = tile(mesh.last() as usize);
    // tenstorrent_noc_tlb_config, address, end pair, start pair,
    // NoC 0, mcast=1, default ordering, never linked, dynamic VC.
    let xy = |(x, y): Coord| (x | (y << 16)) as u64;
    [
        id,
        (address & !(SIZE - 1)) as u64,
        xy(last) | (xy(first) << 32),
        1 << 8,
        0,
        0,
    ]
}

#[derive(Default)]
struct Rectangle {
    window: Option<Window>,
    active: Option<Mesh>,
}
impl Rectangle {
    fn free(&mut self, fd: &File) -> Result<()> {
        self.active = None;
        if let Some(w) = self.window.take() {
            w.free(fd)?;
        }
        Ok(())
    }
    fn select(&mut self, fd: &File, mesh: Mesh, address: usize, bytes: usize) -> Result<bool> {
        let w = if let Some(w) = &self.window {
            w
        } else {
            let Some(w) = Window::try_allocate(fd, address == 0, bytes)? else {
                return Ok(false);
            };
            self.window.insert(w)
        };
        if self.active != Some(mesh) {
            self.active = None;
            let mut args = config(w.id, mesh, address);
            unsafe { ioctl(fd, Updater::<0xfa0d, _>::new(&mut args))? };
            self.active = Some(mesh);
        }
        Ok(true)
    }
    // No reads through this mapping, even for a posted-write drain.
    // A batch of disjoint WC writes may share a fence. No target is
    // retargeted or read before the final fence and unicast readback.
    fn stage(&self, addr: usize, data: &[u8]) {
        self.window.as_ref().unwrap().stage(addr, data);
    }
    fn put(&self, addr: usize, data: &[u8]) {
        self.stage(addr, data);
        unsafe { _mm_mfence() };
    }
}
// A dense group uses both a WC and a UC aperture. On scattered sets,
// keep WC mailboxes and group just the UC reset registers instead.
const BULK_GROUPS: usize = 6;
// Keep room for a rotation of compute, transfer and reduction maps.
// This is a limit on reuse, not a reservation. Pinned unicast requests
// can reclaim every group outside the active mapping at any time.
const CACHED_GROUPS: usize = 3 * BULK_GROUPS;
const GROUPS: usize = 60;
// Control traffic and L1 payloads have separate mappings. Keeping their
// recency lists independent lets a scattered reset reuse UC windows
// without evicting the next dense launch's code and argument targets.
#[derive(Default)]
struct Rectangles(alloc::vec::Vec<Rectangle>);
impl Rectangles {
    fn trim(&mut self, fd: &File, keep: usize) -> Result<bool> {
        let changed = self.0.len() > keep;
        while self.0.len() > keep {
            self.0.pop().unwrap().free(fd)?;
        }
        Ok(changed)
    }
    // Restore a complete cached plan in one scan. Rectangles are
    // disjoint, so their first tile is a unique key within this plan.
    // Every hit becomes part of the active prefix. A miss leaves all
    // windows usable by choose(), without reconfiguring any TLB.
    fn promote(&mut self, plan: &[Mesh]) -> bool {
        if self.0.len() < plan.len() {
            return false;
        }
        let mut wanted = [u8::MAX; TILES];
        for (i, m) in plan.iter().enumerate() {
            wanted[m.first() as usize] = i as u8;
        }
        let mut found = 0;
        for i in 0..self.0.len() {
            // Recheck a displaced slot until it is in place or not wanted.
            while let Some(m) = self.0[i].active {
                let pos = &mut wanted[m.first() as usize];
                let k = *pos as usize;
                if plan.get(k) != Some(&m) {
                    break;
                }
                *pos = u8::MAX;
                found += 1;
                if i != k {
                    self.0.swap(i, k);
                }
                if found == plan.len() {
                    return true;
                }
                if i >= k {
                    break;
                }
            }
        }
        false
    }
    fn fits(&self, plan: &[Mesh], capacity: usize) -> bool {
        let used = self.0.len();
        used + plan.len() <= capacity
            || used
                + plan
                    .iter()
                    .filter(|m| !self.0.iter().any(|g| g.active.as_ref() == Some(*m)))
                    .count()
                <= capacity
    }
    // Keep the active prefix intact. On a miss, append only an allocated
    // window or borrow an existing one that won't be needed later.
    fn choose(
        &mut self,
        fd: &File,
        plan: &[Mesh],
        i: usize,
        cache: usize,
        payload: bool,
    ) -> Result<bool> {
        let mesh = plan[i];
        let (addr, bytes) = if payload {
            (0, LAUNCH_BYTES)
        } else {
            (RESET, windows::CONTROL_BYTES)
        };
        let list = &mut self.0;
        let slot = if let Some(k) = list[i..].iter().position(|g| g.active == Some(mesh)) {
            i + k
        } else {
            let mut pos = None;
            if list.len() == i || list.len() < cache {
                let mut next = Rectangle::default();
                match next.select(fd, mesh, addr, bytes) {
                    Ok(true) => {
                        pos = Some(list.len());
                        list.push(next);
                    }
                    Ok(false) => {}
                    Err(e) => {
                        next.free(fd)?;
                        return Err(e);
                    }
                }
            }
            if list.len() == i {
                return Ok(false);
            }
            pos.unwrap_or_else(|| {
                list[i..]
                    .iter()
                    .rposition(|g| g.active.is_none_or(|m| !plan[i + 1..].contains(&m)))
                    .map_or(i, |k| i + k)
            })
        };
        if slot != i {
            list[i..=slot].rotate_right(1);
        }
        list[i].select(fd, mesh, addr, bytes)
    }
}
#[derive(Default)]
pub(super) struct Broadcast {
    validated: u128,
    pub(super) scan: bool,
    pub(super) origins: u128,
    l1: Rectangle,
    resets: Rectangles,
    payloads: Rectangles,
    count: usize,
    enabled: bool,
    automatic: bool,
    pub(super) arguments: bool,
    target: Option<Tiles>,
    fallback: u128,
    bulk: bool,
}
// Take the first remaining tile and the largest gap-free rectangle
// starting there. Stop before allocating more windows than we save.
fn cover(tiles: Tiles) -> Option<([Mesh; GROUPS], usize)> {
    partition(tiles).filter(|&(_, count)| count < tiles.0.count_ones() as usize)
}
fn partition(tiles: Tiles) -> Option<([Mesh; GROUPS], usize)> {
    let mut groups = [Mesh::new(0, 1, 1).ok()?; GROUPS];
    let mut left = tiles.0;
    let mut count = 0;
    while left != 0 {
        if count == GROUPS {
            return None;
        }
        let first = left.trailing_zeros();
        let mut width = 12 - first % 12;
        let (mut rows, mut cols) = (0, 0);
        for r in 0..(10 - first / 12) {
            width = width.min((left >> (first + r * 12)).trailing_ones());
            if width == 0 {
                break;
            }
            if width * (r + 1) > rows * cols {
                (rows, cols) = (r + 1, width);
            }
        }
        let mesh = Mesh::new(first, rows, cols).ok()?;
        for r in 0..rows {
            left &= !(((1u128 << cols) - 1) << (first + r * 12));
        }
        groups[count] = mesh;
        count += 1;
    }
    (count != 0).then_some((groups, count))
}
enum Delivery {
    // Code, arguments and control share the same footprint. Cache size per kind.
    Paired(usize),
    // Use independent L1 mailboxes and a common reset map.
    Reset,
    // Build reset groups only for workers with no fixed UC window.
    Unpinned,
}
fn intersects(mesh: Mesh, workers: u128) -> bool {
    let row = (1u128 << mesh.cols()) - 1;
    (0..mesh.rows()).any(|r| workers & (row << (mesh.first() + 12 * r)) != 0)
}

impl Broadcast {
    fn activate(
        &mut self,
        fd: &File,
        selected: Tiles,
        plan: &[Mesh],
        cache: usize,
        bulk: bool,
    ) -> Result<()> {
        let mut covered = 0u128;
        let mut used = 0;
        let mut paired = 0;
        for (i, &mesh) in plan.iter().enumerate() {
            if !self.resets.choose(fd, plan, i, cache, false)? {
                let keep = if bulk { i } else { BULK_GROUPS };
                if !self.payloads.trim(fd, keep)? || !self.resets.choose(fd, plan, i, 0, false)? {
                    break;
                }
            }
            for rank in 0..mesh.size() {
                covered |= 1u128 << mesh.at(rank).unwrap();
            }
            used += 1;
            if bulk
                && !self.payloads.choose(fd, plan, i, cache, true)?
                && (!self.resets.trim(fd, used)? || !self.payloads.choose(fd, plan, i, 0, true)?)
            {
                break;
            }
            if bulk {
                paired += 1;
            }
        }
        if used > 0 {
            self.count = used;
            self.target = Some(selected);
            self.fallback = selected.0 & !covered;
            self.bulk = paired == plan.len() && self.fallback == 0;
        }
        Ok(())
    }

    pub(super) fn automatic() -> Self {
        Self {
            enabled: true,
            automatic: true,
            scan: true,
            arguments: true,
            ..Self::default()
        }
    }
    pub(super) fn controls(&self, selected: Tiles) -> bool {
        self.target == Some(selected)
    }
    pub(super) fn matches(&self, selected: Tiles) -> bool {
        self.controls(selected) && self.bulk
    }
    pub(super) fn unicast(&self, selected: Tiles) -> u128 {
        if self.controls(selected) {
            self.fallback
        } else {
            selected.0
        }
    }
    pub(super) fn reclaim_unused(&mut self, fd: &File) -> Result<bool> {
        let used = if self.target.is_some() { self.count } else { 0 };
        let freed = self.resets.trim(fd, used)?;
        Ok(self.payloads.trim(fd, if self.bulk { used } else { 0 })? || freed)
    }
    pub(super) fn reset(&mut self, fd: &File) -> Result<()> {
        let (enabled, automatic, scan, arguments) =
            (self.enabled, self.automatic, self.scan, self.arguments);
        self.l1.free(fd)?;
        self.resets.trim(fd, 0)?;
        self.payloads.trim(fd, 0)?;
        *self = Self {
            enabled,
            automatic,
            scan,
            arguments,
            ..Self::default()
        };
        Ok(())
    }
    pub(super) fn control(&self, addr: usize, value: u32) {
        debug_assert!(self.target.is_some() && (RESET..=RESET + 0x8c).contains(&addr));
        for g in &self.resets.0[..self.count] {
            let w = g.window.as_ref().unwrap();
            unsafe { w.map.word(addr % SIZE).write_volatile(value) };
        }
    }
    // Preserve the full launch map for argument delivery and reset.
    // Only rectangles containing a changed image need a WC code write.
    pub(super) fn stage_code(
        &self,
        workers: u128,
        code: &[u8],
        runs: &[core::ops::Range<usize>],
    ) -> usize {
        debug_assert!(self.target.is_some() && self.bulk);
        let mut sent = 0;
        for g in &self.payloads.0[..self.count] {
            if self.count > 1
                && self.target != Some(Tiles(workers))
                && !intersects(g.active.unwrap(), workers)
            {
                continue;
            }
            for r in runs {
                g.stage(r.start, &code[r.clone()]);
            }
            sent += 1;
        }
        unsafe { _mm_mfence() };
        sent
    }
    pub(super) fn payload(&self, addr: usize, data: &[u8]) {
        debug_assert!(self.target.is_some());
        for g in &self.payloads.0[..self.count] {
            g.stage(addr, data);
        }
        unsafe { _mm_mfence() };
    }
    // Slice the global argument table separately for each rectangle.
    // Hardware delivers every byte in that slice to the exact group.
    pub(super) fn input_table(&self, table: &[u32], stride: usize) -> usize {
        let mut sent = 0;
        for group in &self.payloads.0[..self.count] {
            let m = group.active.unwrap();
            let first = (m.first() as usize * stride) & !15;
            let end = ((m.last() as usize + 1) * stride).next_multiple_of(16);
            let data = bytes(&table[first..end]);
            group.stage(completion::command::TABLE + 4 * first, data);
            sent += data.len();
        }
        unsafe { _mm_mfence() };
        sent
    }
    pub(super) fn tails(&self) -> u128 {
        self.payloads.0[..self.count]
            .iter()
            .fold(0, |bits, g| bits | (1u128 << g.active.unwrap().last()))
    }
    pub(super) fn signal(&self, addr: usize, ticket: u32) {
        debug_assert!(self.target.is_some());
        for g in &self.payloads.0[..self.count] {
            // execute() fences all start signals before polling.
            g.stage(addr, &ticket.to_le_bytes());
        }
    }
}
impl Device {
    /// Allow the runtime to distribute a per-worker input table over a
    /// multicast group. Disabling also favors separate L1 mailboxes
    /// when a sparse map would require many paired TLBs.
    pub fn set_argument_broadcast(&mut self, enabled: bool) {
        if self.broadcast.arguments != enabled {
            self.retained = None;
        }
        self.broadcast.arguments = enabled;
    }

    /// Group boot, reset and start writes to translated rectangles when
    /// possible. Disabling this retains all individual writes.
    pub fn set_launch_broadcast(&mut self, enabled: bool) -> Result<()> {
        if self.running.is_some() {
            return Err(Error::other("program still active"));
        }
        self.broadcast.enabled = enabled;
        self.broadcast.automatic = false;
        self.broadcast.target = None;
        self.retained = None;
        if !enabled {
            self.broadcast.reclaim_unused(&self.fd)?;
        }
        Ok(())
    }
    /// Workers whose reset registers are reached by multicast. If the
    /// TLB pool is exhausted, this may be a subset of the launch.
    /// Remaining workers are addressed individually.
    pub fn launch_broadcast(&self) -> Option<Tiles> {
        self.broadcast
            .target
            .map(|t| Tiles(t.0 & !self.broadcast.fallback))
    }
    /// Allow one-shot BRISC checks of receiver registers, program ends
    /// and completion descriptors on cold generated launches. Disable
    /// to use individual PCIe checks and per-group trailer readbacks
    /// when switching programs. Previously validated routes stay valid.
    pub fn set_receiver_scan(&mut self, enabled: bool) {
        if self.broadcast.scan != enabled {
            self.retained = None;
        }
        self.broadcast.scan = enabled;
    }
    fn available_windows(&self) -> usize {
        let fixed = self.launch_windows() + self.control_windows() - self.bar4_launch_windows();
        FREE_SLOTS.saturating_sub(fixed)
    }
    fn delivery(&self, groups: &[Mesh], n: usize, dma: bool) -> Option<Delivery> {
        let adaptive = dma && self.broadcast.scan && self.broadcast.arguments;
        let room = self.available_windows();
        let count = groups.len();
        // A compact map repays paired UC and WC TLBs even for mailbox
        // completion. Larger maps benefit from the DMA argument table and
        // one-shot setup check only if we can keep recent maps too.
        if count > 0 {
            let dense =
                count <= BULK_GROUPS || !adaptive && count <= 2 * BULK_GROUPS && 8 * count <= n;
            let capacity = room.saturating_sub(1) / 2;
            if dense && 2 * count <= n {
                let cache = if adaptive {
                    (room / 4).max(BULK_GROUPS.min(room / 2))
                } else {
                    room / 2
                };
                return Some(Delivery::Paired(cache.min(CACHED_GROUPS)));
            }
            if adaptive
                && n >= 16
                && room >= 4 * BULK_GROUPS
                && count <= capacity
                && self.broadcast.payloads.fits(groups, capacity)
            {
                return Some(Delivery::Paired(capacity));
            }
            if adaptive && (n >= 16 || self.control_windows() > 0) {
                return Some(Delivery::Unpinned);
            }
            if 2 * count <= n {
                return Some(Delivery::Reset);
            }
        } else if adaptive && self.control_windows() > 0 {
            return Some(Delivery::Unpinned);
        }
        None
    }
    pub(super) fn plan_broadcast(
        &mut self,
        selected: Tiles,
        code_space: usize,
        dma: bool,
    ) -> Result<()> {
        self.broadcast.target = None;
        let n = selected.0.count_ones() as usize;
        if !self.broadcast.enabled || self.broadcast.automatic && n < 4 {
            return Ok(());
        }
        let plan = cover(selected);
        let groups = plan.as_ref().map_or(&[][..], |(g, n)| &g[..*n]);
        let b = &mut self.broadcast;
        if dma
            && b.scan
            && b.arguments
            && groups.len() > BULK_GROUPS
            && n >= 16
            && selected.0 & !b.validated == 0
            && b.payloads.promote(groups)
            && b.resets.promote(groups)
        {
            b.target = Some(selected);
            b.count = groups.len();
            b.bulk = true;
            b.fallback = 0;
            return Ok(());
        }
        let Some(mode) = self.delivery(groups, n, dma) else {
            return Ok(());
        };
        let (mut groups, mut count) = match mode {
            Delivery::Unpinned => {
                // Keep L1 pinned across sparse launches. Pack UC pins at
                // one end of the mesh to leave contiguous rows for groups.
                self.reserve_scatter(selected, GROUPS)?;
                let low = (1 << (TILES / 2)) - 1;
                self.reserve_control_windows(Tiles(selected.0 & low))?;
                let missing = selected
                    .indices()
                    .filter(|&i| self.controls.get(i).is_none())
                    .fold(0, |bits, i| bits | (1 << i));
                let Some(maps) = partition(Tiles(missing)) else {
                    return Ok(());
                };
                maps
            }
            Delivery::Reset | Delivery::Paired(_) => plan.unwrap(),
        };
        self.check_broadcast(selected, code_space)?;
        // BlackholeA0 PCIExpressTile/HostToDeviceTLBs.md and tt-kmd
        // blackhole.c reserve BAR0 window 201 for KMD. Two shared windows
        // stay available for fallback. choose() handles actual exhaustion.
        let cache = match mode {
            Delivery::Paired(cache) => cache,
            Delivery::Unpinned => {
                // Keep a few WC slots for the next dense operation. A
                // repeated munmap / mmap costs more than unicast fallback.
                groups[..count].sort_unstable_by_key(|m| core::cmp::Reverse(m.size()));
                let room = self.available_windows();
                count = count.min(room.saturating_sub(BULK_GROUPS));
                room.saturating_sub(self.broadcast.payloads.0.len().max(BULK_GROUPS))
            }
            Delivery::Reset => {
                self.reserve_scatter(selected, count + 2 * BULK_GROUPS)?;
                let mut missing = [0u32; TILES];
                for m in &groups[..count] {
                    for rank in 0..m.size() {
                        let i = m.at(rank).unwrap() as usize;
                        missing[m.first() as usize] += u32::from(self.controls.get(i).is_none());
                    }
                }
                groups[..count]
                    .sort_by_key(|g| core::cmp::Reverse((missing[g.first() as usize], g.size())));
                (count + CACHED_GROUPS).min(
                    self.available_windows()
                        .saturating_sub(self.broadcast.payloads.0.len()),
                )
            }
        };
        let paired = matches!(mode, Delivery::Paired(_));
        self.broadcast
            .activate(&self.fd, selected, &groups[..count], cache, paired)
    }
    pub(super) fn use_argument_table(&self, tiles: Tiles) -> bool {
        self.broadcast.arguments && self.broadcast.matches(tiles)
    }
    /// Number of multicast windows also usable for code and start writes
    /// within the launch region. Requires complete coverage. Partial
    /// multicast is useful for reset registers alone.
    pub fn launch_bulk_rectangles(&self) -> usize {
        if self.broadcast.target.is_some() && self.broadcast.bulk {
            self.broadcast.count
        } else {
            0
        }
    }
    /// Number of disjoint multicast rectangles in the active launch map.
    pub fn launch_rectangles(&self) -> usize {
        if self.broadcast.target.is_some() {
            self.broadcast.count
        } else {
            0
        }
    }
    pub(super) fn check_scattered(&mut self, selected: Tiles, code_space: usize) -> Result<()> {
        if self.broadcast.enabled
            && self.broadcast.scan
            && !self.broadcast.controls(selected)
            && selected.0.count_ones() >= 24
            && self.poll_delay.is_zero()
        {
            let start = Instant::now();
            self.check_broadcast(selected, code_space)?;
            self.stats.routing += start.elapsed();
        }
        Ok(())
    }
    fn check_broadcast(&mut self, selected: Tiles, code_space: usize) -> Result<()> {
        self.healthy()?;
        if self.running.is_some() {
            return Err(Error::other("program still active"));
        }
        let pending = selected.0 & !self.broadcast.validated;
        if pending != 0 {
            self.verify_recipients(
                Tiles(pending),
                if self.broadcast.scan { code_space } else { 0 },
            )?;
            self.broadcast.validated |= pending;
        }
        Ok(())
    }
    // Only after the caller has verified that the card is idle. A peer
    // allocation may borrow optional maps but never a user's pinned TLB.
    pub(super) fn release_broadcast_windows(&mut self) -> Result<()> {
        debug_assert!(self.running.is_none());
        self.retained = None;
        self.broadcast.target = None;
        self.broadcast.reclaim_unused(&self.fd)?;
        self.broadcast.l1.free(&self.fd)
    }
    /// One PCIe write stream for all workers in a translated rectangle.
    /// Check the last word separately on each selected tile. Traffic counts
    /// host payload once. No access through the broadcast TLB is a read.
    ///
    /// # Safety
    /// Own all selected L1 regions. Synchronize other agents first.
    pub unsafe fn write_l1_multicast(
        &mut self,
        mesh: Mesh,
        addr: usize,
        data: &[u8],
    ) -> Result<()> {
        Memory::L1(mesh.first() as usize).region(addr, data.len())?;
        self.check_broadcast(
            Tiles::new((0..mesh.size()).map(|r| mesh.at(r).unwrap() as usize))?,
            0,
        )?;
        let begin = Instant::now();
        // This explicit L1 operation owns the idle card. Retire the old
        // launch map before borrowing any of its cached windows.
        self.retained = None;
        self.broadcast.target = None;
        if !self.broadcast.l1.select(&self.fd, mesh, 0, SIZE)?
            && (!self.broadcast.reclaim_unused(&self.fd)?
                || !self.broadcast.l1.select(&self.fd, mesh, 0, SIZE)?)
        {
            return Err(Error::other("no free 2 MiB PCIe multicast window"));
        }
        self.broadcast.l1.put(addr, data);
        for r in 0..mesh.size() {
            let t = mesh.at(r).unwrap() as usize;
            let last = self.read(tile(t), addr + data.len() - 4)?;
            if last.to_le_bytes() != data[data.len() - 4..] {
                return Err(self.transport_failure(Error::other(format!(
                    "multicast write mismatch at tile {t}"
                ))));
            }
        }
        self.traffic.upload += data.len();
        self.traffic.upload_time += begin.elapsed();
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn mixed_windows() -> Result<()> {
    let mut d = Device::open()?;
    let sparse = |n: usize, shift: usize| Tiles::new((0..n).map(|i| (43 * i + shift) % TILES));
    for n in 0..CACHED_GROUPS {
        let start = 12 * (n / 9) + n % 9;
        d.plan_broadcast(Tiles::new(start..start + 4)?, 0, false)?;
    }
    let a = sparse(43, 9)?;
    let b = sparse(81, 31)?;
    assert!(cover(a).unwrap().1 > 21);
    assert_eq!(cover(b).unwrap().1, 40);
    d.set_argument_broadcast(false);
    // The two unicast sets and pinned reset targets fit together.
    // There is room for only a subset of additional cached groups.
    for tiles in [a, b, a, b] {
        crate::scale_on(&mut d, tiles, &[1; TILES])?;
        assert!(tiles.indices().all(|i| d.mailboxes.get(i).is_some()));
    }
    d.set_argument_broadcast(true);
    // Keep one general-purpose multicast mapping in use as well.
    unsafe {
        d.write_l1_multicast(Mesh::ALL, 0x18000, &0u32.to_le_bytes())?;
    }
    for _ in 0..4 {
        for tiles in [
            Tiles::ALL,
            a,
            b,
            Tiles::new(12..36)?,
            sparse(119, 19)?,
            Tiles::new([5, 11, 34])?,
            Tiles::new([119])?,
            Tiles::new(0..12)?,
        ] {
            let out = crate::scale_on(&mut d, tiles, &[3; TILES])?;
            for (i, words) in out.iter().enumerate() {
                let expected = if (tiles.0 >> i) & 1 != 0 {
                    core::array::from_fn(|h| (i as u32 + 3) * (h as u32 + 1))
                } else {
                    [0; 5]
                };
                assert_eq!(*words, expected);
            }
            if tiles == Tiles::ALL {
                assert_eq!(d.launch_bulk_rectangles(), 1);
            }
            assert!(
                d.broadcast
                    .resets
                    .0
                    .iter()
                    .chain(&d.broadcast.payloads.0)
                    .all(|g| g.window.is_some())
            );
        }
    }
    d.verify_idle(Tiles::ALL)
}

#[cfg(test)]
#[test]
fn promote_interleaved_maps() {
    let mut rects = Rectangles::default();
    // Overlapping plans may place different rectangles at the same origin.
    let mut all = alloc::vec::Vec::new();
    for i in 0..GROUPS {
        let start = (i % 10 * 12 + i / 10) as u32;
        for width in [1, 3] {
            let mesh = Mesh::new(start, 1, width).unwrap();
            all.push(mesh);
            rects.0.push(Rectangle {
                active: Some(mesh),
                ..Default::default()
            });
        }
    }
    for stride in [1, 7, 13, 43, 59] {
        for first in 0..GROUPS {
            let mut plan = alloc::vec::Vec::new();
            for i in 0..=first {
                plan.push(all[2 * ((first + i * stride) % GROUPS) + (i + first) % 2]);
            }
            assert!(rects.promote(&plan));
            for (entry, m) in rects.0.iter().zip(&plan) {
                assert_eq!(entry.active, Some(*m));
            }
            plan[first] = Mesh::new(119, 1, 1).unwrap();
            assert!(!rects.promote(&plan));
        }
    }
    assert!(
        all.iter()
            .all(|&m| rects.0.iter().any(|r| r.active == Some(m)))
    );
}

#[cfg(test)]
#[test]
fn rectangle_order() {
    assert_eq!(cover(Tiles::ALL).unwrap().1, 1);
    assert!(cover(Tiles::new([0]).unwrap()).is_none());
    assert!(cover(Tiles::new([11, 12]).unwrap()).is_none());
    let all = Mesh::new(0, 10, 12).unwrap();
    assert_eq!(
        config(7, all, 0xffb121b0),
        [7, 0xffa00000, 0x0002_0001_000b_000e, 256, 0, 0]
    );
    let cut = Mesh::new(42, 2, 2).unwrap();
    assert_eq!(config(8, cut, 0)[2], 0x0005_0007_0006_000a);
}

#[cfg(test)]
#[test]
fn no_extra_recipients() {
    let check = |t: Tiles| {
        let Some((groups, count)) = cover(t) else {
            return false;
        };
        let mut got = 0u128;
        assert!((1..=GROUPS).contains(&count));
        for m in &groups[..count] {
            for k in 0..m.size() {
                let bit = 1u128 << m.at(k).unwrap();
                assert_eq!(got & bit, 0);
                got |= bit;
            }
        }
        assert_eq!(got, t.0);
        true
    };
    for i in 0..TILES {
        assert!(check(Tiles(Tiles::ALL.0 ^ (1u128 << i))));
        for j in 0..TILES {
            check(Tiles(Tiles::ALL.0 & !(1 << i) & !(1 << j)));
        }
    }
    for n in 1..4096u128 {
        check(Tiles(n | (n << 12) | (n << 48)));
    }
}

#[test]
fn changed_workers_respect_row_gaps() {
    let mesh = Mesh::new(5, 6, 4).unwrap();
    for i in 0..TILES {
        assert_eq!(intersects(mesh, 1 << i), mesh.rank(i as u32).is_ok());
    }
}
