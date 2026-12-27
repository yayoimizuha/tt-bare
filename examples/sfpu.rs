//! Functional T02. Read and check every lane, including the comparison
//! mask and both optimized and unoptimized paths, with integer and FP inputs.
use tt_bare::{Device, Memory, Result, TILES, Tiles};

#[tt_bare::tile]
mod vectors {
    #[trisc1]
    fn transform(_: u32, count: u32) -> u32 {
        let mut dst = unsafe { tt::Dst::acquire() };
        for batch in 0..count {
            for lane in 0..32 {
                let base = (0x10000 + (batch * 32 + lane) * 32) as *const u32;
                for j in 0..8 {
                    dst.write(2 * j, lane, unsafe { base.add(j as usize).read_volatile() });
                }
            }
            dst.publish();
            sfpu! {
                let a:Sfpu<f32>=load(0);
                let b:Sfpu<f32>=load(2);
                let c=load(4);
                store(16,a+b);
                store(18,a-b);
                store(20,a*b);
                store(22,a*b+c);
                store(24,mad(a,b,c));
                store(26,abs(a));
                store(28,-a);
            }
            sfpu! {
                let a=load(10);
                let b=load(12);
                let mask:Mask=gt(a,b);
                store(30,mask);
                store(32,le(a,b));
                store(34,select(mask,a,b));
                store(36,select(!mask,a,b));
            }
            sfpu! {
                let x=load_bits(6);
                let y=load_bits(8);
                store(38,x+y);
                store(40,x-y);
                store(42,x&y);
                store(44,x|y);
                store(46,x^y);
                store(48,!x);
                store(50,shl(x,13));
                store(52,shr(x,15));
                store(54,mul23_lo(x,y));
                store(56,mul23_hi(x,y));
                let v:SignMag=to_sm(x);
                store(58,v);
                store(60,to_twos(v));
                store(62,float_sm(v));
            }
            sfpu!(64, recip_approx(load(14)));
            sfpu!(66, exp_approx(load(14)));
            sfpu!(68, load(0) * load(2) + load(0) * load(2));
            sfpu_unoptimized!(70, load(0) * load(2) + load(0) * load(2));
            sfpu!(72, (u32(0xffea_1234) + u32(0x1234_5678)) ^ load_bits(6));
            sfpu_unoptimized!(74, (u32(0xffea_1234) + u32(0x1234_5678)) ^ load_bits(6));
            sfpu!(76, from_bits(bits(load(10))));
            sfpu!(78, load(0) * f32(-0.5));
            sfpu_unoptimized!(80, select(gt(load(10), load(12)), load(10), load(12)));
            // Cyclic in-place permutation reads the original values first.
            sfpu! {store(6,load_bits(8));store(8,load_bits(6));}
            sfpu!(82, load_bits(6));
            sfpu!(84, load_bits(8));
            sfpu!(510, load(4));
            dst.wait();
            for lane in 0..32 {
                let base = (0x20000 + (batch * 32 + lane) * 36 * 4) as *mut u32;
                for j in 0..36 {
                    let value = dst.read(if j == 35 { 510 } else { 16 + j * 2 }, lane);
                    unsafe { base.add(j as usize).write_volatile(value) }
                }
            }
        }
        count
    }
}
fn input(i: usize) -> [u32; 8] {
    let rand = |k: u32| {
        let mut x = (i as u32).wrapping_add(0x9e3779b9u32.wrapping_mul(k));
        x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
        x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
        x ^ (x >> 16)
    };
    let small = |k| (rand(k) as i32 % 2001) as f32 / 512.;
    let (a, b, c) = match i % 32 {
        0 => (1. + 1. / 8192., 1. - 1. / 8192., -1.),
        1 => (-0., 1., -0.),
        2 => (-0., -1., 0.),
        _ => (small(1), small(2), small(3)),
    };
    let x = match i % 32 {
        0 => 0,
        1 => 1,
        2 => u32::MAX,
        3 => 0x80000000,
        4 => 0x7fffffff,
        _ => rand(4),
    };
    let (l, r) = match i % 32 {
        0 => (0x80000000, 0),
        1 => (0, 0x80000000),
        2 => (0x7f800000, 0xff800000),
        3 => (0x7fc00001, 0x7fc00002),
        4 => (0xffc00010, 0xff800000),
        5 => (x, x),
        6 => (1, 0),
        _ => (rand(6), rand(7)),
    };
    let arg = if i.is_multiple_of(2) {
        1.
    } else if i.is_multiple_of(5) {
        -1.
    } else {
        (rand(8) as i32 % 8191) as f32 / 4096.
    };
    [
        a.to_bits(),
        b.to_bits(),
        c.to_bits(),
        x,
        rand(5),
        l,
        r,
        arg.to_bits(),
    ]
}
fn check(i: usize, got: &[u32], errors: &mut [f32; 2]) -> usize {
    let [a, b, c, x, y, l, r, t] = input(i);
    let (a, b, c, t) = (
        f32::from_bits(a),
        f32::from_bits(b),
        f32::from_bits(c),
        f32::from_bits(t),
    );
    let gt = f32::from_bits(l).total_cmp(&f32::from_bits(r)).is_gt();
    let mask = if gt { u32::MAX } else { 0 };
    let p = (x & 0x7fffff) as u64 * (y & 0x7fffff) as u64;
    let sm = if (x as i32) < 0 {
        x.wrapping_neg() | 0x80000000
    } else {
        x
    };
    let sm_float = if sm >> 31 == 1 {
        -((sm & 0x7fff_ffff) as f32)
    } else {
        sm as f32
    };
    let mul = a * b;
    let expected = [
        (a + b).to_bits(),
        (a - b).to_bits(),
        mul.to_bits(),
        (mul + c).to_bits(),
        a.mul_add(b, c).to_bits(),
        a.abs().to_bits(),
        (-a).to_bits(),
        mask,
        !mask,
        if gt { l } else { r },
        if gt { r } else { l },
        x.wrapping_add(y),
        x.wrapping_sub(y),
        x & y,
        x | y,
        x ^ y,
        !x,
        x << 13,
        x >> 15,
        p as u32 & 0x7fffff,
        (p >> 23) as u32,
        sm,
        x,
        sm_float.to_bits(),
        got[24],
        got[25],
        (mul + mul).to_bits(),
        (mul + mul).to_bits(),
        0xffea1234u32.wrapping_add(0x12345678) ^ x,
        0xffea1234u32.wrapping_add(0x12345678) ^ x,
        l,
        (-0.5 * a).to_bits(),
        if gt { l } else { r },
        y,
        x,
        c.to_bits(),
    ];
    for (j, &word) in expected.iter().enumerate() {
        assert_eq!(
            got[j],
            word,
            "index {i} offset {} input {:08x?}, got {:08x} expected {word:08x}",
            16 + 2 * j,
            input(i),
            got[j]
        );
    }
    for (j, (v, bound)) in [(1. / t, 0.0057), (t.exp(), 0.023)].into_iter().enumerate() {
        let z = f32::from_bits(got[24 + j]);
        if z == v {
            continue;
        }
        let err = (z / v - 1.).abs();
        assert!(
            err < bound,
            "index {i} approximate {j}, x={t}, got {z} expected {v}"
        );
        errors[j] = errors[j].max(err);
    }
    usize::from(got[3] != got[4])
}
fn main() -> Result<()> {
    let mut dev = Device::open()?;
    let quick = std::env::args().any(|a| a == "--quick");
    let n = if quick { 1 } else { TILES };
    let batches = if quick { 2 } else { 32 };
    let count = 32 * batches;
    let mut errors = [0.; 2];
    let mut different = 0;
    for tile in 0..n {
        let data: Vec<_> = (tile * count..(tile + 1) * count)
            .flat_map(input)
            .flat_map(u32::to_le_bytes)
            .collect();
        unsafe { dev.write_memory(Memory::L1(tile), 0x10000, &data)? }
    }
    let out = vectors_on(&mut dev, Tiles::new(0..n)?, &[batches as u32; TILES])?;
    let mut data = vec![0u8; 36 * 4 * count];
    for (tile, row) in out.iter().enumerate().take(n) {
        assert_eq!(row[3], batches as u32);
        unsafe { dev.read_memory(Memory::L1(tile), 0x20000, &mut data)? }
        for (j, chunk) in data.as_chunks::<{ 36 * 4 }>().0.iter().enumerate() {
            let got = chunk
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(u32::from_le_bytes)
                .collect::<Vec<_>>();
            different += check(tile * count + j, &got, &mut errors);
        }
    }
    assert!(different > 0);
    println!(
        "{n} tiles, {} samples x 36 outputs passed, {different} explicit MAD differences, max relative errors reciprocal={} exponential={}",
        count * n,
        errors[0],
        errors[1]
    );
    Ok(())
}
