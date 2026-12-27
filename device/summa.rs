// 2-D SUMMA. One 64x64 output per worker, left operands travel across
// rows, right operands travel along columns.
use super::Mesh;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribution {
    /// Each worker issues its own reads. Useful as a reference.
    Independent,
    /// Each root writes to the other members one by one.
    Unicast,
    /// Pipeline messages to the next neighbour in the direction of the NoC.
    Relay,
    /// Binomial spanning tree in the direction of the NoC.
    Tree,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Banks {
    Single,
    Striped,
    Rotate,
    Split,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ports {
    Fixed(u32),
    RoundRobin,
    /// Two bits per bank, low end for bank 0, one table per operand.
    PerBank([u16; 2]),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSchedule {
    pub stages: u32,
    /// Limit simultaneous matrix engines. Rows stay intact. Each additional
    /// wave fetches a second copy of the B panels from the same GDDR6 range.
    pub max_active: u32,
    pub distribution: Distribution,
    pub banks: Banks,
    pub ports: Ports,
    pub row_noc: Noc,
    /// Root position counted from the upstream end, modulo line length.
    pub roots: [u32; 2],
}
impl Default for GridSchedule {
    fn default() -> Self {
        Self {
            stages: 2,
            max_active: 60,
            distribution: Distribution::Relay,
            banks: Banks::Striped,
            ports: Ports::Fixed(0),
            row_noc: Noc::Zero,
            roots: [0; 2],
        }
    }
}
impl GridSchedule {
    pub fn noc(&self, side: usize) -> Noc {
        if side == 0 {
            self.row_noc
        } else if self.row_noc == Noc::Zero {
            Noc::One
        } else {
            Noc::Zero
        }
    }
    pub fn root(&self, side: usize, len: u32) -> u32 {
        let i = self.roots[side] % len;
        if self.noc(side) == Noc::Zero {
            i
        } else {
            len - 1 - i
        }
    }
    /// Parent of this rank. A root (or an independent reader) fetches
    /// its own input from a GDDR6 port.
    pub fn parent(&self, side: usize, len: u32, rank: u32) -> Option<u32> {
        let root = self.root(side, len);
        let forward = self.noc(side) == Noc::Zero;
        let dist = if forward {
            (rank + len - root) % len
        } else {
            (root + len - rank) % len
        };
        if dist == 0 {
            return None;
        }
        let prev = match self.distribution {
            Distribution::Independent => return None,
            Distribution::Unicast => 0,
            Distribution::Relay => dist - 1,
            Distribution::Tree => dist & (dist - 1),
        };
        Some(if forward {
            (root + prev) % len
        } else {
            (root + len - prev) % len
        })
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Summa {
    tile: Tile,
    grid: Mesh,
    step_count: u32,
    ctrl: Local,
    base: u32,
    schedule: GridSchedule,
    panel_pitch: u32,
}
impl Summa {
    /// Two local barrier slots, two producer controls, release flags and
    /// a grid-wide barrier. Each slot is a full 64 bytes.
    pub const CONTROL_BYTES: u32 = 64 * 52;
    /// The GDDR6 arena starts at the same address on all eight banks.
    /// Left/right and output ranges are disjoint by construction.
    pub fn new(
        tile: Tile,
        grid: Mesh,
        steps: u32,
        ctrl: Local,
        base: u32,
        schedule: GridSchedule,
    ) -> Result<Self, LayoutError> {
        if steps == 0
            || steps > 64
            || !(1..=4).contains(&schedule.stages)
            || !(grid.cols()..=120).contains(&schedule.max_active)
            || ctrl.bytes() != Self::CONTROL_BYTES
        {
            return Err(LayoutError::Size);
        }
        match schedule.ports {
            Ports::Fixed(v) if v >= 3 => return Err(LayoutError::Unsupported),
            Ports::PerBank(p) if p.iter().any(|&v| v & (v >> 1) & 0x5555 != 0) => {
                return Err(LayoutError::Unsupported);
            }
            _ => {}
        }
        let bytes = tile.format.bytes(tile.depth);
        if tile.a.0.bytes() < bytes * schedule.stages || tile.b.0.bytes() < bytes * schedule.stages
        {
            return Err(LayoutError::TooSmall);
        }
        for v in [tile.a.0, tile.b.0, tile.c.0] {
            if v.on(0).intersects(ctrl.on(0)) {
                return Err(LayoutError::Overlap);
            }
        }
        let panel_pitch = match schedule.banks {
            Banks::Single => grid.rows() + grid.cols(),
            Banks::Split => grid.rows().max(grid.cols()).div_ceil(4),
            _ => (grid.rows() + grid.cols()).div_ceil(8),
        };
        let out = Self {
            tile,
            grid,
            step_count: steps,
            ctrl,
            base,
            schedule,
            panel_pitch,
        };
        Dram::new(0, base, out.bank_bytes()).map_err(|_| LayoutError::Size)?;
        Ok(out)
    }
    pub fn bank_bytes(&self) -> u32 {
        self.panel_pitch * self.step_count * self.bytes()
            + self.grid.size().div_ceil(8) * Tile::OUTPUT_BYTES
    }
    pub fn grid(&self) -> Mesh {
        self.grid
    }
    pub fn control(&self) -> Local {
        self.ctrl
    }
    pub fn tile(&self) -> Tile {
        self.tile
    }
    pub fn schedule(&self) -> GridSchedule {
        self.schedule
    }
    pub fn steps(&self) -> u32 {
        self.step_count
    }
    pub fn bytes(&self) -> u32 {
        self.tile.format.bytes(self.tile.depth)
    }
    pub fn shape(&self) -> [u32; 3] {
        [
            64 * self.grid.rows(),
            self.tile.depth * self.step_count,
            64 * self.grid.cols(),
        ]
    }
    fn rows_per_wave(&self) -> u32 {
        (self.schedule.max_active / self.grid.cols()).min(self.grid.rows())
    }
    pub fn waves(&self) -> u32 {
        self.grid.rows().div_ceil(self.rows_per_wave())
    }
    pub fn wave(&self, tile: u32) -> Result<u32, LayoutError> {
        let rank = self.grid.rank(tile).map_err(|_| LayoutError::Size)?;
        Ok(rank / self.grid.cols() / self.rows_per_wave())
    }
    /// Distribution group and global storage index for this worker.
    pub fn line(&self, tile: u32, side: usize) -> Result<(Mesh, u32), LayoutError> {
        let rank = self.grid.rank(tile).map_err(|_| LayoutError::Size)?;
        let (r, c) = (rank / self.grid.cols(), rank % self.grid.cols());
        let (m, i) = match side {
            0 => (Mesh::new(tile - c, 1, self.grid.cols()), r),
            1 => {
                let span = self.rows_per_wave();
                let local_row = r % span;
                let remaining = self.grid.rows() - (r - local_row);
                (Mesh::new(tile - 12 * local_row, span.min(remaining), 1), c)
            }
            _ => return Err(LayoutError::Size),
        };
        Ok((m.unwrap(), i))
    }
    pub fn panel(&self, side: usize, index: u32, step: u32) -> Result<Dram, LayoutError> {
        if step >= self.step_count
            || side > 1
            || index
                >= if side == 0 {
                    self.grid.rows()
                } else {
                    self.grid.cols()
                }
        {
            return Err(LayoutError::Size);
        }
        let i = if side == 0 {
            index
        } else {
            index + self.grid.rows()
        };
        let (bank, slot) = match self.schedule.banks {
            Banks::Single => (0, i),
            Banks::Striped => (i % 8, i / 8),
            Banks::Rotate => ((i + 3 * step) % 8, i / 8),
            Banks::Split => (index % 4 + 4 * side as u32, index / 4),
        };
        let port = match self.schedule.ports {
            Ports::Fixed(x) => x,
            Ports::RoundRobin => (index + step + side as u32) % 3,
            Ports::PerBank(p) => ((p[side] as u32) >> (bank * 2)) & 3,
        };
        let offset = self.base + (self.panel_pitch * step + slot) * self.bytes();
        Dram::via(bank, port, offset, self.bytes()).map_err(|_| LayoutError::Size)
    }
    pub fn result(&self, tile: u32) -> Result<Dram, LayoutError> {
        let rank = self.grid.rank(tile).map_err(|_| LayoutError::Size)?;
        let start = self.base + self.panel_pitch * self.step_count * self.bytes();
        Dram::new(
            rank % 8,
            start + rank / 8 * Tile::OUTPUT_BYTES,
            Tile::OUTPUT_BYTES,
        )
        .map_err(|_| LayoutError::Size)
    }
}

#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn disjoint_panels() {
    use std::collections::BTreeSet;
    let l = |x, n| Local::new(x, n).unwrap();
    let t = Tile::new(
        Format::I8,
        Fidelity::HiFi4,
        256,
        Left(l(0x20000, 0x8000)),
        Right(l(0x30000, 0x8000)),
        Output(l(0x40000, 0x4000)),
    )
    .unwrap();
    let ctr = l(0x10000, Summa::CONTROL_BYTES);
    let base = 0x4000000;
    let bad = |c, b, s| Summa::new(t, Mesh::ALL, 3, c, b, s).is_err();
    assert!(bad(
        l(0x20000, Summa::CONTROL_BYTES),
        base,
        GridSchedule::default()
    ));
    assert!(bad(
        ctr,
        base,
        GridSchedule {
            stages: 3,
            ..Default::default()
        }
    ));
    for max_active in [0, 11, 121, u32::MAX] {
        assert!(bad(
            ctr,
            base,
            GridSchedule {
                max_active,
                ..Default::default()
            }
        ));
    }
    for grid in [
        Mesh::ALL,
        Mesh::new(17, 9, 3).unwrap(),
        Mesh::new(2, 1, 5).unwrap(),
    ] {
        for max_active in grid.cols()..=120 {
            let p = Summa::new(
                t,
                grid,
                3,
                ctr,
                base,
                GridSchedule {
                    max_active,
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(p.wave(120).is_err());
            let mut counts = [0; 10];
            for i in 0..grid.size() {
                let tile = grid.at(i).unwrap();
                let wave = p.wave(tile).unwrap();
                counts[wave as usize] += 1;
                for side in 0..2 {
                    let (line, index) = p.line(tile, side).unwrap();
                    assert_eq!(
                        index,
                        if side == 0 {
                            i / grid.cols()
                        } else {
                            i % grid.cols()
                        }
                    );
                    assert!(line.rank(tile).is_ok());
                    for j in 0..line.size() {
                        let peer = line.at(j).unwrap();
                        assert_eq!(p.line(peer, side), Ok((line, index)));
                        assert_eq!(p.wave(peer), Ok(wave));
                    }
                }
            }
            for (w, c) in counts.iter().enumerate() {
                assert!(*c <= max_active && (*c > 0) == (w < p.waves() as usize));
            }
        }
    }
    assert!(bad(ctr, 3_999_999_936, GridSchedule::default()));
    assert!(bad(
        ctr,
        base,
        GridSchedule {
            ports: Ports::PerBank([0xc0, 0]),
            ..Default::default()
        }
    ));
    assert!(
        t.in_gddr(
            Dram::via(0, 2, base, t.format.bytes(t.depth)).unwrap(),
            Dram::new(1, base, t.format.bytes(t.depth)).unwrap(),
            Dram::new(0, base, Tile::OUTPUT_BYTES).unwrap(),
            [Noc::Zero; 3]
        )
        .is_err()
    );
    for grid in [
        Mesh::ALL,
        Mesh::new(16, 3, 6).unwrap(),
        Mesh::new(0, 1, 1).unwrap(),
    ] {
        for banks in [Banks::Single, Banks::Striped, Banks::Rotate, Banks::Split] {
            let p = Summa::new(
                t,
                grid,
                17,
                ctr,
                base,
                GridSchedule {
                    banks,
                    ports: Ports::RoundRobin,
                    ..Default::default()
                },
            )
            .unwrap();
            let mut seen = BTreeSet::new();
            let mut record = |a: Dram| {
                assert!(a.address() >= base && a.address() + a.bytes() <= base + p.bank_bytes());
                assert_eq!(a.bytes(), 16384);
                assert!(seen.insert((a.bank(), a.address())));
            };
            for k in 0..p.steps() {
                for (s, count) in [grid.rows(), grid.cols()].into_iter().enumerate() {
                    for i in 0..count {
                        record(p.panel(s, i, k).unwrap())
                    }
                }
            }
            for r in 0..grid.size() {
                record(p.result(grid.at(r).unwrap()).unwrap())
            }
        }
    }
}
