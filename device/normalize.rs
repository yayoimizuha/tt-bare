// Input cache in worker blocks 0..2, feature scratch in 2..4 and
// one transposed or contiguous output page in block 4. With a single
// DMA owner the five blocks of the idle second worker hold scratch.
// Statistics and
// affine vectors have their own area, outside both workers' DMA buffers.
const STATS: u32 = ARENA + 2 * WORKER_BYTES;
const STATS_STRIDE: u32 = 0x8000;
const AFFINE: u32 = 0x4000;
const _: () = assert!(128 * core::mem::size_of::<Stats>() <= AFFINE as usize);
const _: () = assert!(AFFINE + 2048 <= STATS_STRIDE && STATS + 2 * STATS_STRIDE <= 0x180000);

#[derive(Clone, Copy)]
struct Strip {
    w: Worker,
    // First logical row for axis 1, first column for axis 0.
    start: u32,
    groups: u32,
    width: u32,
    axis: u32,
    count: u32,
    span: u32,
    cache: bool,
    dst: u32,
    param: u32,
    cooperative: bool,
}
impl Strip {
    fn compact(self, block: u32) -> u32 {
        let base = if self.cooperative {
            ARENA + WORKER_BYTES
        } else {
            self.w.base + 2 * TILE
        };
        base + if self.cache {
            block * self.span * 1024
        } else {
            0
        }
    }
    fn gather(self, src: &mut Source, block: u32) -> bool {
        let w = self.w;
        if self.cooperative && self.axis == 1 && src.direct(self.groups, self.width) {
            src.rows(w, self.start, block * 128, self.count, self.compact(block));
            return true;
        }
        let mut ok = true;
        let len = 128.min(self.width - block * 128);
        let step = if self.axis == 1 { src.col } else { src.row };
        for g in 0..self.count {
            let dest = self.compact(block) + g * 1024;
            let mut i = 0;
            while i < len {
                let at = if self.axis == 1 {
                    src.position(self.start + g, block * 128 + i)
                } else {
                    src.position(block * 128 + i, self.start + g)
                };
                let s = src.span(w, at, step, len - i);
                for j in 0..s.len {
                    let a = load_bits(s.ptr + j * s.pitch);
                    if (a >> 52) & 2047 == 2047 {
                        ok = false;
                        store_bits(dest + (i + j) * 8, 0);
                    } else {
                        store_bits(dest + (i + j) * 8, a);
                    }
                }
                i += s.len;
            }
        }
        ok
    }
    fn fetch_parameter(self, base: u32, block: u32, offset: u32) {
        if base != 0 {
            self.w.link.copy(
                false,
                self.param + offset,
                bank(block % 8) + self.w.port,
                base + block / 8 * 1024,
                1024,
            );
        }
    }
    fn output(self, block: u32, stats: &[Stats], op: u32) -> bool {
        let w = self.w;
        let gamma = arg(34);
        let beta = arg(35);
        self.fetch_parameter(gamma, block, 0);
        self.fetch_parameter(beta, block, 1024);
        let vector = self.width == 1 || self.groups == 1;
        let column = self.axis == 0 && !vector;
        let len = 128.min(self.width - block * 128);
        let local = w.dst();
        let mut ok = true;
        // The final job also clears the unused rows or columns of a tile.
        let padded = if self.start + self.count == self.groups {
            128 - self.start % 128
        } else {
            self.count
        };
        if self.cooperative
            && !vector
            && !column
            && len == 128
            && self.count == padded
            && gamma == 0
            && beta == 0
        {
            let i = self.start / 128 * self.width.div_ceil(128) + block;
            w.link.copy(
                true,
                self.compact(block),
                bank(i % 8) + w.port,
                self.dst + i / 8 * TILE + self.start % 128 * 1024,
                padded * 1024,
            );
            return true;
        }
        let rows = if self.groups == 1 { 1 } else { padded };
        let cols = if self.width == 1 && self.groups > 1 {
            1
        } else {
            128
        };
        for g in 0..rows {
            let row = self.compact(block) + g * 1024;
            for j in 0..cols {
                let idx = if column { j * padded + g } else { g * cols + j };
                let mut v = 0.;
                if g < self.count && j < len {
                    let raw = f64::from_bits(load_bits(row + j * 8));
                    v = if self.cooperative {
                        raw
                    } else {
                        let stat = &stats[g as usize];
                        let y = if self.cache {
                            raw
                        } else {
                            stat.numerator(op, raw)
                        };
                        y * stat.inv
                    };
                    if gamma != 0 {
                        v *= f64::from_bits(load_bits(self.param + j * 8));
                    }
                    if beta != 0 {
                        v += f64::from_bits(load_bits(self.param + 1024 + j * 8));
                    }
                    ok &= v.is_finite();
                }
                store_bits(local + idx * 8, v.to_bits());
            }
        }
        let group = self.start / 128;
        if vector {
            w.store(self.dst, block + group, 1024, 0, 1024);
        } else if !column {
            let i = group * self.width.div_ceil(128) + block;
            w.store(self.dst, i, TILE, self.start % 128 * 1024, padded * 1024);
        } else {
            let i = block * self.groups.div_ceil(128) + group;
            if padded == 128 {
                w.store(self.dst, i, TILE, 0, TILE);
            } else {
                for j in 0..128 {
                    w.link.copy(
                        true,
                        local + j * padded * 8,
                        bank(i % 8) + w.port,
                        self.dst + i / 8 * TILE + j * 1024 + self.start % 128 * 8,
                        padded * 8,
                    );
                }
            }
        }
        ok
    }
    fn run(
        self,
        src: &mut Source,
        stats: &mut [Stats],
        team: &mut Team,
        first: u32,
        op: u32,
        eps: f64,
        root: f64,
    ) -> bool {
        let blocks = self.width.div_ceil(128);
        let mut ok = true;
        if self.cooperative {
            if team.hart == 0 {
                for block in 0..blocks {
                    ok &= self.gather(src, block);
                }
            }
            team.sync();
        }
        for stage in 0..4 {
            if stage == 1 && op != 1 {
                continue;
            }
            for b in 0..blocks {
                if !self.cooperative && (stage == 0 || !self.cache) {
                    ok &= self.gather(src, b);
                }
                if stage == 3 && !self.cooperative {
                    ok &= self.output(b, stats, op);
                    continue;
                }
                let len = 128.min(self.width - b * 128);
                for (g, stat) in stats.iter_mut().enumerate() {
                    let row = self.compact(b) + (first + g as u32) * 1024;
                    for j in 0..len {
                        let addr = row + j * 8;
                        let x = f64::from_bits(load_bits(addr));
                        match stage {
                            0 => {
                                if x.is_finite() {
                                    stat.observe(x)
                                } else {
                                    ok = false;
                                    store_bits(addr, 0);
                                    stat.observe(0.);
                                }
                            }
                            1 => stat.add_mean(x),
                            3 => {
                                let value = x * stat.inv;
                                ok &= value.is_finite();
                                store_bits(addr, value.to_bits());
                            }
                            _ => {
                                let y = stat.add_square(op, x);
                                if self.cache {
                                    store_bits(addr, y.to_bits());
                                }
                            }
                        }
                    }
                }
            }
            for stat in stats.iter_mut() {
                match stage {
                    0 => stat.prepare(op, root),
                    1 => stat.finish_mean(self.width as f64),
                    2 => ok &= stat.finish(op, self.width as f64, eps),
                    _ => {}
                }
            }
        }
        if self.cooperative {
            team.sync();
            if team.hart == 0 {
                for b in 0..blocks {
                    ok &= self.output(b, &[], op);
                }
            }
        }
        ok
    }
}
pub fn normalize(tile: u32, hart: u32, jobs: u32) -> u32 {
    let cooperative = arg(36) == 5;
    let mut team = Team::new(hart);
    let worker = if cooperative { 0 } else { hart };
    let Some(w) = Worker::new(tile, worker) else {
        return 0;
    };
    let span = arg(18);
    let groups = arg(19);
    let width = arg(20);
    let op = arg(22);
    let eps = f64::from_bits(u64::from(arg(32)) | u64::from(arg(33)) << 32);
    let root = math::sqrt(eps);
    let scratch = STATS + worker * STATS_STRIDE;
    let mut src = Source::new(w, 0);
    let mut ok = true;
    let strips = arg(37);
    let unit = arg(38);
    let units = 128 / unit;
    let mut job = w.first;
    let mut done = 0;
    while job < jobs {
        let strip_id = job % strips;
        let begin = strip_id * units / strips;
        let end = (strip_id + 1) * units / strips;
        let start = job / strips * 128 + begin * unit;
        let count = ((end - begin) * unit).min(groups - start);
        let strip = Strip {
            w,
            start,
            groups,
            width,
            axis: arg(31),
            count,
            span,
            cache: cooperative || span * width.div_ceil(128) <= 256,
            dst: arg(21),
            param: scratch + AFFINE,
            cooperative,
        };
        // Each hart owns disjoint groups even while sharing the transfer strip.
        let first = if cooperative { hart * count / 5 } else { 0 };
        let size = if cooperative {
            (hart + 1) * count / 5 - first
        } else {
            count
        };
        let scratch = scratch + first * core::mem::size_of::<Stats>() as u32;
        let stats = unsafe {
            let ptr = scratch as *mut Stats;
            for j in 0..size as usize {
                ptr.add(j).write(Stats::EMPTY);
            }
            core::slice::from_raw_parts_mut(ptr, size as usize)
        };
        ok &= strip.run(&mut src, stats, &mut team, first, op, eps, root);
        job += w.workers;
        done += 1;
    }
    if ok { done } else { u32::MAX }
}
