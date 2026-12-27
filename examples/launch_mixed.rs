//! Requires exclusive use of the card. Overwrites 4 KiB at 64 and 128 MiB
//! in each bank and the copy workers' L1 scratch. Path discovery is untimed.
use tt_bare::{Device, Memory, Result, SequenceReport, TILES, Tiles};

#[tt_bare::kernel]
fn left(tile: u32, hart: u32, x: u32) -> u32 {
    x.rotate_left(tile) ^ hart
}

#[tt_bare::kernel]
fn right(tile: u32, hart: u32, x: u32) -> u32 {
    x.rotate_right(tile) ^ hart
}

fn check(rows: &[[u32; 5]; TILES], inputs: &[u32; TILES], tiles: Tiles, right: bool) {
    for i in tiles.indices() {
        let x = if right {
            inputs[i].rotate_right(i as u32)
        } else {
            inputs[i].rotate_left(i as u32)
        };
        assert_eq!(rows[i], core::array::from_fn(|h| x ^ h as u32));
    }
}

fn main() -> Result<()> {
    const SRC: u32 = 64 << 20;
    const DST: u32 = 128 << 20;
    const N: usize = 4096;
    let trials = std::env::args()
        .nth(1)
        .map_or(20, |s| s.parse::<usize>().unwrap());
    assert!((1..=10000).contains(&trials));
    println!(
        "case,workers,trial,step,host_us,active_us,setup_us,launches,preparations,code_bytes,probes"
    );
    for disjoint in [false, true] {
        let mut d = Device::open()?;
        let paths = d.gddr_paths()?;
        let tiles = if disjoint {
            Tiles::new((0..TILES).filter(|&i| !paths.iter().any(|p| p.tile == i)))?
        } else {
            Tiles::ALL
        };
        let mut reports: Vec<(&str, SequenceReport)> = Vec::with_capacity(5);
        for trial in 0..trials {
            let inputs: [[u32; TILES]; 16] = core::array::from_fn(|j| {
                core::array::from_fn(|i| {
                    ((trial * 16 + j) as u32).wrapping_mul(0x9e3779b9) ^ (i as u32 + 1)
                })
            });
            let data: [u8; N] = core::array::from_fn(|j| (trial + j) as u8);
            for bank in 0..8 {
                unsafe {
                    d.write_memory(Memory::Gddr(bank), SRC as usize, &data)?;
                    d.write_memory(Memory::Gddr(bank), DST as usize, &[0; N])?;
                }
            }
            let (a, r) = d.measure_tensix(|d| left_on(d, tiles, &inputs[0]))?;
            reports.push((if trial == 0 { "first" } else { "after_batch" }, r));
            let (b, r) = d.measure_tensix(|d| left_on(d, tiles, &inputs[1]))?;
            reports.push(("repeat", r));
            let (_, r) = d.measure_tensix(|d| unsafe { d.copy_gddr(SRC, DST, N as u32) })?;
            reports.push(("switch_copy", r));
            let (c, r) = d.measure_tensix(|d| right_on(d, tiles, &inputs[2]))?;
            reports.push(("switch_right", r));
            let (batch, r) =
                d.measure_tensix(|d| unsafe { d.run_batch(tiles, left_image(), &inputs) })?;
            reports.push(("switch_batch16", r));
            check(&a, &inputs[0], tiles, false);
            check(&b, &inputs[1], tiles, false);
            check(&c, &inputs[2], tiles, true);
            assert_eq!(batch.len(), inputs.len());
            for (rows, args) in batch.iter().zip(&inputs) {
                check(rows, args, tiles, false);
            }
            for bank in 0..8 {
                let mut out = [0; N];
                unsafe {
                    d.read_memory(Memory::Gddr(bank), DST as usize, &mut out)?;
                }
                assert_eq!(out, data);
            }
            for (step, r) in reports.drain(..) {
                println!(
                    "{},{},{trial},{step},{:.3},{:.3},{:.3},{},{},{},{}",
                    if disjoint { "disjoint" } else { "overlap" },
                    tiles.indices().count(),
                    r.host.as_secs_f64() * 1e6,
                    r.active.as_secs_f64() * 1e6,
                    r.phases.setup.as_secs_f64() * 1e6,
                    r.launches,
                    r.preparations,
                    r.traffic.code,
                    r.traffic.probes
                );
            }
        }
        d.verify_idle(Tiles::ALL)?;
    }
    Ok(())
}
