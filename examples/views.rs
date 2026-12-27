//! Read-only view composition, broadcast, device arithmetic and GEMM.
use tt_bare::{Binary, Device, Layout, Mode, Network, Result, Schedule, Session, Tiles, Unary};

fn same(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (i, (&a, &b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "element {i}, {a:e} vs {b:e}");
    }
}
fn smoke(s: &Session) -> Result<()> {
    let x = s.from_slice([2, 3], &[1., -2., 3., 4., 5., 6.])?;
    let v = s.from_slice([1, 2], &[7., 8.])?;
    let before = s.traffic();
    let t = x.transpose();
    let y = t.add(&v)?;
    let z = y.div(2.)?;
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    same(&y.to_vec()?, &[8., 12., 5., 13., 10., 14.]);
    same(&z.to_vec()?, &[4., 6., 2.5, 6.5, 5., 7.]);
    Ok(())
}

fn verify_views(s: &Session, [m, n]: [usize; 2], layout: Layout) -> Result<usize> {
    let data: Vec<_> = (0..m * n)
        .map(|i| {
            if i % 61 == 0 {
                -0.
            } else {
                ((i * 373) % 1297) as f64 - 59.
            }
        })
        .collect();
    let a = s.tensor([m, n], layout, &data)?;
    let before = s.traffic();
    let t = a.transpose();
    let cut = t.strided_slice(2..n, 1..m, [3, 2])?;
    let [p, q] = cut.shape();
    let mut expected = Vec::new();
    for j in (2..n).step_by(3) {
        for i in (1..m).step_by(2) {
            expected.push(data[i * n + j]);
        }
    }
    assert_eq!([p, q], [(n - 2).div_ceil(3), (m - 1).div_ceil(2)]);
    assert_eq!(cut.offset(), n + 2);
    assert_eq!(cut.strides(), [3, n * 2]);
    assert!(!cut.is_contiguous());
    assert!(cut.reshape([1, p * q]).is_err());
    assert!(a.reshape([1, m * n - 1]).is_err());
    assert!(a.slice(m - 1..m + 1, 0..1).is_err());
    assert!(a.broadcast_to([m, n + 1]).is_err());
    let now = s.traffic();
    assert_eq!(
        (
            before.code,
            before.arguments,
            before.upload,
            before.download
        ),
        (now.code, now.arguments, now.upload, now.download)
    );
    let whole = t.contiguous()?;
    let mut transpose = vec![0.; m * n];
    for i in 0..m * n {
        transpose[i % n * m + i / n] = data[i];
    }
    same(&whole.to_vec()?, &transpose);
    same(&cut.to_vec()?, &expected);
    same(&a.reshape([n, m])?.to_vec()?, &data);
    same(&a.reshape([m * n, 1])?.to_vec()?, &data);
    same(&a.reshape([1, m * n])?.to_vec()?, &data);
    let one = a.slice(1..2, 2..3)?.broadcast_to([137, 129])?;
    same(&one.to_vec()?, &vec![data[n + 2]; 137 * 129]);
    let row = a.slice(m - 1..m, 0..n)?;
    let col = a.slice(0..m, n - 1..n)?;
    same(&row.to_vec()?, &data[(m - 1) * n..]);
    same(
        &col.to_vec()?,
        &(0..m).map(|i| data[i * n + n - 1]).collect::<Vec<_>>(),
    );
    let mut broadcast = vec![0.; m * n];
    for i in 0..m * n {
        broadcast[i] = data[i % n + (m - 1) * n] + data[i / n * n + n - 1];
    }
    for network in [
        Network::Auto,
        Network::Noc0,
        Network::Noc1,
        Network::Alternate,
    ] {
        let schedule = Schedule::auto()
            .tiles(Tiles::new([1, 7, 69, 85, 119])?)
            .noc(network);
        let (r, report) = row.binary_with(col, Binary::Add, schedule)?;
        assert!(
            report.tiles.indices().eq([1, 7, 69, 85, 119]
                .into_iter()
                .take(report.tiles.indices().count()))
        );
        same(&r.to_vec()?, &broadcast);
    }
    let mut sums = vec![0.; p];
    for i in 0..p {
        sums[i] = expected[i * q..(i + 1) * q].iter().sum();
    }
    same(&cut.sum_dim(1)?.to_vec()?, &sums);
    same(&cut.sum()?.to_vec()?, &[sums.iter().sum()]);
    same(&a.to_vec()?, &data);
    Ok(9 * m * n + p * q + p + 1 + 137 * 129 + m + n)
}

fn verify_vectors(s: &Session) -> Result<usize> {
    let mut checked = 0;
    for size in [1, 2, 127, 128, 129, 257, 1025, 32769] {
        let data: Vec<_> = (0..size).map(|x| x as f64 - 1.).collect();
        for shape in [[size, 1], [1, size]] {
            let x = s.from_slice(shape, &data)?;
            same(&x.transpose().to_vec()?, &data);
            same(
                &x.transpose().mul(-2.)?.to_vec()?,
                &data.iter().map(|v| v * (-2.)).collect::<Vec<_>>(),
            );
            same(
                &x.transpose().relu()?.to_vec()?,
                &data.iter().map(|v| v.max(0.)).collect::<Vec<_>>(),
            );
            checked += 3 * size;
        }
        if size <= 1025 {
            let col = s.from_slice([size, 1], &data)?;
            let out = col.sub(col.transpose())?;
            let actual = out.to_vec()?;
            for (i, &a) in actual.iter().enumerate() {
                assert_eq!(a.to_bits(), (data[i / size] - data[i % size]).to_bits());
            }
            checked += size * size;
        }
    }
    Ok(checked)
}

fn verify_arithmetic(s: &Session) -> Result<usize> {
    let mut state = 25032490771u64;
    let mut bits = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let tiny = f64::from_bits(1);
    let small = f64::MIN_POSITIVE;
    let mut checked = 0;
    let (m, n) = (257, 263);
    for op in [
        Binary::Add,
        Binary::Sub,
        Binary::Mul,
        Binary::Div,
        Binary::Min,
        Binary::Max,
    ] {
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut expected = Vec::new();
        let edge = [
            0.,
            -0.,
            tiny,
            -tiny,
            small - tiny,
            small,
            small + tiny,
            small * 2.,
            -small,
            0.5,
            -1.,
            3.,
            1. + f64::EPSILON,
            1. - f64::EPSILON / 2.,
            0.375,
            f64::MAX,
            -f64::MAX,
        ];
        let mut j = 0;
        while a.len() < m * n {
            let (x, y) = if j < edge.len() * edge.len() {
                (edge[j / edge.len()], edge[j % edge.len()])
            } else {
                (f64::from_bits(bits()), f64::from_bits(bits()))
            };
            j += 1;
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            let v = match op {
                Binary::Add => x + y,
                Binary::Sub => x - y,
                Binary::Mul => x * y,
                Binary::Div => x / y,
                Binary::Min => {
                    if x.total_cmp(&y).is_lt() {
                        x
                    } else {
                        y
                    }
                }
                Binary::Max => {
                    if x.total_cmp(&y).is_gt() {
                        x
                    } else {
                        y
                    }
                }
            };
            if v.is_finite() {
                a.push(x);
                b.push(y);
                expected.push(v);
            }
        }
        let lhs = s.from_slice([m, n], &a)?;
        let rhs = s.from_slice([m, n], &b)?;
        let (out, _) = lhs.view().binary_with(&rhs, op, Schedule::auto())?;
        println!("check {op:?}");
        same(&out.to_vec()?, &expected);
        checked += expected.len();
        if op == Binary::Add {
            same(
                &lhs.abs()?.to_vec()?,
                &a.iter().map(|x| x.abs()).collect::<Vec<_>>(),
            );
            same(
                &lhs.neg()?.to_vec()?,
                &a.iter().map(|x| -x).collect::<Vec<_>>(),
            );
            same(
                &lhs.relu()?.to_vec()?,
                &a.iter()
                    .map(|x| if x.is_sign_negative() { 0. } else { *x })
                    .collect::<Vec<_>>(),
            );
            checked += 3 * m * n;
        }
    }
    let bad = s.from_slice([1, 3], &[f64::MAX, 0., -1.])?;
    let partial = bad.empty_like()?;
    assert!(partial.transpose().contiguous().is_err());
    assert!(bad.div(0.).is_err());
    assert!(bad.div(-0.).is_err());
    assert!(bad.mul(2.).is_err());
    assert!(bad.add(f64::INFINITY).is_err());
    assert!(bad.div(&partial).is_err());
    assert!(
        bad.view()
            .unary_with(Unary::Copy, Schedule::auto().reuse_output(true))
            .is_err()
    );
    same(&bad.to_vec()?, &[f64::MAX, 0., -1.]);
    Ok(checked)
}
fn verify_gemm(s: &Session) -> Result<usize> {
    let (m, k, n) = (137, 133, 139);
    let a: Vec<_> = (0..m * k).map(|i| (i % 17) as f64 - 6.).collect();
    let b: Vec<_> = (0..n * k).map(|i| (i % 13) as f64 - 7.).collect();
    let x = s.from_slice([k, m], &a)?;
    let y = s.from_slice([n, k], &b)?;
    let before = s.traffic();
    let (c, r) = x
        .transpose()
        .matmul_with(y.transpose(), Mode::Guarded, Schedule::auto())?;
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    assert_eq!(r.total_launches(), 5);
    assert!(
        r.elapsed
            >= r.gemm
                + r.repack
                    .iter()
                    .chain(&r.materialize)
                    .sum::<std::time::Duration>()
    );
    assert_eq!(
        r.tflops,
        2. * (m * k * n) as f64 / r.elapsed.as_secs_f64() / 1e12
    );
    let expected: Vec<f64> = (0..m * n)
        .map(|p| (0..k).map(|j| a[j * m + p / n] * b[p % n * k + j]).sum())
        .collect();
    same(&c.to_vec()?, &expected);
    let v = c.transpose().slice(1..n, 1..m)?;
    let want: Vec<_> = (0..(n - 1) * (m - 1))
        .map(|i| expected[(i % (m - 1) + 1) * n + i / (m - 1) + 1])
        .collect();
    same(&v.add(0.)?.to_vec()?, &want);
    let z = c.view().matmul(c.transpose())?;
    let e: Vec<f64> = (0..m * m)
        .map(|i| {
            (0..n)
                .map(|j| expected[i / m * n + j] * expected[i % m * n + j])
                .sum()
        })
        .collect();
    same(&z.to_vec()?, &e);
    Ok(expected.len() + want.len() + e.len())
}

fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    smoke(&s)?;
    println!("smoke passed");
    let mut count = 12;
    for layout in [Layout::Tiled, Layout::Left, Layout::Right] {
        for shape in [[7, 19], [133, 257], [259, 273]] {
            println!("check {shape:?} {layout:?}");
            count += verify_views(&s, shape, layout)?;
        }
    }
    count += verify_vectors(&s)?;
    count += verify_arithmetic(&s)?;
    count += verify_gemm(&s)?;
    println!("{count} verified results");
    Ok(())
}
