// BRISC, translated coordinates. The command buffer is reusable after
// command acceptance. L1 is reusable only after all responses / write acks.
const TILE: u32 = 128 * 128 * 8;
fn block_bytes(layout: u32) -> u32 {
    if layout == 4 { 1024 } else { TILE }
}
const INPUT: u32 = 0x20000;
const OUTPUT: u32 = 0x40000;
fn rd(a: u32) -> u32 {
    unsafe { (a as *const u32).read_volatile() }
}
fn wr(a: u32, v: u32) {
    unsafe { (a as *mut u32).write_volatile(v) }
}
fn fence() {
    unsafe { core::arch::asm!("fence rw,rw") }
}
fn bank(b: u32) -> u32 {
    (17 + b / 4) | ((12 + 3 * (b % 4)) << 6)
}
fn xy(tile: u32) -> u32 {
    ((tile / 12 + 2) << 6) | (tile % 12 + if tile % 12 < 7 { 1 } else { 3 })
}
#[derive(Clone, Copy)]
struct Link {
    me: u32,
    noc: u32,
}
impl Link {
    fn copy(self, write: bool, local: u32, remote: u32, addr: u32, bytes: u32) {
        // Split modes have one transfer owner per tile. The other
        // harts never touch the two aggregate completion counters.
        let network = match self.noc {
            4 => u32::from(!write),
            5 => u32::from(write),
            n => n,
        };
        let noc = 0xffb20000 + network * 0x10000;
        let cmd = if write { noc + 0x800 } else { noc };
        let counter = if write { noc + 0x204 } else { noc + 0x208 };
        let start = rd(counter);
        fence();
        if write {
            // Drain the issuing hart's L1 port before crossing into NIU MMIO.
            let _ = rd(local + bytes - 4);
            fence();
        }
        let chunks = bytes.div_ceil(16384);
        for i in 0..chunks {
            let off = i * 16384;
            let (from, src, to, dst, ctrl) = if write {
                (self.me, local + off, remote, addr + off, 0x12)
            } else {
                (remote, addr + off, self.me, local + off, 0x10)
            };
            wr(cmd, src);
            wr(cmd + 4, 0);
            wr(cmd + 8, from);
            wr(cmd + 12, dst);
            wr(cmd + 16, 0);
            wr(cmd + 20, to);
            wr(cmd + 24, 0);
            wr(cmd + 28, ctrl);
            wr(cmd + 32, (bytes - off).min(16384));
            fence();
            wr(cmd + 64, 1);
            while rd(cmd + 64) != 0 {}
            if i % 4 == 3 || i + 1 == chunks {
                while rd(counter).wrapping_sub(start) < i + 1 {}
            }
        }
        fence();
    }
}
