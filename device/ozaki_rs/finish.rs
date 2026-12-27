const WORDS: u32 = INPUT + NT * 32768;
const CHUNKS: u32 = NT * 8;
fn piece(i: u32) -> u32 {
    i / 16 * 16 + i % 2 * 8 + i % 16 / 2
}
#[inline(never)]
fn round_worker(id: u32, w: u32) {
    wr(80 + id, 0);
    let mut total = 0;
    for i in 0..CHUNKS {
        let token = w * CHUNKS + i + 1;
        wait(22, token);
        let t = tick();
        let j = piece(i);
        let row = j / 16 * 64 + j % 8 * 8;
        let col = j / 8 % 2 * 64 + id * 16;
        let src = WORDS + 8192 * (i & 1) + 128 * id;
        for y in 0..8 {
            let sa = get(SA + 4 * (row + y));
            for x in 0..16 {
                let p = src + x % 4 * 512 + y * 16 + x / 4 * 4;
                let d = rounded(p, -((sa + get(SB + 4 * (col + x))) as i32), id, row);
                store(INPUT + 8 * ((row + y) * 128 + col + x), d)
            }
        }
        total += tick() - t;
        post(38 + id, token)
    }
    add(42 + id, total)
}
fn output_addr(row: u32, col: u32) -> (u32, u32) {
    let idx = row / 128 % 10 * 12 + col / 128 % 12;
    let wave = row / 1280 * rd(52) + col / 1536;
    let base = rd(23) - if TALL { 0 } else { rd(54) / 8 * 131072 };
    (
        gddr(idx % 8),
        base + (wave * 15 + idx / 8) * 131072 + (row % 128 * 128 + col % 128) * 8,
    )
}
fn origin(w: u32) -> (u32, u32) {
    (panel(w, 0) * 128 + half() * 64, panel(w, 1) * 128)
}
fn finish_wave(w: u32) {
    let start = tick();
    let mut waiting = 0;
    let n = net(1);
    let ack = n.ack();
    let (r, c) = origin(w);
    let send = |i| {
        let (bank, a) = output_addr(r + i * 16, c);
        n.send(bank, INPUT + i * 16384, a, 16384)
    };
    for i in 0..CHUNKS {
        let token = w * CHUNKS + i + 1;
        let t = tick();
        if i >= 2 {
            for id in 0..4 {
                wait(38 + id, token - 2)
            }
        }
        waiting += tick() - t;
        if i >= 5 && i % 4 == 1 {
            send(i / 4 - 1)
        }
        reconstruct(DIG + piece(i) * 512, WORDS + 8192 * (i & 1));
        post(22, token)
    }
    for id in 0..4 {
        wait(38 + id, (w + 1) * CHUNKS)
    }
    add(46, tick() - start);
    add(47, waiting);
    let t = tick();
    send(NT * 2 - 1);
    n.confirm(ack, NT * 2);
    add(48, tick() - t)
}
