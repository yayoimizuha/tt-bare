const SHIFTS: u32 = 0x158000;
const ABSENT: i32 = -4096;
fn top_exp(p: u32) -> i32 {
    let h = get(p + 4) & 0x7fffffff;
    if h >> 20 != 0 {
        return (h >> 20) as i32;
    }
    let m = ((h as u64) << 32) | get(p) as u64;
    if m == 0 {
        ABSENT
    } else {
        12 - m.leading_zeros() as i32
    }
}
fn mass(p: u32, t: i32) -> u32 {
    let h = get(p + 4) & 0x7fffffff;
    let e = (h >> 20) as i32;
    let s = 9 + t.max(1) - e.max(1);
    if s < 21 {
        ((h & 0xfffff) | (((e != 0) as u32) << 20)) >> s
    } else {
        0
    }
}
#[unsafe(link_section = ".init.balance")]
#[inline(never)]
fn propose(n: Net) -> u32 {
    let sections = rd(2);
    let worker = rd(54);
    for i in (worker..sections * 8).step_by(120) {
        let o = i % 8;
        let s = i / 8;
        let (bank, slot) = location(1, 0, o);
        n.fetch(gddr(o), rd(56) + s * 131072, RAW, 16384);
        n.fetch(
            bank,
            rd(57) + (slot * sections + s) * 131072,
            RAW + 16384,
            16384,
        );
        n.finish();
        let entry = SHIFTS + i * 512;
        for k in 0..128 {
            let (mut a, mut b) = (ABSENT, ABSENT);
            let (mut ta, mut tb) = (0, 0);
            for r in 0..16 {
                let p = RAW + r * 1024 + 8 * k;
                a = a.max(top_exp(p));
                b = b.max(top_exp(p + 16384));
                ta |= get(p);
                tb |= get(p + 16384)
            }
            let mut up = 0;
            if a != ABSENT && b != ABSENT && (b - a) & 1 != 0 {
                let (mut sa, mut sb) = (0, 0);
                for r in 0..16 {
                    let p = RAW + r * 1024 + 8 * k;
                    sa += mass(p, a);
                    sb += mass(p + 16384, b)
                }
                up = (sb > sa) as i32
            }
            put(
                entry + 4 * k,
                (4 * a + 2 * up + (ta & 65535 != 0) as i32) as u16 as u32
                    | (((2 * b + (tb & 65535 != 0) as i32) as u32) << 16),
            )
        }
        fence();
        let ack = n.ack();
        for j in 1..120 {
            let p = (worker + j) % 120;
            n.send(xy(p / 12, p % 12), entry, entry, 512)
        }
        n.confirm(ack, 119)
    }
    any(0, 0, 4);
    let (mut ma, mut mb, mut aa, mut bb) = (ABSENT, ABSENT, ABSENT, ABSENT);
    let hint = |k: u32| {
        let v = get(SHIFTS + k * 4) as i32;
        let a = (v as i16 as i32) >> 2;
        let b = v >> 17;
        (
            v,
            a,
            b,
            if a == ABSENT || b == ABSENT {
                0
            } else {
                ((b - a) >> 1) + (v >> 1 & 1)
            },
        )
    };
    for k in 0..sections * 1024 {
        let (_, a, b, t) = hint(k);
        ma = ma.max(a);
        mb = mb.max(b);
        aa = aa.max(a + t);
        bb = bb.max(b - t)
    }
    let gain = ma - aa + mb - bb;
    let iso = gain < 4;
    let center = (ma - aa - (mb - bb)) >> 1;
    let mut changed = 0;
    for k in 0..sections * 1024 {
        let (v, a, b, t) = hint(k);
        let diff = (b - mb) - (a - ma);
        let d = if !iso {
            center + t
        } else if a != ABSENT
            && b != ABSENT
            && ((diff >= 60 && v & 65536 == 0) || (diff <= -60 && v & 1 == 0))
        {
            diff >> 1
        } else {
            0
        };
        changed += (d != 0) as u32;
        put(SHIFTS + k * 4, d as u32)
    }
    if changed == 0 || iso && changed > sections * 64 {
        return 0;
    }
    wr(115, (gain >= 24) as u32);
    1 + iso as u32
}
#[unsafe(link_section = ".init.scale")]
#[inline(never)]
fn rescale(data: u32, off: u32, b: u32, rows: core::ops::Range<u32>, bound: bool, init: bool) {
    for r in rows {
        let mut peak = ABSENT;
        for k in 0..128 {
            let d = get(off + 4 * k) as i32;
            let d = if b == 1 { -d } else { d };
            let p = data + r * 1024 + 8 * k;
            let hi = get(p + 4);
            let e = (hi >> 20 & 2047) as i32;
            if e != 0 {
                if (e + d - 1) as u32 >= 2046 {
                    wr(110, 1)
                } else {
                    put(p + 4, hi + ((d as u32) << 20))
                }
                peak = peak.max(e)
            } else {
                let e = top_exp(p);
                peak = peak.max(e);
                if e != ABSENT && d != 0 {
                    if (e + d - 1) as u32 >= 2046 {
                        wr(110, 1)
                    } else {
                        let m = pair(p) << (1 - e);
                        put(p, m as u32);
                        put(
                            p + 4,
                            (hi & 0x80000000)
                                | ((m >> 32) as u32 & 0xfffff)
                                | (((e + d) as u32) << 20),
                        )
                    }
                }
            }
        }
        if bound {
            let p = SCALES + 4096 + 4 * r;
            let mut lim = if peak == ABSENT { ABSENT } else { 1083 - peak };
            if !init {
                let old = get(p) as i32;
                if lim == ABSENT || old != ABSENT && old < lim {
                    lim = old
                }
            }
            put(p, lim as u32)
        }
    }
}
