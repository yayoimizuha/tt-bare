// Each hart has a separate 64 KiB region for its index block. The two
// sources use 64 byte cache lines for irregular reads. A 128 KiB tile read
// per random element would be particularly expensive for per-cell gathers.
const INDEX: u32 = ARENA + 2 * WORKER_BYTES;
const _: () = assert!(INDEX + 2 * 65536 <= 0x180000);
const LINES: u32 = 2048;
struct RandomReader {
    input: Source,
}
impl RandomReader {
    fn new(w: Worker, side: u32) -> Self {
        let input = Source::new(w, side);
        unsafe { core::ptr::write_bytes(input.local as *mut u32, 0, LINES as usize) };
        Self { input }
    }
    fn read(&self, w: Worker, r: u32, c: u32) -> u64 {
        let s = &self.input;
        let pos = s.position(r, c);
        let (i, j) = (pos / s.n, pos % s.n);
        let (b, k) = location(s.layout, s.m, s.n, i / 128, j / 128);
        let offset = match s.layout {
            1 => (j % 128) * 128 + i % 128,
            4 => (i + j) % 128,
            _ => (i % 128) * 128 + j % 128,
        };
        let addr = s.base + k * block_bytes(s.layout) + offset * 8;
        let tag = (addr & !63) | b;
        let slot = ((addr >> 6) ^ (addr >> 17) ^ b * 97) & (LINES - 1);
        let entry = s.local + slot * 4;
        let local = s.local + TILE + slot * 64;
        if rd(entry) != tag {
            w.link.copy(false, local, bank(b) + w.port, addr & !63, 64);
            wr(entry, tag);
        }
        load_bits(local + (addr & 63))
    }
}
// The host has already expanded sparse updates into an inverse index map.
// A missing entry selects the existing destination element. No worker
// performs a remote read-modify-write, even for sub-cache-line updates.
pub fn indexing(tile: u32, hart: u32, jobs: u32) -> u32 {
    let Some(w) = Worker::new(tile, hart) else {
        return 0;
    };
    let (strips, m, n, dst, axis) = (arg(18), arg(19), arg(20), arg(21), arg(22));
    let (base, cells, bound, scatter) = (arg(39), arg(40) != 0, arg(41), arg(42) != 0);
    let indices = INDEX + hart * 65536;
    let src = RandomReader::new(w, 0);
    let old = RandomReader::new(w, 1);
    let mut count = 0;
    let mut job = w.first;
    let mut bad = false;
    let vector = m == 1 || n == 1;
    let bytes = if vector { 1024 } else { TILE };
    let blocks = jobs / strips;
    let cols = n.div_ceil(128);
    while job < jobs {
        let block = job % blocks;
        let rows = if vector { 1 } else { 128 / strips };
        let off = job / blocks * rows;
        let row = block / cols * 128 + off;
        let col = block % cols * 128;
        let idx = if cells {
            block
        } else if axis == 0 {
            row / 128
        } else {
            col / 128
        };
        let len = if cells && !vector { 65536 } else { 512 };
        w.link.copy(
            false,
            indices,
            bank(idx % 8) + w.port,
            base + idx / 8 * len,
            len,
        );
        for i in 0..rows {
            for j in 0..128 {
                let (r, c) = if n == 1 {
                    (row + j, 0)
                } else {
                    (row + i, col + j)
                };
                let mut bits = 0;
                if r < m && c < n {
                    let slot = if cells {
                        if vector {
                            (r + c) % 128
                        } else {
                            r % 128 * 128 + c % 128
                        }
                    } else if axis == 0 {
                        r % 128
                    } else {
                        c % 128
                    };
                    let index = rd(indices + slot * 4);
                    if index < bound {
                        bits = if axis == 0 {
                            src.read(w, index, c)
                        } else {
                            src.read(w, r, index)
                        };
                    } else if scatter && index == u32::MAX {
                        bits = old.read(w, r, c);
                    } else {
                        bad = true;
                    }
                    bad |= (bits >> 52) & 2047 == 2047;
                }
                store_bits(w.dst() + i * 1024 + j * 8, bits);
            }
        }
        w.store(dst, block, bytes, off * 1024, bytes / strips);
        count += 1;
        job += w.workers;
    }
    if bad { u32::MAX } else { count }
}
