// The BRISC reads on NoC 0 while NCRISC drains completed blocks on NoC 1.
// Three TRISCs own disjoint destination rows within each block. Each slot
// is reused only after all readers finish and the write ACK arrives.
const STAGES: u32 = 2;
fn notify(hart: u32, seq: u32) {
    fence();
    wr(0xb000 + (20 + hart) * 4, seq);
    fence();
}
fn await_hart(hart: u32, seq: u32) {
    while rd(0xb000 + (20 + hart) * 4) < seq {
        fence()
    }
    fence();
}
fn wait_all(seq: u32) {
    for t in 2..5 {
        await_hart(t, seq);
    }
}
#[inline(always)]
fn element(src: u32, dst: u32) -> u32 {
    let lo = rd(src);
    let hi = rd(src + 4);
    wr(dst, lo);
    wr(dst + 4, hi);
    u32::from(hi & 0x7ff0_0000 == 0x7ff0_0000)
}
fn interior<const TRANSPOSE: bool>(src: u32, dst: u32, first: u32, last: u32) -> u32 {
    let mut bad = 0;
    for i in first..last {
        let a = src + if TRANSPOSE { i * 8 } else { i * 1024 };
        for j in 0..128 {
            bad |= element(
                a + j * if TRANSPOSE { 1024 } else { 8 },
                dst + i * 1024 + j * 8,
            );
        }
    }
    bad
}
pub fn repack(tile: u32, hart: u32, jobs: u32) -> u32 {
    let arg = |i: u32| rd(0xb000 + 4 * i);
    let (src, dst, m, n, right, layout) =
        (arg(14), arg(15), arg(16), arg(17), arg(18) != 0, arg(19));
    let net = Link {
        me: xy(tile),
        noc: u32::from(hart == 1),
    };
    let port = (tile / 12) % 3 * 64;
    let mut job = tile;
    let mut count = 0;
    if src == 0 {
        if hart != 0 {
            return 0;
        }
        for j in 0..128 * 128 {
            wr(OUTPUT + j * 8, 0);
            wr(OUTPUT + j * 8 + 4, 0x7ff80000);
        }
        fence();
        while job < jobs {
            net.copy(
                true,
                OUTPUT,
                bank(job % 8) + port,
                dst + job / 8 * TILE,
                TILE,
            );
            job += 120;
            count += 1;
        }
        return count;
    }
    let sections = if right { m } else { n }.div_ceil(1024);
    let panels = if right { 12 } else { 10 };
    let mut bad = 0;
    while job < jobs {
        let group = job / (8 * panels);
        let panel = (group / sections) * panels + job / 8 % panels;
        let block = group % sections * 8 + job % 8;
        let (r, c) = if right {
            (block, panel)
        } else {
            (panel, block)
        };
        let h = m.saturating_sub(128 * r).min(128);
        let w = n.saturating_sub(128 * c).min(128);
        let input = INPUT + (count % STAGES) * (2 * TILE);
        let output = OUTPUT + (count % STAGES) * (2 * TILE);
        let seq = count + 1;
        if hart == 0 {
            if seq > STAGES {
                wait_all(seq - STAGES);
            }
            if h != 0 && w != 0 {
                let (b, slot) = location(layout, m, n, r, c);
                let size = block_bytes(layout);
                net.copy(false, input, bank(b) + port, src + slot * size, size);
            }
        } else if hart == 1 {
            wait_all(seq);
            let (b, slot) = location(u32::from(right), m, n, r, c);
            net.copy(true, output, bank(b) + port, dst + slot * TILE, TILE);
        } else {
            await_hart(0, seq);
            if seq > STAGES {
                await_hart(1, seq - STAGES);
            }
            let first = (hart - 2) * 128 / 3;
            let last = (hart - 1) * 128 / 3;
            if h == 128 && w == 128 {
                bad |= if right != (layout == 1) {
                    interior::<true>(input, output, first, last)
                } else {
                    interior::<false>(input, output, first, last)
                };
            } else {
                for i in first..last {
                    for j in 0..128 {
                        let (row, col) = if right { (j, i) } else { (i, j) };
                        let out = output + (i * 128 + j) * 8;
                        if row < h && col < w {
                            let x = if layout == 4 {
                                row + col
                            } else if layout == 1 {
                                col * 128 + row
                            } else {
                                row * 128 + col
                            };
                            bad |= element(input + x * 8, out);
                        } else {
                            wr(out, 0);
                            wr(out + 4, 0);
                        }
                    }
                }
            }
            fence();
            let _ = rd(output + last * 1024 - 4);
        }
        notify(hart, seq);
        job += 120;
        count += 1;
    }
    if bad != 0 { u32::MAX } else { count }
}
