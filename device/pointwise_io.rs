// Both NoCs use translated coordinates. BRISC and NCRISC have disjoint
// L1 regions and disjoint NoC registers. Each worker owns a complete set
// of destination cache lines until all its write acknowledgements arrive.
const ARENA: u32 = 0x10000;
const WORKER_BYTES: u32 = 5 * TILE;
const _: () = assert!(ARENA + 2 * WORKER_BYTES <= 0x180000);

fn arg(i: u32) -> u32 {
    rd(0xb000 + 4 * i)
}

fn load_bits(addr: u32) -> u64 {
    u64::from(rd(addr)) | (u64::from(rd(addr + 4)) << 32)
}
fn store_bits(addr: u32, x: u64) {
    wr(addr, x as u32);
    wr(addr + 4, (x >> 32) as u32);
}

#[derive(Clone, Copy)]
struct Worker {
    link: Link,
    port: u32,
    base: u32,
    first: u32,
    workers: u32,
}
impl Worker {
    fn new(tile: u32, hart: u32) -> Option<Self> {
        if hart >= arg(16) {
            return None;
        }
        Some(Self {
            link: Link {
                me: xy(tile),
                noc: if arg(17) == 2 { hart } else { arg(17) },
            },
            port: tile / 12 % 3 * 64,
            base: ARENA + hart * WORKER_BYTES,
            first: arg(14) * arg(16) + hart,
            workers: arg(15),
        })
    }
    fn dst(&self) -> u32 {
        self.base + 4 * TILE
    }
    fn store(&self, base: u32, block: u32, bytes: u32, offset: u32, len: u32) {
        self.link.copy(
            true,
            self.dst(),
            bank(block % 8) + self.port,
            base + block / 8 * bytes + offset,
            len,
        );
    }
}
struct Source {
    base: u32,
    layout: u32,
    m: u32,
    n: u32,
    offset: u32,
    row: u32,
    col: u32,
    // Two blocks cover a row that crosses a source block boundary.
    local: u32,
    recent: usize,
    tags: [u32; 2],
}
struct Span {
    ptr: u32,
    pitch: u32,
    len: u32,
}
impl Source {
    fn new(w: Worker, side: u32) -> Self {
        Self::from_args(23 + 8 * side, w.base + side * 2 * TILE)
    }
    fn from_args(i: u32, local: u32) -> Self {
        let base = arg(i);
        if base == 0 {
            // An inline scalar occupies the first eight local bytes.
            wr(local, arg(i + 1));
            wr(local + 4, arg(i + 2));
        }
        Self {
            base,
            layout: arg(i + 1),
            m: arg(i + 2),
            n: arg(i + 3),
            offset: arg(i + 4),
            row: arg(i + 5),
            col: arg(i + 6),
            local,
            recent: 0,
            tags: [0; 2],
        }
    }
    #[inline]
    fn position(&self, r: u32, c: u32) -> u32 {
        self.offset + self.row * r + self.col * c
    }
    fn fetch(&mut self, w: Worker, r: u32, c: u32) -> u32 {
        let (b, slot) = location(self.layout, self.m, self.n, r, c);
        let bytes = block_bytes(self.layout);
        let addr = self.base + slot * bytes;
        let tag = addr | b;
        if self.tags[self.recent] != tag {
            self.recent ^= 1;
            if self.tags[self.recent] != tag {
                let ptr = self.local + self.recent as u32 * TILE;
                w.link.copy(false, ptr, bank(b) + w.port, addr, bytes);
                self.tags[self.recent] = tag;
            }
        }
        self.local + self.recent as u32 * TILE
    }
    // A span never crosses a physical block, nor wraps a logical row.
    // Relative strides belong to the logical tensor before the view.
    fn span(&mut self, w: Worker, pos: u32, step: u32, len: u32) -> Span {
        if self.base == 0 {
            return Span {
                ptr: self.local,
                pitch: 0,
                len,
            };
        }
        let (r, c) = (pos / self.n, pos % self.n);
        let block = self.fetch(w, r / 128, c / 128);
        let (rs, cs) = match self.layout {
            1 => (8, 1024),
            4 => (8, 8),
            _ => (1024, 8),
        };
        let ptr = block + (r % 128) * rs + (c % 128) * cs;
        let (pitch, len) = if step == 0 {
            (0, len)
        } else if step < self.n {
            let left = (128 - c % 128).min(self.n - c);
            (cs * step, len.min(left.div_ceil(step)))
        } else if step.is_multiple_of(self.n) {
            let delta = step / self.n;
            let left = (128 - r % 128).min(self.m - r);
            (rs * delta, len.min(left.div_ceil(delta)))
        } else {
            (0, 1)
        };
        Span { ptr, pitch, len }
    }
}
