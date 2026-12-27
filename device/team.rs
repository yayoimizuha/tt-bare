// A BRISC and its four local peers cooperate on a single work item.
// The host clears mailbox words 40..45 with each launch. No two harts
// write the same flag. A new job may reuse L1 only after the barrier.
struct Team {
    hart: u32,
    generation: u32,
}
impl Team {
    fn new(hart: u32) -> Self {
        Self {
            hart,
            generation: 0,
        }
    }
    fn sync(&mut self) {
        let base = 0xb000 + 4 * 40;
        self.generation += 1;
        fence();
        if self.hart == 0 {
            for h in 1..5 {
                while rd(base + 4 * h) < self.generation {
                    fence();
                }
            }
            fence();
            wr(base, self.generation);
        } else {
            wr(base + 4 * self.hart, self.generation);
            while rd(base) < self.generation {
                fence();
            }
        }
        fence();
    }
}
impl Source {
    fn direct(&self, rows: u32, cols: u32) -> bool {
        // A contiguous prefix keeps the physical block coordinates.
        // An output column vector instead gathers across physical rows.
        self.offset == 0
            && cols > 1
            && self.m >= rows
            && self.n == cols
            && self.row == cols
            && self.col == 1
            && self.layout != 1
            && self.layout != 4
    }
    fn rows(&self, w: Worker, r: u32, c: u32, rows: u32, local: u32) {
        let (b, slot) = location(self.layout, self.m, self.n, r / 128, c / 128);
        w.link.copy(
            false,
            local,
            bank(b) + w.port,
            self.base + slot * TILE + (r % 128) * 1024,
            rows * 1024,
        );
    }
}
