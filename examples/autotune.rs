//! Exclusive P150a only. Compare partitions of the same integer recurrence
//! workload. Time host launch through completion, excluding verification.
use std::time::Instant;
use tt_bare::*;

#[tt_bare::kernel]
fn recurrence(_: u32, hart: u32, arg: u32) -> u32 {
    let start = arg & 4095;
    let count = (arg >> 12) & 4095;
    let mut total = 0u32;
    for j in start..start + count {
        let mut x = ((arg >> 24) + hart) ^ j;
        for _ in 0..1024 {
            x = x.rotate_left(5).wrapping_add(17);
        }
        total = total.wrapping_add(x);
    }
    total
}

fn benchmark(d: &mut Device, c: TuneConfig, i: TuneInput<'_>) -> Result<Measurement> {
    let count = c.tiles.indices().count();
    let jobs = i.shape[0] / count;
    let mut input = [0; TILES];
    let mut expected = [[0u32; 5]; TILES];
    for (rank, t) in c.tiles.indices().enumerate() {
        let start = rank * jobs;
        input[t] = start as u32 | (jobs as u32) << 12 | (i.id as u32) << 24;
        for (hart, sum) in expected[t].iter_mut().enumerate() {
            for j in start..start + jobs {
                let x = (i.id as u32 + hart as u32) ^ j as u32;
                *sum =
                    sum.wrapping_add((0..1024).fold(x, |v, _| v.rotate_left(5).wrapping_add(17)));
            }
        }
    }
    let mut samples = [0; 5];
    let mut accurate = true;
    for ns in &mut samples {
        let start = Instant::now();
        let out = recurrence_on(d, c.tiles, &input)?;
        *ns = start.elapsed().as_nanos() as u64;
        accurate &= c.tiles.indices().all(|t| out[t] == expected[t]);
    }
    samples.sort_unstable();
    println!(
        "input={} tiles={count} median={} ns accurate={accurate}",
        i.id, samples[2]
    );
    Ok(Measurement {
        ns: samples[2],
        accurate,
    })
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let train = TuneInput::new(&[256, 1], 7);
    let unseen = TuneInput::new(&[384, 1], 19);
    let hash = recurrence_image()
        .bytes()
        .iter()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
    let image = format!("{hash:x}");
    let mut t = Tuner {
        key: TuneKey {
            arch: "Blackhole",
            card_id: "process-local P150a 0",
            image_hash: &image,
            op_kind: "rotate-add",
            shape: train.shape,
            dtype: DType::U32,
            layout: Layout::Vector,
            mode: Mode::Exact,
        },
        limits: TuneLimits {
            minimum: [Some(matrix::Fidelity::LoFi); 4],
            ..Default::default()
        },
        space: SearchSpace {
            tiles: Axis::Search(vec![
                Tiles::new([0])?,
                Tiles::new(0..4)?,
                Tiles::new(0..16)?,
                Tiles::new((0..16).map(|i| i * 7))?,
            ]),
            ..Default::default()
        },
    };
    let baseline = t.space.candidate(0)?;
    let reference = benchmark(&mut d, baseline, unseen)?;
    if !reference.accurate {
        return Err(Error::other("invalid baseline"));
    }
    let mut cache = TuneCache::default();
    let winner = t.tune(
        &mut cache,
        train,
        HeldOutValidation {
            cases: &[(unseen, reference.ns)],
            top_k: 3,
        },
        |c, i| benchmark(&mut d, c, i),
    )?;
    let restored = TuneCache::decode(&cache.encode())?;
    assert_eq!(restored.lookup(&t, train)?, Some(winner));
    println!("validated {winner:?}");
    let sample = benchmark(&mut d, winner, train)?;
    if !sample.accurate {
        return Err(Error::other("verification failed on cached launch"));
    }
    let telemetry = d.telemetry()?;
    if telemetry.input_w > 0 && telemetry.ai_mhz > 0 {
        // Count one rotate and one add per iteration. No floating point work.
        let work = RooflineWork {
            executed_ops: train.shape[0] as u64 * 5 * 1024 * 2,
            ..Default::default()
        };
        let model = RooflineModel {
            theoretical: HardwareCeilings::p150a(
                ComputeEngine::BabyRiscV,
                5 * winner.tiles.indices().count(),
                1350.,
            )?,
            measured: None,
        };
        println!(
            "Post-launch telemetry estimate {}",
            model.analyze(
                work,
                sample.ns as f64,
                telemetry.ai_mhz as f64,
                telemetry.input_w as f64
            )?
        );
    }
    t.space.tiles = Axis::Fixed(winner.tiles);
    assert!(restored.lookup(&t, train)?.is_none());
    Ok(())
}
