//! T02. Hold the same number of MADs fixed for the first five cases.
//! The independent lanes have exactly representable increments. No DMA.
use tt_bare::{Device, Result, TILES, Tiles};
#[tt_bare::tile]
mod measure {
    #[trisc1]
    fn run(_: u32, case: u32) -> u32 {
        fn cycles() -> u32 {
            let v: u32;
            unsafe { core::arch::asm!("rdcycle {}", out(reg)v, options(nostack)) }
            v
        }
        let mut dst = unsafe { tt::Dst::acquire() };
        for i in 0..32 {
            dst.write(0, i, 0x3f800000 + i * 0x40000); // 1+i/32
            dst.write(2, i, 0x3f000000); // 1/2
            for j in 0..4 {
                dst.write(4 + 2 * j, i, 0x3f800000 + (j << 23)); // 1,2,4,8
                dst.write(16 + 2 * j, i, 0x7fc00000);
            }
        }
        dst.publish();
        let start = cycles();
        match case {
            0 => {
                sfpu_loop! {
                    let x = load(0); let y = load(2); let a = load(4); let b = load(6); let c = load(8); let d = load(10);
                    unroll(256) {
                        a = mad(x, y, a); b = mad(x, y, b); c = mad(x, y, c); d = mad(x, y, d);
                };
                store(16,a); store(18,b); store(20,c); store(22,d);
                }
            }
            1 => {
                sfpu_loop! {
                    let x = load(0); let y = load(2); let a = load(4); let b = load(6); let c = load(8); let d = load(10);
                    replay(256) {
                        a = mad(x, y, a); b = mad(x, y, b); c = mad(x, y, c); d = mad(x, y, d);
                };
                store(16,a); store(18,b); store(20,c); store(22,d);
                }
            }
            2 => {
                sfpu_loop! {
                    let x = load(0); let y = load(2); let a = load(4); let b = load(6); let c = load(8); let d = load(10);
                    mop(256) {
                        a = mad(x, y, a); b = mad(x, y, b); c = mad(x, y, c); d = mad(x, y, d);
                };
                store(16,a); store(18,b); store(20,c); store(22,d);
                }
            }
            3 => {
                unsafe {
                    tt::configure_mop(0x04000040, 255);
                    core::arch::asm!(
                        ".4byte 0xc00f8001", // 0x7003e000
                        ".4byte 0xc04f8009", // 0x7013e002
                        ".4byte 0xc08f8011", // 0x7023e004
                        ".4byte 0xc0cf8019", // 0x7033e006
                        ".4byte 0xc10f8021", // 0x7043e008
                        ".4byte 0xc14f8029", // 0x7053e00a
                        ".4byte 0x1000010c", // 0x4000043
                        ".4byte 0x10004882", // 0x84001220
                        ".4byte 0x10004cc2", // 0x84001330
                        ".4byte 0x10005102", // 0x84001440
                        ".4byte 0x10005542", // 0x84001550
                        ".4byte 0x6000000",  // 0x1800000
                        ".4byte 0xc8938041", // 0x7224e010
                        ".4byte 0xc8d38049", // 0x7234e012
                        ".4byte 0xc9138051", // 0x7244e014
                        ".4byte 0xc9538059", // 0x7254e016
                        options(nostack)
                    );
                }
            }
            4 => {
                sfpu_loop! {
                    let x = load(0); let y = load(2); let a = load(4);
                    mop(256) {
                        a = mad(x, y, a);
                        a = mad(x, y, a);
                        a = mad(x, y, a);
                        a = mad(x, y, a);
                };
                store(16,a);
                }
            }
            5 => {
                sfpu_loop! {
                    let x = load(0); let y = load(2); let a = load(4); let b = load(6); let c = load(8); let d = load(10);
                    mop(1024) {
                        a = mad(x, y, a); b = mad(x, y, b); c = mad(x, y, c); d = mad(x, y, d);
                        a = mad(x, y, a); b = mad(x, y, b); c = mad(x, y, c); d = mad(x, y, d);
                        a = mad(x, y, a); b = mad(x, y, b); c = mad(x, y, c); d = mad(x, y, d);
                        a = mad(x, y, a); b = mad(x, y, b); c = mad(x, y, c); d = mad(x, y, d);
                };
                store(16,a); store(18,b); store(20,c); store(22,d);
                }
            }
            _ => return 0,
        }
        dst.wait();
        let elapsed = cycles().wrapping_sub(start);
        // Check all active accumulators. The initial values are powers
        // of two and increments are multiples of four.
        for j in 0..if case == 4 { 1 } else { 4 } {
            for i in 0..32 {
                let total = match case {
                    4 => 1024,
                    5 => 4096,
                    _ => 256,
                };
                let expected = (1u32 << j) + (32 + i) * (total / 64);
                let exponent = 31 - expected.leading_zeros();
                let word = ((127 + exponent) << 23) | ((expected << (23 - exponent)) & 0x7fffff);
                if dst.read(16 + 2 * j, i) != word {
                    return 0x80000000 | (j << 8) | i;
                }
            }
        }
        elapsed
    }
}
fn main() -> Result<()> {
    let mut dev = Device::open()?;
    let quick = std::env::args().any(|s| s == "--quick");
    let n = if quick { 1 } else { TILES };
    let tiles = Tiles::new(0..n)?;
    let code = measure_image();
    let stream: Vec<u32> = code
        .bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .map(|v| v.rotate_right(2))
        .collect();
    let mad = [0x84001220, 0x84001330, 0x84001440, 0x84001550];
    assert!(
        stream
            .windows(1024)
            .any(|w| w.iter().copied().eq(mad.into_iter().cycle().take(1024)))
    );
    let hand = [
        0x7003e000, 0x7013e002, 0x7023e004, 0x7033e006, 0x7043e008, 0x7053e00a, 0x4000043,
        0x84001220, 0x84001330, 0x84001440, 0x84001550, 0x1800000, 0x7224e010, 0x7234e012,
        0x7244e014, 0x7254e016,
    ];
    // LLVM may merge equivalent arms.
    assert!(stream.windows(hand.len()).any(|w| w == hand));
    eprintln!(
        "{} B, verified 1024 consecutive MAD instructions and MOP sequence",
        code.bytes().len()
    );
    println!("case,rep,tile,mad_instructions,streams,sequence_words,cycles,verification");
    for rep in 0..if quick { 1 } else { 21 } {
        for step in 0..6 {
            let k = (step + rep) % 6;
            let (name, words) = [
                ("unroll", 1034),
                ("replay", 270),
                ("mop", 16),
                ("hand", 16),
                ("dependent", 14),
                ("peak", 28),
            ][k];
            let out = measure_on(&mut dev, tiles, &[k as u32; TILES])?;
            for (tile, row) in out.iter().enumerate().take(n) {
                let cycles = row[3];
                let count = if k == 5 { 16384 } else { 1024 };
                assert!(
                    cycles >= count && cycles < 1000000,
                    "case {name} tile {tile} {cycles:#x}"
                );
                println!(
                    "{name},{rep},{tile},{count},{},{words},{cycles},pass",
                    if k == 4 { 1 } else { 4 }
                );
            }
        }
    }
    Ok(())
}
