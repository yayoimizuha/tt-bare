//! Inspect both NIUs before using a rectangular hardware multicast.
//! Coordinates are in each NoC's own direction of travel.
use super::*;
use crate::dataflow::Noc;
mod gddr;
mod receivers;
pub use gddr::GddrPath;
pub(super) use receivers::Translation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Node {
    pub x: u8,
    pub y: u8,
}
impl Node {
    fn read(d: &mut Device, xy: Coord, n: usize) -> Result<Self> {
        let v = d.read(xy, 0xffb20044 + (n << 16))?;
        Self::from_id(v, xy, n)
    }
    fn from_id(v: u32, xy: Coord, n: usize) -> Result<Self> {
        let me = Self {
            x: (v & 63) as u8,
            y: ((v >> 6) & 63) as u8,
        };
        if me.x >= 17
            || me.y >= 12
            || (v >> 12) & 127 != 17
            || (v >> 19) & 127 != 12
            || (v >> 28) & 1 == n as u32
        {
            return Err(Error::other(format!(
                "unexpected NoC {n} node ID {v:#x} at {xy:?}"
            )));
        }
        Ok(me)
    }
    fn opposite(self) -> Self {
        Self {
            x: 16 - self.x,
            y: 11 - self.y,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Topology {
    workers: [Node; TILES],
    ports: [[Node; 3]; 8],
    excluded: [(u32, u32); 2],
}
impl Topology {
    pub fn worker(&self, index: usize, noc: Noc) -> Option<Node> {
        self.workers
            .get(index)
            .map(|&x| if noc == Noc::Zero { x } else { x.opposite() })
    }
    pub fn port(&self, bank: usize, port: usize, noc: Noc) -> Option<Node> {
        self.ports
            .get(bank)?
            .get(port)
            .map(|&x| if noc == Noc::Zero { x } else { x.opposite() })
    }
    pub fn excluded(&self, noc: Noc) -> (u32, u32) {
        self.excluded[noc as usize]
    }
    fn validate(&self) -> Result<()> {
        for n in [Noc::Zero, Noc::One] {
            let (mut xs, mut ys) = (0, 0);
            for i in 0..TILES {
                let p = self.worker(i, n).unwrap();
                xs |= 1 << p.x;
                ys |= 1 << p.y;
                let w = self.workers[i];
                let (r, c) = (i / 12, i % 12);
                if w.x != self.workers[c].x
                    || w.y != self.workers[12 * r].y
                    || c > 0 && self.workers[i - 1].x >= w.x
                    || r > 0 && self.workers[i - 12].y >= w.y
                {
                    return Err(Error::other(format!(
                        "non-monotone P150a worker mapping at {i}"
                    )));
                }
            }
            if self.excluded[n as usize] != (0x1ffff ^ xs, 0xfff ^ ys) {
                return Err(Error::other(format!(
                    "unexpected NoC {n:?} broadcast exclusions {:?}, workers {xs:#x}/{ys:#x}",
                    self.excluded[n as usize]
                )));
            }
        }
        Ok(())
    }
}
impl Device {
    /// Read the physical coordinates, multicast masks and 24 GDDR6 ports.
    /// Returns an error if the 12 by 10 software grid is not in physical
    /// order, or the hardware receiver count is not as expected.
    pub fn topology(&mut self) -> Result<Topology> {
        self.healthy()?;
        let mut t = Topology {
            workers: [Node::default(); TILES],
            ports: [[Node::default(); 3]; 8],
            excluded: [(0, 0); 2],
        };
        for i in 0..TILES {
            let xy = tile(i);
            for n in 0..2 {
                let base = 0xffb20000 + (n << 16);
                let node = Node::read(self, xy, n)?;
                if n == 0 {
                    t.workers[i] = node
                } else if node != t.workers[i].opposite() {
                    return Err(Error::other("inconsistent NoC worker identities"));
                }
                let cfg = self.read(xy, base + 0x100)?;
                let masks = (
                    self.read(xy, base + 0x108)? & 0x1ffff,
                    self.read(xy, base + 0x110)? & 0xfff,
                );
                if i == 0 {
                    t.excluded[n] = masks
                }
                if cfg & 0x15000 != 0x4000 || t.excluded[n] != masks {
                    return Err(Error::other(format!(
                        "NoC {n} tile {i} cfg={cfg:#x}, masks={masks:?}"
                    )));
                }
            }
        }
        t.validate()?;
        self.read_ports(&mut t)?;
        Ok(t)
    }
    fn read_ports(&mut self, t: &mut Topology) -> Result<()> {
        for (b, row) in t.ports.iter_mut().enumerate() {
            let (x, y) = bank_xy(b);
            for (port, slot) in row.iter_mut().enumerate() {
                let a = Node::read(self, (x, y + port), 0)?;
                if Node::read(self, (x, y + port), 1)? != a.opposite() {
                    return Err(Error::other("inconsistent NoC GDDR6 identities"));
                }
                *slot = a;
            }
        }
        Ok(())
    }
}

use crate::dataflow::{Axis, Mesh};

/// One hop always carries a whole 64-byte flit. Loads include packet
/// headers and acknowledgements, but exclude arbitration delays.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LinkLoad {
    pub x: u64,
    pub y: u64,
    pub injection: u64,
    pub delivery: u64,
}
impl LinkLoad {
    pub fn peak(&self) -> u64 {
        self.x.max(self.y).max(self.injection).max(self.delivery)
    }
}
pub struct Routes<'a> {
    map: &'a Topology,
    noc: Noc,
    links: [LinkLoad; 17 * 12],
}
impl Topology {
    pub fn routes(&self, noc: Noc) -> Routes<'_> {
        Routes {
            map: self,
            noc,
            links: [LinkLoad::default(); 17 * 12],
        }
    }
}
impl Node {
    fn at(self, axis: Axis) -> u8 {
        match axis {
            Axis::X => self.x,
            Axis::Y => self.y,
        }
    }
    fn index(self) -> usize {
        self.y as usize * 17 + self.x as usize
    }
}
fn counts(bytes: u32) -> Result<(u64, u64)> {
    if bytes == 0 || !bytes.is_multiple_of(64) {
        return Err(Error::other("expected whole flits"));
    }
    let packets = bytes.div_ceil(16384) as u64;
    Ok((packets, packets + bytes as u64 / 64))
}
impl Routes<'_> {
    pub fn loads(&self) -> impl Iterator<Item = (Node, LinkLoad)> + '_ {
        self.links.iter().enumerate().map(|(i, l)| {
            (
                Node {
                    x: (i % 17) as u8,
                    y: (i / 17) as u8,
                },
                *l,
            )
        })
    }
    /// Ideal link-limited lower bound at one flit per link per cycle.
    pub fn min_cycles(&self) -> u64 {
        self.links.iter().map(LinkLoad::peak).max().unwrap()
    }
    pub fn link_bytes(&self) -> u64 {
        self.links.iter().map(|l| 64 * (l.x + l.y)).sum()
    }
    fn hop(&mut self, p: &mut Node, axis: Axis, count: u64) {
        let entry = &mut self.links[p.index()];
        match axis {
            Axis::X => {
                entry.x += count;
                p.x = (p.x + 1) % 17
            }
            Axis::Y => {
                entry.y += count;
                p.y = (p.y + 1) % 12
            }
        }
    }
    fn unicast(&mut self, mut from: Node, to: Node, count: u64) {
        self.links[from.index()].injection += count;
        for a in match self.noc {
            Noc::Zero => [Axis::X, Axis::Y],
            Noc::One => [Axis::Y, Axis::X],
        } {
            while from.at(a) != to.at(a) {
                self.hop(&mut from, a, count)
            }
        }
        self.links[to.index()].delivery += count;
    }
    fn worker(&self, tile: usize) -> Result<Node> {
        self.map
            .worker(tile, self.noc)
            .ok_or_else(|| Error::other("invalid worker"))
    }
    pub fn gddr(
        &mut self,
        tile: usize,
        bank: usize,
        port: usize,
        bytes: u32,
        write: bool,
    ) -> Result<()> {
        let me = self.worker(tile)?;
        let bank = self
            .map
            .port(bank, port, self.noc)
            .ok_or_else(|| Error::other("invalid GDDR6 port"))?;
        let (h, d) = counts(bytes)?;
        self.unicast(me, bank, if write { d } else { h });
        self.unicast(bank, me, if write { h } else { d });
        Ok(())
    }
    pub fn write(&mut self, from: usize, to: usize, bytes: u32) -> Result<()> {
        let (a, b) = (self.worker(from)?, self.worker(to)?);
        let (h, d) = counts(bytes)?;
        self.unicast(a, b, d);
        self.unicast(b, a, h);
        Ok(())
    }
    pub fn multicast(
        &mut self,
        from: usize,
        dest: Mesh,
        include: bool,
        major: Axis,
        bytes: u32,
    ) -> Result<()> {
        let src = self.worker(from)?;
        let (h, d) = counts(bytes)?;
        if dest.size() == 1 {
            if from == dest.first() as usize && !include {
                return Err(Error::other("empty broadcast"));
            }
            return self.write(from, dest.first() as usize, bytes);
        }
        let a = self.worker(dest.first() as usize)?;
        let b = self.worker(dest.last() as usize)?;
        let (lo, hi) = if self.noc == Noc::Zero {
            (a, b)
        } else {
            (b, a)
        };
        let minor = if major == Axis::X { Axis::Y } else { Axis::X };
        let inside = |p: Node, axis| (lo.at(axis)..=hi.at(axis)).contains(&p.at(axis));
        self.links[src.index()].injection += d;
        let mut trunk = src;
        while !inside(trunk, major) {
            self.hop(&mut trunk, major, d)
        }
        // Routers in harvested columns still forward packets. Include
        // those links in the tree. Only real receivers generate ACKs.
        let mut lines = hi.at(minor) - lo.at(minor) + 1;
        loop {
            if inside(trunk, minor) {
                let mut remaining = hi.at(major) - lo.at(major) + 1;
                let mut branch = trunk;
                loop {
                    if inside(branch, major) {
                        remaining -= 1;
                        if remaining == 0 {
                            break;
                        }
                    }
                    self.hop(&mut branch, major, d)
                }
                lines -= 1;
                if lines == 0 {
                    break;
                }
            }
            self.hop(&mut trunk, minor, d)
        }
        for r in 0..dest.size() {
            let to = self.worker(dest.at(r).unwrap() as usize)?;
            if include || src != to {
                self.links[to.index()].delivery += d;
                self.unicast(to, src, h)
            }
        }
        Ok(())
    }
}

// Include the payload, release flags and final store. The initial barrier
// and inter-wave barriers are not modelled. Timings include the latter.
impl Topology {
    /// Opt in to the measured N05 placement. This performs no benchmark
    /// and never changes the format or fidelity. Reserve four slots for
    /// each operand before constructing the corresponding Summa.
    pub fn tuned_summa(
        &self,
        grid: Mesh,
        format: crate::matrix::Format,
        fidelity: crate::matrix::Fidelity,
        depth: u32,
        steps: u32,
    ) -> Option<crate::matrix::GridSchedule> {
        use crate::matrix::{Banks, Distribution, Fidelity, Format, GridSchedule, Ports};
        if (format, fidelity, depth, steps) != (Format::I8, Fidelity::HiFi4, 1024, 12) {
            return None;
        }
        // Check the measured physical placement including each DRAM endpoint.
        for (i, w) in self.workers.iter().enumerate() {
            let x = i % 12 + if i % 12 < 6 { 1 } else { 5 };
            if w.x as usize != x || w.y as usize != i / 12 + 2 {
                return None;
            }
        }
        for (b, ports) in self.ports.iter().enumerate() {
            for (i, p) in ports.iter().enumerate() {
                if p.x != if b < 4 { 0 } else { 9 }
                    || p.y != [0, 1, 11, 2, 10, 3, 9, 4, 8, 5, 7, 6][(b % 4) * 3 + i]
                {
                    return None;
                }
            }
        }
        // Winners of the five-repeat training phase. The disjoint seed
        // only checks the selection. It never determines the schedule.
        let (banks, port, roots) = if grid == Mesh::ALL {
            (Banks::Split, 2, [0, 1])
        } else if grid == Mesh::new(16, 5, 6).unwrap() {
            (Banks::Striped, 1, [0, 0])
        } else {
            return None;
        };
        Some(GridSchedule {
            stages: 4,
            max_active: 60,
            banks,
            ports: Ports::Fixed(port),
            row_noc: Noc::One,
            distribution: Distribution::Relay,
            roots,
        })
    }
    pub fn summa_routes(&self, plan: crate::matrix::Summa, noc: Noc) -> Result<Routes<'_>> {
        let mut paths = self.routes(noc);
        let cfg = plan.schedule();
        let grid = plan.grid();
        let side = usize::from(noc != cfg.row_noc);
        for rank in 0..grid.size() {
            let tile = grid.at(rank).unwrap();
            let (line, index) = plan.line(tile, side).unwrap();
            let parent = cfg.parent(side, line.size(), line.rank(tile).unwrap());
            for k in 0..plan.steps() {
                let d = plan.panel(side, index, k).unwrap();
                if let Some(r) = parent {
                    let src = line.at(r).unwrap() as usize;
                    paths.write(src, tile as usize, d.bytes())?;
                    paths.write(src, tile as usize, 64)?;
                    if k >= cfg.stages {
                        paths.write(tile as usize, src, 64)?
                    }
                } else {
                    paths.gddr(
                        tile as usize,
                        d.bank() as usize,
                        d.port() as usize,
                        d.bytes(),
                        false,
                    )?;
                }
            }
            if side == 0 {
                let d = plan.result(tile).unwrap();
                paths.gddr(
                    tile as usize,
                    d.bank() as usize,
                    d.port() as usize,
                    d.bytes(),
                    true,
                )?;
            }
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p150() -> Topology {
        let workers = core::array::from_fn(|t| Node {
            x: (t % 12 + if t % 12 < 6 { 1 } else { 5 }) as u8,
            y: (t / 12 + 2) as u8,
        });
        Topology {
            workers,
            ports: core::array::from_fn(|bank| {
                [[0, 1, 11], [2, 10, 3], [9, 4, 8], [5, 7, 6]][bank % 4].map(|y| Node {
                    x: if bank < 4 { 0 } else { 9 },
                    y,
                })
            }),
            excluded: [(1921, 3), (66496, 3072)],
        }
    }
    #[test]
    fn physical_bank_paths() {
        let t = p150();
        let paths = t.gddr_paths(Tiles::ALL).unwrap();
        Tiles::new(paths.map(|p| p.tile)).unwrap();
        // Equal-cost choices leave the first 48 workers for computation.
        assert!(paths.iter().all(|p| p.tile >= 48));
        for write in [false, true] {
            let mut routes = [t.routes(Noc::Zero), t.routes(Noc::One)];
            for (bank, p) in paths.iter().enumerate() {
                assert_eq!(p.bank, bank);
                assert_ne!(p.read, p.write);
                let n = if write { p.write } else { p.read };
                let x = t.worker(p.tile, n).unwrap();
                let y = t.port(bank, p.port, n).unwrap();
                assert_eq!(x.y, y.y);
                assert_eq!(
                    if write {
                        (y.x + 17 - x.x) % 17
                    } else {
                        (x.x + 17 - y.x) % 17
                    },
                    if bank < 4 { 1 } else { 2 }
                );
                routes[n as usize]
                    .gddr(p.tile, bank, p.port, 16384, write)
                    .unwrap();
            }
            assert_eq!(
                routes.iter().map(Routes::link_bytes).sum::<u64>(),
                64 * (257 * 12 + 8 * 17 - 12)
            );
            assert!(routes.iter().all(|r| r.min_cycles() <= 258));
        }
        assert!(t.gddr_paths(Tiles::new(0..7).unwrap()).is_err());
        let row = Tiles::new(0..8).unwrap();
        let paths = t.gddr_paths(row).unwrap();
        assert_eq!(row, Tiles::new(paths.map(|p| p.tile)).unwrap());
        for p in paths {
            assert_eq!(
                t.worker(p.tile, p.read).unwrap().y,
                2 + if p.read == Noc::Zero { 0 } else { 7 }
            );
        }
    }
    #[test]
    fn counts_and_edges() {
        let mut t = p150();
        t.validate().unwrap();
        let mut r = t.routes(Noc::Zero);
        r.write(5, 6, 64).unwrap();
        // Data and ACK traverse opposite parts of the same 17-router row.
        assert_eq!(r.link_bytes(), 64 * (5 * 2 + 12));
        assert_eq!(r.min_cycles(), 2);
        let mut r = t.routes(Noc::One);
        r.write(5, 6, 64).unwrap();
        assert_eq!(r.link_bytes(), 64 * (12 * 2 + 5));
        let mut r = t.routes(Noc::Zero);
        r.multicast(0, Mesh::row(0).unwrap(), false, Axis::X, 16384)
            .unwrap();
        assert_eq!(r.loads().map(|(_, l)| l.injection).sum::<u64>(), 257 + 11);
        assert_eq!(
            r.loads().map(|(_, l)| l.delivery).sum::<u64>(),
            257 * 11 + 11
        );
        // Ten earlier receivers also send their ACKs over x=15 -> 16.
        assert_eq!(r.min_cycles(), 257 + 10);
        assert!(r.gddr(0, 0, 3, 64, false).is_err());
        t.excluded[0].0 ^= 1;
        assert!(t.validate().is_err());
        let mut t = p150();
        t.workers.swap(5, 6);
        assert!(t.validate().is_err());
    }
}
