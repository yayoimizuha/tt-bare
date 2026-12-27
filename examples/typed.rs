//! P06. Storage conversion on P150a, independent packed representations,
//! boundaries and arithmetic on exactly decoded inputs.
use tt_bare::{
    BfpRounding, DType, Device, Mode, Order, Placement, Result, Schedule, Session, Storage,
    StoragePlan, Tiles, View,
};
fn smoke(s: &Session) -> Result<()> {
    let a = s.from_typed([2, 3], &[-0.0f32, 1., 2., 3., 4., 5.])?;
    let f = a.to_tensor()?;
    assert_eq!(f.to_vec()?, [-0., 1., 2., 3., 4., 5.]);
    let b = f.transpose().cast(DType::F16)?;
    assert_eq!(b.to_vec()?, [0., 3., 1., 4., 2., 5.]);
    let before = s.traffic();
    let (c, report) = a.matmul_with(&b, Mode::Exact, Schedule::auto())?;
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    assert_eq!(report.total_launches(), 5);
    assert!(
        report.elapsed
            >= report.gemm
                + report
                    .materialize
                    .iter()
                    .chain(report.repack.iter())
                    .sum::<std::time::Duration>()
    );
    assert_eq!(c.to_vec()?, [5., 14., 14., 50.]);
    let copy = b.relocate(Placement::Replicated, Schedule::auto())?.0;
    for i in 0..8 {
        assert_eq!(copy.packed_bytes(i)?, b.packed_bytes(0)?);
    }
    Ok(())
}

fn reference(plan: StoragePlan, data: &[f64]) -> (Vec<u8>, Vec<f64>) {
    let mut raw = vec![0u8; plan.packed_bytes()];
    let mut decoded = vec![0.; data.len()];
    let dtype = plan.dtype();
    let storage = plan.storage();
    let [m, n] = plan.shape();
    let width = dtype.bits() as usize;
    for (page, buf) in raw.chunks_mut(dtype.page_bytes() as usize).enumerate() {
        for group in 0..64 {
            let xy: [_; 16] = std::array::from_fn(|i| {
                let t = 16 * group + i;
                let j = page * 1024 + t;
                let (r, c) = match storage.order {
                    Order::RowMajor => (j / n, j % n),
                    Order::ColumnMajor => (j % m, j / m),
                    Order::Tile32 => {
                        let p = n.div_ceil(32);
                        let face = t / 256;
                        (
                            page / p * 32 + face / 2 * 16 + t % 256 / 16,
                            page % p * 32 + face % 2 * 16 + t % 16,
                        )
                    }
                };
                let coord = (r < m && c < n).then_some([r, c]);
                assert_eq!(plan.coordinates(page, t), coord);
                coord.map(|[i, j]| i * n + j)
            });
            let x = xy.map(|index| index.map_or(0., |j| data[j]));
            let packed = dtype.encode_block(x, storage.rounding);
            if let Some(block) = packed {
                buf[group] = block.exponent;
            }
            for i in 0..16 {
                let (bits, value) = if let Some(block) = packed {
                    (
                        u64::from(block.values[i]),
                        dtype
                            .decode_block_value(block.exponent, block.values[i])
                            .unwrap(),
                    )
                } else {
                    let bits = dtype.encode(x[i]).unwrap();
                    (bits, dtype.decode(bits).unwrap())
                };
                if let Some(j) = xy[i] {
                    decoded[j] = value;
                } else {
                    assert_eq!(bits, 0);
                }
                let off = (group * 16 + i) * width;
                let start = dtype.header_bytes() as usize + off / 8;
                if width == 4 {
                    buf[start] |= (bits as u8) << (off % 8);
                } else {
                    buf[start..start + width / 8].copy_from_slice(&bits.to_le_bytes()[..width / 8]);
                }
            }
        }
    }
    (raw, decoded)
}
fn check(
    s: &Session,
    v: View<'_, '_>,
    expected: &[f64],
    name: &str,
    storage: Storage,
    dtype: DType,
    select: bool,
) -> Result<()> {
    let plan = StoragePlan::new(v.shape(), dtype, storage)?;
    let (packed, values) = reference(plan, expected);
    let q = if select {
        Schedule::auto().tiles(Tiles::new([11, 13, 14, 29, 74])?)
    } else {
        Schedule::auto()
    };
    let before = s.traffic();
    let (data, r) = v.cast_with(dtype, storage, q)?;
    assert_eq!(data.plan(), plan);
    assert_eq!(r.bytes_written, plan.physical_bytes());
    let (out, t) = data.to_tensor_with(q)?;
    let (moved, transfer) = data.relocate(Placement::Sharded { first: 5, banks: 5 }, q)?;
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    for copy in 0..storage.placement.copies() {
        let actual = data.packed_bytes(copy as usize)?;
        if actual != packed {
            let index = actual
                .iter()
                .zip(&packed)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!(
                "{name} {plan:?} packed byte {index} 0x{:02x} vs 0x{:02x}",
                actual[index], packed[index]
            );
        }
    }
    assert_eq!(moved.packed_bytes(0)?, packed);
    for (i, (&a, &b)) in out.to_vec()?.iter().zip(&values).enumerate() {
        assert_eq!(
            a.to_bits(),
            b.to_bits(),
            "{name} {plan:?} at {i} {a:e} vs {b:e}"
        );
    }
    let [m, n] = plan.shape();
    let placement = match storage.placement {
        Placement::Interleaved { .. } => "interleaved",
        Placement::Sharded { .. } => "sharded",
        _ => "replicated",
    };
    println!(
        "{name},{m},{n},{dtype:?},{:?},{placement},{:?},{select},{},{},{},{},{},{},{},{},0,0,pass",
        storage.order,
        storage.rounding,
        plan.pages(),
        plan.bytes_per_bank(),
        plan.physical_bytes(),
        r.elapsed.as_nanos(),
        t.elapsed.as_nanos(),
        transfer.elapsed.as_nanos(),
        m * n,
        plan.physical_bytes() + packed.len()
    );
    Ok(())
}

fn values(n: usize) -> Vec<f64> {
    let tiny = f64::from_bits(1);
    let edge = [
        0.,
        -0.,
        tiny,
        -tiny,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        1.,
        -1.,
        0.5,
        1.5,
        0.390625,
        1.9921875,
        1.0 + 2f64.powi(-11),
        1.0 + 2f64.powi(-11) + f64::EPSILON,
        1.0 + 2f64.powi(-8),
        2f64.powi(-14),
        2f64.powi(-25),
        2f64.powi(-24),
        2f64.powi(-133),
        2f64.powi(-149),
        f32::MAX as f64,
        -f64::MAX,
        f64::MAX,
        -65504.,
        65504.,
        65520.,
        65535.99,
        2147483647.,
        -2147483649.,
        4294967295.,
        4294967296.,
    ];
    let mut state = 577955002151u64;
    (0..n)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if i % 113 < edge.len() {
                edge[i % 113]
            } else if i % 113 >= 64 {
                ((state % 300001) as f64 - 150000.) / 37.
            } else {
                f64::from_bits((state & 0x800f_ffff_ffff_ffff) | (((state >> 52) % 2047) << 52))
            }
        })
        .collect()
}
fn typed_inputs(s: &Session) -> Result<()> {
    macro_rules! test {
        ($t:ty) => {
            let data: Vec<$t> = (0..3713)
                .map(|i| ((i * 337 % 9123) as f64 - 7563.875) as $t)
                .collect();
            let a = s.from_typed([47, 79], &data)?;
            assert_eq!(a.to_typed_vec::<$t>()?, data);
            let x = a.to_tensor()?;
            assert_eq!(
                x.to_vec()?,
                data.iter().map(|&v| v as f64).collect::<Vec<_>>()
            );
            for order in [Order::Tile32, Order::ColumnMajor] {
                let b = a.convert(a.dtype(), Storage::new(order))?;
                assert_eq!(b.to_typed_vec::<$t>()?, data);
            }
        };
    }
    test!(u8);
    test!(i8);
    test!(u16);
    test!(i16);
    test!(u32);
    test!(i32);
    test!(f32);
    test!(f64);
    assert!(s.from_typed([1, 1], &[f32::NAN]).is_err());
    let x = s.from_typed([1, 2], &[-0.0f32, 1.])?;
    assert!(x.to_typed_vec::<u32>().is_err());
    assert_eq!(x.to_typed_vec::<f32>()?[0].to_bits(), (-0.0f32).to_bits());
    Ok(())
}
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    smoke(&s)?;
    typed_inputs(&s)?;
    println!(
        "source,m,n,dtype,order,placement,bfp_rounding,selected,pages,reservation,bytes_written,pack_ns,unpack_ns,move_ns,elements,bytes_checked,upload,download,verification"
    );
    for [m, n] in [[1, 1], [1, 1027], [1025, 1], [33, 65], [137, 133]] {
        let data = values(m * n);
        let x = s.from_slice([m, n], &data)?;
        let transpose: Vec<_> = (0..m * n).map(|i| data[i % m * n + i / m]).collect();
        for dtype in DType::ALL {
            for (idx, order) in [Order::RowMajor, Order::ColumnMajor, Order::Tile32]
                .into_iter()
                .enumerate()
            {
                let placement = match idx {
                    0 => Placement::Interleaved { first: 3 },
                    1 => Placement::Sharded { first: 6, banks: 3 },
                    _ => Placement::Replicated,
                };
                let storage = Storage::new(order).placement(placement);
                check(&s, x.view(), &data, "original", storage, dtype, false)?;
                if m != 1 && n != 1 {
                    check(
                        &s,
                        x.transpose(),
                        &transpose,
                        "transpose",
                        storage,
                        dtype,
                        true,
                    )?;
                }
                if dtype.block_float() {
                    check(
                        &s,
                        x.view(),
                        &data,
                        "packer",
                        storage.rounding(BfpRounding::Packer),
                        dtype,
                        true,
                    )?;
                }
            }
        }
    }
    Ok(())
}
