// Shared by the resident image and the host arithmetic tests.
mod math {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/device/math.rs"));
}
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/device/statistics.rs"));

pub const TOP: u32 = 0;
pub const MEAN: u32 = 1;
pub const VAR: u32 = 2;
pub const RMS: u32 = 3;
pub const ROTATE: u32 = 4;
pub const SILU: u32 = 5;
pub const GATE: u32 = 6;
pub const CLAMP: u32 = 7;
pub const RECIP: u32 = 8;

#[derive(Clone, Copy)]
struct Ranking {
    values: [f64; 8],
    indices: [u32; 8],
}
impl Ranking {
    const EMPTY: Self = Self {
        values: [f64::NEG_INFINITY; 8],
        indices: [0; 8],
    };
    // Columns arrive in increasing order. Strict comparisons preserve ties,
    // including opposite signs of zero. Rejected candidates cost one compare.
    fn insert(&mut self, k: usize, col: u32, x: f64) {
        let mut i = k - 1;
        if x <= self.values[i] {
            return;
        }
        while i > 0 && x > self.values[i - 1] {
            self.values[i] = self.values[i - 1];
            self.indices[i] = self.indices[i - 1];
            i -= 1;
        }
        self.values[i] = x;
        self.indices[i] = col;
    }
}
fn element(op: u32, x: f64, y: f64, lo: f64, hi: f64) -> f64 {
    match op {
        RECIP => 1. / x,
        CLAMP => x.clamp(lo, hi),
        _ => {
            let t = math::exp(-x.abs());
            let s = if x < -700. {
                // Keep the product representable past exp's underflow point.
                let half = math::exp(x * 0.5);
                (x * half) * half
            } else if x < 0. {
                (x * t) / (1. + t)
            } else {
                x / (1. + t)
            };
            if op == GATE { s * y } else { s }
        }
    }
}
fn rotate(x: f64, y: f64, c: f64, s: f64) -> [f64; 2] {
    [x * c - y * s, x * s + y * c]
}
fn statistic(a: &Stats, n: f64, op: u32) -> f64 {
    if op == MEAN {
        ((a.pivot + a.mean) + a.residual) / a.scale
    } else {
        (((a.hi + a.lo) / n) / a.scale) / a.scale
    }
}

#[cfg(target_arch = "riscv32")]
mod image {
    use super::*;
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/device/blocks.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/device/block_io.rs"));
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/device/pointwise_io.rs"
    ));

    fn read(w: Worker, a: &mut Source, r: u32, c: u32) -> f64 {
        let p = a.position(r, c);
        f64::from_bits(load_bits(a.span(w, p, 0, 1).ptr))
    }
    fn put(w: Worker, i: u32, x: f64) -> bool {
        store_bits(w.dst() + 8 * i, x.to_bits());
        x.is_finite()
    }
    fn clear(w: Worker, bytes: u32) {
        for i in 0..bytes / 8 {
            store_bits(w.dst() + 8 * i, 0)
        }
    }
    pub(crate) fn run<const OP: u32>(tile: u32, hart: u32, jobs: u32) -> u32 {
        // Split NoCs, BRISC alone owns all DMA and the two worker regions.
        if hart != 0 {
            return 0;
        }
        let w = Worker::new(tile, 0).unwrap();
        let (m, n, dst, op) = (arg(19), arg(20), arg(21), OP);
        let k = arg(18);
        let axis = arg(47);
        let lo = f64::from_bits(load_bits(0xb000 + 48 * 4));
        let hi = f64::from_bits(load_bits(0xb000 + 50 * 4));
        let mut a = Source::new(w, 0);
        let mut b = Source::new(w, 1);
        let mut sin = Source::from_args(39, ARENA + 5 * TILE);
        let mut done = 0;
        let mut job = w.first;
        let cols = n.div_ceil(128);
        let bytes = if m == 1 || n == 1 { 1024 } else { TILE };
        while job < jobs {
            // A row block for reductions, one output block for independent maps.
            let row = if op >= ROTATE {
                job / cols * 128
            } else if axis == 1 {
                job * 128
            } else {
                0
            };
            let col = if op >= ROTATE {
                job % cols * 128
            } else if axis == 0 {
                job * 128
            } else {
                0
            };
            let end_r = if axis == 1 || op >= ROTATE {
                (row + 128).min(m)
            } else {
                m
            };
            let end_c = if axis == 0 || op >= ROTATE {
                (col + 128).min(n)
            } else {
                n
            };
            let count = match axis {
                0 => m as f64,
                1 => n as f64,
                _ => m as f64 * n as f64,
            };
            // The first seven blocks hold three two-page caches and one output.
            // Scratch is initialized before any typed reads.
            let stats = (ARENA + 7 * TILE) as *mut Stats;
            let ranks = (ARENA + 8 * TILE) as *mut Ranking;
            for i in 0..128 {
                unsafe {
                    stats.add(i).write(Stats::EMPTY);
                    ranks.add(i).write(Ranking::EMPTY);
                }
            }
            let passes = match op {
                MEAN => 2,
                VAR | RMS => 3,
                _ => 1,
            };
            for pass in 0..passes {
                for rb in (row..end_r).step_by(128) {
                    for cb in (col..end_c).step_by(128) {
                        let output = op >= ROTATE || op == RMS && pass == 2;
                        if output {
                            clear(w, bytes)
                        }
                        for r in rb..(rb + 128).min(end_r) {
                            let mut c = cb;
                            while c < (cb + 128).min(end_c) {
                                let g = match axis {
                                    0 => c - col,
                                    1 => r - row,
                                    _ => 0,
                                } as usize;
                                let i = if n == 1 {
                                    r - rb
                                } else {
                                    (r - rb) * 128 + c - cb
                                };
                                if op == TOP {
                                    let span = a.span(
                                        w,
                                        a.position(r, c),
                                        a.col,
                                        (cb + 128).min(end_c) - c,
                                    );
                                    let best = unsafe { &mut *ranks.add(g) };
                                    for j in 0..span.len {
                                        let x =
                                            f64::from_bits(load_bits(span.ptr + j * span.pitch));
                                        if !x.is_finite() {
                                            return u32::MAX;
                                        }
                                        best.insert(k as usize, c + j, x);
                                    }
                                    c += span.len;
                                    continue;
                                }
                                let x = read(w, &mut a, r, c);
                                if !x.is_finite() {
                                    return u32::MAX;
                                }
                                if op == ROTATE {
                                    let y = read(w, &mut a, r, c + 1);
                                    let [u, v] = rotate(
                                        x,
                                        y,
                                        read(w, &mut b, r, c / 2),
                                        read(w, &mut sin, r, c / 2),
                                    );
                                    if !put(w, i, u) || !put(w, i + 1, v) {
                                        return u32::MAX;
                                    }
                                    c += 1;
                                } else if op >= SILU {
                                    let y = if op == GATE {
                                        read(w, &mut b, r, c)
                                    } else {
                                        0.
                                    };
                                    if !put(w, i, element(op, x, y, lo, hi)) {
                                        return u32::MAX;
                                    }
                                } else {
                                    let s = unsafe { &mut *stats.add(g) };
                                    let v = if op == RMS {
                                        x + read(w, &mut b, r, c)
                                    } else {
                                        x
                                    };
                                    if !v.is_finite() {
                                        return u32::MAX;
                                    }
                                    match pass {
                                        0 => s.observe(v),
                                        1 if op == RMS => {
                                            s.add_square(2, v);
                                        }
                                        1 => s.add_mean(v),
                                        _ if op == RMS => {
                                            if !put(w, i, s.numerator(2, v) * s.inv) {
                                                return u32::MAX;
                                            }
                                        }
                                        _ => {
                                            s.add_square(1, v);
                                        }
                                    }
                                }
                                c += 1;
                            }
                        }
                        if output {
                            w.store(dst, rb / 128 * cols + cb / 128, bytes, 0, bytes)
                        }
                    }
                }
                if op == TOP {
                    let size = if k == 1 || m == 1 { 1024 } else { TILE };
                    for side in 0..2 {
                        clear(w, size);
                        for r in 0..end_r - row {
                            let best = unsafe { &*ranks.add(r as usize) };
                            for j in 0..k {
                                let v = if side == 0 {
                                    best.values[j as usize]
                                } else {
                                    best.indices[j as usize] as f64
                                };
                                put(w, if k == 1 { r } else { 128 * r + j }, v);
                            }
                        }
                        w.store(if side == 0 { dst } else { arg(52) }, job, size, 0, size);
                    }
                } else if op <= RMS {
                    if pass + 1 == passes && op != RMS {
                        clear(w, 1024)
                    }
                    for g in 0..match axis {
                        0 => end_c - col,
                        1 => end_r - row,
                        _ => 1,
                    } {
                        let s = unsafe { &mut *stats.add(g as usize) };
                        match pass {
                            0 => s.prepare(
                                if op == RMS { 2 } else { 1 },
                                if op == RMS { math::sqrt(lo) } else { 0. },
                            ),
                            1 if op == RMS => {
                                if !s.finish(2, count, lo) {
                                    return u32::MAX;
                                }
                            }
                            1 => s.finish_mean(count),
                            _ => {}
                        }
                        if pass + 1 == passes && op != RMS && !put(w, g, statistic(s, count, op)) {
                            return u32::MAX;
                        }
                    }
                    if pass + 1 == passes && op != RMS {
                        w.store(dst, job, 1024, 0, 1024)
                    }
                }
            }
            done += 1;
            job += w.workers;
        }
        done
    }
}
#[cfg(target_arch = "riscv32")]
pub(super) use image::run;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_router_across_pages() {
        for k in 1..=8 {
            let mut best = Ranking::EMPTY;
            for col in 0..131 {
                best.insert(
                    k,
                    col,
                    match col {
                        0 => -0.,
                        1 => 0.,
                        128 | 130 => 1.,
                        _ => -1.,
                    },
                );
            }
            assert_eq!(&best.indices[..k], &[128, 130, 0, 1, 2, 3, 4, 5][..k]);
            if k >= 3 {
                assert_eq!(best.values[2].to_bits(), (-0f64).to_bits());
            }
        }
    }

    fn moments(data: &[f64]) -> (f64, f64) {
        let n = data.len() as f64;
        let mut s = Stats::EMPTY;
        for &x in data {
            s.observe(x)
        }
        s.prepare(1, 0.);
        for &x in data {
            s.add_mean(x)
        }
        s.finish_mean(n);
        for &x in data {
            s.add_square(1, x);
        }
        (statistic(&s, n, MEAN), statistic(&s, n, VAR))
    }
    #[test]
    fn centered_moments() {
        assert_eq!(moments(&[1e16, 1e16 + 2., 1e16 + 4.]), (1e16 + 2., 8. / 3.));
        assert_eq!(moments(&[1e16, 1., -1e16]).0, 1. / 3.);
        assert_eq!(moments(&[f64::MAX; 129]), (f64::MAX, 0.));
        assert_eq!(moments(&[f64::from_bits(1); 129]), (f64::from_bits(1), 0.));
        assert_eq!(moments(&[1e16, 1e16 + 2.]).1, 1.);
    }
    #[test]
    fn finite_element_contract() {
        for x in [0., -0., f64::from_bits(1), -f64::from_bits(1)] {
            assert!(!element(RECIP, x, 0., 0., 0.).is_finite());
        }
        for x in [f64::MAX, -f64::MAX, 0.25, -0.25] {
            assert_eq!(element(RECIP, x, 0., 0., 0.), 1. / x);
            assert_eq!(element(CLAMP, x, 0., -1., 1.), x.clamp(-1., 1.));
            assert_eq!(
                element(GATE, x, 0.5, 0., 0.),
                element(SILU, x, 0., 0., 0.) * 0.5
            );
        }
        assert_eq!(
            element(SILU, -f64::MAX, 0., 0., 0.).to_bits(),
            (-0f64).to_bits()
        );
        assert!(element(SILU, -748., 0., 0., 0.) < 0.);
    }
    #[test]
    fn residual_and_adjacent_pairs() {
        let mut s = Stats::EMPTY;
        let x = [1., 2., -4.];
        let residual = [2., 2., 4.];
        for i in 0..3 {
            s.observe(x[i] + residual[i]);
        }
        s.prepare(2, 1.);
        for i in 0..3 {
            s.add_square(2, x[i] + residual[i]);
        }
        assert!(s.finish(2, 3., 1.));
        for i in 0..3 {
            let got = s.numerator(2, x[i] + residual[i]) * s.inv;
            let reference = [3., 4., 0.][i] / (25f64 / 3. + 1.).sqrt();
            assert!(got.to_bits().abs_diff(reference.to_bits()) <= 1);
        }
        for (x, y) in [(3., 4.), (-1., 0.), (f64::MIN_POSITIVE, 1.)] {
            assert_eq!(rotate(x, y, 0., 1.), [-y, x]);
            assert_eq!(
                rotate(x, y, 0.6, 0.8),
                [0.6 * x - 0.8 * y, 0.8 * x + 0.6 * y]
            );
        }
    }
}
