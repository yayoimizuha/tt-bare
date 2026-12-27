//! Compare single-launch and materialized binary64 sums, including rounding edges.
use tt_bare::{Device, Layout, Network, Reduction, Result, Schedule, Session, Tensor, Tiles};

fn same(a: &Tensor<'_>, b: &Tensor<'_>) -> Result<()> {
    assert_eq!(a.shape(), b.shape());
    for (x, y) in a.to_vec()?.into_iter().zip(b.to_vec()?) {
        assert_eq!(x.to_bits(), y.to_bits(), "{x} and {y}");
    }
    Ok(())
}
fn edges(s: &Session) -> Result<()> {
    let tiny = f64::from_bits(1);
    let v = [
        -0.0,
        0.0,
        tiny,
        -tiny,
        1.0,
        -1.0,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        1. + f64::EPSILON,
        9007199254740992.,
        -9007199254740992.,
        f64::MAX,
        -f64::MAX,
    ];
    let data: Vec<_> = v.into_iter().cycle().take(131 * 387).collect();
    for layout in [Layout::Tiled, Layout::Right, Layout::Left] {
        let t = s.tensor([131, 387], layout, &data)?;
        let view = t.slice(1..130, 1..386)?.transpose();
        for delta in [tiny, -tiny, 0.5 * f64::EPSILON, -1., 1.] {
            let added = view.add(delta)?;
            same(&view.add_sum(delta)?, &added.sum()?)?;
            for (dim, network) in [(0, Network::Read0Write1), (1, Network::Read1Write0)] {
                let q = Schedule::auto()
                    .noc(network)
                    .tiles(Tiles::new([1, 7, 18, 49, 65, 80, 113, 119])?)
                    .reduction(Reduction::Tree(2));
                let p = view.prepare_add_sum(delta, Some(dim), q)?;
                let mut out = p.allocate_output()?;
                for _ in 0..2 {
                    p.run_view_into(view, &mut out)?;
                    same(&out, &added.sum_dim(dim)?)?;
                }
                let neg = view.prepare_neg_sum(Some(dim), q)?.run_view(view)?;
                same(&neg, &view.neg()?.sum_dim(dim)?)?;
            }
        }
    }
    let x = s.from_slice([1, 2], &[f64::MAX, -f64::MAX])?;
    let before = s.traffic();
    assert!(x.add_sum(f64::NAN).is_err() && x.add_sum(f64::INFINITY).is_err());
    assert_eq!(s.traffic().arguments, before.arguments);
    let p = x.view().prepare_add_sum(f64::MAX, None, Schedule::auto())?;
    let mut out = p.allocate_output()?;
    assert!(p.run_into(&x, &mut out).is_err());
    assert!(out.to_vec().is_err());
    let y = s.from_slice([1, 2], &[1., -1.])?;
    same(
        &y.add_sum(0.5 * f64::EPSILON)?,
        &y.add(0.5 * f64::EPSILON)?.sum()?,
    )?;
    assert_eq!(y.neg_sum()?.to_vec()?[0].to_bits(), 0);
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    edges(&s)?;
    eprintln!("rounding, overflow, views, axes, placement, reuse passed");
    println!("n,op,mode,trial,launches,host_ns,active_ns,code,arguments");
    for n in [1, 127, 4096, 32768, 65536] {
        let data: Vec<_> = (0..n).map(|i| (i % 23) as f64 - 7.).collect();
        let x = s.from_slice([1, n], &data)?;
        for op in ["neg", "add"] {
            for round in 0..4 {
                for j in 0..2 {
                    let fused = (j + round) % 2 == 0;
                    let mode = if fused { "fused" } else { "separate" };
                    let mut results = Vec::new();
                    for trial in 0..34 {
                        let scalar = (trial + 1) as f64 * 0.25;
                        let (y, r) = s.measure_tensix(|| match (op, fused) {
                            ("neg", true) => x.neg_sum(),
                            ("neg", false) => x.neg()?.sum(),
                            (_, true) => x.add_sum(scalar),
                            (_, false) => x.add(scalar)?.sum(),
                        })?;
                        assert_eq!((r.traffic.upload, r.traffic.download), (0, 0));
                        assert_eq!(r.launches, if fused { 1 } else { 2 });
                        println!(
                            "{n},{op},{mode},{trial},{},{},{},{},{}",
                            r.launches,
                            r.host.as_nanos(),
                            r.active.as_nanos(),
                            r.traffic.code,
                            r.traffic.arguments
                        );
                        results.push((y, scalar));
                    }
                    for (y, a) in results {
                        let expected: f64 = data
                            .iter()
                            .map(|x| if op == "neg" { -*x } else { *x + a })
                            .sum();
                        assert_eq!(y.to_vec()?, [expected]);
                    }
                }
            }
        }
    }
    Ok(())
}
