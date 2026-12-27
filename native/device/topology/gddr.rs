//! One worker per GDDR6 bank. Plan once using the measured physical map.
use super::*;

/// A payload sent in the reverse direction uses the opposite NoC, so it
/// retraces the same links in reverse order. The port is shared by both directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GddrPath {
    pub tile: usize,
    pub bank: usize,
    pub port: usize,
    pub read: Noc,
    pub write: Noc,
}

fn hops(src: Node, dst: Node) -> u32 {
    u32::from((dst.x + 17 - src.x) % 17 + (dst.y + 12 - src.y) % 12)
}

impl Topology {
    // A 16 KiB packet has 256 data flits, one header and one request or
    // acknowledgement. Swapping the two NoCs exchanges the two hop counts.
    fn best_port(&self, bank: usize, tile: usize) -> (u32, GddrPath) {
        let worker = self.workers[tile];
        let mut best = u32::MAX;
        let mut path = GddrPath {
            tile,
            bank,
            port: 0,
            read: Noc::Zero,
            write: Noc::One,
        };
        for (port, &node) in self.ports[bank].iter().enumerate() {
            let a = hops(node, worker);
            let b = hops(worker, node);
            let cost = a.min(b) * 257 + a.max(b);
            if cost < best {
                best = cost;
                path.port = port;
                (path.read, path.write) = if a <= b {
                    (Noc::Zero, Noc::One)
                } else {
                    (Noc::One, Noc::Zero)
                };
            }
        }
        (best, path)
    }

    /// Choose distinct workers from `allowed` and one of each bank's
    /// three ports. The array is indexed by bank. Minimize the total number
    /// of flit hops for equal 16 KiB transfers. Arbitration and contention
    /// are excluded. Equal costs favor NoC 0 reads and the highest worker
    /// index. This keeps low indices available for the common prefix of
    /// compute workers. Inspect restricted grids with `routes`.
    /// No card access or allocation occurs here.
    pub fn gddr_paths(&self, allowed: Tiles) -> Result<[GddrPath; 8]> {
        if allowed.0.count_ones() < 8 {
            return Err(Error::other("GDDR6 paths need eight distinct workers"));
        }
        let paths = core::array::from_fn(|bank| {
            allowed
                .indices()
                .map(|tile| self.best_port(bank, tile))
                .min_by_key(|&(cost, path)| (cost, path.read as u8, core::cmp::Reverse(path.tile)))
                .unwrap()
                .1
        });
        let used = paths.iter().fold(0u128, |mask, p| mask | (1 << p.tile));
        if used.count_ones() == 8 {
            return Ok(paths);
        }
        // Restricted grids can have competing nearest workers. dp[mask]
        // is the cheapest assignment for that subset of banks using tiles
        // seen so far. Descend through masks so a tile is used only once.
        let mut dp = [u32::MAX; 256];
        let mut chosen = [[0u8; 8]; 256];
        dp[0] = 0;
        for tile in allowed.indices() {
            let costs: [u32; 8] = core::array::from_fn(|b| self.best_port(b, tile).0);
            for mask in (0..255usize).rev() {
                if dp[mask] == u32::MAX {
                    continue;
                }
                let mut free = 255 ^ mask;
                while free != 0 {
                    let b = free.trailing_zeros() as usize;
                    free &= free - 1;
                    let next = mask | (1 << b);
                    let c = dp[mask] + costs[b];
                    if c < dp[next] {
                        dp[next] = c;
                        chosen[next] = chosen[mask];
                        chosen[next][b] = tile as u8;
                    }
                }
            }
        }
        Ok(core::array::from_fn(|b| {
            self.best_port(b, chosen[255][b] as usize).1
        }))
    }
}

// Unicast path selection needs worker positions, not the multicast state
// of every idle worker. P150a translates a monotone rectangular subgrid.
// Reconstruct it from the two exclusion masks, then verify the actual
// participants against their NIUs before accepting the plan.
fn axes<const N: usize>(mask: u32, domain: u32) -> Result<[u8; N]> {
    let mut active = domain & !mask;
    if active.count_ones() != N as u32 {
        return Err(Error::other("unexpected worker count in exclusion mask"));
    }
    Ok(core::array::from_fn(|_| {
        let v = active.trailing_zeros();
        active &= active - 1;
        v as u8
    }))
}
fn grid(excluded: [(u32, u32); 2]) -> Result<Topology> {
    let x = axes::<12>(excluded[0].0, 0x1ffff)?;
    let y = axes::<10>(excluded[0].1, 0xfff)?;
    let t = Topology {
        workers: core::array::from_fn(|i| Node {
            x: x[i % 12],
            y: y[i / 12],
        }),
        ports: [[Node::default(); 3]; 8],
        excluded,
    };
    t.validate()?;
    Ok(t)
}
impl Device {
    pub(in crate::device) fn worker_grid(&mut self) -> Result<Topology> {
        let mut masks = [(0, 0); 2];
        for (n, m) in masks.iter_mut().enumerate() {
            let base = 0xffb20000 + (n << 16);
            *m = (
                self.read(tile(0), base + 0x108)? & 0x1ffff,
                self.read(tile(0), base + 0x110)? & 0xfff,
            );
        }
        grid(masks)
    }
    pub(in crate::device) fn discover_gddr_paths(&mut self) -> Result<[GddrPath; 8]> {
        let mut t = self.worker_grid()?;
        self.read_ports(&mut t)?;
        let paths = t.gddr_paths(Tiles::ALL)?;
        for p in paths {
            let xy = tile(p.tile);
            for n in [Noc::Zero, Noc::One] {
                let base = 0xffb20000 + ((n as usize) << 16);
                if Some(Node::read(self, xy, n as usize)?) != t.worker(p.tile, n)
                    || self.read(xy, base + 0x100)? & 0x15000 != 0x4000
                {
                    return Err(Error::other(
                        "inconsistent GDDR6 worker identity or translation",
                    ));
                }
            }
        }
        Ok(paths)
    }
}
#[cfg(test)]
#[test]
fn reconstruct_only_monotone_active_axes() {
    let primary = (0x781u32, 3u32);
    let secondary = (
        primary.0.reverse_bits() >> 15,
        primary.1.reverse_bits() >> 20,
    );
    let t = grid([primary, secondary]).unwrap();
    assert_eq!(t.workers[0], Node { x: 1, y: 2 });
    assert_eq!(t.workers[6], Node { x: 11, y: 2 });
    assert_eq!(t.workers[119], Node { x: 16, y: 11 });
    assert!(grid([primary, primary]).is_err());
    assert!(grid([(0, 3), secondary]).is_err());
    assert!(grid([(primary.0, 0), secondary]).is_err());
    assert!(grid([(u32::MAX, u32::MAX); 2]).is_err());
}
