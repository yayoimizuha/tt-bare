//! Sparse top-2 MoE, deterministic fixture. Run only on an exclusive card.
//! --in-vram preloads all experts. Otherwise --dir=PATH (default .) must
//! support O_TMPFILE and O_DIRECT. Use an NVMe mount for storage benchmarks.
//! --rope rotates X before the block. --fp32 rounds FFN inputs to FP32.
//! --tune calibrates softmax outside the block. --check-stages also reads
//! intermediates after timing. Unit tests never construct a Device.
//!
//! Session owns Device exclusively and exposes no HostDma or tensor import.
//! Thus direct I/O uses aligned host buffers and explicit from_typed uploads.
//! The file stores logical row-major FP32, not raw bank extents. Only routing
//! metadata crosses PCIe between compute stages besides new expert weights.
use rustix::fd::OwnedFd;
use rustix::{
    fs::{Mode as Permissions, OFlags, fsync, open},
    io::{pread, pwrite},
};
use std::time::Instant;
use tt_bare::*;

const T: usize = 8;
const D: usize = 128;
const H: usize = 256;
const E: usize = 16;
const K: usize = 2;
const EPS: f64 = 1e-5;
const MATRIX: usize = D * H;
const PAGE: usize = 4096;
const RECORD: usize = (3 * MATRIX * 4).next_multiple_of(PAGE);

#[derive(Default)]
struct Options {
    resident: bool,
    rope: bool,
    fp32: bool,
    tune: bool,
    stages: bool,
    dir: String,
}

fn samples(n: usize, mut seed: u64, scale: f64) -> Vec<f64> {
    (0..n)
        .map(|_| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed as i64 as f64 / (1u64 << 63) as f64) * scale
        })
        .collect()
}

struct Inputs {
    x: Vec<f64>,
    r: Vec<f64>,
    router: Vec<f64>,
    cos: Vec<f64>,
    sin: Vec<f64>,
}
impl Inputs {
    fn new() -> Self {
        let (sin, cos) = (0..T * D / 2)
            .map(|i| {
                let pos = i / (D / 2);
                let freq = 10000f64.powf(-((i % (D / 2)) as f64) * 2. / D as f64);
                (pos as f64 * freq).sin_cos()
            })
            .unzip();
        Self {
            x: samples(T * D, 1, 1.),
            r: samples(T * D, 2, 0.25),
            router: samples(D * E, 3, 0.15),
            cos,
            sin,
        }
    }
}

// One independent, reproducible gate/up/down record per expert.
fn expert(id: usize) -> Vec<f32> {
    samples(3 * MATRIX, 100 + id as u64, 0.125)
        .into_iter()
        .map(|v| v as f32)
        .collect()
}
fn offset(id: usize) -> u64 {
    (id * RECORD) as u64
}
fn pack(buf: &mut [u8], w: &[f32]) {
    assert_eq!(w.len(), 3 * MATRIX);
    buf.fill(0);
    for (word, x) in buf[..w.len() * 4].as_chunks_mut::<4>().0.iter_mut().zip(w) {
        word.copy_from_slice(&x.to_le_bytes());
    }
}
fn unpack(buf: &[u8]) -> Vec<f32> {
    buf[..3 * MATRIX * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&v| f32::from_le_bytes(v))
        .collect()
}
fn aligned(storage: &mut [u8]) -> &mut [u8] {
    let skip = storage.as_ptr().align_offset(PAGE);
    &mut storage[skip..skip + RECORD]
}
fn store(dir: &str) -> Result<OwnedFd> {
    let f = open(
        dir,
        OFlags::TMPFILE | OFlags::DIRECT | OFlags::RDWR | OFlags::CLOEXEC,
        Permissions::RUSR | Permissions::WUSR,
    )?;
    let mut storage = vec![0; RECORD + PAGE];
    let buf = aligned(&mut storage);
    for id in 0..E {
        pack(buf, &expert(id));
        if pwrite(&f, buf, offset(id))? != RECORD {
            return Err(Error::other("short expert write"));
        }
    }
    fsync(&f)?;
    Ok(f)
}

// Rendezvous bounds memory to the current upload and one record ahead.
// The reader never touches the Session. Dropping rx cancels a blocked send.
fn stream(
    ids: &[usize],
    mut read: impl FnMut(usize, &mut [u8]) -> Result<()> + Send,
    mut consume: impl FnMut(usize, &[f32]) -> Result<()>,
) -> Result<()> {
    std::thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::sync_channel(0);
        scope.spawn(move || {
            let mut storage = vec![0; RECORD + PAGE];
            let buf = aligned(&mut storage);
            for &id in ids {
                let result = read(id, buf).map(|_| unpack(buf));
                let failed = result.is_err();
                if tx.send(result).is_err() || failed {
                    break;
                }
            }
        });
        for &id in ids {
            let w = rx
                .recv()
                .map_err(|_| Error::other("expert reader stopped"))??;
            consume(id, &w)?;
        }
        Ok(())
    })
}

fn project<W: Copy + Into<f64>>(x: &[f64], w: &[W], n: usize) -> Vec<f64> {
    assert_eq!(w.len(), x.len() * n);
    let mut y = vec![0.; n];
    for (&v, row) in x.iter().zip(w.chunks_exact(n)) {
        for (z, &a) in y.iter_mut().zip(row) {
            *z += v * a.into()
        }
    }
    y
}
fn route(logits: &[f64]) -> ([usize; K], [f64; K]) {
    let mut ids: Vec<_> = (0..logits.len()).collect();
    // Stable sort retains column order, including +0 versus -0.
    ids.sort_by(|&a, &b| logits[b].partial_cmp(&logits[a]).unwrap());
    let best = [ids[0], ids[1]];
    let q = (logits[best[1]] - logits[best[0]]).exp();
    (best, [1. / (1. + q), q / (1. + q)])
}
fn round_input(x: &mut [f64], fp32: bool) {
    if fp32 {
        for v in x {
            *v = (*v as f32) as f64
        }
    }
}
fn ffn(mut x: Vec<f64>, w: &[f32], fp32: bool) -> (Vec<f64>, Vec<f64>) {
    round_input(&mut x, fp32);
    let mut hidden = project(&x, &w[..MATRIX], H);
    let up = project(&x, &w[MATRIX..2 * MATRIX], H);
    for (v, u) in hidden.iter_mut().zip(up) {
        *v = *v / (1. + (-*v).exp()) * u
    }
    round_input(&mut hidden, fp32);
    let out = project(&hidden, &w[2 * MATRIX..], D);
    (hidden, out)
}
#[derive(Default)]
struct Oracle {
    residual: Vec<f64>,
    norm: Vec<f64>,
    ids: Vec<usize>,
    values: Vec<f64>,
    prob: Vec<f64>,
    hidden: Vec<Vec<f64>>,
    experts: Vec<Vec<f64>>,
    output: Vec<f64>,
}
fn reference(a: &Inputs, opt: &Options) -> Oracle {
    let mut o = Oracle::default();
    let mut x = a.x.clone();
    if opt.rope {
        for (i, p) in x.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let (c, s) = (a.cos[i], a.sin[i]);
            (p[0], p[1]) = (p[0] * c - p[1] * s, p[0] * s + p[1] * c);
        }
    }
    for (v, r) in x.iter_mut().zip(&a.r) {
        *v += r
    }
    o.residual = x.clone();
    for row in x.as_chunks::<D>().0.iter() {
        let rms = (row.iter().map(|v| v * v).sum::<f64>() / D as f64 + EPS).sqrt();
        let norm: Vec<_> = row.iter().map(|v| v / rms).collect();
        let logits = project(&norm, &a.router, E);
        let (ids, weights) = route(&logits);
        let mut y = row.to_vec();
        for (id, p) in ids.into_iter().zip(weights) {
            let (hidden, out) = ffn(norm.clone(), &expert(id), opt.fp32);
            for (v, z) in y.iter_mut().zip(&out) {
                *v += p * z
            }
            o.hidden.push(hidden);
            o.experts.push(out);
            o.values.push(logits[id]);
        }
        o.ids.extend(ids);
        o.prob.extend(weights);
        o.norm.extend(norm);
        o.output.extend(y);
    }
    o
}

fn check(name: &str, got: &[f64], want: &[f64], tol: f64) -> Result<()> {
    if got.len() != want.len() {
        return Err(Error::other(format!("{name} length mismatch")));
    }
    let (mut abs, mut rel) = (0f64, 0f64);
    let mut failure = None;
    for (i, (&x, &y)) in got.iter().zip(want).enumerate() {
        let d = (x - y).abs();
        abs = abs.max(d);
        if d > 0. {
            rel = rel.max(d / y.abs())
        }
        if !d.is_finite() || d > tol + tol * y.abs() {
            failure.get_or_insert(i);
        }
    }
    println!(
        "{name} n={} max_abs={abs:.6e} max_rel={rel:.6e} atol=rtol={tol:e}",
        got.len()
    );
    if let Some(i) = failure {
        return Err(Error::other(format!(
            "{name}[{i}] got {} expected {}",
            got[i], want[i]
        )));
    }
    Ok(())
}

type Weights<'s> = [TypedTensor<'s>; 3];
fn upload<'s>(s: &'s Session, w: &[f32]) -> Result<Weights<'s>> {
    Ok([
        s.from_typed([D, H], &w[..MATRIX])?,
        s.from_typed([D, H], &w[MATRIX..2 * MATRIX])?,
        s.from_typed([H, D], &w[2 * MATRIX..])?,
    ])
}

// Positions in the flattened [token, rank] table double as probability indices.
fn groups(ids: &[f64]) -> Result<Vec<Vec<usize>>> {
    if ids.len() != T * K {
        return Err(Error::other("wrong route count"));
    }
    let mut g = vec![vec![]; E];
    for (i, &id) in ids.iter().enumerate() {
        if id as usize >= E || id as usize as f64 != id || (i % K == 1 && ids[i - 1] == id) {
            return Err(Error::other(format!("invalid route {i} -> {id}")));
        }
        g[id as usize].push(i);
    }
    Ok(g)
}

fn stage<A>(s: &Session, name: &str, compute: bool, run: impl FnOnce() -> Result<A>) -> Result<A> {
    let before = s.traffic();
    let start = Instant::now();
    let a = run()?;
    let elapsed = start.elapsed();
    let after = s.traffic();
    let up = after.upload - before.upload;
    let down = after.download - before.download;
    let kind = if compute { "implicit" } else { "explicit" };
    println!("{name} wall={elapsed:?} {kind} upload={up} download={down}");
    if compute && (up != 0 || down != 0) {
        return Err(Error::other(format!("implicit transfer in {name}")));
    }
    Ok(a)
}

// A process-local cache avoids stale schedules across builds or cards.
fn tune(s: &Session) -> Result<Schedule> {
    let shape = [T, K];
    let train = TuneInput::new(&shape, 40);
    let held = TuneInput::new(&shape, 41);
    let tuner = Tuner {
        key: TuneKey {
            arch: "Blackhole",
            card_id: "P150a 0",
            image_hash: "process-local",
            op_kind: "router softmax",
            shape: &shape,
            dtype: DType::F64,
            layout: Layout::Tiled,
            mode: Mode::Exact,
        },
        limits: TuneLimits {
            minimum: [Some(matrix::Fidelity::LoFi); 4],
            ..Default::default()
        },
        space: SearchSpace {
            network: Axis::Search(vec![Network::Read0Write1, Network::Read1Write0]),
            strips: Axis::Fixed(32),
            ..Default::default()
        },
    };
    let measure = |c: TuneConfig, i: TuneInput<'_>| -> Result<Measurement> {
        let x = samples(T * K, i.id, 2.);
        let input = s.from_slice(shape, &x)?;
        let (out, r) = input.normalize_with(1, Normalization::Softmax, c.schedule())?;
        let accurate = out
            .to_vec()?
            .as_chunks::<K>()
            .0
            .iter()
            .zip(x.as_chunks::<K>().0.iter())
            .all(|(p, v)| {
                let a = 1. / (1. + (v[1] - v[0]).exp());
                (p[0] - a).abs() < 1e-10 && (p[1] - (1. - a)).abs() < 1e-10
            });
        Ok(Measurement {
            ns: r.elapsed.as_nanos() as u64,
            accurate,
        })
    };
    let baseline = measure(tuner.space.candidate(0)?, held)?;
    let mut cache = TuneCache::default();
    tuner.tune(
        &mut cache,
        train,
        HeldOutValidation {
            cases: &[(held, baseline.ns + baseline.ns / 5)],
            top_k: 2,
        },
        measure,
    )?;
    let config = TuneCache::decode(&cache.encode())?
        .lookup(&tuner, train)?
        .ok_or_else(|| Error::other("softmax cache miss"))?;
    println!("softmax cache hit network={:?}", config.network);
    Ok(config.schedule())
}

fn mm<'s>(
    reports: &mut Vec<Report>,
    a: &TypedTensor<'s>,
    b: &TypedTensor<'_>,
) -> Result<Tensor<'s>> {
    let (out, r) = a.matmul_with(b, Mode::Guarded, Schedule::auto())?;
    reports.push(r);
    Ok(out)
}

fn roofline(reports: &[Report], mhz: u32) -> Result<()> {
    let mut ns = 0.;
    let mut bound = [0.; 2];
    for report in reports {
        if let Some(work) = report.work {
            ns += report.elapsed.as_secs_f64() * 1e9;
            for (sum, cost) in bound.iter_mut().zip([work.minimum, work.maximum]) {
                *sum += cost.limit(mhz as f64, HardwareCeilings::GDDR_GBS)?.bound_ns;
            }
        }
    }
    if ns > 0. {
        println!(
            "Ozaki GEMM elapsed_ns={ns:.0} roofline={:.3}..{:.3}% at {mhz} MHz {} GB/s",
            100. * bound[0] / ns,
            100. * bound[1] / ns,
            HardwareCeilings::GDDR_GBS
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut opt = Options {
        dir: ".".into(),
        ..Default::default()
    };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--in-vram" => opt.resident = true,
            "--rope" => opt.rope = true,
            "--fp32" => opt.fp32 = true,
            "--check-stages" => opt.stages = true,
            "--tune" => opt.tune = true,
            v if v.starts_with("--dir=") => opt.dir = v[6..].into(),
            _ => return Err(Error::other(format!("unknown option {arg}"))),
        }
    }
    let a = Inputs::new();
    let cpu = reference(&a, &opt);
    let file = if opt.resident {
        None
    } else {
        Some(store(&opt.dir)?)
    };
    let s = Device::open()?.into_session();
    let schedule = if opt.tune {
        tune(&s)?
    } else {
        Schedule::auto()
    };
    let mut weights: Vec<Option<Weights<'_>>> = (0..E).map(|_| None).collect();
    let (x, r, router, angles) = stage(&s, "setup", false, || {
        if opt.resident {
            for (id, w) in weights.iter_mut().enumerate() {
                *w = Some(upload(&s, &expert(id))?)
            }
        }
        let angles = if opt.rope {
            Some((
                s.from_slice([T, D / 2], &a.cos)?,
                s.from_slice([T, D / 2], &a.sin)?,
            ))
        } else {
            None
        };
        Ok((
            s.from_slice([T, D], &a.x)?,
            s.from_slice([T, D], &a.r)?,
            s.from_slice([D, E], &a.router)?,
            angles,
        ))
    })?;
    let x = if let Some((c, sin)) = angles {
        stage(&s, "RoPE", true, || x.rope(&c, &sin))?
    } else {
        x
    };
    let (norm, residual) = stage(&s, "1 residual RMSNorm", true, || {
        Ok((x.fused_residual_rms_norm(&r, EPS)?, x.add(&r)?))
    })?;
    let mut reports = Vec::new();
    let (values, indices, prob) = stage(&s, "2 router", true, || {
        let (logits, report) = norm.matmul_with(&router, Mode::Guarded, Schedule::auto())?;
        reports.push(report);
        let (v, i) = logits.topk(K)?;
        let (p, _) = v.normalize_with(1, Normalization::Softmax, schedule)?;
        Ok((v, i, p))
    })?;
    let ids = stage(&s, "route IDs", false, || indices.to_vec())?;
    let grouped = groups(&ids)?;
    check(
        "topk IDs",
        &ids,
        &cpu.ids.iter().map(|&id| id as f64).collect::<Vec<_>>(),
        0.,
    )?;
    let plans = stage(&s, "dispatch maps", false, || {
        let mut plans = vec![];
        for (id, slots) in grouped.iter().enumerate() {
            if slots.is_empty() {
                continue;
            }
            let rows: Vec<_> = slots.iter().map(|i| i / K).collect();
            plans.push((
                id,
                s.prepare_gather([T, D], 0, &rows)?,
                s.prepare_gather([T * K, 1], 0, slots)?,
                s.prepare_scatter([T, D], 0, &rows)?,
            ));
        }
        Ok(plans)
    })?;
    println!("active={}/{} record_bytes={RECORD}", plans.len(), E);
    stage(&s, "3 expert weights", false, || {
        if let Some(f) = file {
            let active: Vec<_> = plans.iter().map(|p| p.0).collect();
            stream(
                &active,
                |id, buf| {
                    if pread(&f, buf, offset(id))? != RECORD {
                        return Err(Error::other(format!("short read for expert {id}")));
                    }
                    Ok(())
                },
                |id, w| {
                    weights[id] = Some(upload(&s, w)?);
                    Ok(())
                },
            )?;
        }
        Ok(())
    })?;
    let mut intermediate = vec![];
    let output = stage(&s, "4 sparse SwiGLU + residual", true, || {
        let mut sum = None;
        let dtype = if opt.fp32 { DType::F32 } else { DType::F64 };
        for (id, gather, select, scatter) in plans {
            let [gate, up, down] = weights[id].as_ref().unwrap();
            let x = gather.gather(&norm)?.cast(dtype)?;
            let h = mm(&mut reports, &x, gate)?
                .swiglu(&mm(&mut reports, &x, up)?)?
                .cast(dtype)?;
            let y = mm(&mut reports, &h, down)?;
            let (p, _) = select.run(prob.reshape([T * K, 1])?, None, Schedule::auto())?;
            let base = sum.as_ref().unwrap_or(&residual);
            let updated = gather.gather(base)?.add(&y.mul(&p)?)?;
            sum = Some(scatter.scatter(base, &updated)?);
            if opt.stages {
                intermediate.push((id, h, y))
            }
        }
        sum.ok_or_else(|| Error::other("empty routing plan"))
    })?;
    let t = s.telemetry()?;
    println!(
        "clock={} MHz input={} W ASIC={} C GDDR={} C",
        t.ai_mhz, t.input_w, t.asic_c, t.gddr_c
    );
    roofline(&reports, t.ai_mhz)?;
    let tol = if opt.fp32 { 2e-6 } else { 1e-9 };
    stage(&s, "explicit verification", false, || {
        if opt.stages {
            check("residual", &residual.to_vec()?, &cpu.residual, 1e-11)?;
            check("RMSNorm", &norm.to_vec()?, &cpu.norm, 1e-11)?;
            check("topk logits", &values.to_vec()?, &cpu.values, 1e-10)?;
            check("probabilities", &prob.to_vec()?, &cpu.prob, 1e-10)?;
            for (id, h, y) in intermediate {
                let hidden: Vec<_> = grouped[id]
                    .iter()
                    .flat_map(|&i| cpu.hidden[i].iter().copied())
                    .collect();
                check(&format!("SwiGLU {id}"), &h.to_vec()?, &hidden, tol)?;
                let expected: Vec<_> = grouped[id]
                    .iter()
                    .flat_map(|&i| cpu.experts[i].iter().copied())
                    .collect();
                check(&format!("expert {id}"), &y.to_vec()?, &expected, tol)?;
            }
        }
        check("output", &output.to_vec()?, &cpu.output, tol)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_top_two() {
        assert_eq!(route(&[-0., 0., 0.]), ([0, 1], [0.5, 0.5]));
        assert_eq!(route(&[1., 2., 2., 2.]).0, [1, 2]);
        let (ids, p) = route(&[1000., -1000., 1001.]);
        assert_eq!(ids, [2, 0]);
        assert!((p[0] + p[1] - 1.).abs() < 1e-15);
        assert!((p[0] / p[1] - 1f64.exp()).abs() < 1e-14);
    }
    #[test]
    fn direct_records() {
        let mut storage = vec![0; RECORD + PAGE];
        let buf = aligned(&mut storage);
        assert_eq!(buf.as_ptr().align_offset(PAGE), 0);
        for id in 0..E {
            assert_eq!(offset(id) % PAGE as u64, 0);
            assert_eq!(offset(id + 1) - offset(id), RECORD as u64);
        }
        let w = expert(E - 1);
        pack(buf, &w);
        for i in [0, MATRIX, 2 * MATRIX, 3 * MATRIX - 1] {
            assert_eq!(&buf[i * 4..i * 4 + 4], &w[i].to_le_bytes());
        }
        assert_eq!(unpack(buf), w);
    }
    #[test]
    fn pipelined_order_and_errors() {
        let ids = [7, 2, 11];
        let mut seen = vec![];
        stream(
            &ids,
            |id, buf| {
                pack(buf, &expert(id));
                Ok(())
            },
            |id, w| {
                assert_eq!(w, expert(id));
                seen.push(id);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(seen, ids);
        assert!(
            stream(
                &ids,
                |_, _| Err(Error::other("read failed")),
                |_, _| panic!()
            )
            .is_err()
        );
        assert!(
            stream(
                &ids,
                |_, _| Ok(()),
                |_, _| Err(Error::other("upload failed"))
            )
            .is_err()
        );
    }
    #[test]
    fn reject_bad_routes() {
        for bad in [f64::NAN, -1., 0.5, E as f64, 1.] {
            let mut ids = [0., 1.].repeat(T);
            ids[0] = bad;
            assert!(groups(&ids).is_err());
        }
    }
    #[test]
    fn known_swiglu() {
        let mut w = vec![0f32; MATRIX * 3];
        w[H + 2] = 1.;
        w[MATRIX + 2] = 3.;
        w[2 * MATRIX + 2 * D + 4] = -2.;
        let mut x = vec![0.; D];
        x[0] = 2.;
        x[1] = -1.;
        let mut y = vec![0.; D];
        y[4] = 12. / (1. + 1f64.exp());
        check("sparse FFN", &ffn(x, &w, false).1, &y, 1e-14).unwrap();
    }
    #[test]
    fn oracle_and_grouped_dispatch() {
        let a = Inputs::new();
        for fp32 in [false, true] {
            let opt = Options {
                fp32,
                rope: fp32,
                ..Default::default()
            };
            let o = reference(&a, &opt);
            let ids: Vec<_> = o.ids.iter().map(|&i| i as f64).collect();
            let g = groups(&ids).unwrap();
            assert!(g.iter().any(Vec::is_empty));
            assert!(g.iter().any(|v| v.len() > 1));
            let mut y = a.r.clone();
            for (i, pair) in a.x.as_chunks::<2>().0.iter().enumerate() {
                let (c, s) = if opt.rope {
                    (a.cos[i], a.sin[i])
                } else {
                    (1., 0.)
                };
                y[2 * i] += pair[0] * c - pair[1] * s;
                y[2 * i + 1] += pair[0] * s + pair[1] * c;
            }
            for (t, row) in y.as_chunks::<D>().0.iter().enumerate() {
                let scale = (EPS + row.iter().map(|x| x * x / D as f64).sum::<f64>()).sqrt();
                let norm = &o.norm[t * D..(t + 1) * D];
                assert!(
                    norm.iter()
                        .zip(row)
                        .all(|(x, r)| (x * scale - r).abs() < 1e-14)
                );
                let p = &o.prob[t * K..(t + 1) * K];
                assert!((p[0] + p[1] - 1.).abs() < 1e-15 && p[0] >= p[1]);
            }
            for (id, slots) in g.iter().enumerate() {
                if slots.is_empty() {
                    continue;
                }
                let mut buf = vec![0; RECORD];
                pack(&mut buf, &expert(id));
                let w = unpack(&buf);
                for &slot in slots {
                    let start = slot / K * D;
                    let (_, out) = ffn(o.norm[start..start + D].to_vec(), &w, fp32);
                    for (v, z) in y[start..start + D].iter_mut().zip(out) {
                        *v += o.prob[slot] * z
                    }
                }
            }
            check("grouped", &y, &o.output, 1e-14).unwrap();
        }
    }
    #[test]
    fn verification_rejects_failures() {
        for bad in [f64::NAN, f64::INFINITY, 1.0001] {
            assert!(check("bad", &[0., bad], &[0., 1.], 1e-9).is_err());
        }
        assert!(check("short", &[], &[0.], 1e-9).is_err());
    }
}
