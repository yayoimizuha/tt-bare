//! FP64 Tensor jobs for the resident X280 monitor. A hart owns a disjoint
//! 16 KiB slice of the cluster LIM. A copied descriptor may be overwritten
//! by the first transfer. No two harts write the same 1024-byte output row.
use super::{blocks, math, pointwise_ops::Unary, statistics::Stats, x280_math};
const ELEMENTS: usize = 2048;
const WINDOW: usize = 0x080430000000;
const CACHE: usize = 1usize << 46;

// Discard all cacheable aliases in the same page, including prefetches.
fn flush_page(address: usize) {
    let base = address & !4095;
    fence();
    for i in 0..64 {
        unsafe {
            (0x02010200 as *mut usize).write_volatile(base + i * 64);
        }
    }
    fence();
}

fn fence() {
    unsafe { core::arch::asm!("fence iorw,iorw", options(nostack)) }
}
fn now(enabled: bool) -> u64 {
    if enabled {
        unsafe { (0x0200bff8 as *const u64).read_volatile() }
    } else {
        0
    }
}
unsafe fn copy(src: usize, dst: usize) {
    // VLEN=512, LMUL=8. Both addresses are 1 KiB aligned.
    unsafe {
        core::arch::asm!(
            "vsetvli {vl},zero,e64,m8,ta,ma",
            "vle64.v v8,({a})","vle64.v v16,({b})",
            "vse64.v v8,({c})","vse64.v v16,({d})",
            vl=out(reg)_,a=in(reg)src,b=in(reg)src+512,c=in(reg)dst,d=in(reg)dst+512,
            out("v8") _,out("v9") _,out("v10") _,out("v11") _,out("v12") _,out("v13") _,out("v14") _,out("v15") _,
            out("v16") _,out("v17") _,out("v18") _,out("v19") _,out("v20") _,out("v21") _,out("v22") _,out("v23") _,
            options(nostack)
        )
    }
}

struct Matrix {
    a: usize,
    b: usize,
    m: usize,
    n: usize,
    layout: u32,
}
impl Matrix {
    fn vector(&self) -> bool {
        self.m == 1 || self.n == 1
    }
    fn addr(&self, out: bool, row: usize, block: usize) -> (usize, usize) {
        let (bank, offset) = if self.vector() {
            (block % 8, block / 8 * 1024)
        } else {
            let m = self.m as u32;
            let n = self.n as u32;
            let i = row as u32 / 128;
            let j = block as u32;
            let (bank, slot) = if out {
                blocks::location(3, m, n, i, j)
            } else if self.layout == 1 {
                // The source is a transposed view of a right operand.
                blocks::location(1, n, m, j, i)
            } else {
                blocks::location(self.layout, m, n, i, j)
            };
            (bank as usize, slot as usize * 131072 + row % 128 * 1024)
        };
        (
            bank,
            WINDOW + (bank << 37) + if out { self.b } else { self.a } + offset,
        )
    }
}

#[inline(always)]
fn unary(op: u32, x: f64) -> f64 {
    match op {
        k if k == Unary::Copy as u32 => x,
        k if k == Unary::Neg as u32 => -x,
        k if k == Unary::Abs as u32 => x.abs(),
        k if k == Unary::Relu as u32 => {
            if x > 0. {
                x
            } else {
                0.
            }
        }
        k if k == Unary::Sqrt as u32 => {
            let y: f64;
            unsafe {
                core::arch::asm!("fsqrt.d {y},{x},rne",y=out(freg)y,x=in(freg)x,options(nomem,nostack))
            };
            y
        }
        k if k == Unary::Exp as u32 => math::exp(x),
        k if k == Unary::Log as u32 => math::log(x),
        k if k == Unary::Gelu as u32 => math::gelu(x),
        _ => f64::NAN,
    }
}
fn single(op: u32, x: f64, eps: f64, root: f64) -> f64 {
    if op == 8 {
        return 1.;
    }
    if op == 9 {
        return if eps > 0. { 0. } else { f64::NAN };
    }
    let mut s = Stats::EMPTY;
    s.observe(x);
    s.prepare(2, root);
    let y = s.add_square(2, x);
    if s.finish(2, 1., eps) {
        y * s.inv
    } else {
        f64::NAN
    }
}

fn process(
    buf: &mut [f64],
    op: u32,
    stage: usize,
    stats: &mut Stats,
    retained: bool,
    eps: f64,
    root: f64,
    rvv: bool,
) -> bool {
    let mut ok = true;
    match stage {
        0 => {
            for &x in buf.iter() {
                ok &= x.is_finite();
                stats.observe(x);
            }
        }
        1 => {
            for &x in buf.iter() {
                stats.add_mean(x);
            }
        }
        2 if rvv && op == 8 => {
            shifted_exp(buf, stats.max);
            for &x in buf.iter() {
                stats.accumulate(x);
            }
        }
        2 => {
            for x in buf {
                let t = stats.add_square(op - 8, *x);
                if retained {
                    *x = t;
                }
            }
        }
        3 => {
            let retained = if rvv && op == 8 && !retained {
                shifted_exp(buf, stats.max);
                true
            } else {
                retained
            };
            for x in buf {
                let y = if retained {
                    *x
                } else {
                    stats.numerator(op - 8, *x)
                };
                *x = y * stats.inv;
                ok &= x.is_finite();
            }
        }
        _ => {
            for chunk in buf.chunks_mut(32) {
                if rvv && (4..8).contains(&op) {
                    let mut mask = x280_math::apply(op, chunk, 0.);
                    while mask != 0 {
                        let x = &mut chunk[mask.trailing_zeros() as usize];
                        mask &= mask - 1;
                        ok &= x.is_finite();
                        *x = unary(op, *x);
                        ok &= x.is_finite();
                    }
                    continue;
                }
                for x in chunk {
                    ok &= x.is_finite();
                    *x = if op < 8 {
                        unary(op, *x)
                    } else {
                        single(op, *x, eps, root)
                    };
                    ok &= x.is_finite();
                }
            }
        }
    }
    ok
}
fn shifted_exp(buf: &mut [f64], max: f64) {
    for chunk in buf.chunks_mut(32) {
        let mut mask = x280_math::apply(Unary::Exp as u32, chunk, max);
        while mask != 0 {
            let x = &mut chunk[mask.trailing_zeros() as usize];
            mask &= mask - 1;
            *x = math::exp(*x - max);
        }
    }
}
pub(super) fn run(arg: u64) -> u64 {
    let ctx = arg as *mut u64;
    let word = |i| unsafe { ctx.add(i).read_volatile() };
    let matrix = Matrix {
        a: word(0) as usize,
        b: word(1) as usize,
        m: word(2) as usize,
        n: word(3) as usize,
        layout: word(4) as u32,
    };
    let op = word(5) as u32;
    let eps = f64::from_bits(word(6));
    let root = math::sqrt(eps);
    let rank = word(7) as usize;
    let workers = word(8) as usize;
    let jobs = word(9) as usize;
    let profile = word(10) != 0;
    let cookie = word(11);
    let scratch = word(12) as usize;
    let policy = word(13);
    let rvv = word(14) != 0;
    let first = word(15) as usize;
    let buffer = if policy == 0 { arg as usize } else { scratch };
    let src_alias = if policy >= 2 { CACHE } else { 0 };
    let dst_alias = if policy >= 3 { CACHE } else { 0 };
    let mut read = 0u64;
    let mut compute = 0u64;
    let mut write = 0u64;
    if !(1..=16).contains(&workers) || rank >= workers || jobs == 0 || op > 10 {
        return 0;
    }
    let split = matrix.vector() && (op < 8 || matrix.n == 1);
    let mut pending = [(0usize, 0u64); 8];
    let mut done = 0;
    let mut ok = true;
    // Move all launch words out of the slice before overwriting it.
    fence();
    // Keep a whole 4 KiB page under one hart's ownership until flush.
    let rows = if policy >= 2 { 4 } else { 1 };
    for group in (rank..jobs).step_by(workers) {
        for job in first + group * rows..first + (group + 1) * rows {
            let row = if split { 0 } else { job };
            let start = if split { job } else { 0 };
            let width = if split {
                128.min(matrix.m.max(matrix.n) - 128 * job)
            } else {
                matrix.n
            };
            let padding = row >= matrix.m;
            let retained = width <= ELEMENTS;
            let once = op < 8 || split || padding;
            let mut stats = Stats::EMPTY;
            for stage in if once { 4..5 } else { 0..4 } {
                if stage == 1 && op != 9 {
                    continue;
                }
                let last = stage >= 3;
                for col in (0..width).step_by(ELEMENTS) {
                    let len = ELEMENTS.min(width - col);
                    let blocks = len.div_ceil(128);
                    if !padding && (once || stage == 0 || !retained) {
                        let t = now(profile);
                        for b in 0..blocks {
                            let (_, ptr) = matrix.addr(false, row, start + col / 128 + b);
                            unsafe {
                                copy(ptr | src_alias, buffer + 1024 * b);
                            }
                        }
                        fence();
                        if src_alias != 0
                            && (retained || last)
                            && (row % 4 == 3 || row + 1 == matrix.m)
                        {
                            for b in 0..blocks {
                                let (_, p) = matrix.addr(false, row, start + col / 128 + b);
                                flush_page(p | src_alias);
                            }
                        }
                        read += now(profile).wrapping_sub(t);
                    }
                    let t = now(profile);
                    let buf = unsafe {
                        core::slice::from_raw_parts_mut(buffer as *mut f64, blocks * 128)
                    };
                    if !padding {
                        ok &= process(
                            &mut buf[..len],
                            op,
                            stage,
                            &mut stats,
                            retained,
                            eps,
                            root,
                            rvv,
                        );
                    }
                    if last {
                        buf[if padding { 0 } else { len }..].fill(0.);
                    }
                    compute += now(profile).wrapping_sub(t);
                    if last {
                        let t = now(profile);
                        fence();
                        for b in 0..blocks {
                            let (bank, ptr) = matrix.addr(true, row, start + col / 128 + b);
                            let tail = unsafe {
                                ((buffer + b * 1024 + 1016) as *const u64).read_volatile()
                            };
                            unsafe {
                                copy(buffer + 1024 * b, ptr | dst_alias);
                            }
                            if dst_alias != 0 && row % 4 == 3 {
                                flush_page(ptr | dst_alias);
                            }
                            pending[bank] = (ptr + 1016, tail);
                        }
                        fence();
                        write += now(profile).wrapping_sub(t);
                    }
                }
                let t = now(profile);
                match stage {
                    0 => stats.prepare(op - 8, root),
                    1 => stats.finish_mean(width as f64),
                    2 => ok &= stats.finish(op - 8, width as f64, eps),
                    _ => {}
                }
                compute += now(profile).wrapping_sub(t);
            }
        }
        done += 1;
    }
    // One readback per destination after all earlier Strict AXI stores.
    let t = now(profile);
    fence();
    if policy != 0 {
        for i in 0..4 {
            flush_page(buffer + 4096 * i);
        }
    }
    for (address, value) in pending {
        if address != 0 {
            ok &= unsafe { (address as *const u64).read_volatile() } == value;
        }
    }
    fence();
    write += now(profile).wrapping_sub(t);
    for (i, v) in [read, compute, write, done].into_iter().enumerate() {
        unsafe { ctx.add(12 + i).write_volatile(v) };
    }
    fence();
    if ok { cookie } else { 0 }
}
