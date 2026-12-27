const SHARE: u32 = (NT * 4096 + 384).div_ceil(120);
const STRIDE: u32 = (SHARE + 4) / 4 * 16;
const MAX: u32 = 120 * SHARE;
const RETRY: u32 = DIG + 262144;
const INBOX: u32 = RETRY + MAX * 4;
const PENDING: u32 = 0xb200;
const _: () = assert!(INBOX + STRIDE * 120 <= 0x180000 && INPUT + MAX * 16 <= DIG);
fn buffer(t: u32, id: u32, b: u32) -> u32 {
    DIG + ((t % 2 * 4 + id) * 2 + b) * 16384
}
fn key(i: u32) -> u32 {
    get(RETRY + i * 4)
}
fn result(i: u32) -> u32 {
    INPUT + i * 16 + key(i) % 2 * 8
}
#[inline(never)]
fn recompute(id: u32, w: u32) {
    wait(86, w + 1);
    let mut token = w * MAX * 4;
    let k = rd(2) * 1024;
    for i in (id..rd(87)).step_by(4) {
        let mut sum = dot::ExactDot::ZERO;
        for j in (0..k).step_by(2048) {
            token += 1;
            wait(88, token);
            let a = buffer(token, id, 0);
            let b = buffer(token, id, 1);
            for l in 0..(k - j).min(2048) {
                sum.product(pair(a + 8 * l), pair(b + 8 * l));
            }
            if j + 2048 >= k {
                store(result(i), sum.finish_in_place())
            }
            post(89 + id, token)
        }
    }
}
fn unresolved(w: u32) -> u32 {
    let extremes = rd(80) | rd(81) | rd(82) | rd(83);
    let flags = rd(78) | rd(79);
    if extremes == 0 && flags & 1 == 0 {
        return 0;
    }
    let (row, col) = origin(w);
    let width = rd(52) * 1536;
    let mut count = 0;
    for r in 0..BM * 64 {
        if flags & 1 == 0 && extremes & (1 << (r / 8)) == 0 {
            continue;
        }
        let a = get(sa_ptr(r) + 512);
        if a == 2 {
            continue;
        }
        let sa = get(SA + 4 * r);
        for c in 0..128 {
            let b = get(SB + 512 + 4 * c);
            if b == 2 {
                continue;
            }
            let be = get(INPUT + (r * 128 + c) * 8 + 4) >> 20 & 2047;
            if a | b != 0 || extremes != 0 && near(be, (sa + get(SB + 4 * c)) as i32) {
                put(RETRY + 4 * count, (row + r) * width + col + c);
                count += 1
            }
        }
    }
    count
}
fn tasks(n: Net, total: u32, g: u32) -> u32 {
    let owner = rd(54);
    let ack = n.ack();
    let dest = INBOX + owner * STRIDE;
    for j in 0..total.min(120) {
        let target = (owner + j) % 120;
        let src = if j == 0 { dest } else { INPUT + j * STRIDE };
        let mut count = 0;
        for i in (j..total).step_by(120) {
            count += 1;
            put(src + 4 * count, key(i))
        }
        put(src, count);
        if j != 0 {
            n.send(xy(target / 12, target % 12), src, dest, (count + 1) * 4)
        }
    }
    if total != 0 {
        n.confirm(ack, total.min(120) - 1)
    }
    any(g, 0, 1);
    let mut local = 0;
    for j in 0..120 {
        let src = INBOX + j * STRIDE;
        for i in 0..get(src) {
            put(RETRY + 4 * local, get(src + 4 * (i + 1)));
            local += 1
        }
    }
    local
}
#[inline(never)]
fn resolve(w: u32, last: bool) {
    let fresh = unresolved(w);
    let queued = rd(108);
    let total = fresh + queued;
    for j in 0..120 {
        put(INBOX + j * STRIDE, 0)
    }
    let status = any(w + 1, (total > 384) as u32, 0);
    if fresh != 0 {
        add(93, fresh);
        add(94, 1)
    }
    if !last && status == 0 {
        for j in 0..fresh {
            put(PENDING + 4 * (queued + j), key(j))
        }
        wr(108, total);
        wr(87, 0);
        post(86, w + 1);
        return;
    }
    let start = tick();
    for j in 0..queued {
        put(RETRY + 4 * (fresh + j), get(PENDING + 4 * j))
    }
    wr(108, 0);
    let count = tasks(net(0), total, w + 1);
    add(103, count);
    add(104, 1);
    wr(87, count);
    post(86, w + 1);
    if count == 0 {
        return;
    }
    let width = rd(52) * 1536;
    let sections = rd(2);
    let first = w * MAX * 4;
    let consumed = |seq| {
        let group = (seq - 1 - first) / sections.div_ceil(2);
        for id in 0..4.min(count - 4 * group) {
            wait(89 + id, seq)
        }
    };
    let mut token = first;
    for i in (0..count).step_by(4) {
        for j in (0..sections).step_by(2) {
            token += 1;
            if token - first > 2 {
                consumed(token - 2)
            }
            for id in 0..4.min(count - i) {
                let idx = key(i + id);
                for b in 0..2 {
                    let row = if b == 0 { idx / width } else { idx % width };
                    let n = net(b);
                    let mut dst = buffer(token, id, b);
                    if b == 1 && rd(120) != 0 {
                        let channel = [n.base, n.me, 10, rd(4), rd(5), n.tag];
                        staged::tiled_column(
                            channel.as_ptr() as u32,
                            row / 128,
                            row % 128,
                            1,
                            dst,
                            j,
                            sections.min(j + 2),
                        );
                        continue;
                    }
                    for part in j..sections.min(j + 2) {
                        for o in 0..8 {
                            let (bank, slot) = location(b, row / 128, o);
                            n.fetch(
                                bank,
                                rd(56 + b) + (slot * sections + part) * 131072 + row % 128 * 1024,
                                dst,
                                1024,
                            );
                            dst += 1024
                        }
                        n.finish()
                    }
                }
            }
            post(88, token)
        }
    }
    if token - first >= 2 {
        consumed(token - 1)
    }
    consumed(token);
    let n = net(1);
    let ack = n.ack();
    for i in 0..count {
        let idx = key(i);
        let (bank, addr) = output_addr(idx / width, idx % width);
        n.send(bank, result(i), addr, 8)
    }
    n.confirm(ack, count);
    add(95, tick() - start)
}
