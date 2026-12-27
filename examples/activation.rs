//! P07. Test device FP64 functions against independent reference values.
//! Optional --bench compares the same finite inputs at 1024x1024.
use tt_bare::{Device, Layout, Network, Result, Schedule, Session, Tiles, Unary};

fn reference(op: Unary, count: usize, bench: bool) -> Vec<(f64, f64)> {
    let mut seed = 0xc191620b1ef0be94u64;
    let mut pairs = Vec::new();
    if op == Unary::Gelu {
        let mut values = vec![];
        for line in include_str!("data/gelu.txt").lines() {
            let (x, v) = line.split_once(' ').unwrap();
            let decode = |s| f64::from_bits(u64::from_str_radix(s, 16).unwrap());
            let x = decode(x);
            if !bench || x.abs() <= 4. {
                values.push((x, decode(v)))
            }
        }
        pairs.extend(values.iter().cycle().take(count));
        return pairs;
    }
    let mut inputs = vec![
        0.,
        -0.,
        1.,
        1f64.next_up(),
        1f64.next_down(),
        f64::MIN_POSITIVE,
        f64::MIN_POSITIVE.next_down(),
        f64::from_bits(1),
        f64::from_bits(2),
        f64::MAX,
        -f64::MAX,
        -746.,
        -745.1332191019412,
        -745.1332191019411,
        -744.,
        -10.,
        f64::MAX.ln(),
        f64::MAX.ln().next_down(),
    ];
    for k in -1074..=1023 {
        let t = k as f64 * std::f64::consts::LN_2;
        for x in [t, t.next_up(), t.next_down()] {
            inputs.push(x);
        }
    }
    if bench {
        inputs.clear();
    }
    let mut pre = inputs.into_iter();
    while pairs.len() < count {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let value = if bench {
            (seed as i64) as f64 / i64::MAX as f64 * 4.
        } else if let Some(x) = pre.next() {
            x
        } else if seed & 3 == 0 {
            (seed as i64) as f64 / i64::MAX as f64 * 710.
        } else if seed & 3 == 1 {
            0.5 + seed as f64 / u64::MAX as f64 * 1.5
        } else {
            f64::from_bits(seed.rotate_left(29))
        };
        if !value.is_finite() {
            continue;
        }
        let x = if op == Unary::Sqrt && value != 0. || op == Unary::Log {
            value.abs()
        } else {
            value
        };
        let y = match op {
            Unary::Sqrt => x.sqrt(),
            Unary::Exp => x.exp(),
            Unary::Log => x.ln(),
            Unary::Relu => {
                if x.is_sign_negative() {
                    0.
                } else {
                    x
                }
            }
            _ => unreachable!(),
        };
        if y.is_finite() {
            pairs.push((x, y));
        }
    }
    pairs
}
fn run(s: &Session, shape: [usize; 2], layout: Layout, op: Unary, bench: bool) -> Result<()> {
    let [m, n] = shape;
    let pairs = reference(op, m * n, bench);
    let x = s.tensor(
        shape,
        layout,
        &pairs.iter().map(|p| p.0).collect::<Vec<_>>(),
    )?;
    let check = |trial: usize, which: &str, q: Schedule| -> Result<()> {
        let v = match which {
            "transpose" => x.transpose(),
            "sliced" => x.view().strided_slice(0..m, 0..n, [2, 3])?,
            "broadcast" => x.slice(0..1, 0..n)?.broadcast_to(shape)?,
            _ => x.view(),
        };
        let before = s.traffic();
        let (y, r) = v.unary_with(op, q)?;
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        assert_eq!(y.shape(), v.shape());
        let [p, t] = y.shape();
        let [rs, cs] = v.strides();
        let mut peak = 0;
        let mut changed = 0;
        for (i, z) in y.to_vec()?.into_iter().enumerate() {
            let (a, b) = pairs[v.offset() + i / t * rs + i % t * cs];
            let ulp = z.to_bits().abs_diff(b.to_bits());
            let limit = match op {
                Unary::Gelu => 5,
                Unary::Log | Unary::Exp => 2,
                _ => 0,
            };
            assert!(
                ulp <= limit,
                "{op:?}, input {a:e}, got {z:e}, expected {b:e}, {ulp} ulps"
            );
            peak = peak.max(ulp);
            changed += usize::from(ulp != 0);
        }
        println!(
            "{op:?},{layout:?},{which},{p},{t},{trial},{},{},{},{},{},{},{},{},{changed},{peak},0,0,pass",
            r.tiles.indices().count(),
            r.workers,
            r.max_concurrent_workers,
            r.harts_per_worker,
            r.strips_per_block,
            r.launches,
            r.elapsed.as_nanos(),
            p * t
        );
        Ok(())
    };
    if bench {
        for trial in 0..5 {
            check(trial, "direct", Schedule::auto())?;
        }
    } else {
        check(0, "direct", Schedule::auto())?;
        check(
            0,
            "transpose",
            Schedule::auto()
                .tiles(Tiles::new([5, 11, 33, 52, 93, 111, 119])?)
                .noc(Network::Noc1),
        )?;
        check(0, "sliced", Schedule::auto().noc(Network::Noc0))?;
        if m > 1 && n > 1 {
            check(0, "broadcast", Schedule::auto().noc(Network::Alternate))?;
        }
    }
    Ok(())
}
fn smoke(s: &Session) -> Result<()> {
    let x = s.from_slice([1, 3], &[-1., 0., 4.])?;
    assert!(x.sqrt().is_err());
    assert!(x.log().is_err());
    assert!(x.slice(0..1, 1..2)?.log().is_err());
    assert!(
        s.from_slice([1, 1], &[f64::MAX.ln().next_up()])?
            .exp()
            .is_err()
    );
    let y = x.relu()?.sqrt()?;
    assert_eq!(y.to_vec()?, [0., 0., 2.]);
    assert_eq!(x.gelu()?.shape(), [1, 3]);
    let a = s.from_slice([2, 1], &[1., 4.])?;
    let b = s.from_slice([1, 2], &[4., 16.])?;
    let z = a.matmul(&b)?;
    assert_eq!(z.sqrt()?.to_vec()?, [2., 4., 4., 8.]);
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let bench = std::env::args().any(|a| a == "--bench");
    if !bench {
        smoke(&s)?;
    }
    println!(
        "op,layout,view,m,n,trial,tiles,workers,concurrent,harts_per_worker,strips,launches,ns,verified,nonidentical,max_ulp,upload,download,verification"
    );
    for op in [
        Unary::Relu,
        Unary::Sqrt,
        Unary::Exp,
        Unary::Log,
        Unary::Gelu,
    ] {
        if bench {
            run(&s, [1024, 1024], Layout::Tiled, op, true)?;
        } else {
            for (dims, layout) in [
                ([1, 65537], Layout::Vector),
                ([65955, 1], Layout::Vector),
                ([259, 513], Layout::Tiled),
                ([137, 139], Layout::Left),
                ([143, 129], Layout::Right),
            ] {
                run(&s, dims, layout, op, false)?;
            }
        }
    }
    Ok(())
}
