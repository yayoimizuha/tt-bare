//! Session-level kernel with checked resident tensor bindings.
use tt_bare::{Binding, Device, Layout, Result, TILES, Tensor, Tiles};

#[tt_bare::kernel(zba_zbb)]
fn negate(tile: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    // Session::launch_kernel owns the immutable descriptor table.
    let (a, b) = unsafe { (tt::binding(0).unwrap(), tt::binding(1).unwrap()) };
    if a.shape() != b.shape() || a.layout() != b.layout() || a.writable() || !b.writable() {
        return u32::MAX;
    }
    let rank = arg & 0xffff;
    let workers = arg >> 16;
    let [m, n] = a.shape();
    let columns = n.div_ceil(128);
    let local = tt::L1Layout::new().allocate(a.block_bytes(), 64).unwrap();
    let net = if rank & 1 == 0 {
        tt::Noc::Zero
    } else {
        tt::Noc::One
    };
    unsafe {
        tt::transfers(tile, |q| {
            let mut job = rank;
            let mut count = 0;
            while job < m.div_ceil(128) * columns {
                let (r, c) = (job / columns, job % columns);
                let e = q.read(net, a.input_block(r, c).unwrap(), local).unwrap();
                q.wait(e).unwrap();
                // Toggle only logical sign bits. Leave padded +0 unchanged.
                {
                    let mut buffer = q.local(local).unwrap();
                    let words = buffer.words();
                    for i in 0..(m - r * 128).min(128) {
                        for j in 0..(n - c * 128).min(128) {
                            let off = if a.packed() {
                                i + j
                            } else if a.transposed() {
                                j * 128 + i
                            } else {
                                i * 128 + j
                            };
                            words[2 * off as usize + 1] ^= 1 << 31;
                        }
                    }
                }
                let e = q.write(net, local, b.output_block(r, c).unwrap()).unwrap();
                q.wait(e).unwrap();
                count += 1;
                job += workers;
            }
            count
        })
    }
}

#[tt_bare::kernel]
fn change_eight(tile: u32, hart: u32, fail: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    if fail == 1 {
        return u32::MAX;
    }
    unsafe {
        let b = tt::binding(0).unwrap();
        if b.range() != (64..128) || b.source(0, 0, 64).is_ok() || b.destination(0, 128, 64).is_ok()
        {
            return u32::MAX;
        }
        tt::transfers(tile, |q| {
            let tmp = tt::Local::new(0x20000, 64).unwrap();
            let r = q
                .read(tt::Noc::Zero, b.source(0, 64, 64).unwrap(), tmp)
                .unwrap();
            q.wait(r).unwrap();
            for word in q.local(tmp).unwrap().words().iter_mut().skip(1).step_by(2) {
                *word ^= 1 << 31;
            }
            let _write = q
                .write(tt::Noc::One, tmp, b.destination(0, 64, 64).unwrap())
                .unwrap();
            // Scope exit drains outstanding writes even without a wait call.
            8
        })
    }
}

fn inverted<'s>(x: &Tensor<'s>, s: &tt_bare::Session) -> Result<Tensor<'s>> {
    let mut out = x.empty_like()?;
    assert!(Binding::read(&out).is_err());
    assert!(Binding::update(&mut out).is_err());
    assert!(Binding::write(&mut out).range(0..64).is_err());
    drop(out);
    let mut out = x.zeros_like()?;
    let tiles = Tiles::new([0, 11, 59, 100, 119])?;
    let mut args = [0; TILES];
    for (i, t) in tiles.indices().enumerate() {
        args[t] = (5 << 16) | i as u32;
    }
    let r = unsafe {
        s.launch_kernel(
            negate_image(),
            tiles,
            &args,
            &mut [Binding::read(x)?, Binding::update(&mut out)?],
        )?
    };
    let [m, n] = x.shape();
    assert_eq!(
        r.values.iter().map(|a| a[0] as usize).sum::<usize>(),
        m.div_ceil(128) * n.div_ceil(128)
    );
    Ok(out)
}

fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let (m, n) = (129, 259);
    let data: Vec<_> = (0..m * n)
        .map(|i| ((13 * i + 3) % 31) as f64 - 15.)
        .collect();
    let neg: Vec<_> = data.iter().map(|x| -x).collect();
    for layout in [Layout::Tiled, Layout::Left, Layout::Right] {
        let x = s.tensor([m, n], layout, &data)?;
        let before = s.traffic();
        let y = inverted(&x, &s)?;
        let r = y.sum_dim(1)?;
        let col = y.sum_dim(0)?;
        let outer = r.matmul(&col)?;
        let z = inverted(&outer, &s)?;
        let row_sum = r.sum()?;
        let col_sum = col.sum_dim(1)?;
        let neg_col = inverted(&col, &s)?;
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        let rows: Vec<f64> = neg.chunks(n).map(|row| row.iter().sum()).collect();
        let cols: Vec<f64> = (0..n).map(|j| neg[j..].iter().step_by(n).sum()).collect();
        let ref_outer: Vec<_> = rows
            .iter()
            .flat_map(|a| cols.iter().map(move |b| a * b))
            .collect();
        let check = |a: &[f64], b: &[f64]| {
            assert_eq!(a.len(), b.len());
            for (x, y) in a.iter().zip(b) {
                assert_eq!(x.to_bits(), y.to_bits());
            }
        };
        check(&x.to_vec()?, &data);
        check(&y.to_vec()?, &neg);
        assert_eq!(row_sum.to_vec()?, [neg.iter().sum::<f64>()]);
        assert_eq!(col_sum.to_vec()?, row_sum.to_vec()?);
        assert_eq!(outer.to_vec()?, ref_outer);
        assert_eq!(
            z.to_vec()?,
            ref_outer.iter().map(|x| -x).collect::<Vec<_>>()
        );
        check(
            &neg_col.to_vec()?,
            &cols.iter().map(|x| -x).collect::<Vec<_>>(),
        );
        println!(
            "{layout:?} -> custom -> sum -> vector pair -> GEMM -> custom passed, 0 intermediate host matrix bytes"
        );
    }
    let mut want = data[..129].to_vec();
    let mut t = s.from_slice([1, want.len()], &want)?;
    let one = Tiles::new([119])?;
    assert!(Binding::read(&t)?.range(4..64).is_err());
    unsafe {
        s.launch_kernel(
            change_eight_image(),
            one,
            &[0; TILES],
            &mut [Binding::update(&mut t)?.range(64..128)?],
        )?;
    }
    for e in &mut want[8..16] {
        *e = -*e;
    }
    assert_eq!(t.to_vec()?, want);
    {
        let mut args = [Binding::update(&mut t)?.range(64..128)?];
        let failure = unsafe { s.launch_kernel(change_eight_image(), one, &[1; TILES], &mut args) }
            .unwrap_err();
        assert!(failure.to_string().contains("119 hart 0"));
        let before = s.traffic();
        assert!(
            unsafe { s.launch_kernel(change_eight_image(), one, &[0; TILES], &mut args) }.is_err()
        );
        assert_eq!(before.code, s.traffic().code);
    }
    assert!(t.to_vec().is_err());
    assert!(t.sum().is_err());
    println!("64 B update, output invalidation and stale binding rejection passed");
    Ok(())
}
