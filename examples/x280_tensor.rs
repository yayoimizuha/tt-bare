//! X07. Run only on an exclusive P150a with the tt-bare X280 monitor booted.
use tt_bare::{Device, Normalization as Op, Result, Session, Unary};

fn smoke(s: &Session) -> Result<()> {
    assert!(unsafe { s.x280_tensors(0) }.is_err());
    let mut engine = unsafe { s.x280_tensors(1)? };
    assert_eq!(engine.mask(), 1);
    engine.set_profiling(true);
    println!(
        "ready code={} setup={:?}",
        engine.code_bytes(),
        engine.setup_time()
    );
    let a: Vec<_> = (0..257).map(|i| (i as f64 - 100.) * 0.125).collect();
    let x = s.from_slice([1, 257], &a)?;
    let (y, r) = engine.unary(&x, Unary::Copy)?;
    assert_eq!(y.to_vec()?, a);
    assert!(r.reused);
    println!("copy {r:?}");
    assert!(engine.unary(&x, Unary::Sqrt).is_err());
    let (y, r) = engine.unary(&x, Unary::Abs)?;
    assert_eq!(y.to_vec()?, a.iter().map(|v| v.abs()).collect::<Vec<_>>());
    println!("abs {r:?}");
    let (z, r) = engine.unary(&y, Unary::Sqrt)?;
    assert_eq!(
        z.to_vec()?,
        a.iter().map(|v| v.abs().sqrt()).collect::<Vec<_>>()
    );
    println!("sqrt {r:?}");
    let (z, r) = engine.normalize(&x, 1, Op::Softmax)?;
    assert_eq!(z.to_vec()?, x.softmax(1)?.to_vec()?);
    println!("softmax {r:?}");
    let row = s.from_slice([3, 3], &[1., 0., 1., -0., 4., 5., 0., 2., 3.])?;
    let (e, r) = engine.unary(&row, Unary::Exp)?;
    assert_eq!(e.to_vec()?, row.exp()?.to_vec()?);
    println!("exp {r:?}");
    let op = Op::LayerNorm { eps: 1e-5 };
    let (v, r) = engine.normalize(&row, 1, op)?;
    assert_eq!(v.to_vec()?, row.layer_norm(1e-5)?.to_vec()?);
    assert_eq!(
        v.sum_dim(1)?.to_vec()?,
        row.layer_norm(1e-5)?.sum_dim(1)?.to_vec()?
    );
    println!("layer {r:?}");
    Ok(())
}

use tt_bare::{Layout, Network, Schedule, Tiles, View, X280TensorCache as Cache, X280TensorEngine};
fn vectorized() -> bool {
    !std::env::args().any(|v| v == "--scalar")
}
fn cache() -> Cache {
    if std::env::args().any(|v| v == "--work") {
        Cache::Work
    } else if std::env::args().any(|v| v == "--inputs") {
        Cache::Inputs
    } else if std::env::args().any(|v| v == "--output") {
        Cache::InputsAndOutput
    } else {
        Cache::Lim
    }
}
#[derive(Debug, Clone, Copy)]
enum Kind {
    Unary(Unary),
    Norm(Op, usize),
}
use Kind::{Norm as N, Unary as F};
use Unary::{Copy, Exp, Gelu, Log, Sqrt};
const LAYER: Op = Op::LayerNorm { eps: 1e-5 };
const RMS: Op = Op::RmsNorm { eps: 1e-5 };

fn compare(
    s: &Session,
    engine: &X280TensorEngine<'_>,
    x: View<'_, '_>,
    kind: Kind,
    label: &str,
    repeats: usize,
) -> Result<()> {
    let [m, n] = x.shape();
    let begin = std::time::Instant::now();
    let (refout, base) = s.measure_tensix(|| match kind {
        F(op) => x.unary_with(op, Schedule::auto()).map(|r| r.0),
        N(op, axis) => x.normalize_with(axis, op, Schedule::auto()).map(|r| r.0),
    })?;
    let base_wall = begin.elapsed();
    let expected = refout.to_vec()?;
    let (name, axis) = match kind {
        F(op) => (format!("{op:?}"), 1),
        N(op, axis) => (
            match op {
                Op::Softmax => "Softmax",
                Op::LayerNorm { .. } => "Layer",
                Op::RmsNorm { .. } => "Rms",
            }
            .into(),
            axis,
        ),
    };
    for trial in 0..repeats {
        let before = s.traffic();
        let (y, r) = match kind {
            F(op) => engine.unary(x, op)?,
            N(op, axis) => engine.normalize(x, axis, op)?,
        };
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        assert_eq!(y.shape(), x.shape());
        assert_eq!(r.mask & engine.mask(), r.mask);
        assert!(r.reused);
        let got = y.to_vec()?;
        let mut peak = 0u64;
        for (i, (&a, &b)) in expected.iter().zip(&got).enumerate() {
            let d = a.to_bits().abs_diff(b.to_bits());
            peak = peak.max(d);
            assert_eq!(
                d, 0,
                "{name}, {label}, {m}x{n}, axis {axis} index {i} got {b:e}, ref {a:e}"
            );
        }
        println!(
            "{label},{name},{m},{n},{axis},{trial},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{peak},0,0,{:?},{},{},{},{},{},{},pass",
            engine.mask(),
            r.mask,
            r.mask.count_ones(),
            r.jobs,
            engine.setup_time().as_nanos(),
            engine.reused(),
            r.reused,
            r.profiled,
            r.elapsed.as_nanos(),
            r.materialize[0].as_nanos(),
            r.materialize[1].as_nanos(),
            r.prepare.as_nanos(),
            r.dispatch.as_nanos(),
            r.collect.as_nanos(),
            r.read.as_nanos(),
            r.compute.as_nanos(),
            r.write.as_nanos(),
            base.elapsed.as_nanos(),
            m * n,
            r.cache,
            r.vectorized,
            base_wall.as_nanos(),
            r.tensix_rows,
            r.tensix_workers,
            r.tensix.as_nanos(),
            r.tensix_active.as_nanos()
        );
    }
    Ok(())
}
fn check(s: &Session) -> Result<()> {
    let mut engine = unsafe { s.x280_tensors(u16::MAX)? };
    engine.set_profiling(true);
    engine.set_cache(cache());
    engine.set_vectorized(vectorized());
    for ([m, n], layout) in [
        ([1, 1], Layout::Vector),
        ([1, 257], Layout::Vector),
        ([259, 1], Layout::Vector),
        ([1, 2093], Layout::Vector),
        ([130, 159], Layout::Left),
        ([257, 130], Layout::Right),
        ([133, 243], Layout::Tiled),
        ([129, 2048], Layout::Tiled),
        ([69, 2049], Layout::Tiled),
    ] {
        if layout == Layout::Vector && matches!(cache(), Cache::Inputs | Cache::InputsAndOutput) {
            continue;
        }
        let a: Vec<_> = (0..m * n)
            .map(|j| ((j * 197 + 5) % 173) as f64 / 43. + 0.0625)
            .collect();
        let x = s.tensor([m, n], layout, &a)?;
        let kind = format!("{layout:?}");
        for op in [
            F(Copy),
            F(Sqrt),
            F(Exp),
            F(Log),
            F(Gelu),
            N(Op::Softmax, 1),
            N(LAYER, 1),
            N(RMS, 1),
            N(LAYER, 0),
        ] {
            compare(s, &engine, x.view(), op, &kind, 1)?;
        }
        if m > 1 && n > 1 {
            compare(s, &engine, x.transpose(), F(Gelu), "transpose", 1)?;
            compare(
                s,
                &engine,
                x.view().strided_slice(0..m, 2..n, [3, 2])?,
                N(Op::Softmax, 1),
                "slice",
                1,
            )?;
        }
    }
    verify_ranges(s, &engine)?;
    if matches!(cache(), Cache::Inputs | Cache::InputsAndOutput) {
        let short = s.from_slice([1, 2], &[1., 2.])?;
        assert!(engine.unary(&short, Unary::Copy).is_err());
        return Ok(());
    }
    for i in 1..=32 {
        // Force every partial VL with gather indices above VL-1.
        let v = (0..i)
            .map(|j| if j & 1 == 0 { 7.9375 } else { -7.03125 })
            .collect::<Vec<_>>();
        let x = s.from_slice([1, i], &v)?;
        compare(s, &engine, x.view(), F(Gelu), "tail", 1)?;
    }
    let mut edges = vec![
        f64::from_bits(1),
        f64::MIN_POSITIVE,
        f64::MAX,
        1.,
        1f64.next_up(),
    ];
    for op in [Sqrt, Log] {
        compare(
            s,
            &engine,
            s.from_slice([1, edges.len()], &edges)?.view(),
            F(op),
            "edge",
            1,
        )?;
    }
    edges.extend([0., -0., -f64::MAX, -38., -37., -1.]);
    for op in [
        F(Gelu),
        F(Unary::Relu),
        F(Unary::Neg),
        F(Unary::Abs),
        N(RMS, 1),
        N(LAYER, 1),
        N(Op::Softmax, 1),
    ] {
        compare(
            s,
            &engine,
            s.from_slice([1, edges.len()], &edges)?.view(),
            op,
            "edge",
            1,
        )?;
    }
    for line in include_str!("data/normalize.txt").lines() {
        let row: Vec<_> = line
            .split_whitespace()
            .map(|s| f64::from_bits(u64::from_str_radix(s, 16).unwrap()))
            .collect();
        let n = (row.len() - 1) / 4;
        let x = s.from_slice([1, n], &row[1..=n])?;
        let eps = row[0];
        for op in [Op::Softmax, Op::LayerNorm { eps }, Op::RmsNorm { eps }] {
            compare(s, &engine, x.view(), N(op, 1), "oracle", 1)?;
        }
    }
    let a = s.from_slice([13, 1], &[1.; 13])?;
    let b = s.from_slice([1, 23], &[1.; 23])?;
    let y = a.matmul(&b)?;
    compare(s, &engine, y.view(), F(Gelu), "output", 1)?;
    let bad = s.from_slice([1, 2], &[1., -1.])?;
    for op in [Log, Sqrt] {
        assert!(engine.unary(&bad, op).is_err());
    }
    assert!(engine.normalize(&bad, 2, LAYER).is_err());
    for mask in [1, 0x8421, 0x1111, 0xa280, 0xffff] {
        let mut e = unsafe { s.x280_tensors(mask)? };
        e.set_vectorized(vectorized());
        let v = bad.broadcast_to([128, 2])?;
        compare(s, &e, v, F(Gelu), "broadcast", 1)?;
    }
    Ok(())
}
fn verify_ranges(s: &Session, engine: &X280TensorEngine<'_>) -> Result<()> {
    let (m, n) = (33, 2177);
    let make = |a: &[f64]| {
        s.from_slice(
            [m, n],
            &a.iter().copied().cycle().take(m * n).collect::<Vec<_>>(),
        )
    };
    let mut seed = 0xecd8b1719e4a15b3u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut positive = vec![
        f64::from_bits(1),
        f64::MIN_POSITIVE.next_down(),
        f64::MIN_POSITIVE,
        f64::MAX,
    ];
    for p in [1., std::f64::consts::SQRT_2, 2.] {
        positive.extend([p.next_down(), p, p.next_up()]);
    }
    while positive.len() < m * n {
        positive.push(f64::from_bits(random() % f64::MAX.to_bits() + 1));
    }
    let x = make(&positive)?;
    for op in [Log, Sqrt] {
        compare(s, engine, x.view(), F(op), "positive", 1)?;
    }
    let mut a = vec![
        0.,
        -0.,
        -f64::MAX,
        -746.,
        -745.,
        -700.,
        (-700f64).next_down(),
        700.,
        700f64.next_up(),
        f64::MAX.ln(),
    ];
    for k in -1074..=1023 {
        let b = k as f64 * std::f64::consts::LN_2;
        a.extend([b.next_down(), b, b.next_up()]);
    }
    while a.len() < m * n {
        a.push((random() as i64) as f64 / i64::MAX as f64 * 700.);
    }
    let x = make(&a)?;
    compare(s, engine, x.view(), F(Exp), "signed", 1)?;
    compare(s, engine, x.view(), N(Op::Softmax, 1), "shifted", 1)?;
    let mut a = vec![
        1e-17f64.next_down(),
        1e-17,
        1e-17f64.next_up(),
        8f64.next_down(),
        8.,
    ];
    while a.len() < m * n {
        a.push((random() as i64) as f64 / i64::MAX as f64 * 8.);
    }
    compare(s, engine, make(&a)?.view(), F(Gelu), "signed", 1)?;
    let pairs = include_str!("data/gelu.txt")
        .lines()
        .map(|line| {
            let (x, y) = line.split_once(' ').unwrap();
            (
                f64::from_bits(u64::from_str_radix(x, 16).unwrap()),
                u64::from_str_radix(y, 16).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    let x = make(&pairs.iter().map(|p| p.0).collect::<Vec<_>>())?;
    compare(s, engine, x.view(), F(Gelu), "oracle", 1)?;
    let result = engine.unary(&x, Gelu)?.0.to_vec()?;
    for ((x, y), value) in pairs.iter().cycle().zip(result) {
        assert!(y.abs_diff(value.to_bits()) <= 5, "GELU({x:?}) = {value:?}");
    }
    let bad = make(&[1., 800.])?;
    assert!(engine.unary(&bad, Exp).is_err());
    Ok(())
}
fn split_check(s: &Session) -> Result<()> {
    let mut e = unsafe { s.x280_tensors(0xffff)? };
    let q = Schedule::auto()
        .tiles(Tiles::new(0..32)?)
        .noc(Network::Noc1);
    e.set_cache(cache());
    e.set_profiling(true);
    e.set_vectorized(vectorized());
    let short = s.from_slice([1, 133], &[1.; 133])?;
    e.set_tensix_rows(128, q);
    assert!(e.unary(&short, Exp).is_err());
    drop(short);
    for (m, n, layout) in [
        (129, 129, Layout::Tiled),
        (256, 255, Layout::Left),
        (340, 513, Layout::Right),
        (255, 2051, Layout::Tiled),
    ] {
        let a = (0..m * n)
            .map(|j| ((j * 91 + 17) % 227) as f64 / 36. + 0.25)
            .collect::<Vec<_>>();
        let x = s.tensor([m, n], layout, &a)?;
        for rows in [1, 127, m.next_multiple_of(128)] {
            e.set_tensix_rows(rows, q);
            assert!(e.unary(&x, Exp).is_err());
        }
        e.set_tensix_rows(128, q);
        for op in [
            F(Copy),
            F(Unary::Neg),
            F(Unary::Abs),
            F(Unary::Relu),
            F(Exp),
            F(Log),
            F(Sqrt),
            F(Gelu),
            N(Op::Softmax, 1),
            N(LAYER, 1),
            N(RMS, 1),
            N(Op::Softmax, 0),
            N(LAYER, 0),
        ] {
            compare(s, &e, x.view(), op, &format!("{layout:?}"), 1)?;
        }
        compare(s, &e, x.transpose(), F(Log), "transpose", 1)?;
        compare(
            s,
            &e,
            x.slice(0..129, 1..n)?.broadcast_to([129, n - 1])?,
            F(Gelu),
            "slice",
            1,
        )?;
    }
    // A rejection by either side must drain the other side's jobs.
    for i in [0, 129] {
        let mut a = vec![1.; 256 * 133];
        a[i * 133] = -1.;
        let x = s.from_slice([256, 133], &a)?;
        assert!(e.unary(&x, Sqrt).is_err());
        compare(s, &e, x.view(), F(Exp), "after-error", 1)?;
    }
    e.set_tensix_rows(0, q);
    compare(
        s,
        &e,
        s.from_slice([17, 20], &[1.; 340])?.view(),
        F(Exp),
        "clear",
        1,
    )?;
    Ok(())
}
fn balanced(s: &Session, fresh: bool) -> Result<()> {
    let mut e = unsafe { s.x280_tensors(0xffff)? };
    e.set_cache(Cache::Inputs);
    let shapes = if fresh {
        &[
            (645usize, 1377usize),
            (1027, 593),
            (1536, 1536),
            (2113, 1019),
        ][..]
    } else {
        &[
            (1024, 1024),
            (513, 575),
            (785, 1281),
            (1536, 768),
            (1929, 2048),
        ][..]
    };
    for &(m, n) in shapes {
        let mut seed = 0x3de0c92b16653a1bu64;
        let x = s.from_slice(
            [m, n],
            &(0..m * n)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    seed as f64 / u64::MAX as f64 * 4. + 0.0625
                })
                .collect::<Vec<_>>(),
        )?;
        for op in [
            F(Exp),
            F(Log),
            F(Sqrt),
            F(Gelu),
            N(Op::Softmax, 1),
            N(LAYER, 1),
            N(RMS, 1),
        ] {
            e.set_tensix_rows(0, Schedule::auto());
            compare(s, &e, x.view(), op, "solo", 3)?;
            e.set_auto_split();
            compare(s, &e, x.view(), op, "balanced", 3)?;
        }
    }
    Ok(())
}
fn outliers(s: &Session) -> Result<()> {
    let mut e = unsafe { s.x280_tensors(0xffff)? };
    e.set_cache(cache());
    e.set_vectorized(vectorized());
    let (m, n) = (513, 575);
    for op in [F(Exp), F(Log), F(Sqrt), F(Gelu), N(Op::Softmax, 1)] {
        for every in [0, 1024, 32, 2] {
            let values = (0..m * n)
                .map(|j| {
                    if every != 0 && j % every == 0 {
                        match op {
                            F(Exp) => -732.,
                            F(Log) => f64::from_bits(3),
                            F(Sqrt) => -0.,
                            F(Gelu) => {
                                if j / every % 2 == 0 {
                                    -0.
                                } else {
                                    -11.
                                }
                            }
                            _ => -10000.,
                        }
                    } else {
                        ((j * 197 + 5) % 173) as f64 / 43. + 0.0625
                    }
                })
                .collect::<Vec<_>>();
            let x = s.from_slice([m, n], &values)?;
            compare(s, &e, x.view(), op, &format!("every{every}"), 3)?;
        }
    }
    Ok(())
}
fn split_bench(s: &Session) -> Result<()> {
    let mut e = unsafe { s.x280_tensors(0xffff)? };
    e.set_cache(cache());
    e.set_vectorized(vectorized());
    let n = 1024;
    let a = (0..n * n)
        .map(|j| ((j * 197 + 5) % 173) as f64 / 43. + 0.0625)
        .collect::<Vec<_>>();
    let x = s.from_slice([n, n], &a)?;
    for op in [
        F(Exp),
        F(Log),
        F(Sqrt),
        F(Gelu),
        N(Op::Softmax, 1),
        N(LAYER, 1),
        N(RMS, 1),
    ] {
        e.set_tensix_rows(0, Schedule::auto());
        compare(s, &e, x.view(), op, "solo", 3)?;
        for (tiles, network) in [
            (32, Network::Noc1),
            (48, Network::Noc1),
            (48, Network::Alternate),
        ] {
            let q = Schedule::auto().tiles(Tiles::new(0..tiles)?).noc(network);
            for rows in (128..n).step_by(128) {
                e.set_tensix_rows(rows, q);
                compare(s, &e, x.view(), op, &format!("{network:?}"), 3)?;
            }
        }
    }
    Ok(())
}
fn bench(s: &Session, scale: bool) -> Result<()> {
    for &mask in if scale {
        &[1, 3, 15, 0x1111, 0x3333, 0xffff][..]
    } else {
        &[0xffff][..]
    } {
        let mut e = unsafe { s.x280_tensors(mask)? };
        e.set_cache(cache());
        e.set_vectorized(vectorized());
        let n = if scale { 256 } else { 1024 };
        let a: Vec<_> = (0..n * n)
            .map(|j| ((j * 197 + 5) % 173) as f64 / 43. + 0.0625)
            .collect();
        let x = s.from_slice([n, n], &a)?;
        for op in [
            F(Copy),
            F(Sqrt),
            F(Exp),
            F(Log),
            F(Gelu),
            N(Op::Softmax, 1),
            N(LAYER, 1),
            N(RMS, 1),
        ] {
            if scale && !matches!(op, F(Copy | Exp) | N(Op::LayerNorm { .. }, 1)) {
                continue;
            }
            e.set_profiling(true);
            compare(s, &e, x.view(), op, "direct", 1)?;
            e.set_profiling(false);
            compare(s, &e, x.view(), op, "direct", 3)?;
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let opt = std::env::args().nth(1);
    if opt.is_none() {
        return smoke(&s);
    }
    println!(
        "layout,op,m,n,axis,trial,mask,used,harts,jobs,engine_setup_ns,warm,reused,profile,ns,materialize_ns,transpose_ns,prepare_ns,dispatch_ns,collect_ns,read_ns,compute_ns,write_ns,tensix_ns,verified,max_ulp,upload,download,cache,vectorized,tensix_wall_ns,tensix_rows,workers,prefix_ns,prefix_active_ns,verification"
    );
    match opt.as_deref() {
        Some("--verify") => check(&s),
        Some("--bench") => bench(&s, false),
        Some("--scale") => bench(&s, true),
        Some("--split-check") => split_check(&s),
        Some("--split") => split_bench(&s),
        Some("--outliers") => outliers(&s),
        Some("--balanced") => balanced(&s, false),
        Some("--held") => balanced(&s, true),
        _ => Err(tt_bare::Error::other(
            "expected --verify, --bench, --scale, --split-check, --outliers, --balanced, --held or --split",
        )),
    }
}
