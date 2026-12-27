fn xy(r: u32, c: u32) -> u32 {
    ((r + 2) << 6) + c + if c < 7 { 1 } else { 3 }
}
fn gddr(i: u32) -> u32 {
    17 + i / 4 % 2 + ((12 + 3 * (i % 4) + i / 8) << 6)
}
fn location(b: u32, p: u32, o: u32) -> (u32, u32) {
    if b == 0 {
        (gddr(o), p)
    } else {
        (
            gddr(p % 12 / 6 * 4 + [1, 1, 3, 3, 2, 2, 0, 0][o as usize]),
            p / 12 * 12 + p % 6 * 2 + o % 2,
        )
    }
}
#[derive(Clone, Copy)]
struct Net {
    base: u32,
    me: u32,
    tag: u32,
}
fn net(b: u32) -> Net {
    Net {
        base: 0xffb20000 + b * 65536,
        me: xy(rd(4), rd(5)),
        tag: b + 1,
    }
}
#[inline(always)]
fn packet(c: u32, from: u32, src: u32, to: u32, dst: u32, n: u32, mode: u32) {
    put(c, src);
    put(c + 4, 0);
    put(c + 8, from);
    put(c + 12, dst);
    put(c + 16, 0);
    put(c + 20, to);
    put(c + 28, mode);
    put(c + 32, n);
    fence();
    put(c + 64, 1);
    while get(c + 64) != 0 {}
}
impl Net {
    fn fetch(self, from: u32, src: u32, dst: u32, n: u32) {
        put(self.base + 24, self.tag << 10);
        fence();
        for i in (0..n).step_by(16384) {
            packet(
                self.base,
                from,
                src + i,
                self.me,
                dst + i,
                (n - i).min(16384),
                16,
            )
        }
    }
    fn drain(self, tag: u32, shift: u32) {
        if get(self.base + 256) & 65536 != 0 {
            while get(self.base + 100) >> shift & 255 != 16 {}
        }
        while get(self.base + 0x240 + 4 * tag) != 0 {}
        fence()
    }
    fn finish(self) {
        self.drain(self.tag, 0)
    }
    fn ack(self) -> u32 {
        get(self.base + 0x204)
    }
    fn confirm(self, start: u32, n: u32) {
        while self.ack() - start < n {}
        fence()
    }
    fn send(self, to: u32, src: u32, dst: u32, n: u32) {
        packet(self.base + 0x800, self.me, src, to, dst, n, 18)
    }
    fn signal(self, to: u32, a: u32, t: u32) {
        put(a + 256, t);
        packet(self.base + 0x800, self.me, a + 256, to, a, 4, 2)
    }
}
#[inline(never)]
fn any(g: u32, request: u32, phase: u32) -> u32 {
    let mut token = 4 * (g + 1) + request;
    for b in 0..2 {
        let a = 0xb800 + phase * 256 + g % 2 * 128 + b * 64;
        let n = net(b);
        let mine = rd(5 - b);
        let count = 12 - b * 2;
        let ack = n.ack();
        let p = a + 4 * mine;
        put(p, token);
        for i in 0..count {
            if i != mine {
                n.send(if b == 0 { xy(rd(4), i) } else { xy(i, rd(5)) }, p, p, 4)
            }
        }
        n.confirm(ack, count - 1);
        for i in 0..count {
            let p = a + i * 4;
            wait_at(p, 4 * (g + 1));
            token |= get(p)
        }
    }
    token & 3
}
