//! B03. Match scalar results and both canaries at each possible tail
//! length. Includes slices that are aligned to 4 bytes but not 16.
use tt_bare::{Device, Result, TILES, Tiles};

#[tt_bare::tile]
mod vector_ops {
    #[trisc2]
    fn all(tile: u32, first: u32) -> u32 {
        fn bits(i: usize, tile: u32) -> (u32, u32) {
            let a = (i as u32 + tile * 67).wrapping_mul(0x9e3779b9) ^ 0x80000000;
            let b = (i as u32).wrapping_mul(0x31415927).rotate_left(tile & 31);
            (a, b)
        }
        fn values(xs: &mut [u32]) -> &mut [f32] {
            unsafe { core::slice::from_raw_parts_mut(xs.as_mut_ptr().cast(), xs.len()) }
        }
        fn signed(xs: &mut [u32]) -> &mut [i32] {
            unsafe { core::slice::from_raw_parts_mut(xs.as_mut_ptr().cast(), xs.len()) }
        }
        let mut x = [0u32; 72];
        let mut y = [0u32; 72];
        let mut z = [0u32; 72];
        let start = first as usize;
        for k in 0..22 {
            for n in 0..=65 {
                let range = start..start + n;
                z.fill(0xd15c0ded);
                let (a, b, c) = (
                    &mut x[range.clone()],
                    &mut y[range.clone()],
                    &mut z[range.clone()],
                );
                for i in 0..n {
                    if k < 17 || k == 21 {
                        (a[i], b[i]) = bits(i, tile);
                    } else {
                        a[i] = 0x3f800000 + ((i as u32 & 63) << 17); // 1 + j/64
                        b[i] = 0x40000000; // 2
                        c[i] = 0x3f800000;
                    }
                }
                match k {
                    0 => rvv!(add, m1, a, b, c),
                    1 => rvv!(add, m2, a, b, c),
                    2 => rvv!(add, m4, a, b, c),
                    3 => rvv!(add, m8, a, b, c),
                    4 => rvv!(sub, m4, a, b, c),
                    5 => rvv!(mul, m4, a, b, c),
                    6 => rvv!(mul_high, m4, a, b, c),
                    7 => rvv!(and, m8, a, b, c),
                    8 => rvv!(or, m8, a, b, c),
                    9 => rvv!(xor, m8, a, b, c),
                    10 => rvv!(shl, m2, a, b, c),
                    11 => rvv!(shr, m2, a, b, c),
                    12 => rvv!(min, m2, a, b, c),
                    13 => rvv!(max, m2, a, b, c),
                    14 => rvv!(min_i, m4, signed(a), signed(b), signed(c)),
                    15 => rvv!(max_i, m4, signed(a), signed(b), signed(c)),
                    16 => rvv!(sar, m4, signed(a), signed(b), signed(c)),
                    17 => rvv!(fadd, m4, values(a), values(b), values(c)),
                    18 => rvv!(fsub, m4, values(a), values(b), values(c)),
                    19 => rvv!(fmul, m4, values(a), values(b), values(c)),
                    20 => rvv!(fmad, m4, values(a), values(b), values(c)),
                    _ => rvv!(add, auto, a, b, c),
                }
                for (i, &v) in z.iter().enumerate() {
                    let expected = if range.contains(&i) {
                        let (x, y) = bits(i - start, tile);
                        let j = (i - start) as u32 & 63;
                        match k {
                            0..=3 | 21 => x.wrapping_add(y),
                            4 => x.wrapping_sub(y),
                            5 => x.wrapping_mul(y),
                            6 => ((x as u64 * y as u64) >> 32) as u32,
                            7 => x & y,
                            8 => x | y,
                            9 => x ^ y,
                            10 => x << (y & 31),
                            11 => x >> (y & 31),
                            12 => x.min(y),
                            13 => x.max(y),
                            14 => (x as i32).min(y as i32) as u32,
                            15 => (x as i32).max(y as i32) as u32,
                            16 => ((x as i32) >> (y & 31)) as u32,
                            17 => 0x40400000 + (j << 16),
                            18 => {
                                let m = 64 - j;
                                let e = 31 - m.leading_zeros();
                                0x80000000 | ((121 + e) << 23) | ((m << (23 - e)) & 0x7fffff)
                            }
                            19 => 0x40000000 + (j << 17),
                            _ if j < 32 => 0x40400000 + (j << 17),
                            _ => 0x40800000 + ((j - 32) << 16),
                        }
                    } else {
                        0xd15c0ded
                    };
                    if v != expected {
                        return 0x80000000 | (k << 20) | ((n as u32) << 8) | i as u32;
                    }
                }
            }
        }
        22 * 66
    }
}
#[tt_bare::tile]
mod vector_stream {
    #[trisc2]
    fn run(tile: u32, job: u32) -> u32 {
        fn time() -> u32 {
            let t;
            unsafe { core::arch::asm!("rdcycle {}",out(reg)t,options(nostack)) }
            t
        }
        let n = (job & 0xffff) as usize;
        let method = job >> 16;
        let region = |k| tt::Local::new(0x10000 + 0x10000u32 * k, 0x5000).unwrap();
        unsafe {
            tt::transfers(tile, |q| {
                let (mut x, mut y, mut z) =
                    q.local3(region(0u32), region(1u32), region(2u32)).unwrap();
                let (a, b, c) = (
                    &mut x.words()[..n],
                    &mut y.words()[..n],
                    &mut z.words()[..n],
                );
                for i in 0..n {
                    a[i] = (i as u32).wrapping_mul(0x9e3779b9).wrapping_add(tile);
                    b[i] = (i as u32).wrapping_mul(257);
                    c[i] = 0;
                }
                let t = time();
                for _ in 0..32 {
                    match method {
                        0 => {
                            for i in 0..n {
                                c[i] = a[i].wrapping_add(b[i])
                            }
                        }
                        1 => rvv!(add, m1, a, b, c),
                        2 => rvv!(add, m2, a, b, c),
                        3 => rvv!(add, m4, a, b, c),
                        4 => rvv!(add, m8, a, b, c),
                        _ => rvv!(add, auto, a, b, c),
                    }
                    core::arch::asm!("", options(nostack));
                }
                let elapsed = time().wrapping_sub(t);
                for i in 0..n {
                    if c[i] != a[i].wrapping_add(b[i]) {
                        return 0x80000000 | i as u32;
                    }
                }
                elapsed
            })
        }
    }
}
fn main() -> Result<()> {
    let mut dev = Device::open()?;
    let short = std::env::args().any(|s| s == "--quick");
    let tiles = if short { Tiles::new([0])? } else { Tiles::ALL };
    for offset in [1, 2, 3, 4] {
        let r = vector_ops_on(&mut dev, tiles, &[offset; TILES])?;
        for (i, out) in r.iter().enumerate().take(if short { 1 } else { TILES }) {
            assert_eq!(
                out[4],
                22 * 66,
                "tile {i}, start {offset}, error code {:08x}",
                out[4]
            );
        }
    }
    eprintln!(
        "{} tiles, 22 cases, lengths 0..65, four alignments and all canaries passed",
        if short { 1 } else { TILES }
    );
    println!("elements,method,rep,tile,repeats,cycles,verification");
    let tiles = if short {
        tiles
    } else {
        Tiles::new([0, 11, 52, 67, 108, 119])?
    };
    for rep in 0..if short { 1 } else { 11 } {
        for n in [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 19, 23, 27, 31, 32, 33,
            35, 37, 41, 45, 51, 59, 63, 64, 65, 81, 93, 117, 127, 128, 256, 512, 1024, 2031, 4096,
            4097,
        ] {
            for i in 0..6 {
                let method = (i + rep) % 6;
                let name = ["scalar", "m1", "m2", "m4", "m8", "auto"][method];
                let r = vector_stream_on(&mut dev, tiles, &[n | ((method as u32) << 16); TILES])?;
                for tile in [0, 11, 52, 67, 108, 119]
                    .into_iter()
                    .take(if short { 1 } else { 6 })
                {
                    let cycles = r[tile][4];
                    assert!(
                        cycles != 0 && cycles < 0x80000000,
                        "{name} n={n} err {cycles:#x}"
                    );
                    println!("{n},{name},{rep},{tile},32,{cycles},pass");
                }
            }
        }
    }
    Ok(())
}
