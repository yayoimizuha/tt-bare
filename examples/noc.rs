// N01/M02: single BRISC, both networks. Destroys 128 KiB at the
// start of the tt-bare arena in each GDDR6 bank. Run on an idle card.
use tt_bare::{Device, TILES, Tiles};

#[tt_bare::kernel(zba_zbb)]
fn probe(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    fn rd(a: u32) -> u32 {
        unsafe { (a as *const u32).read_volatile() }
    }
    fn wr(a: u32, v: u32) {
        unsafe { (a as *mut u32).write_volatile(v) }
    }
    fn fence() {
        unsafe { core::arch::asm!("fence rw,rw") }
    }
    fn tick() -> u32 {
        let t: u32;
        unsafe { core::arch::asm!("rdcycle {}",out(reg)t) };
        t
    }
    fn xy(t: u32) -> u32 {
        ((t / 12 + 2) << 6) | (t % 12 + if t % 12 < 7 { 1 } else { 3 })
    }
    fn bank(b: u32) -> u32 {
        (17 + b / 4) | ((12 + 3 * (b % 4)) << 6)
    }
    fn pattern(t: u32, i: u32) -> u32 {
        0x5a000000 | (t << 16) | i
    }
    const BUF: u32 = 0x80000;
    const RAW: u32 = 0x4000000;
    const LOCAL: u32 = 0x40000;
    let init = arg == 0;
    if init {
        for j in 0..32768 {
            wr(BUF + j * 4, pattern(tile, j));
        }
        fence();
        if tile >= 8 {
            return 1;
        }
    }
    let peer = if init { 128 + tile } else { arg & 255 };
    let base = 0xffb20000 + ((arg >> 8) & 1) * 0x10000;
    let remote = if peer >= 128 {
        bank(peer - 128)
    } else {
        xy(peer)
    };
    let size = if init { 16384 } else { 1 << ((arg >> 9) & 31) };
    let window = if init { 4 } else { 1 << ((arg >> 14) & 3) };
    let cmd = base + if init { 0x800 } else { 0 };
    let counter = base + if init { 0x204 } else { 0x208 };
    let mut received = rd(counter);
    let count = if init {
        8
    } else if arg & (1 << 16) != 0 {
        4096
    } else {
        256
    };
    if !init {
        for j in 0..size * 2 {
            wr(LOCAL + j * 4, 0);
        }
        fence();
    }
    let start = tick();
    for i in 0..count {
        let offset = (i % 8) * size;
        let (a, src, b, dst, mode) = if init {
            (xy(tile), BUF + offset, remote, RAW + offset, 0x12)
        } else {
            (
                remote,
                if peer >= 128 { RAW } else { BUF } + offset,
                xy(tile),
                LOCAL + offset,
                0x10,
            )
        };
        wr(cmd, src);
        wr(cmd + 4, 0);
        wr(cmd + 8, a);
        wr(cmd + 12, dst);
        wr(cmd + 16, 0);
        wr(cmd + 20, b);
        wr(cmd + 24, 0);
        wr(cmd + 28, mode);
        wr(cmd + 32, size);
        fence();
        wr(cmd + 64, 1);
        while rd(cmd + 64) != 0 {}
        if (i + 1) % window == 0 {
            while rd(counter).wrapping_sub(received) < window {}
            received = received.wrapping_add(window);
        }
    }
    fence();
    let cycles = tick().wrapping_sub(start);
    if init {
        return 1;
    }
    for j in 0..size * 2 {
        if rd(LOCAL + j * 4) != pattern(peer % 128, j) {
            return 0;
        }
    }
    cycles
}
fn main() -> tt_bare::Result<()> {
    let mut d = Device::open()?;
    let peers = [
        1, 6, 11, 12, 108, 119, 128, 129, 130, 131, 132, 133, 134, 135,
    ];
    let init = probe(&mut d, &[0; TILES])?;
    assert!(init.iter().all(|x| x[0] == 1));
    match std::env::args().nth(1).as_deref() {
        Some("--concurrent") => return concurrent(&mut d, false),
        Some("--tune") => return concurrent(&mut d, true),
        _ => {}
    }
    println!("from,peer,noc,bytes,window,sample,packets,cycles");
    let one = Tiles::new([0])?;
    for peer in peers {
        for noc in 0..2 {
            for (power, depth) in [(6, 0), (10, 0), (14, 0), (14, 2)] {
                let arg = peer | (noc << 8) | (power << 9) | (depth << 14);
                for sample in 0..11 {
                    let n = probe_on(&mut d, one, &[arg; TILES])?[0][0];
                    assert!(n > 0, "bad data peer={peer} noc={noc}");
                    println!(
                        "0,{peer},{noc},{},{},{sample},256,{n}",
                        1 << power,
                        1 << depth
                    );
                }
            }
        }
    }
    Ok(())
}

// Equal aggregate payload in all cases. Host interval includes start skew,
// validation of the last eight packets and completion polling.
fn concurrent(d: &mut Device, tune: bool) -> tt_bare::Result<()> {
    let initiators = [0, 11, 24, 35, 60, 71, 96, 107];
    let tiles = Tiles::new(initiators)?;
    println!("placement,noc,sample,signal_ns,elapsed_ns,bytes,slowest_cycles,gb_s");
    let bytes = 8u64 * 4096 * 16384;
    let mut measure = |placement: &str, mask: u32, sample: i32| -> tt_bare::Result<u128> {
        let mut args = [0; TILES];
        for (i, t) in initiators.into_iter().enumerate() {
            let b = if placement == "same" { 0 } else { i as u32 };
            let noc = (mask >> i) & 1;
            args[t] = (128 + b) | (noc << 8) | (14 << 9) | (2 << 14) | (1 << 16);
        }
        let output = probe_on(d, tiles, &args)?;
        let stats = d.last_launch();
        let elapsed = (stats.signal + stats.wait).as_nanos();
        assert!(initiators.iter().all(|&i| output[i][0] != 0));
        let slow = output.iter().map(|v| v[0]).max().unwrap();
        println!(
            "{placement},{mask},{sample},{},{elapsed},{bytes},{slow},{}",
            stats.signal.as_nanos(),
            bytes as f64 / elapsed as f64
        );
        Ok(elapsed)
    };
    let mut candidates = vec![0, 255, 170];
    if tune {
        let mut ranks = Vec::new();
        for i in 0..256 {
            let mask = i * 149 % 256;
            ranks.push((measure("search", mask, -1)?, mask));
        }
        ranks.sort_unstable();
        for &(_, mask) in &ranks[..4] {
            if !candidates.contains(&mask) {
                candidates.push(mask);
            }
        }
    }
    for sample in 0..11 {
        for placement in ["same", "striped"] {
            if tune && placement == "same" {
                continue;
            }
            for &mask in &candidates {
                measure(placement, mask, sample)?;
            }
        }
        candidates.rotate_left(1);
    }
    Ok(())
}
