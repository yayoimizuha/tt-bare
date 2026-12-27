fn nonfinite(x: u64) -> u32 {
    u32::from((x >> 52) as u32 & 2047 == 2047)
}
pub fn pointwise(tile: u32, hart: u32, jobs: u32) -> u32 {
    let Some(w) = Worker::new(tile, hart) else {
        return 0;
    };
    let (strips, m, n, dst, op) = (arg(18), arg(19), arg(20), arg(21), arg(22));
    let mut a = Source::new(w, 0);
    let mut b = Source::new(w, 1);
    let mut job = w.first;
    let mut count = 0;
    let vector = m == 1 || n == 1;
    let bytes = if vector { 1024 } else { TILE };
    let mut bad = 0u32;
    while job < jobs {
        let blocks = jobs / strips;
        let block = job % blocks;
        let rows = if vector { 1 } else { 128 / strips };
        let off = job / blocks * rows;
        let cols = n.div_ceil(128);
        let row = block / cols * 128 + off;
        let col = block % cols * 128;
        let vertical = n == 1;
        let (da, db) = if vertical {
            (a.row, b.row)
        } else {
            (a.col, b.col)
        };
        for i in 0..rows {
            let r = row + i;
            let d = w.dst() + i * 1024;
            let width = if vertical {
                m - r
            } else if r < m {
                n - col
            } else {
                0
            }
            .min(128);
            let mut c = 0;
            while c < width {
                let (y, x) = if vertical { (r + c, 0) } else { (r, col + c) };
                let left = a.span(w, a.position(y, x), da, width - c);
                let right = b.span(w, b.position(y, x), db, left.len);
                for j in 0..right.len {
                    let p = load_bits(left.ptr + left.pitch * j);
                    let q = load_bits(right.ptr + right.pitch * j);
                    let value = apply(op, p, q);
                    bad |= nonfinite(p) | nonfinite(q) | nonfinite(value);
                    store_bits(d + (c + j) * 8, value);
                }
                c += right.len;
            }
            for j in width..128 {
                store_bits(d + j * 8, 0);
            }
        }
        w.store(dst, block, bytes, off * 1024, bytes / strips);
        count += 1;
        job += w.workers;
    }
    if bad != 0 { u32::MAX } else { count }
}
