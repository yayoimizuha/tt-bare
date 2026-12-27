// A whole batch in one launch. BRISC streams one pair of 128-by-128
// panels at a time, NCRISC and TRISC0..2 each own 32 exact accumulators.
// The results of different workers occupy disjoint 1 KiB rows.
const BINS: u32 = 0xa0000;
const RESULT: u32 = 0xe0000;
const _: () = assert!(INPUT + 4 * TILE <= BINS);
const _: () = assert!(BINS + 128 * core::mem::size_of::<ExactDot>() as u32 <= RESULT);
const _: () = assert!(RESULT + TILE <= 0x180000);
fn notify(h: u32, s: u32) {
    fence();
    wr(0xb000 + 4 * (24 + h), s);
    fence();
}
fn await_hart(h: u32, s: u32) {
    while rd(0xb000 + 4 * (24 + h)) < s {
        fence();
    }
    fence();
}
fn wait_consumers(s: u32) {
    for t in 1..5 {
        await_hart(t, s);
    }
}
#[derive(Clone, Copy)]
struct Matrix {
    layout: u32,
    m: u32,
    n: u32,
    base: u32,
}
impl Matrix {
    fn fetch(self, link: Link, local: u32, port: u32, r: u32, c: u32, single: Option<u32>) {
        let (bank_id, index) = location(self.layout, self.m, self.n, r, c);
        let bytes = block_bytes(self.layout);
        let rows = (self.m - r * 128).min(128);
        let cols = (self.n - c * 128).min(128);
        let (offset, len) = match self.layout {
            4 => (0, bytes),
            1 => (0, (cols - 1) * 1024 + rows.div_ceil(8) * 64),
            _ => match single {
                Some(i) => (i * 1024, cols.div_ceil(8) * 64),
                None => (0, (rows - 1) * 1024 + cols.div_ceil(8) * 64),
            },
        };
        link.copy(
            false,
            local + offset,
            bank(bank_id) + port,
            self.base + index * bytes + offset,
            len,
        );
    }
    fn pitches(self) -> (u32, u32) {
        match self.layout {
            1 => (8, 1024),
            4 => (8, 8),
            _ => (1024, 8),
        }
    }
}

pub fn batch_dot(tile: u32, hart: u32, jobs: u32) -> u32 {
    let (mut job, workers, m, k, n) = (arg(14), arg(15), arg(16), arg(17), arg(18));
    let (left, right, net) = (arg(19), arg(20), arg(21));
    let link = Link {
        me: xy(tile),
        noc: net,
    };
    let port = tile / 12 % 3 * 64;
    let vertical = n == 1;
    let vector = m == 1 || vertical;
    let columns = n.div_ceil(128);
    let per_batch = if vertical {
        m.div_ceil(128)
    } else {
        m * columns
    };
    let panels = k.div_ceil(128);
    let mut count = 0u32;
    let mut bad = false;
    let mut padded = false;
    while job < jobs {
        let descriptor = 32 + 3 * (job / per_batch);
        let a = Matrix {
            layout: left,
            m,
            n: k,
            base: arg(descriptor),
        };
        let b = Matrix {
            layout: right,
            m: k,
            n,
            base: arg(descriptor + 1),
        };
        let dst = arg(descriptor + 2);
        let task = job % per_batch;
        let (row, col) = if vertical {
            (task * 128, 0)
        } else {
            (task / columns, task % columns * 128)
        };
        let len = if vertical { m - row } else { n - col }.min(128);
        let (ar, ak) = a.pitches();
        let (bk, bc) = b.pitches();
        for p in 0..panels {
            let seq = count * panels + p + 1;
            let lhs = INPUT + p % 2 * 2 * TILE;
            let rhs = lhs + TILE;
            if hart == 0 {
                if p >= 2 {
                    wait_consumers(seq - 2);
                }
                a.fetch(
                    link,
                    lhs,
                    port,
                    row / 128,
                    p,
                    (!vertical).then_some(row % 128),
                );
                b.fetch(link, rhs, port, p, col / 128, None);
                notify(0, seq);
            } else {
                if !vector && row + 1 == m && !padded {
                    // Consumers initialize disjoint pieces of the last block's
                    // tail while BRISC fetches operands. All jobs have the same
                    // edge height so each worker needs this initialization once.
                    let part = (127 - row % 128) * 256;
                    if part != 0 {
                        let begin = RESULT + 1024 + (hart - 1) * part;
                        unsafe {
                            core::ptr::write_bytes(begin as *mut u32, 0, (part / 4) as usize);
                        }
                        fence();
                        let _ = rd(begin + part - 4);
                    }
                    padded = true;
                }
                await_hart(0, seq);
                let depth = (k - p * 128).min(128);
                let mut j = hart - 1;
                while j < 128 {
                    let out = RESULT + j * 8;
                    if j < len {
                        let ptr = unsafe { (BINS as *mut ExactDot).add(j as usize) };
                        if p == 0 {
                            unsafe { core::ptr::write_bytes(ptr, 0, 1) };
                        }
                        let acc = unsafe { &mut *ptr };
                        let aa = lhs + (if vertical { j } else { row % 128 }) * ar;
                        let bb = rhs + (if vertical { 0 } else { j }) * bc;
                        for t in 0..depth {
                            bad |= !acc.product(load_bits(aa + t * ak), load_bits(bb + t * bk));
                        }
                        if p + 1 == panels {
                            store_bits(out, acc.finish_in_place());
                        }
                    } else if p + 1 == panels {
                        store_bits(out, 0);
                    }
                    j += 4;
                }
                fence();
                if p + 1 == panels {
                    let _ = rd(RESULT + (hart - 1) * 8 + 4);
                }
                notify(hart, seq);
            }
        }
        if hart == 0 {
            wait_consumers((count + 1) * panels);
            let block = row / 128 * columns + col / 128;
            let offset = if vector { 0 } else { row % 128 * 1024 };
            let bytes = if vector { 1024 } else { TILE };
            let size = if !vector && row + 1 == m {
                bytes - offset
            } else {
                1024
            };
            link.copy(
                true,
                RESULT,
                bank(block % 8) + port,
                dst + block / 8 * bytes + offset,
                size,
            );
        }
        count += 1;
        job += workers;
    }
    if bad { u32::MAX } else { count }
}
