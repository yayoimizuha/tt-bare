//! P06. Arithmetic references constructed without the tt-bare encoders.
use tt_bare::{BfpRounding, DType, Device, Order, Result, Schedule, Session, Storage};

fn table(m: u32, bias: i32, maximum: u32) -> Vec<f64> {
    let unit = 1 << m;
    (0..=maximum)
        .map(|code| {
            let e = (code / unit) as i32;
            let frac = (code % unit) as f64 / unit as f64;
            (f64::from(e != 0) + frac) * 2f64.powi(e.max(1) - bias)
        })
        .collect()
}

fn verify(s: &Session, d: DType, policy: BfpRounding, src: &[f64], want: &[f64]) -> Result<()> {
    let x = s.from_slice([1, src.len()], src)?;
    let layout = Storage::new(Order::RowMajor).rounding(policy);
    let before = s.traffic();
    let (y, pack) = x.cast_with(d, layout, Schedule::auto())?;
    let (z, unpack) = y.to_tensor_with(Schedule::auto())?;
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    let got = z.to_vec()?;
    assert_eq!(got.len(), want.len());
    for (i, (&a, &b)) in got.iter().zip(want).enumerate() {
        assert_eq!(
            a.to_bits(),
            b.to_bits(),
            "{d:?} {policy:?} pos {i} input {:e} got {a:e} expected {b:e}",
            src[i]
        );
    }
    println!(
        "{d:?},{policy:?},{},{},{},0,0,pass",
        src.len(),
        pack.elapsed.as_nanos(),
        unpack.elapsed.as_nanos()
    );
    Ok(())
}
fn nearest(s: &Session, d: DType, values: &[f64]) -> Result<()> {
    let mut input = Vec::new();
    let mut want = Vec::new();
    for sign in [-1., 1.] {
        for (i, pair) in values.windows(2).enumerate() {
            let mid = (pair[0] + pair[1]) * 0.5;
            let tie = pair[i % 2];
            input.extend([
                pair[0] * sign,
                mid.next_down() * sign,
                mid * sign,
                mid.next_up() * sign,
            ]);
            want.extend([pair[0] * sign, pair[0] * sign, tie * sign, pair[1] * sign]);
        }
        let max = values[values.len() - 1] * sign;
        input.extend([max, sign * f64::MAX]);
        want.extend([max, max]);
    }
    verify(s, d, BfpRounding::NearestEven, &input, &want)
}
fn bf_nearest(x: f64, bf: &[f64]) -> usize {
    let hi = bf.partition_point(|&v| v < x);
    if hi == 0 {
        return hi;
    }
    if hi == bf.len() {
        return hi - 1;
    }
    let mid = (bf[hi] + bf[hi - 1]) * 0.5;
    if x > mid || (x == mid && hi % 2 == 0) {
        hi
    } else {
        hi - 1
    }
}
fn block_values(values: &[f64], bf: &[f64], width: u32, packer: bool) -> Vec<f64> {
    let mut out = Vec::with_capacity(values.len());
    let cap = ((1 << (width - 1)) - 1) as f64;
    for g in values.chunks(16) {
        let codes: Vec<_> = g.iter().map(|x| bf_nearest(x.abs(), bf)).collect();
        let exp = if packer {
            (*codes.iter().max().unwrap() / 128) as i32 - 127
        } else {
            let peak = g.iter().map(|x| x.abs()).fold(0f64, f64::max);
            let mut e = -127;
            while e < 127 && peak >= 2f64.powi(e + 1) {
                e += 1;
            }
            e
        };
        let unit = 2f64.powi(exp - width as i32 + 2);
        for (&x, &code) in g.iter().zip(&codes) {
            let mag = if packer {
                // The packer interprets exponent zero with no implicit bit.
                let normalized = if code < 128 { bf[code] * 0.5 } else { bf[code] };
                let narrow = (normalized / 2f64.powi(exp - 6)).round().min(127.);
                if width == 4 {
                    (narrow / 16.).floor()
                } else {
                    narrow
                }
            } else {
                (x.abs() / unit).round_ties_even().min(cap)
            };
            out.push(if mag == 0. {
                0.
            } else {
                (mag * unit).copysign(x)
            });
        }
    }
    out
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    println!("dtype,bfp_rounding,verified,pack_ns,unpack_ns,upload,download,verification");
    let bf = table(7, 127, 0x7f7f);
    nearest(&s, DType::F16, &table(10, 15, 0x7bff))?;
    nearest(&s, DType::Bf16, &bf)?;
    nearest(&s, DType::F8E4M3Fn, &table(3, 7, 126))?;
    let mut values = Vec::new();
    for e in -134..=130 {
        let scale = 2f64.powi(e);
        for i in 0..128 {
            let mid = (i as f64 + 0.5) / 64.;
            values.extend([
                0.,
                -0.,
                scale,
                -scale,
                scale * mid,
                -scale * mid,
                scale * mid.next_up(),
                scale * mid.next_down(),
                -scale * mid.next_down(),
                -scale * mid.next_up(),
                scale / 4.,
                scale * 0.25,
                scale * 1.75,
                scale * 1.9921875,
                scale * 0.03125,
                -scale * 0.3125,
            ]);
        }
    }
    values.extend([f64::MAX, f64::MIN, f64::from_bits(1), -f64::from_bits(1)]);
    for (width, d) in [(4, DType::Bfp4), (8, DType::Bfp8)] {
        for mode in [BfpRounding::NearestEven, BfpRounding::Packer] {
            let want = block_values(&values, &bf, width, mode == BfpRounding::Packer);
            verify(&s, d, mode, &values, &want)?;
        }
    }
    for d in [
        DType::F64,
        DType::F32,
        DType::I8,
        DType::U8,
        DType::I16,
        DType::U16,
        DType::I32,
        DType::U32,
    ] {
        let want: Vec<_> = values
            .iter()
            .map(|&x| match d {
                DType::F32 => (x as f32).clamp(-f32::MAX, f32::MAX) as f64,
                DType::I8 => x as i8 as f64,
                DType::U8 => x as u8 as f64,
                DType::I16 => x as i16 as f64,
                DType::U16 => x as u16 as f64,
                DType::I32 => x as i32 as f64,
                DType::U32 => x as u32 as f64,
                _ => x,
            })
            .collect();
        verify(&s, d, BfpRounding::NearestEven, &values, &want)?;
    }
    Ok(())
}
