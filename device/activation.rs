fn apply(op: u32, a: u64, _b: u64) -> u64 {
    let x = f64::from_bits(a);
    if !x.is_finite() {
        return f64::NAN.to_bits();
    }
    match op {
        v if v == Unary::Exp as u32 => math::exp(x),
        v if v == Unary::Log as u32 => math::log(x),
        v if v == Unary::Sqrt as u32 => math::sqrt(x),
        v if v == Unary::Gelu as u32 => math::gelu(x),
        _ => f64::NAN,
    }
    .to_bits()
}
pub fn activation(tile: u32, hart: u32, jobs: u32) -> u32 {
    let w = Worker::new(tile, 0).unwrap();
    let mut team = Team::new(hart);
    let (strips, m, n, dst, op) = (arg(18), arg(19), arg(20), arg(21), arg(22));
    let mut src = Source::new(w, 0);
    let mut job = w.first;
    let mut done = 0;
    let mut ok = true;
    let vector = m == 1 || n == 1;
    let bytes = if vector { 1024 } else { TILE };
    let blocks = jobs / strips;
    let rows = if vector { 1 } else { 128 / strips };
    let direct = src.direct(m, n);
    let cols = n.div_ceil(128);
    let pitch = if n == 1 { src.row } else { src.col };
    let local = w.dst();
    while job < jobs {
        let b = job % blocks;
        let off = job / blocks * rows;
        let row = b / cols * 128 + off;
        let col = b % cols * 128;
        let height = rows.min(m.saturating_sub(row));
        let width = 128.min(if n == 1 { m - row } else { n - col });
        if hart == 0 {
            if direct && height != 0 {
                src.rows(w, row, col, height, local);
            } else {
                for i in 0..height {
                    let mut c = 0;
                    while c < width {
                        let pos = if n == 1 {
                            src.position(row + c, 0)
                        } else {
                            src.position(row + i, col + c)
                        };
                        let span = src.span(w, pos, pitch, width - c);
                        for j in 0..span.len {
                            store_bits(
                                local + i * 1024 + (j + c) * 8,
                                load_bits(span.ptr + j * span.pitch),
                            );
                        }
                        c += span.len;
                    }
                }
            }
        }
        team.sync();
        // Split within a row as well, so a one-dimensional vector can
        // use all five harts. Do not apply exp or log to padding.
        let total = rows * 128;
        let lo = hart * total / 5;
        let hi = (hart + 1) * total / 5;
        for j in lo..hi {
            let ptr = local + j * 8;
            let value = if j / 128 < height && j % 128 < width {
                let value = apply(op, load_bits(ptr), 0);
                ok &= (value >> 52) & 2047 != 2047;
                value
            } else {
                0
            };
            store_bits(ptr, value);
        }
        team.sync();
        if hart == 0 {
            w.store(dst, b, bytes, off * 1024, bytes / strips);
        }
        done += 1;
        job += w.workers;
    }
    if ok { done } else { u32::MAX }
}
