const RAW: u32 = 0x20000;
const SCALES: u32 = 0x19000;
const ENCODED: u32 = 0x60000;
const PREP: u32 = 0x110000;
fn ceil_shift(x: u64, s: u32) -> u64 {
    if s >= 64 {
        (x != 0) as u64
    } else {
        (x >> s) + ((x >> s << s) != x) as u64
    }
}
#[unsafe(link_section = ".init.scan")]
#[inline(never)]
fn scan_rows(data: u32, rows: core::ops::Range<u32>, init: bool, last: bool, scratch: u32) {
    for r in rows {
        let ptr = data + r * 1024;
        let p = scratch + r * 4;
        let sums = scratch + 1024 + 8 * r;
        let mut top = 0;
        for j in (0..128).step_by(8) {
            for i in 0..8 {
                top = top.max(get(ptr + 8 * (j + i) + 4) & 0x7fffffff)
            }
        }
        let mut e = (top >> 20).max(1);
        let mut status = top | if init { 0 } else { get(p + 512) };
        if status == 0 {
            for j in 0..128 {
                status |= get(ptr + 8 * j)
            }
        }
        let (mut part, mut l1) = (0, 0);
        for j in (0..128).step_by(4) {
            for i in 0..4 {
                let w = get(ptr + 8 * (j + i) + 4);
                let exp = w >> 20 & 2047;
                let m = if e >= 11 {
                    ((w >> 11 & 511) + 512) >> (e - exp).min(10)
                } else {
                    ((w & 0xfffff) | (((exp != 0) as u32) << 20)) >> (11 + e - exp.max(1))
                };
                part += (1 + m) * (1 + m);
                l1 += m
            }
        }
        let mut sum = part as u64;
        if !init {
            let old = get(p);
            let d = e.abs_diff(old);
            let lower = get(p + 2048);
            if old > e {
                sum = pair(sums) + ceil_shift(sum, 2 * d);
                l1 = lower + l1.checked_shr(d).unwrap_or(0);
                e = old
            } else {
                sum += ceil_shift(pair(sums), 2 * d);
                l1 += lower.checked_shr(d).unwrap_or(0)
            }
        }
        store(sums, sum);
        put(p + 2048, l1);
        if last {
            let mut bits = (56 + sum.leading_zeros()) / 2;
            if sum << (2 * bits - 80) <= 15u64 << 35 {
                bits += 1
            }
            e = bits + 1032 - e;
            status = if status == 0 {
                2
            } else {
                (l1 as u64 * l1 as u64 * 16 < (rd(2) * 9216) as u64 * sum) as u32
            }
        }
        put(p + 512, status);
        put(p, e)
    }
}
#[unsafe(link_section = ".init.slow")]
#[inline(never)]
fn slow(x: u64, scale: i32, isolated: bool, adj: i32, discard: bool) -> u64 {
    let e = (x >> 52 & 2047) as i32;
    let m = (x & ((1 << 52) - 1)) | (((e != 0) as u64) << 52);
    let shift = e.max(1) - 1075 + scale;
    if isolated && adj < 0 && m != 0 && (m.trailing_zeros() as i32) < -shift {
        wr(110, 1)
    }
    let q = if discard || shift < -53 {
        0
    } else if shift >= 0 {
        m << shift
    } else {
        let s = -shift;
        let q = m >> s;
        let half = 1u64 << (s - 1);
        let rem = m & ((half << 1) - 1);
        q + (rem > half || rem == half && q & 1 != 0) as u64
    };
    if x >> 63 != 0 { 0 - q } else { q }
}
// Align a normal significand at bit 60. The shift and sticky/tie
// decision then fit in one RV32 word for the common exponent range.
#[inline(always)]
fn quantize(lo: u32, hi: u32, scale: i32) -> u64 {
    let e = hi >> 20 & 2047;
    let s = 1083 - e - scale as u32;
    if e == 0 || s.wrapping_sub(1) >= 31 {
        return slow(lo as u64 | ((hi as u64) << 32), scale, false, 0, false);
    }
    let high = ((hi & 0xfffff | 0x100000) << 8) | (lo >> 24);
    let low = lo << 8;
    let right = (low >> s) | (high << (32 - s));
    let a = right + ((low << (32 - s)) > 0x80000000 - (right & 1)) as u32;
    let b = (high >> s) + (a < right) as u32;
    let sign = hi >> 31;
    let mask = 0 - sign;
    ((((b ^ mask) + (a < sign) as u32) as u64) << 32) | ((a ^ mask) + sign) as u64
}
fn split(i: u32) -> u32 {
    if i == 0 {
        0
    } else {
        16 * (216 + 808 * (i - 1) / 3)
    }
}
#[unsafe(link_section = ".init.prepare")]
#[inline(never)]
fn prepare<const B: bool, const SHIFT: bool>(src: u32, dst: u32, id: u32, offset: u32) {
    let discard = offset != 0 && rd(110) != 0;
    let isolated = offset != 0 && rd(109) == 3;
    for base in (split(id)..split(id + 1)).step_by(16) {
        let r = base / 8192 * 64 + base / 256 % 4 * 16 + if B { 0 } else { base / 16 % 16 };
        let k = base / 1024 % 8 * 16 + if B { base / 16 % 16 } else { 0 };
        let ptr = src + (r * 128 + k) * 8;
        let off = dst + base / 512 * 4096 + base % 512 * 4;
        for j in 0..16 {
            let a = ptr + j * if B { 1024 } else { 8 };
            let adj = if !SHIFT {
                0
            } else if B {
                -(get(offset + 4 * k) as i32)
            } else {
                get(offset + 4 * (k + j)) as i32
            };
            let scale = get(SCALES + 4 * (r + if B { j } else { 0 })) as i32 + adj;
            let lo = get(a);
            let hi = get(a + 4);
            let v = if SHIFT {
                slow(
                    lo as u64 | ((hi as u64) << 32),
                    scale,
                    isolated,
                    adj,
                    discard,
                )
            } else {
                quantize(lo, hi, scale)
            };
            put(off + 4 * j, v as u32);
            put(off + 4 * j + 2048, (v >> 32) as u32)
        }
    }
}
#[unsafe(link_section = ".init.encode")]
#[inline(never)]
fn encode_all(id: u32) {
    let start = tick();
    let n = net(0);
    let writer = net(1);
    let sections = rd(2);
    let ap = rd(51) * 10;
    let total = ap + rd(52) * 12;
    let rows = id * 128 / 5..(id + 1) * 128 / 5;
    let mut seq = 0;
    if id == 0 {
        post(109, 1 + propose(n))
    } else {
        wait(109, 1)
    }
    let mut balance = rd(109) > 1;
    for pass in 0..2 {
        if id == 0 {
            for i in 0..4096 {
                put(CARRY + 4 * i, 0)
            }
        }
        for panel in (rd(54)..total).step_by(120) {
            let b = (panel >= ap) as u32;
            let p = panel - ap * b;
            let skew = if b == 1 { 2 * (p / 12 * 6 + p % 6) } else { p };
            let count = sections * 8;
            let owner = |i: u32| (i + skew) % 8;
            let prefetch = |i: u32, o| {
                let (bank, slot) = location(b, p, o);
                n.fetch(
                    bank,
                    rd(56 + b) + (slot * sections + i / 8) * 131072,
                    RAW + i % 2 * 131072,
                    131072,
                )
            };
            let bound = balance && rd(115) != 0;
            let start_scan = tick();
            for retry in 0..2 {
                if id == 0 {
                    prefetch(0, 0)
                }
                for i in 0..count {
                    seq += 1;
                    if id == 0 {
                        n.finish();
                        post(64, seq);
                        if i + 1 < count {
                            prefetch(i + 1, (i + 1) % 8)
                        }
                    } else {
                        wait(64, seq)
                    }
                    let data = RAW + i % 2 * 131072;
                    let orig = SCALES + 4096;
                    if balance {
                        if !bound || retry != 0 {
                            scan_rows(data, rows.clone(), i == 0, i + 1 == count, orig)
                        }
                        if retry == 0 {
                            rescale(data, SHIFTS + i * 512, b, rows.clone(), bound, i == 0)
                        }
                    }
                    if retry == 0 {
                        scan_rows(data, rows.clone(), i == 0, i + 1 == count, SCALES)
                    }
                    if balance && i + 1 == count {
                        for j in rows.clone() {
                            if (get(SCALES + 4 * j) as i32) < get(orig + 4 * j) as i32 {
                                if bound && retry == 0 {
                                    wr(112, seq)
                                } else {
                                    wr(110, 1)
                                }
                            }
                        }
                    }
                    if id == 0 {
                        for h in 1..5 {
                            wait(64 + h, seq)
                        }
                    } else {
                        post(64 + id, seq)
                    }
                }
                if !bound || retry != 0 {
                    break;
                }
                if id == 0 {
                    post(113, seq)
                } else {
                    wait(113, seq)
                }
                if rd(112) != seq {
                    break;
                }
                if id == 0 {
                    add(114, 1)
                }
            }
            if id == 0 {
                let ack = n.ack();
                n.send(gddr(panel % 8), SCALES, scale(panel), 1024);
                n.confirm(ack, 1);
                add(61, tick() - start_scan);
                prefetch(0, owner(0))
            }
            for i in 0..count + 2 {
                seq += 1;
                let slot = i % 2;
                let q = PREP + slot * 131072;
                let src = ENCODED + slot * 16384 * 21;
                if id == 4 {
                    if i < count {
                        wait(72, seq);
                        let t = tick();
                        vector_encode(q, src, b);
                        add(73, tick() - t);
                        post(68, seq)
                    }
                    continue;
                }
                let t = tick();
                if id == 0 {
                    if i < count {
                        n.finish()
                    }
                    let tic = tick();
                    if i >= 2 {
                        wait(68, seq - 2)
                    }
                    let after = tick();
                    add(74, tic - t);
                    add(75, after - tic);
                    post(64, seq);
                    if i + 1 < count {
                        prefetch(i + 1, owner(i + 1))
                    }
                    add(76, tick() - after);
                    add(60, tick() - t)
                } else {
                    wait(64, seq)
                }
                let t = tick();
                let mut ack = 0;
                if i >= 2 {
                    fix97(b, src, id);
                    if id != 0 {
                        post(104 + id, seq)
                    } else {
                        for h in 1..4 {
                            wait(104 + h, seq)
                        }
                        ack = writer.ack();
                        let (bank, slot) = location(b, p, owner(i - 2));
                        let bank = bank + 64 * (rd(5) % 3);
                        let base = rd(10 + b) + slot * rd(50) * 16384;
                        let part = (i - 2) / 8;
                        for mi in 0..21 {
                            let step = mi * sections
                                + if mi == 0 { 0 } else { sections.div_ceil(8) }
                                + part;
                            writer.send(bank, src + mi * 16384, base + step * 16384, 16384)
                        }
                        let chunk = base + (sections + part / 8) * 16384 + part % 8 * 1024;
                        let size = if part + 1 == sections {
                            (8 - part % 8) * 1024
                        } else {
                            1024
                        };
                        for half in [0, 8192] {
                            writer.send(bank, CARRY + half, chunk + half, size)
                        }
                    }
                }
                if i < count {
                    let offset = if balance {
                        SHIFTS + (i / 8 * 8 + owner(i)) * 512
                    } else {
                        0
                    };
                    let data = RAW + slot * 131072;
                    match (b, balance) {
                        (0, false) => prepare::<false, false>(data, q, id, 0),
                        (0, true) => prepare::<false, true>(data, q, id, offset),
                        (_, false) => prepare::<true, false>(data, q, id, 0),
                        (_, true) => prepare::<true, true>(data, q, id, offset),
                    }
                }
                if id != 0 {
                    post(64 + id, seq)
                } else {
                    for h in 1..4 {
                        wait(64 + h, seq)
                    }
                    add(62, tick() - t);
                    let t = tick();
                    if i >= 2 {
                        writer.confirm(ack, 23)
                    }
                    if i < count {
                        post(72, seq)
                    }
                    add(63, tick() - t)
                }
            }
        }
        if id == 0 {
            wr(59, tick() - start);
            let decision = any(pass, 1 | if balance { rd(110) << 1 } else { 0 }, 2);
            if pass == 0 {
                wr(111, decision >> 1)
            }
            wr(3, 21);
            wr(97, 21);
            post(69, pass + 1)
        } else {
            wait(69, pass + 1)
        }
        if !balance || rd(111) == 0 {
            break;
        }
        balance = false
    }
}
