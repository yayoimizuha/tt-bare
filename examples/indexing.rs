//! P04. Checked gathers and scatters, shared axis lists and per-cell maps.
use tt_bare::{Device, IndexOp, Layout, Result, Schedule, Session, Tiles, View};
fn same(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    for (i, (&x, &y)) in a.iter().zip(b).enumerate() {
        assert_eq!(x.to_bits(), y.to_bits(), "at {i}: {x} vs {y}");
    }
}
fn small(s: &Session) -> Result<()> {
    let x = s.from_slice([2, 3], &[1., 2., 3., 4., 5., 6.])?;
    let source = s.from_slice([2, 2], &[8., 7., 9., -0.])?;
    let before = s.traffic();
    assert!(x.gather(1, &[3]).is_err());
    assert!(x.gather(1, &[]).is_err());
    assert!(x.scatter(1, &[2, 2], &source).is_err());
    assert!(x.scatter(1, &[0], &source).is_err());
    assert!(x.scatter_elements(1, &[0, 1, 2, 2], &source).is_err());
    assert!(x.gather_elements(1, [2, 3], &[0, 1]).is_err());
    let after = s.traffic();
    assert_eq!((before.upload, before.code), (after.upload, after.code));
    same(
        &x.gather(1, &[2, 0, 2])?.to_vec()?,
        &[3., 1., 3., 6., 4., 6.],
    );
    same(
        &x.scatter(1, &[2, 0], &source)?.to_vec()?,
        &[7., 2., 8., -0., 5., 9.],
    );
    let map = [2, 0, 0, 1];
    same(
        &x.gather_elements(1, [2, 2], &map)?.to_vec()?,
        &[3., 1., 4., 5.],
    );
    same(
        &x.scatter_elements(1, &map, &source)?.to_vec()?,
        &[7., 2., 8., 9., -0., 6.],
    );
    Ok(())
}

fn check(
    s: &Session,
    label: &str,
    v: View<'_, '_>,
    data: &[f64],
    axis: usize,
    per_cell: bool,
) -> Result<()> {
    let shape = v.shape();
    let mut selected = shape;
    selected[axis] = shape[axis].div_ceil(2);
    let size = selected[0] * selected[1];
    let count = if per_cell { size } else { selected[axis] };
    let mut ids = Vec::new();
    let mut expected = vec![0.; size];
    let mut inverse = data.to_vec();
    let patch: Vec<_> = (0..size)
        .map(|i| if i % 53 == 0 { -0. } else { -(i as f64) - 71. })
        .collect();
    for i in 0..count {
        let coord = if per_cell {
            [i / selected[1], i % selected[1]]
        } else {
            [i, i]
        };
        let base = if per_cell { coord[1 - axis] * 91 } else { 5 };
        ids.push((base + shape[axis] - 1 - coord[axis]) % shape[axis]);
    }
    for i in 0..size {
        let mut coord = [i / selected[1], i % selected[1]];
        coord[axis] = ids[if per_cell { i } else { coord[axis] }];
        let src = coord[0] * shape[1] + coord[1];
        expected[i] = data[src];
        inverse[src] = patch[i];
    }
    let updates = s.from_slice(selected, &patch)?;
    for op in [IndexOp::Gather, IndexOp::Scatter] {
        let before = s.traffic();
        let prepared = if per_cell {
            s.prepare_index_elements(op, shape, axis, selected, &ids)?
        } else if op == IndexOp::Scatter {
            s.prepare_scatter(shape, axis, &ids)?
        } else {
            s.prepare_gather(shape, axis, &ids)?
        };
        let info = prepared.plan();
        assert_eq!(s.traffic().upload - before.upload, info.upload_bytes);
        for trial in 0..2 {
            let (x, base, want) = if op == IndexOp::Scatter {
                (updates.view(), Some(v), &inverse)
            } else {
                (v, None, &expected)
            };
            let schedule = if trial == 0 {
                Schedule::auto()
            } else {
                Schedule::auto().tiles(Tiles::new([1, 6, 11, 33, 57, 63, 94, 119])?)
            };
            let before = s.traffic();
            let (y, report) = prepared.run(x, base, schedule)?;
            let after = s.traffic();
            assert_eq!(
                (after.upload, after.download),
                (before.upload, before.download)
            );
            same(&y.to_vec()?, want);
            println!(
                "{label},{},{},{op:?},{axis},{per_cell},{trial},{},{},{},{},{},0,0,pass",
                shape[0],
                shape[1],
                report.workers,
                info.bytes_per_bank,
                info.upload_bytes,
                report.elapsed.as_nanos(),
                want.len()
            );
        }
    }
    same(&v.to_vec()?, data);
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    small(&s)?;
    println!(
        "layout,m,n,op,axis,per_cell,trial,workers,index_bank,index_upload,ns,verified,upload,download,verification"
    );
    for [m, n] in [[1, 1], [1, 1033], [912, 1], [5, 7], [129, 133], [263, 257]] {
        let data: Vec<_> = (0..m * n)
            .map(|i| {
                if i % 17 == 0 {
                    -0.
                } else {
                    f64::from_bits(i as u64 + 1)
                }
            })
            .collect();
        for layout in [Layout::Tiled, Layout::Vector, Layout::Left, Layout::Right] {
            if layout == Layout::Vector && m > 1 && n > 1 {
                continue;
            }
            let x = s.tensor([m, n], layout, &data)?;
            for axis in [0, 1] {
                for per_cell in [false, true] {
                    check(&s, &format!("{layout:?}"), x.view(), &data, axis, per_cell)?;
                    if layout == Layout::Right {
                        let y = x.transpose().strided_slice(0..n, 0..m, [2, 1])?;
                        let mut vt = vec![];
                        for j in (0..n).step_by(2) {
                            for i in 0..m {
                                vt.push(data[i * n + j]);
                            }
                        }
                        check(&s, "transpose", y, &vt, axis, per_cell)?;
                    }
                }
            }
        }
    }
    Ok(())
}
