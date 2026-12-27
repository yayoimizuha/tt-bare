//! Check receiver identity, translation mode and multicast masks. Keep
//! single-word MMIO accesses even when the checks run on a BRISC.
use super::*;

const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/receiver_probe.bin"));
const OUT: usize = 0xb800;
const _: () = assert!(OUT + TILES * 16 <= 0xbfc0);
const NIU: usize = 0xffb2_0000;
const PCI_NIU: usize = 0x1fd0_4000;

// All Tensix virtual coordinates have x != 0,9 and 2 <= y <= 11.
// They never take Blackhole's DDR column swap or DDR Y lookup. X uses
// entries 1..14, Y uses entries 2..11, six 5-bit entries per word.
pub(in crate::device) struct Translation {
    x: [u32; 3],
    y: [u32; 2],
    cols: u32,
    rows: u32,
}
impl Translation {
    // KMD gives access to the full BAR before this handle allocates
    // its first TLB. Translation is fixed while the device is owned.
    pub(in crate::device) fn host(bar: &Map) -> Result<Self> {
        Self::read(|offset| Ok(unsafe { bar.word(PCI_NIU + offset).read_volatile() }))
    }
    fn read(mut rd: impl FnMut(usize) -> Result<u32>) -> Result<Self> {
        Ok(Self {
            x: [rd(0x118)?, rd(0x11c)?, rd(0x120)?],
            y: [rd(0x130)?, rd(0x134)?],
            cols: rd(0x150)?,
            rows: rd(0x154)?,
        })
    }
    fn worker(&self, i: usize) -> Node {
        let (x, y) = tile(i);
        debug_assert!(!matches!(x, 0 | 9));
        let entry =
            |table: &[u32], index: usize| (table[index / 6] >> (5 * (index % 6))) as u8 & 31;
        Node {
            x: if self.rows & (1 << y) != 0 {
                x as u8
            } else {
                entry(&self.x, x)
            },
            y: if self.cols & (1 << x) != 0 {
                y as u8
            } else {
                entry(&self.y, y)
            },
        }
    }
    fn check(&self, expected: &Topology) -> Result<()> {
        for (i, &node) in expected.workers.iter().enumerate() {
            if self.worker(i) != node {
                return Err(Error::other(format!(
                    "unexpected NoC 0 translation for worker {i}"
                )));
            }
        }
        Ok(())
    }
}

impl Topology {
    fn check_receiver(&self, i: usize, [id, cfg, x, y]: [u32; 4]) -> Result<()> {
        if Node::from_id(id, tile(i), 0)? != self.workers[i]
            || cfg & 0x15000 != 0x4000
            || (x & 0x1ffff, y & 0xfff) != self.excluded[0]
        {
            return Err(Error::other(format!(
                "unexpected NoC 0 multicast receiver {i}"
            )));
        }
        Ok(())
    }
}
impl Device {
    fn read_receiver(&mut self, i: usize) -> Result<[u32; 4]> {
        let at = tile(i);
        Ok([
            self.read(at, NIU + 0x44)?,
            self.read(at, NIU + 0x100)?,
            self.read(at, NIU + 0x108)?,
            self.read(at, NIU + 0x110)?,
        ])
    }
    pub(in crate::device) fn verify_recipients(
        &mut self,
        selected: Tiles,
        code_space: usize,
    ) -> Result<()> {
        let expected = self.worker_grid()?;
        // Only new images with the generated ABI own the entire probe
        // scratch region. No temporary code on a retained or raw image.
        let first = selected.0.trailing_zeros() as usize;
        let last = 127 - selected.0.leading_zeros() as usize;
        let span = last + 1 - first;
        // With a compact span the setup checks amortize from about
        // eight workers. A wider scan also reads the gaps between them.
        let n = selected.0.count_ones() as usize;
        if code_space < PROBE.len()
            || n < 8
            || (n < 16 && span > 4 * n)
            || self.poll_delay != Duration::ZERO
        {
            for i in selected.indices() {
                expected.check_receiver(i, self.read_receiver(i)?)?;
            }
            return Ok(());
        }

        // Check the two request origins independently before letting the
        // worker issue any requests. No multicast window is used here.
        self.translation.check(&expected)?;
        expected.check_receiver(last, self.read_receiver(last)?)?;
        let from_worker = Translation::read(|offset| self.read(tile(last), NIU + offset))?;
        from_worker.check(&expected)?;
        // Probe only one selected tile. It reads the four registers of
        // each worker in the span and writes solely into its own scratch.
        let mut receivers = [[0u32; 4]; TILES];
        self.probe_receivers(last, first, &mut receivers[..span])?;
        for i in selected.indices() {
            expected.check_receiver(i, receivers[i - first])?;
        }
        self.broadcast.origins |= 1 << last;
        Ok(())
    }
    fn probe_receivers(
        &mut self,
        leader: usize,
        first: usize,
        rows: &mut [[u32; 4]],
    ) -> Result<()> {
        let request = ((first as u32) << 8) | rows.len() as u32;
        self.run_probe(leader, PROBE, request, (rows.len() * 16) as u32)?;
        self.burst(tile(leader), OUT, rows.as_flattened_mut())?;
        self.traffic.status += core::mem::size_of_val(rows);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translation_and_masks() {
        let mut t = Translation {
            x: [0; 3],
            y: [0; 2],
            cols: 0,
            rows: 0,
        };
        for i in 0..15 {
            t.x[i / 6] |= (16 - i as u32) << (5 * (i % 6));
        }
        for i in 0..12 {
            t.y[i / 6] |= (11 - i as u32) << (5 * (i % 6));
        }
        for i in 0..TILES {
            let (x, y) = tile(i);
            assert_eq!(
                t.worker(i),
                Node {
                    x: 16 - x as u8,
                    y: 11 - y as u8
                }
            );
        }
        t.cols = 1 << 1;
        t.rows = 1 << 3;
        assert_eq!(t.worker(12), Node { x: 1, y: 3 });
        assert_eq!(t.worker(0), Node { x: 15, y: 2 });
        assert_eq!(t.worker(13), Node { x: 2, y: 8 });
        let topo = Topology {
            workers: core::array::from_fn(|i| t.worker(i)),
            ports: [[Node::default(); 3]; 8],
            excluded: [(1921, 3), (66496, 3072)],
        };
        t.check(&topo).unwrap();
        t.rows ^= 1 << 5;
        assert!(t.check(&topo).is_err());
        let id = (1 << 28) | (12 << 19) | (17 << 12) | (3 << 6) | 1;
        let config = [id, 0x4000, 1921, 3];
        topo.check_receiver(12, config).unwrap();
        for (j, mask) in [
            (0, 1),
            (0, 1 << 6),
            (0, 1 << 12),
            (0, 1 << 19),
            (0, 1 << 28),
            (1, 0x4000),
            (1, 0x10000),
            (2, 2),
            (3, 16),
        ] {
            let mut bad = config;
            bad[j] ^= mask;
            assert!(topo.check_receiver(12, bad).is_err());
        }
    }
}
