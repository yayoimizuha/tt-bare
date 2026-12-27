// Packed pages have 1024 logical positions and optional BFP exponent
// bytes first. All page sizes are multiples of 64 bytes on GDDR6.
#[derive(Clone, Copy)]
struct Packed {
    dtype: DType,
    order: Order,
    placement: Placement,
    rounding: BfpRounding,
    pages: u32,
    base: u32,
    m: u32,
    n: u32,
}
impl Packed {
    fn descriptor(i: u32) -> Self {
        let first = arg(i + 4) as u8;
        Self {
            dtype: DType::ALL[arg(i + 1) as usize],
            order: match arg(i + 2) {
                0 => Order::RowMajor,
                1 => Order::ColumnMajor,
                _ => Order::Tile32,
            },
            placement: match arg(i + 3) {
                0 => Placement::Interleaved { first },
                1 => Placement::Sharded {
                    first,
                    banks: arg(i + 5) as u8,
                },
                _ => Placement::Replicated,
            },
            rounding: if arg(i + 6) == 0 {
                BfpRounding::NearestEven
            } else {
                BfpRounding::Packer
            },
            pages: arg(i + 7),
            base: arg(i),
            m: arg(19),
            n: arg(20),
        }
    }
    fn transfer(&self, w: Worker, write: bool, local: u32, page: u32, copy: u32) {
        let (b, slot) = self.placement.address(page, self.pages, copy);
        let size = self.dtype.page_bytes();
        w.link.copy(
            write,
            local,
            bank(b) + w.port,
            self.base + slot * size,
            size,
        );
    }
}
// Each grouped job consumes an integral number of complete pages.
// Fast paths are selected only for identity views with checked dimensions.
fn stage_row(src: &Source, w: Worker, local: u32, page: u32) {
    // Pull only the eight physical 1024-byte rows needed for this page.
    for chunk in 0..8 {
        let linear = page * 1024 + chunk * 128;
        let row = linear / src.n;
        let col = linear % src.n;
        let (b, slot) = location(src.layout, src.m, src.n, row / 128, col / 128);
        w.link.copy(
            false,
            local + chunk * 1024,
            bank(b) + w.port,
            src.base + slot * TILE + row % 128 * 1024,
            1024,
        );
    }
}
fn stage_columns(src: &mut Source, w: Worker, local: u32, job: u32, group: u32) -> (u32, u32) {
    // Up to 32 complete pages share the same eight input blocks.
    let depth = src.m / 1024;
    let col = job / depth * group;
    let slab = job % depth;
    for chunk in 0..8 {
        let block = src.fetch(w, slab * 8 + chunk, col / 128);
        for row in 0..128 {
            let ptr = block + row * 1024 + col % 128 * 8;
            let dst = local + chunk * 1024 + row * 8;
            for c in 0..group {
                store_bits(dst + c * 8192, load_bits(ptr + c * 8));
            }
        }
    }
    (col * depth + slab, depth)
}
fn pack(w: Worker, p: Packed, jobs: u32) -> u32 {
    let mut input = Source::new(w, 0);
    let dtype = p.dtype;
    let width = dtype.bits();
    let data = w.dst() + dtype.header_bytes();
    let path = arg(18);
    let group = arg(39);
    let mut job = w.first;
    let mut count = 0;
    let mut bad = false;
    let temp = w.base + 2 * TILE;
    while job < jobs {
        let (first, pitch) = match path {
            1 => {
                stage_row(&input, w, temp, job);
                (job, 1)
            }
            2 => stage_columns(&mut input, w, temp, job, group),
            // Each worker gets a consecutive run, with lengths differing
            // by at most one. A run can span partial source blocks.
            3 => (
                w.first * (jobs / w.workers) + w.first.min(jobs % w.workers) + job / w.workers,
                1,
            ),
            _ => (job * group, 1),
        };
        for part in 0..group {
            let order = first + pitch * part;
            let mut page = order;
            let mut block = 0;
            let (ar, ac) = if input.layout == 1 {
                (8, 1024)
            } else {
                (1024, 8)
            };
            if path == 3 {
                // Visit the sixteen 32x32 pages belonging to a 128x128
                // input block together, preserving page order in GDDR6.
                let blocks = p.n / 128;
                let r = order / 16 / blocks;
                let c = order / 16 % blocks;
                let i = order % 16 / 4;
                let j = order % 4;
                block = input.fetch(w, r, c) + 32 * (i * ar + j * ac);
                page = (4 * r + i) * (p.n / 32) + 4 * c + j;
            }
            let mut exps = 0;
            for g in 0..64 {
                let mut values = [0u64; 16];
                if path != 0 {
                    let (ptr, step) = if path == 3 {
                        let r = (g / 32) * 16 + g % 16;
                        let c = (g / 16 % 2) * 16;
                        (block + r * ar + c * ac, ac)
                    } else {
                        (temp + part * 8192 + g * 128, 8)
                    };
                    for t in 0..16 {
                        let x = load_bits(ptr + t * step);
                        bad |= (x >> 52) & 2047 == 2047;
                        values[t as usize] = x;
                    }
                } else {
                    let mut j = 0;
                    while j < 16 {
                        let (r, c) = p.order.coordinates(p.m, p.n, page, g * 16 + j);
                        if r >= p.m || c >= p.n {
                            break;
                        }
                        let (step, bound) = if p.order == Order::ColumnMajor {
                            (input.row, p.m - r)
                        } else {
                            (input.col, p.n - c)
                        };
                        let span = input.span(w, input.position(r, c), step, (16 - j).min(bound));
                        for t in 0..span.len {
                            let x = load_bits(span.ptr + t * span.pitch);
                            bad |= (x >> 52) & 2047 == 2047;
                            values[(j + t) as usize] = x;
                        }
                        j += span.len;
                    }
                }
                let start = data + g * 2 * width;
                if dtype == DType::F64 {
                    for (i, &x) in values.iter().enumerate() {
                        store_bits(start + i as u32 * 8, x);
                    }
                    continue;
                }
                let block = if dtype.block_float() {
                    let block = dtype.encode_block_bits(&values, p.rounding);
                    exps |= (block.exponent as u32) << ((g % 4) * 8);
                    if g % 4 == 3 {
                        wr(w.dst() + g - 3, exps);
                        exps = 0;
                    }
                    Some(block)
                } else {
                    None
                };
                let mut word = 0;
                for (i, &v) in values.iter().enumerate() {
                    let bits = match &block {
                        Some(b) => b.values[i] as u32,
                        None => dtype.encode_finite(v) as u32,
                    };
                    let bit = i as u32 * width;
                    word |= bits << (bit % 32);
                    if (bit + width) % 32 == 0 {
                        wr(start + bit / 32 * 4, word);
                        word = 0;
                    }
                }
            }
            for b in 0..p.placement.copies() {
                p.transfer(w, true, w.dst(), page, b);
            }
        }
        job += w.workers;
        count += 1;
    }
    if bad { u32::MAX } else { count }
}

struct Pages {
    tags: [u32; 16],
    layout: Packed,
    worker: Worker,
}
impl Pages {
    fn page(&mut self, page: u32) -> u32 {
        let p = self.layout;
        let slot = page % 16;
        let local = self.worker.base + slot * 8192;
        let tag = &mut self.tags[slot as usize];
        if *tag != page {
            p.transfer(
                self.worker,
                false,
                local,
                page,
                self.worker.first % p.placement.copies(),
            );
            *tag = page;
        }
        local
    }
    #[inline(always)]
    fn read(dtype: DType, local: u32, i: u32) -> Option<u64> {
        if dtype == DType::F64 {
            let bits = load_bits(local + i * 8);
            return (bits >> 52 & 2047 != 2047).then_some(bits);
        }
        let width = dtype.bits();
        let bit = i * width;
        let src = local + dtype.header_bytes() + bit / 32 * 4;
        let value = (rd(src) >> (bit % 32)) & (u32::MAX >> (32 - width));
        if dtype.block_float() {
            let exponent = rd(local + i / 64 * 4) >> (i / 16 % 4 * 8);
            dtype
                .decode_block_value(exponent as u8, value as u8)
                .map(f64::to_bits)
        } else {
            dtype.decode(value as u64).map(f64::to_bits)
        }
    }
}
fn unpack(w: Worker, p: Packed, jobs: u32) -> u32 {
    let mut src = Pages {
        tags: [u32::MAX; 16],
        layout: p,
        worker: w,
    };
    let (m, n, dst, strips) = (p.m, p.n, arg(21), arg(18));
    let vector = m == 1 || n == 1;
    let bytes = if vector { 1024 } else { TILE };
    let rows = if vector { 1 } else { 128 / strips };
    let blocks = jobs / strips;
    let cols = n.div_ceil(128);
    let mut job = w.first;
    let mut count = 0;
    let mut bad = false;
    while job < jobs {
        let block = job % blocks;
        let off = job / blocks * rows;
        let start = block / cols * 128 + off;
        let col = block % cols * 128;
        let vertical = n == 1 || (!vector && p.order == Order::ColumnMajor);
        let (lines, extent) = if vertical && !vector {
            (128, rows)
        } else {
            (rows, 128)
        };
        for line in 0..lines {
            let (r, c) = if vertical {
                (start, col + line)
            } else {
                (start + line, col)
            };
            let (d, pitch) = if vertical && !vector {
                (w.dst() + line * 8, 1024)
            } else {
                (w.dst() + line * 1024, 8)
            };
            let valid = if c >= n || r >= m {
                0
            } else if vertical {
                extent.min(m - r)
            } else {
                extent.min(n - c)
            };
            let mut j = 0;
            while j < valid {
                let (y, x) = if vertical { (r + j, c) } else { (r, c + j) };
                let (page, index) = p.order.location(m, n, y, x);
                let local = src.page(page);
                let (stride, take) = match p.order {
                    Order::Tile32 if vertical => (16, 16 - y % 16),
                    Order::Tile32 => (1, 16 - x % 16),
                    _ => (1, 1024 - index),
                };
                let len = (valid - j).min(take);
                for k in 0..len {
                    let bits = match Pages::read(p.dtype, local, index + k * stride) {
                        Some(x) => x,
                        None => {
                            bad = true;
                            0
                        }
                    };
                    store_bits(d + (j + k) * pitch, bits);
                }
                j += len;
            }
            for j in valid..extent {
                store_bits(d + j * pitch, 0);
            }
        }
        w.store(dst, block, bytes, off * 1024, bytes / strips);
        job += w.workers;
        count += 1;
    }
    if bad { u32::MAX } else { count }
}
pub fn cast(tile: u32, hart: u32, jobs: u32) -> u32 {
    let Some(w) = Worker::new(tile, hart) else {
        return 0;
    };
    let p = Packed::descriptor(31);
    if arg(22) == 3 {
        let target = Packed::descriptor(40);
        let mut page = w.first;
        let mut count = 0;
        while page < jobs {
            p.transfer(w, false, w.dst(), page, w.first % p.placement.copies());
            for dest in 0..target.placement.copies() {
                target.transfer(w, true, w.dst(), page, dest);
            }
            page += w.workers;
            count += 1;
        }
        return count;
    }
    if arg(22) == 1 {
        pack(w, p, jobs)
    } else {
        unpack(w, p, jobs)
    }
}
