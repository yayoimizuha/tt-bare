//! Hardware-only FP64 checks. Timings exclude explicit uploads and downloads.
use std::time::Instant;
use tt_bare::{Device, Result, Session, TILES, Tiles};

#[tt_bare::tile]
mod lanes {
    #[trisc1]
    fn check(_: u32, _: u32) -> u32 {
        let mut d = unsafe { tt::Dst::acquire() };
        for i in 0..32 {
            d.write(0, i, 0x3f800000 + i * 0x10000);
        }
        d.publish();
        sfpu! {
            let x=load(0);
            let a=x*x;
            store(2,a+x*x);
            store(4,select(gt(x,f32(1.125)),x,-x));
            store(6,shl(bits(x)^u32(0),0));
        }
        d.wait();
        let mut errors = 0;
        for i in 0..32 {
            // x=(128+i)/128. Both the product and sum are exact here.
            let square = (128 + i) * (128 + i);
            let x = 0x3f800000 + i * 0x10000;
            errors += u32::from(d.read(2, i) != 0x40000000 + (square - 16384) * 512);
            errors += u32::from(d.read(4, i) != if i > 16 { x } else { x | 0x80000000 });
            errors += u32::from(d.read(6, i) != x);
        }
        errors
    }
}

fn timed<T>(s: &Session, name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let before = s.traffic();
    let t = Instant::now();
    let y = f()?;
    println!("{name} {:?}", t.elapsed());
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    Ok(y)
}
fn check(y: &[f64], len: usize, reference: impl Fn(usize) -> f64, ulps: u64) {
    assert_eq!(y.len(), len);
    for (i, &a) in y.iter().enumerate() {
        let b = reference(i);
        assert!(
            a.is_finite() && a.to_bits().abs_diff(b.to_bits()) <= ulps,
            "{i}: {a} expected {b}"
        );
    }
}
fn matrix(s: &Session, m: usize, n: usize) -> Result<()> {
    println!("shape {m} x {n}");
    let a: Vec<_> = (0..m * n).map(|i| ((i % 98) as f64 - 48.5) / 8.).collect();
    let x = s.from_slice([m, n], &a)?;
    let up = s.from_slice([1, n], &vec![0.5; n])?;
    let silu = |v: f64| v / (1. + (-v).exp());
    macro_rules! compare {
        ($op:expr,$reference:expr,$tol:expr) => {
            check(
                &timed(s, stringify!($op), || $op)?.to_vec()?,
                a.len(),
                $reference,
                $tol,
            )
        };
    }
    compare!(x.silu(), |i| silu(a[i]), 4);
    compare!(x.swiglu(&up), |i| silu(a[i]) * 0.5, 4);
    compare!(x.abs(), |i| a[i].abs(), 0);
    compare!(x.neg(), |i| -a[i], 0);
    compare!(x.clamp(-2., 3.), |i| a[i].clamp(-2., 3.), 0);
    compare!(x.recip(), |i| 1. / a[i], 0);
    for axis in 0..3 {
        let groups = [n, m, 1][axis];
        let width = a.len() / groups;
        let mut sums = vec![0.; groups];
        let mut squares = vec![0.; groups];
        for (i, &v) in a.iter().enumerate() {
            let g = [i % n, i / n, 0][axis];
            sums[g] += v;
            squares[g] += v * v;
        }
        // Small dyadic inputs make both raw moments exact before division.
        let mean = |g: usize| sums[g] / width as f64;
        let y = timed(s, "mean", || {
            if axis == 2 {
                x.mean()
            } else {
                x.mean_dim(axis)
            }
        })?;
        check(&y.to_vec()?, groups, mean, 1);
        let y = timed(s, "variance", || {
            if axis == 2 {
                x.variance()
            } else {
                x.variance_dim(axis)
            }
        })?;
        check(
            &y.to_vec()?,
            groups,
            |g| squares[g] / width as f64 - mean(g) * mean(g),
            6,
        );
    }
    let scale: Vec<_> = a
        .chunks_exact(n)
        .map(|row| {
            1. / (row.iter().map(|v| (v + 0.5) * (v + 0.5)).sum::<f64>() / n as f64 + 1e-6).sqrt()
        })
        .collect();
    compare!(
        x.fused_residual_rms_norm(&up, 1e-6),
        |i| (a[i] + 0.5) * scale[i / n],
        3
    );
    let angles: Vec<_> = (0..m * n / 2)
        .map(|i| (i as f64 * 0.01).sin_cos())
        .collect();
    let table = |f: fn(&(f64, f64)) -> f64| {
        s.from_slice([m, n / 2], &angles.iter().map(f).collect::<Vec<_>>())
    };
    let (sin, cos) = (table(|x| x.0)?, table(|x| x.1)?);
    compare!(
        x.rope(&cos, &sin),
        |i| {
            let (s, c) = angles[i / 2];
            if i % 2 == 0 {
                a[i] * c - a[i + 1] * s
            } else {
                a[i - 1] * s + a[i] * c
            }
        },
        0
    );
    for k in [1, 3, 8] {
        let (v, idx) = timed(s, "topk", || x.topk(k))?;
        let (v, idx) = (v.to_vec()?, idx.to_vec()?);
        for (r, row) in a.chunks_exact(n).enumerate() {
            let mut cols: Vec<_> = (0..n).collect();
            cols.sort_by(|&i, &j| row[j].partial_cmp(&row[i]).unwrap());
            for j in 0..k {
                assert_eq!(
                    (v[r * k + j], idx[r * k + j]),
                    (row[cols[j]], cols[j] as f64)
                );
            }
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let mut card = Device::open()?;
    let start = Instant::now();
    let out = lanes_on(&mut card, Tiles::new(0..1)?, &[0; TILES])?;
    println!("SFPU {:?}", start.elapsed());
    assert_eq!(out[0][3], 0);
    let s = card.into_session();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(s.from_slice([1, 1], &[bad]).is_err());
    }
    for v in [0., -0., f64::from_bits(1)] {
        assert!(s.from_slice([1, 1], &[v])?.recip().is_err());
    }
    let a = [f64::MAX, -f64::MAX, f64::MIN_POSITIVE, -f64::MIN_POSITIVE];
    let x = s.from_slice([1, 4], &a)?;
    check(
        &timed(&s, "extreme reciprocal", || x.recip())?.to_vec()?,
        4,
        |i| 1. / a[i],
        0,
    );
    let x = s.from_slice([1, 3], &[1e16, 1., -1e16])?;
    assert_eq!(x.mean()?.to_vec()?, [1. / 3.]);
    let x = s.from_slice([1, 3], &[1e16, 1e16 + 2., 1e16 + 4.])?;
    assert_eq!(x.variance()?.to_vec()?, [8. / 3.]);
    assert!(x.topk(0).is_err() && x.topk(4).is_err());
    assert!(x.clamp(1., -1.).is_err() && x.clamp(f64::NAN, 1.).is_err());
    assert!(x.mean_dim(2).is_err() && x.variance_dim(2).is_err());
    assert!(x.rope(&x, &x).is_err());
    let tiny = f64::from_bits(1);
    let v = [-tiny, -0., 0., tiny, tiny];
    let t = s.from_slice([5, 1], &v)?;
    check(&t.neg()?.to_vec()?, 5, |i| -v[i], 0);
    check(&t.abs()?.to_vec()?, 5, |i| v[i].abs(), 0);
    let (values, indices) = t.transpose().topk(5)?;
    assert_eq!(indices.to_vec()?, [3., 4., 1., 2., 0.]);
    check(&values.to_vec()?, 5, |i| [tiny, tiny, -0., 0., -tiny][i], 0);
    let z = s.from_slice([1, 2], &[0., 0.])?;
    assert!(z.fused_residual_rms_norm(&z, 0.).is_err());
    matrix(&s, 131, 258)?;
    matrix(&s, 1025, 1026)
}
