// All code in this module runs on BRISC. One inbox per tree depth
// avoids reusing a slot until every participating hart is stopped.
const ACC: u32 = 0x60000;
const INBOX: u32 = 0x80000;
const STRIDE: u32 = 0x12000;
const SIGNAL: u32 = 0x18000;
const FLAGS: u32 = 0xb080;
const _: () = assert!(128 * core::mem::size_of::<Accumulator>() <= STRIDE as usize);
const VIEW_INPUT: u32 = 0x100000;
const _: () = assert!(INBOX + 7 * STRIDE <= VIEW_INPUT);
const _: () = assert!(VIEW_INPUT + 2 * TILE <= 0x180000);

fn gather_block(src: &mut Source, w: Worker, row: u32, col: u32, rows: u32, cols: u32) {
    for i in 0..rows {
        let mut j = 0;
        while j < cols {
            let pos = src.position(row + i, col + j);
            let span = src.span(w, pos, src.col, cols - j);
            for k in 0..span.len {
                store_bits(
                    INPUT + i * 1024 + (j + k) * 8,
                    load_bits(span.ptr + k * span.pitch),
                );
            }
            j += span.len;
        }
    }
    fence();
}

pub struct SumBlock {
    pub rows: usize,
    pub cols: usize,
    pub dim: u32,
    pub row0: usize,
    pub col0: usize,
    transposed: bool,
    packed: bool,
}
impl SumBlock {
    #[inline(always)]
    pub fn bits(&self, i: usize, j: usize) -> u64 {
        assert!(i < self.rows && j < self.cols);
        let idx = if self.packed {
            i + j
        } else if self.transposed {
            j * 128 + i
        } else {
            i * 128 + j
        };
        unsafe { (INPUT as *const u64).add(idx).read() }
    }
    #[inline(always)]
    pub fn slot(&self, i: usize, j: usize) -> usize {
        match self.dim {
            0 => j,
            1 => i,
            _ => 0,
        }
    }
}
fn send(link: Link, stage: u32, len: u32, ok: bool) {
    let parent = xy(arg(23));
    link.copy(true, ACC, parent, INBOX + stage * STRIDE, len);
    wr(SIGNAL, if ok { 1 } else { 2 });
    link.copy(true, SIGNAL, parent, FLAGS + stage * 32, 32);
}
fn combine(stage: u32, sums: &mut [Accumulator]) -> bool {
    let flag = FLAGS + stage * 32;
    while rd(flag) == 0 {
        fence();
    }
    fence();
    let incoming = unsafe {
        core::slice::from_raw_parts((INBOX + stage * STRIDE) as *const Accumulator, sums.len())
    };
    for (a, b) in sums.iter_mut().zip(incoming) {
        a.merge(b);
    }
    rd(flag) == 1
}
pub fn run(tile: u32, hart: u32, rank: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    let (src, dst, m, n, layout, dim) = (arg(14), arg(15), arg(16), arg(17), arg(18), arg(19));
    let (groups, parts, workers, linear) = (arg(20), arg(21), arg(22), arg(24) != 0);
    let link = Link {
        me: xy(tile),
        noc: arg(25),
    };
    let mut view = (arg(27) != 0).then(|| Source::from_args(88, VIEW_INPUT));
    let reader = Worker {
        link,
        port: tile / 12 % 3 * 64,
        base: VIEW_INPUT,
        first: rank,
        workers,
    };
    let nr = m.div_ceil(128);
    let nc = n.div_ceil(128);
    let stripes = match dim {
        0 => nr,
        1 => nc,
        _ => nr * nc,
    };
    let part = rank % parts;
    let mut group = rank / parts;
    let mut processed = 0u32;
    let mut ok = true;
    while group < groups {
        let lanes = match dim {
            0 => n - 128 * group,
            1 => m - 128 * group,
            _ => 1,
        }
        .min(128) as usize;
        let len = lanes as u32 * core::mem::size_of::<Accumulator>() as u32;
        // The previous reduction is complete before this range is reused.
        let sums = unsafe {
            core::ptr::write_bytes(ACC as *mut u32, 0, len as usize / 4);
            core::slice::from_raw_parts_mut(ACC as *mut Accumulator, lanes)
        };
        let mut stripe = part;
        while stripe < stripes {
            let (r, c) = match dim {
                0 => (stripe, group),
                1 => (group, stripe),
                _ => (stripe / nc, stripe % nc),
            };
            let rows = (m - r * 128).min(128);
            let cols = (n - c * 128).min(128);
            if let Some(v) = &mut view {
                gather_block(v, reader, r * 128, c * 128, rows, cols);
            } else {
                let (b, index) = location(layout, m, n, r, c);
                let size = block_bytes(layout);
                link.copy(false, INPUT, bank(b), src + index * size, size);
            }
            let block = SumBlock {
                rows: rows as usize,
                cols: cols as usize,
                dim,
                row0: r as usize * 128,
                col0: c as usize * 128,
                transposed: view.is_none() && layout == 1,
                packed: view.is_none() && layout == 4,
            };
            ok &= local(&block, sums);
            processed += 1;
            stripe += parts;
        }
        // With parts>1 each group owns disjoint harts and each edge is
        // used exactly once. All contributors forward failure to the root.
        if linear {
            if part + 1 < parts {
                ok &= combine(0, sums);
            }
            if part != 0 {
                send(link, 0, len, ok);
            }
        } else {
            let mut level = 0;
            while 1 << level < parts {
                let step = 1 << level;
                if part & step != 0 {
                    send(link, level, len, ok);
                    break;
                }
                if part + step < parts {
                    ok &= combine(level, sums);
                }
                level += 1;
            }
        }
        if part == 0 && ok {
            unsafe {
                core::ptr::write_bytes(OUTPUT as *mut u32, 0, 1024 / 4);
            }
            for (i, acc) in sums.iter_mut().enumerate() {
                let bits = acc.finish();
                let j = i;
                wr(OUTPUT + 8 * j as u32, bits as u32);
                wr(OUTPUT + 8 * j as u32 + 4, (bits >> 32) as u32);
            }
            link.copy(
                true,
                OUTPUT,
                bank(group % 8),
                dst + (group / 8) * 1024,
                1024,
            );
        }
        group += workers / parts;
    }
    if ok { processed } else { u32::MAX }
}
