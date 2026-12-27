//! R02. Direct reductions of strided views. Check first-tie indices,
//! sign of zero, subnormals, layout boundaries and non-power-of-two trees.
use tt_bare::{
    Device, Layout, Network, ReduceOp, Reduction, Result, Schedule, Session, Tiles, View,
};

fn expected(x: &[f64], [m, n]: [usize; 2], op: ReduceOp, dim: Option<usize>) -> Vec<f64> {
    let lanes = match dim {
        Some(0) => n,
        Some(1) => m,
        _ => 1,
    };
    let mut result = vec![None; lanes];
    for (i, &v) in x.iter().enumerate() {
        let (lane, index) = match dim {
            Some(0) => (i % n, i / n),
            Some(1) => (i / n, i % n),
            _ => (0, i),
        };
        let better = match result[lane] {
            None => true,
            Some((_, old)) => match op {
                ReduceOp::Max | ReduceOp::ArgMax => v.total_cmp(&old).is_gt(),
                _ => v.total_cmp(&old).is_lt(),
            },
        };
        if better {
            result[lane] = Some((index, v));
        }
    }
    result
        .into_iter()
        .map(|entry| {
            let (index, v) = entry.unwrap();
            match op {
                ReduceOp::ArgMax | ReduceOp::ArgMin => index as f64,
                _ => v,
            }
        })
        .collect()
}
fn check(s: &Session, name: &str, v: View<'_, '_>, x: &[f64], sweep: bool) -> Result<()> {
    let [m, n] = v.shape();
    assert_eq!(m * n, x.len());
    let before = s.traffic();
    assert!(v.min_dim(2).is_err());
    assert!(
        v.prepare_reduce(
            ReduceOp::Max,
            None,
            Schedule::auto().reduction(Reduction::Tree(0))
        )
        .is_err()
    );
    assert_eq!(s.traffic().code, before.code);
    for dim in [None, Some(0), Some(1)] {
        for op in [
            ReduceOp::Max,
            ReduceOp::Min,
            ReduceOp::ArgMax,
            ReduceOp::ArgMin,
        ] {
            let reference = expected(x, v.shape(), op, dim);
            let mut choices = vec![Schedule::auto()];
            if sweep {
                choices.push(
                    Schedule::auto()
                        .reduction(Reduction::Whole)
                        .noc(Network::Noc0),
                );
                for r in [Reduction::Tree(3), Reduction::Chain(3)] {
                    choices.push(
                        Schedule::auto()
                            .tiles(Tiles::new((0..120).step_by(3))?)
                            .reduction(r)
                            .noc(Network::Noc1),
                    );
                }
            }
            for schedule in choices {
                let plan = v.prepare_reduce(op, dim, schedule)?;
                let p = plan.plan();
                let mut out = plan.allocate_output()?;
                assert!(out.to_vec().is_err());
                for trial in 0..if sweep { 3 } else { 1 } {
                    let before = s.traffic();
                    let r = plan.run_view_into(v, &mut out)?;
                    let after = s.traffic();
                    assert_eq!(
                        (before.upload, before.download),
                        (after.upload, after.download)
                    );
                    assert_eq!(r.partial_bytes, p.partial_bytes);
                    assert_eq!(out.shape(), p.output);
                    assert_eq!(p.op, op);
                    let values = out.to_vec()?;
                    assert_eq!(values.len(), reference.len());
                    for (i, (&actual, &want)) in values.iter().zip(&reference).enumerate() {
                        assert_eq!(
                            actual.to_bits(),
                            want.to_bits(),
                            "{name} {op:?} {dim:?} {i} {actual:e} vs {want:e}"
                        );
                    }
                    println!(
                        "{name},{m},{n},{op:?},{},{:?},{:?},{:?},{},{},{},{trial},{},{},0,0,pass",
                        dim.unwrap_or(2),
                        p.source,
                        p.reduction,
                        p.noc,
                        p.tiles.indices().count(),
                        p.parts,
                        p.partial_bytes,
                        r.elapsed.as_nanos(),
                        values.len()
                    );
                }
            }
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    println!(
        "view,m,n,op,axis,layout,reduction,noc,tiles,parts,partial_bytes,trial,ns,verified,upload,download,verification"
    );
    let (m, n) = (389, 515);
    let mut data: Vec<_> = (0..m * n)
        .map(|i| (((i * 13) ^ (i / 23)) % 43) as f64 - 21.)
        .collect();
    data[3..n].fill(-0.);
    data[0] = 0.;
    data[1] = -0.;
    data[2] = 0.;
    data[n..2 * n].fill(f64::from_bits(1));
    data[2 * n..3 * n].fill(-f64::from_bits(1));
    for i in [129, 258, 388] {
        data[i * n + 13] = f64::MAX;
        data[i * n + 257] = -f64::MAX;
        data[i * n + 514] = f64::MAX;
    }
    for layout in [Layout::Tiled, Layout::Left, Layout::Right] {
        let x = s.tensor([m, n], layout, &data)?;
        check(&s, "full", x.view(), &data, layout == Layout::Tiled)?;
        let cut = x.transpose().strided_slice(1..n, 2..m, [3, 2])?;
        let mut v = vec![];
        for j in (1..n).step_by(3) {
            for i in (2..m).step_by(2) {
                v.push(data[i * n + j]);
            }
        }
        check(&s, "slice", cut, &v, false)?;
        let dup = x.slice(0..1, 0..n)?.broadcast_to([513, n])?;
        check(&s, "broadcast", dup, &data[..n].repeat(513), false)?;
        let neg = x.slice(0..1, 1..2)?.broadcast_to([2, 3])?;
        check(&s, "negative_zero", neg, &[-0.; 6], false)?;
    }
    let row: Vec<_> = (0..16129)
        .map(|i| if i % 43 == 0 { 1. } else { -1. })
        .collect();
    let x = s.from_slice([1, row.len()], &row)?;
    check(&s, "vector", x.view(), &row, false)?;
    check(&s, "column", x.transpose(), &row, false)?;
    check(&s, "scalar", x.slice(0..1, 0..1)?, &[1.], false)?;
    let v = x.reshape([127, 127])?.transpose();
    let t: Vec<_> = (0..127 * 127)
        .map(|i| row[i % 127 * 127 + i / 127])
        .collect();
    check(&s, "reshape", v, &t, false)?;
    let y = s.from_slice([1, 5], &[4., 3., 1., 9., 10.])?;
    let z = y.transpose().matmul(&y)?;
    let host = z.to_vec()?;
    check(&s, "output", z.view(), &host, false)?;
    Ok(())
}
