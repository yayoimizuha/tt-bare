//! P07. Fused vs staged normalizations, on both axes with physical tails.
use tt_bare::{
    Device, Layout, Network, Normalization as Op, Result, Schedule, Session, Tensor, Tiles, View,
};
const EPS: f64 = 1e-5;
const OPS: [(&str, Op); 3] = [
    ("Softmax", Op::Softmax),
    ("Layer", Op::LayerNorm { eps: EPS }),
    ("Rms", Op::RmsNorm { eps: EPS }),
];

fn sum(values: impl Iterator<Item = f64>) -> f64 {
    let mut hi = 0.;
    let mut lo = 0.;
    for x in values {
        let z = x - lo;
        let next = hi + z;
        lo = (next - hi) - z;
        hi = next;
    }
    hi
}
fn reference(x: &[f64], v: View<'_, '_>, axis: usize, op: Op, affine: bool) -> Vec<f64> {
    let shape = v.shape();
    let n = shape[axis];
    let mut y = vec![0.; shape[0] * shape[1]];
    for g in 0..shape[axis ^ 1] {
        let get = |j: usize| x[v.offset() + g * v.strides()[axis ^ 1] + j * v.strides()[axis]];
        let center = match op {
            Op::Softmax => (0..n).map(get).fold(-f64::MAX, f64::max),
            Op::LayerNorm { .. } => sum((0..n).map(get)) / n as f64,
            Op::RmsNorm { .. } => 0.,
        };
        let num = |j: usize| {
            let d = get(j) - center;
            if op == Op::Softmax { d.exp() } else { d }
        };
        let denom = match op {
            Op::Softmax => sum((0..n).map(num)),
            Op::LayerNorm { eps } | Op::RmsNorm { eps } => {
                (sum((0..n).map(|j| num(j) * num(j))) / n as f64 + eps).sqrt()
            }
        };
        for j in 0..n {
            let mut val = num(j) / denom;
            if affine {
                val = val * weight(j) + bias(j);
            }
            y[if axis == 1 {
                g * n + j
            } else {
                j * shape[1] + g
            }] = val;
        }
    }
    y
}
fn weight(i: usize) -> f64 {
    (i % 19) as f64 / 8. - 1.
}
fn bias(i: usize) -> f64 {
    (i % 11) as f64 / 16. - 0.5
}

fn staged<'s>(x: View<'_, 's>, axis: usize, op: Op) -> Result<Tensor<'s>> {
    let n = x.shape()[axis] as f64;
    match op {
        Op::Softmax => {
            let e = x.sub(&x.max_dim(axis)?)?.exp()?;
            e.div(&e.sum_dim(axis)?)
        }
        Op::LayerNorm { eps } => {
            let centered = x.sub(&x.sum_dim(axis)?.div(n)?)?;
            let d = centered
                .mul(&centered)?
                .sum_dim(axis)?
                .div(n)?
                .add(eps)?
                .sqrt()?;
            centered.div(&d)
        }
        Op::RmsNorm { eps } => {
            let d = x.mul(x)?.sum_dim(axis)?.div(n)?.add(eps)?.sqrt()?;
            x.div(&d)
        }
    }
}
fn cases(s: &Session, [m, n]: [usize; 2], layout: Layout, kind: &str, bench: bool) -> Result<()> {
    let data: Vec<_> = (0..m * n)
        .map(|j| ((j * 873 + 73) % 1613) as f64 / 200. - 4.)
        .collect();
    let a = s.tensor([m, n], layout, &data)?;
    let x = match kind {
        "transpose" => a.transpose(),
        "strided" => a.view().strided_slice(1..m, 3..n, [3, 2])?,
        "broadcast" => a.slice(0..1, 0..n)?.broadcast_to([m, n])?,
        _ => a.view(),
    };
    let [m, n] = x.shape();
    for axis in [1, 0] {
        if kind == "long" && axis == 0 || kind == "tall" && axis == 1 {
            continue;
        }
        for (name, op) in OPS {
            let affine = !bench && kind != "long" && op != Op::Softmax;
            let width = x.shape()[axis];
            let param = |f: fn(usize) -> f64| -> Result<Option<Tensor<'_>>> {
                if !affine {
                    return Ok(None);
                }
                s.from_slice([1, width], &(0..width).map(f).collect::<Vec<_>>())
                    .map(Some)
            };
            let (w, b) = (param(weight)?, param(bias)?);
            let expected = reference(&data, x, axis, op, affine);
            for trial in 0..if bench { 5 } else { 1 } {
                for split in [false, true] {
                    if !bench && split {
                        continue;
                    }
                    let method = if split { "staged" } else { "fused" };
                    let q = match kind {
                        "transpose" => Schedule::auto()
                            .tiles(Tiles::new([3, 8, 13, 21, 31, 78, 99, 119])?)
                            .noc(Network::Alternate),
                        "strided" => Schedule::auto().tiles(Tiles::ALL),
                        "broadcast" => Schedule::auto().noc(Network::Noc1),
                        _ => Schedule::auto(),
                    };
                    let ((y, plan), r) = s.measure_tensix(|| {
                        if split {
                            return staged(x, axis, op).map(|y| (y, None));
                        }
                        let (y, r) =
                            x.normalize_affine_with(axis, op, w.as_ref(), b.as_ref(), q)?;
                        Ok((y, Some(r)))
                    })?;
                    assert_eq!((r.traffic.upload, r.traffic.download), (0, 0));
                    assert_eq!(y.shape(), [m, n]);
                    assert!(r.elapsed >= r.active && r.host >= r.elapsed);
                    let (jobs, span, cached, passes, workers, harts_per_worker) =
                        if let Some(t) = plan {
                            let p = t.plan;
                            assert_eq!(p.launches, r.launches);
                            assert_eq!(t.elapsed, r.elapsed);
                            (
                                p.jobs,
                                p.groups_per_job,
                                p.cached,
                                p.passes,
                                p.max_concurrent_workers,
                                p.harts_per_worker,
                            )
                        } else {
                            (0, 0, false, 0, 0, 0)
                        };
                    let mut max_abs = 0f64;
                    for (i, (&z, &u)) in y.to_vec()?.iter().zip(&expected).enumerate() {
                        let d = (z - u).abs();
                        max_abs = max_abs.max(d);
                        assert!(
                            d <= 2e-14 * (1. + u.abs()),
                            "{layout:?} {kind} {method} {op:?} {axis}, i={i}, {z} expected {u}"
                        );
                    }
                    println!(
                        "{name},{layout:?},{kind},{method},{affine},{m},{n},{axis},{trial},{jobs},{span},{cached},{passes},{workers},{harts_per_worker},{},{},{},{},{},{},{max_abs:e},0,0,pass",
                        plan.map_or(0, |r| r.plan.strips_per_block),
                        r.launches,
                        r.elapsed.as_nanos(),
                        r.active.as_nanos(),
                        r.host.as_nanos(),
                        m * n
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
        "op,layout,view,method,affine,m,n,axis,trial,jobs,span,cached,passes,workers,harts_per_worker,strips,launches,ns,active_ns,host_ns,verified,max_abs,upload,download,verification"
    );
    if std::env::args().any(|t| t == "--bench") {
        for n in [128, 1024] {
            cases(&s, [n, n], Layout::Tiled, "direct", true)?;
        }
    } else {
        use Layout::*;
        for (dims, layout, kind) in [
            ([1, 1], Vector, "direct"),
            ([2, 3], Tiled, "direct"),
            ([17, 11], Tiled, "direct"),
            ([1, 257], Vector, "direct"),
            ([131, 1], Vector, "transpose"),
            ([129, 259], Left, "direct"),
            ([261, 135], Right, "transpose"),
            ([131, 135], Tiled, "transpose"),
            ([391, 291], Tiled, "strided"),
            ([257, 259], Tiled, "broadcast"),
            ([3, 32769], Tiled, "long"),
            ([4097, 13], Tiled, "tall"),
            ([10241, 17], Tiled, "tall"),
            ([2, 41001], Tiled, "long"),
            ([1, 33025], Vector, "long"),
        ] {
            cases(&s, dims, layout, kind, false)?;
        }
    }
    Ok(())
}
