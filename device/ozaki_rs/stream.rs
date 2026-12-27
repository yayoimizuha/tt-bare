fn half() -> u32 {
    if TALL { rd(4) & 1 } else { 0 }
}
fn panel(w: u32, b: u32) -> u32 {
    if b == 0 {
        w / rd(52) * 5 * BM + rd(4) * BM / 2
    } else {
        w % rd(52) * 12 + rd(5)
    }
}
fn idx(b: u32, i: u32, t: u32) -> u32 {
    if b != 0 {
        AB + 3 * t + i % 3
    } else if TALL && t < 2 {
        2 * t + i % 2
    } else {
        (if TALL { 4 } else { 3 * t }) + i % 3
    }
}
fn operand(b: u32, i: u32, t: u32) -> u32 {
    INPUT + idx(b, i, t) * 69632
}
fn scale(p: u32) -> u32 {
    rd(58) + p / 8 * 1024
}
fn sa_ptr(j: u32) -> u32 {
    let a = j + half() * 64;
    0xc000 + a / 128 * 1024 + a % 128 * 4
}
#[inline(never)]
fn distribute(b: u32, w: u32) {
    let start = tick();
    let n = net(b);
    let r = rd(4);
    let c = rd(5);
    let owner = rd(6 + b);
    let bank = gddr(rd(8 + b));
    let p = panel(w, b);
    let total = rd(50);
    let epoch = w * total;
    let block = if b == 0 { BM } else { 2 };
    let short = TALL && b == 0;
    let dram = rd(10 + b)
        + (if b == 0 {
            p
        } else {
            p / 12 * 12 + p % 6 * 2 + owner % 2
        }) * total
            * 16384;
    let mut flags = 0;
    if b == 1 {
        let p = p + rd(51) * 10;
        n.fetch(gddr(p % 8), scale(p), SB, 1024);
        n.finish();
        for j in 0..128 {
            flags |= get(SB + 512 + 4 * j)
        }
    } else {
        for j in 0..BM - 1 {
            n.fetch(gddr((p + j) % 8), scale(p + j), 0xc000 + j * 1024, 1024)
        }
        n.finish();
        for j in 0..BM * 64 {
            let a = sa_ptr(j);
            if TALL {
                put(SA + 4 * j, get(a))
            }
            flags |= get(a + 512)
        }
    }
    wr(78 + b, flags);
    for i in 0..3 {
        for t in 0..block {
            if short && i == 2 && t < 2 {
                continue;
            }
            let a = operand(b, i, t);
            for j in 0..1024 {
                put(a + 4 * j, 0x85858585)
            }
        }
    }
    let ready = 0xbb00 + b * 128;
    let next = |j| {
        if b == 1 {
            xy((r + 9 - j) % 10, c)
        } else {
            xy(r, (c + j + 1) % 12)
        }
    };
    let prev = |j| {
        if b == 1 {
            xy((r + j + 1) % 10, c)
        } else {
            xy(r, (c + 11 - j) % 12)
        }
    };
    let mut shards = [0; 12];
    let peers = 12 - 2 * b;
    for j in 0..peers {
        shards[j as usize] = if b == 1 {
            [0, 1, 8, 2, 3, 9, 4, 5, 6, 7][((r + j) % 10) as usize]
        } else {
            [0, 1, 2, 3, 8, 9, 4, 5, 6, 7, 10, 11][((c + 12 - j) % 12) as usize]
        }
    }
    let read = |i| {
        if owner < 8 {
            for t in 0..block {
                let sub = t + if b == 0 { half() } else { 0 };
                n.fetch(
                    bank,
                    dram + (sub / 2 * total + i) * 16384 + sub % 2 * 8192,
                    operand(b, i, t) + 4096 + owner * 8192,
                    8192,
                )
            }
        }
    };
    let credit = |i| {
        let token = epoch + i + 1;
        if short {
            if i >= 2 {
                wait(100, token - 2)
            }
        } else if i >= 3 {
            wait(15, token - 3)
        }
        for j in 0..2 {
            n.signal(prev(j), ready + 4 * j, token)
        }
    };
    read(0);
    credit(0);
    let mut times = [0; 4];
    for i in 0..total {
        let token = epoch + i + 1;
        let t = tick();
        if owner < 8 {
            n.finish()
        }
        let a = tick();
        times[0] += a - t;
        wait_at(ready, token);
        wait_at(ready + 4, token);
        let t = tick();
        times[1] += t - a;
        let copy = |target, k: u32, tag: u32| {
            put(n.base + 0x818, tag << 10);
            for j in 0..block {
                let d = operand(b, i, j) + 4096 + k * 8192;
                n.send(target, d, d, 8192)
            }
        };
        for hop in (0..peers).step_by(2) {
            let k = shards[hop as usize];
            let addr = ready + 4 * (hop + 2);
            if hop == if short { 10 } else { 8 } && i + 1 < total {
                let t = tick();
                credit(i + 1);
                read(i + 1);
                times[3] += tick() - t
            }
            if hop + 2 < peers {
                if k < 8 {
                    copy(next(1), k, 3);
                    n.drain(3, 8);
                    n.signal(next(1), addr, token);
                    copy(next(0), k, 4)
                }
                if shards[hop as usize + 2] < 8 {
                    wait_at(addr, token)
                }
            } else {
                if k < 8 {
                    copy(next(0), k, 4)
                }
                n.drain(4, 8);
                n.signal(next(0), addr, token);
                wait_at(addr, token)
            }
        }
        times[2] += tick() - t;
        post(12 + b, token)
    }
    add(24 + 5 * b, tick() - start);
    for (j, v) in times.into_iter().enumerate() {
        add(25 + 5 * b + j as u32, v)
    }
    post(18 + b, w + 1)
}
