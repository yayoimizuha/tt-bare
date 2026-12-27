//! P05. Small matrices, direct exact products in a single launch.
use tt_bare::{Device, Layout, Mode, Network, Result, Schedule, Session, Tiles};

fn data(len: usize, seed: u64, wide: bool) -> Vec<f64> {
    let mut state = seed;
    (0..len)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let exp = if wide {
                match i % 23 {
                    0 => 0,
                    1 => 2046,
                    _ => (state >> 52) % 2047,
                }
            } else {
                990 + (state >> 52) % 60
            };
            f64::from_bits((state & 0x800f_ffff_ffff_ffff) | (exp << 52))
        })
        .collect()
}
fn check(
    s: &Session,
    [m, k, n]: [usize; 3],
    size: usize,
    layouts: [Layout; 2],
    wide: bool,
    compare: bool,
) -> Result<()> {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut expected = Vec::new();
    for i in 1..=size.min(3) {
        let a = s.tensor(
            [m, k],
            layouts[0],
            &data(m * k, i as u64 * 0x17b5_c8d7, wide),
        )?;
        let b = s.tensor(
            [k, n],
            layouts[1],
            &data(k * n, i as u64 * 0x548f_b989, wide),
        )?;
        let (z, _) = a.matmul_with(&b, Mode::Exact, Schedule::auto())?;
        expected.push(z.to_vec()?);
        left.push(a);
        right.push(b);
    }
    let a: Vec<_> = (0..size).map(|i| &left[i % left.len()]).collect();
    let b: Vec<_> = (0..size).map(|i| &right[i % right.len()]).collect();
    let mut normal = compare
        .then(|| s.prepare_batched_matmul(&a, &b, Mode::Exact, Schedule::auto()))
        .transpose()?;
    for trial in 0..if compare { 5 } else { 1 } {
        let baseline = normal.as_mut().map(|p| p.run(&a, &b)).transpose()?;
        let schedule = if compare {
            Schedule::auto()
        } else {
            Schedule::auto()
                .tiles(Tiles::new([0, 7, 12, 91, 119])?)
                .noc(Network::Noc1)
        };
        let before = s.traffic();
        let start = std::time::Instant::now();
        let (ys, r) = s.batched_exact(&a, &b, schedule)?;
        let host = start.elapsed();
        let after = s.traffic();
        assert_eq!(ys.len(), size);
        assert_eq!(r.count, size);
        assert_eq!(r.launches, size.div_ceil(256));
        assert_eq!(
            r.tflops,
            2. * (m * k * n) as f64 * size as f64 / r.elapsed.as_secs_f64() / 1e12
        );
        assert_eq!(
            (after.upload, after.download),
            (before.upload, before.download)
        );
        for (i, y) in ys.iter().enumerate() {
            for (j, (&got, &want)) in y
                .to_vec()?
                .iter()
                .zip(&expected[i % expected.len()])
                .enumerate()
            {
                assert_eq!(
                    got.to_bits(),
                    want.to_bits(),
                    "{m} {k} {n} {i} {j} {got:e} vs {want:e}"
                );
            }
        }
        println!(
            "{m},{k},{n},{size},{:?},{:?},{wide},{trial},{},{},{},{},{},{},{},0,0,pass",
            layouts[0],
            layouts[1],
            r.launches,
            r.elapsed.as_nanos(),
            host.as_nanos(),
            baseline.as_ref().map_or(0, |p| p.launches),
            baseline.as_ref().map_or(0, |p| p.elapsed.as_nanos()),
            r.tflops,
            m * n * size
        );
    }
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let a = s.from_slice([2, 3], &[1., 2., 3., 4., 5., 6.])?;
    let b = s.from_slice([3, 2], &[1., 2., 3., 4., 5., 6.])?;
    let (out, _) = s.batched_exact(&[&a], &[&b], Schedule::auto().tiles(Tiles::new([3])?))?;
    assert_eq!(out[0].to_vec()?, [22., 28., 49., 64.]);
    println!(
        "m,k,n,batch,left,right,wide,trial,launches,ns,host_ns,baseline_launches,baseline_ns,tflops,verified,upload,download,verification"
    );
    let tiled = [Layout::Tiled; 2];
    let packed = [Layout::Left, Layout::Right];
    for (shape, size, layouts) in [
        ([1, 1, 1], 257, [Layout::Vector; 2]),
        ([1, 1, 129], 11, [Layout::Vector; 2]),
        ([257, 1, 1], 33, [Layout::Vector; 2]),
        ([129, 257, 1], 2, [Layout::Tiled, Layout::Vector]),
        ([1, 257, 129], 2, [Layout::Vector, Layout::Tiled]),
        ([1, 32768, 1], 1, [Layout::Vector; 2]),
        ([7, 1025, 9], 2, packed),
        ([3, 129, 13], 3, [Layout::Right, Layout::Left]),
        ([129, 11, 133], 2, tiled),
        ([3, 5, 9], 9, tiled),
    ] {
        check(&s, shape, size, layouts, true, false)?;
    }
    for (shape, size, layouts) in [
        ([4, 7, 5], 4, tiled),
        ([17, 135, 19], 4, tiled),
        ([17, 135, 19], 4, packed),
        ([32, 32, 32], 8, tiled),
        ([64, 127, 64], 4, tiled),
        ([129, 129, 17], 2, tiled),
    ] {
        check(&s, shape, size, layouts, false, true)?;
    }
    let hostile = s.from_slice([1, 3], &[f64::MAX, 1., -f64::MAX])?;
    let v = s.from_slice([3, 1], &[f64::MAX, 1., f64::MAX])?;
    let (z, _) = s.batched_exact(&[&hostile], &[&v, &v, &v], Schedule::auto())?;
    for x in z {
        assert_eq!(x.to_vec()?, [1.]);
    }
    let z = s.batched_exact(&[&out[0]], &[&out[0]], Schedule::auto())?.0;
    assert_eq!(z[0].to_vec()?, [1856., 2408., 4214., 5468.]);
    Ok(())
}
