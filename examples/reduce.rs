//! The same exact sum through tensor, placement and local-kernel APIs.
use tt_bare::{Device, Layout, Network, Reduction, Result, Schedule, Session, Tensor, Tiles};

#[tt_bare::sum_kernel]
fn reverse(block: &SumBlock, sums: &mut [ExactSum]) -> bool {
    for col in (0..block.cols).rev() {
        for row in (0..block.rows).rev() {
            if !sums[block.slot(row, col)].add_bits(block.bits(row, col)) {
                return false;
            }
        }
    }
    true
}

fn equal(t: &Tensor<'_>, shape: [usize; 2], expected: &[f64]) -> Result<()> {
    assert_eq!(t.shape(), shape);
    let got = t.to_vec()?;
    assert_eq!(got.len(), expected.len());
    for (i, (v, w)) in got.iter().zip(expected).enumerate() {
        assert_eq!(v.to_bits(), w.to_bits(), "element {i}: {v} vs {w}");
    }
    Ok(())
}

fn rows(s: &Session, x: &Tensor<'_>, want: &[f64]) -> Result<()> {
    let shape = [x.shape()[0], 1];
    let before = s.traffic();
    let automatic = x.sum_dim(1)?;
    let single = x.prepare_sum_dim(1, Schedule::auto().tiles(Tiles::new([119])?))?;
    let placed = single.run(x)?;
    let selected = Schedule::auto()
        .tiles(Tiles::new([0, 11, 12, 79, 103, 119])?)
        .noc(Network::Noc1);
    let plan = unsafe { x.prepare_sum_dim(1, selected)?.local_kernel(reverse()) };
    let mut custom = plan.allocate_output()?;
    assert!(custom.to_vec().is_err());
    plan.run_into(x, &mut custom)?;
    let report = plan.run_into(x, &mut custom)?;
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    for tensor in [automatic, placed, custom] {
        equal(&tensor, shape, want)?;
    }
    println!(
        "{:?} {:?} reverse {:?}, {:?}, host matrix bytes=0",
        x.shape(),
        x.layout(),
        plan.plan().reduction,
        report
    );
    Ok(())
}
fn adversarial(s: &Session) -> Result<()> {
    let (m, n) = (131, 385);
    let (min, big, tie) = (f64::from_bits(1), f64::MAX, 2f64.powi(-53));
    let cases = [
        ([big, big, -big, -big], 0.0),
        ([big, -big, min, 0.0], min),
        ([1.0, tie, min, 0.0], 1. + f64::EPSILON),
        ([1.0, tie, -min, 0.0], 1.0),
        ([big, min, -big, -2. * min], -min),
        ([1.0 + f64::EPSILON, tie, 0., 0.], 1. + 2. * f64::EPSILON),
        ([-big, -big, 0., 0.], f64::NEG_INFINITY),
        ([-0., -0., -0., -0.], 0.),
        (
            [f64::MIN_POSITIVE, -min, big, -big],
            f64::from_bits((1 << 52) - 1),
        ),
    ];
    let mut data = vec![0.; m * n];
    let mut expected = vec![0.; m];
    for r in 0..m {
        let (values, want) = cases[r % cases.len()];
        for (i, value) in values.into_iter().enumerate() {
            data[r * n + i * 128] = value;
        }
        expected[r] = want;
    }
    for layout in [Layout::Tiled, Layout::Left, Layout::Right] {
        let x = s.tensor([m, n], layout, &data)?;
        equal(&x, [m, n], &data)?;
        rows(s, &x, &expected)?;
        for network in [Network::Noc0, Network::Noc1, Network::Alternate] {
            for policy in [Reduction::Whole, Reduction::Tree(4), Reduction::Chain(4)] {
                let p = x.prepare_sum_dim(1, Schedule::auto().reduction(policy).noc(network))?;
                equal(&p.run(&x)?, [m, 1], &expected)?;
            }
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    for (m, n) in [(1, 1), (3, 7), (3, 129), (135, 257), (1537, 1541)] {
        let v: Vec<f64> = (0..m * n).map(|i| (i % 37) as f64 - 18.).collect();
        let x = s.from_slice([m, n], &v)?;
        equal(&x.sum()?, [1, 1], &[v.iter().sum()])?;
        rows(
            &s,
            &x,
            &v.chunks(n).map(|r| r.iter().sum()).collect::<Vec<_>>(),
        )?;
        equal(
            &x.sum_dim(0)?,
            [1, n],
            &(0..n)
                .map(|c| v[c..].iter().step_by(n).sum::<f64>())
                .collect::<Vec<_>>(),
        )?;
    }
    adversarial(&s)?;
    let (m, k, n) = (129, 7, 259);
    let av: Vec<_> = (0..m * k).map(|i| (i % 9) as f64 - 4.).collect();
    let bv: Vec<_> = (0..k * n).map(|i| (i % 13) as f64 - 6.).collect();
    let a = s.from_slice([m, k], &av)?;
    let b = s.from_slice([k, n], &bv)?;
    let before = s.traffic();
    let c = a.matmul(&b)?;
    let total = c.sum()?;
    let r = c.sum_dim(1)?;
    let col = c.sum_dim(0)?;
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    let mut expected = vec![0.; m * n];
    for i in 0..m {
        for j in 0..n {
            expected[i * n + j] = (0..k).map(|p| av[i * k + p] * bv[p * n + j]).sum();
        }
    }
    let want: Vec<_> = expected.chunks(n).map(|r| r.iter().sum()).collect();
    equal(&r, [m, 1], &want)?;
    rows(&s, &c, &want)?;
    equal(
        &col,
        [1, n],
        &(0..n)
            .map(|c| expected[c..].iter().step_by(n).sum::<f64>())
            .collect::<Vec<_>>(),
    )?;
    equal(&total, [1, 1], &[expected.iter().sum()])?;
    equal(&c, [m, n], &expected)?;
    println!("Guarded GEMM -> exact sums passed, no intermediate host matrix transfers");
    Ok(())
}
