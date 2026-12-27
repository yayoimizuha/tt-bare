//! N05. 64x64 outputs on a rectangular grid with two simultaneous
//! distribution streams. Never compare these low-precision rates to FP64.
use tt::matrix::*;
use tt_bare::{Device, Memory, Result, TILES, Tiles, Topology, dataflow as tt};
#[path = "support/summa_layout.rs"]
mod summa_layout;
use summa_layout::layout;
#[tt_bare::kernel(zba_zbb, module = "examples/support/summa_layout.rs")]
fn product_grid(tile: u32, hart: u32, arg: u32) -> u32 {
    unsafe { summa_layout::layout(arg).run(tile, hart) }
}
fn pattern(i: u32, k: u32, seed: u32, max: i32) -> i32 {
    let mut v = i.wrapping_mul(0x73658d1f) ^ k.wrapping_mul(0x9873d109) ^ seed;
    v = (v ^ (v >> 16)).wrapping_mul(0x12863f75);
    ((v ^ (v >> 16)) % (2 * max as u32 + 1)) as i32 - max
}
struct Problem {
    a: Vec<Vec<u8>>,
    b: Vec<Vec<u8>>,
    expected: Vec<u32>,
}
impl Problem {
    fn new(p: Summa, seed: u32) -> Self {
        let t = p.tile();
        let [m, k, n] = p.shape();
        let fmt = t.format();
        let max = match (fmt, t.fidelity()) {
            (Format::I8, _) => 127,
            (Format::Bfp8, Fidelity::HiFi2) => 17,
            (Format::Bfp8, _) => 7,
            (Format::Bfp4, _) => 7,
            _ => unreachable!(),
        };
        let head = fmt.header_bytes(t.depth()) as usize;
        let mut aa = vec![0i32; (m * k) as usize];
        let mut bb = vec![0i32; (n * k) as usize];
        let mut panels = |side: usize, indices: u32| {
            let mut out = Vec::new();
            for panel in 0..indices {
                for step in 0..p.steps() {
                    let mut v = vec![0; p.bytes() as usize];
                    v[..head].fill(if fmt == Format::Bfp4 { 129 } else { 133 });
                    for i in 0..64 {
                        let r = panel * 64 + i;
                        for j in 0..t.depth() {
                            let l = step * t.depth() + j;
                            let x = pattern(r, l, seed ^ (side as u32 * 0x5203845b), max);
                            let index = if side == 0 {
                                aa[(r * k + l) as usize] = x;
                                t.left_index(i, j)
                            } else {
                                bb[(l * n + r) as usize] = x;
                                t.right_index(j, i)
                            };
                            let sign = u8::from(x < 0);
                            if fmt == Format::Bfp4 {
                                v[head + index / 2] |=
                                    (sign << 3 | x.unsigned_abs() as u8) << ((index & 1) * 4)
                            } else {
                                v[head + index] = sign << 7 | x.unsigned_abs() as u8;
                            }
                        }
                    }
                    out.push(v);
                }
            }
            out
        };
        let a = panels(0, m / 64);
        let b = panels(1, n / 64);
        let n = n as usize;
        let k = k as usize;
        let mut raw = vec![0i32; m as usize * n];
        std::thread::scope(|s| {
            for (block, workers) in raw.chunks_mut(n * 32).enumerate() {
                let (aa, bb) = (&aa, &bb);
                s.spawn(move || {
                    for (j, row) in workers.chunks_mut(n).enumerate() {
                        for l in 0..k {
                            let a = aa[(block * 32 + j) * k + l];
                            for (d, b) in row.iter_mut().zip(&bb[l * n..l * n + n]) {
                                *d += a * b
                            }
                        }
                    }
                });
            }
        });
        let expected = raw
            .into_iter()
            .map(|x| {
                if fmt == Format::I8 {
                    x.unsigned_abs() | ((x < 0) as u32) << 31
                } else {
                    (x as f32).to_bits()
                }
            })
            .collect();
        Self { a, b, expected }
    }
    fn upload(&self, p: Summa, d: &mut Device) -> Result<()> {
        for (side, panels) in [&self.a, &self.b].iter().enumerate() {
            for (j, v) in panels.iter().enumerate() {
                let panel = p
                    .panel(side, j as u32 / p.steps(), j as u32 % p.steps())
                    .unwrap();
                unsafe {
                    d.write_memory(
                        Memory::Gddr(panel.bank() as usize),
                        panel.address() as usize,
                        v,
                    )?
                }
            }
        }
        Ok(())
    }
    fn test(&self, d: &mut Device, arg: u32, trial: u32) -> Result<u32> {
        let p = layout(arg);
        let grid = p.grid();
        let cfg = p.schedule();
        let all = Tiles::new((0..grid.size()).map(|r| grid.at(r).unwrap() as usize))?;
        let mut raw = [0xa5u8; Tile::OUTPUT_BYTES as usize];
        let mut ctrl = [0u8; Summa::CONTROL_BYTES as usize];
        for i in all.indices() {
            let dst = p.result(i as u32).unwrap();
            unsafe {
                d.write_memory(Memory::L1(i), p.control().offset() as usize, &ctrl)?;
                d.write_memory(
                    Memory::Gddr(dst.bank() as usize),
                    dst.address() as usize,
                    &raw,
                )?;
            }
        }
        let ticks = product_grid_on(d, all, &[arg; TILES])?;
        let elapsed = d.last_launch().signal + d.last_launch().wait;
        let [m, k, n] = p.shape();
        for i in all.indices() {
            let dst = p.result(i as u32).unwrap();
            unsafe {
                d.read_memory(
                    Memory::Gddr(dst.bank() as usize),
                    dst.address() as usize,
                    &mut raw,
                )?;
                d.read_memory(Memory::L1(i), p.control().offset() as usize, &mut ctrl)?;
            }
            let rank = grid.rank(i as u32).unwrap();
            let (r, c) = (rank / grid.cols(), rank % grid.cols());
            for row in 0..64 {
                for col in 0..64 {
                    let j = 4 * Tile::output_index(row, col);
                    let got = u32::from_le_bytes(raw[j..j + 4].try_into().unwrap());
                    let want = self.expected[((r * 64 + row) * n + c * 64 + col) as usize];
                    assert_eq!(
                        got, want,
                        "{arg:#x} tile {i}, ({row},{col}) got {got:#x} want {want:#x}, {:?}",
                        ticks[i]
                    );
                }
            }
            let read = |j: usize| u32::from_le_bytes(ctrl[64 * j..64 * j + 4].try_into().unwrap());
            assert_eq!(
                [read(2), read(3), read(4), read(5)],
                [p.steps(), 1, p.steps(), p.steps()]
            );
            let [left, right, unpack, matrix, pack] = ticks[i];
            println!(
                "{arg},{trial},{m},{k},{n},{:?},{},{},{},{:?},{:?},{:?},{:?},{i},{left},{right},{unpack},{matrix},{pack},{},{},{},{},{},pass",
                p.tile().format(),
                p.tile().fidelity().phases(),
                p.tile().depth(),
                cfg.stages,
                cfg.distribution,
                cfg.banks,
                cfg.ports,
                cfg.row_noc,
                read(16),
                read(17),
                read(18),
                read(19),
                elapsed.as_nanos()
            );
        }
        Ok(all
            .indices()
            .map(|i| ticks[i][0].max(ticks[i][1]))
            .max()
            .unwrap())
    }
}

fn sweep(d: &mut Device, top: &Topology, full: bool) -> Result<()> {
    // The same logical panels and seed in every schedule.
    let problem = (if full { 12 } else { 8 }) | (63 << 4) | (11 << 10);
    let train = Problem::new(layout(problem), 3141592);
    let mut cases = Vec::new();
    for i in 0..512 {
        let v = i * 149 % 512;
        let (s, mode, bank, port, n) = (v % 4, v / 4 % 4, v / 16 % 4, v / 64 % 4, v / 256);
        cases.push(problem | s << 16 | mode << 18 | bank << 20 | port << 22 | n << 24);
    }
    let mut ranked: Vec<(u32, u32)> = Vec::new();
    eprintln!(
        "phase,word,reps,median_cycles,noc0_min_cycles,noc1_min_cycles,noc0_link_bytes,noc1_link_bytes"
    );
    for phase in 0..3 {
        let mut runners = Vec::new();
        let mut measure = |word, problem: &Problem, reps: u32| {
            let p = layout(word);
            problem.upload(p, d)?;
            let mut cycles = Vec::new();
            for i in 0..reps {
                cycles.push(problem.test(d, word, phase * 100 + i)?);
            }
            cycles.sort_unstable();
            let t = cycles[cycles.len() / 2];
            let a = top.summa_routes(p, tt::Noc::Zero)?;
            let b = top.summa_routes(p, tt::Noc::One)?;
            eprintln!(
                "{phase},{word},{reps},{t},{},{},{},{}",
                a.min_cycles(),
                b.min_cycles(),
                a.link_bytes(),
                b.link_bytes()
            );
            runners.push((t, word));
            Ok::<(), tt_bare::Error>(())
        };
        if phase == 0 {
            for &word in &cases {
                measure(word, &train, 1)?
            }
        } else if phase == 1 {
            let mut candidates = std::collections::BTreeSet::new();
            for d in 0..4u32 {
                for &(_, w) in ranked.iter().filter(|(_, w)| w >> 18 & 3 == d).take(8) {
                    candidates.insert(w);
                }
            }
            for n in 0..=1u32 {
                let &(_, best) = ranked
                    .iter()
                    .find(|(_, w)| w >> 24 == n && w >> 18 & 3 >= 2)
                    .unwrap();
                for x in [0, 1, 3, 5, 6, 7] {
                    for y in [0, 1, 3, 5, 7] {
                        candidates.insert(best | x << 25 | y << 28);
                    }
                }
            }
            for w in candidates {
                measure(w, &train, 5)?
            }
        } else {
            let hold = Problem::new(layout(problem), 2718281);
            let mut candidates = std::collections::BTreeSet::new();
            for d in 0..4u32 {
                for &(_, w) in ranked.iter().filter(|(_, w)| w >> 18 & 3 == d).take(4) {
                    candidates.insert(w);
                }
            }
            for i in [0, 1] {
                candidates.insert(problem | 3 << 16 | 2 << 18 | 1 << 20 | i << 24);
            }
            for w in candidates {
                measure(w, &hold, 15)?
            }
        }
        ranked = runners;
        ranked.sort_unstable();
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let low = std::env::var_os("SUMMA_LOW").is_some();
    let mut d = if low {
        Device::open_with_clock(tt_bare::AiClock::Minimum)?
    } else {
        Device::open()?
    };
    if low {
        let mhz = d.telemetry()?.ai_mhz;
        eprintln!("aiclk={mhz}");
        if mhz > 800 {
            return Err(tt_bare::Error::other("minimum clock request was overridden"));
        }
    }
    let top: Topology = d.topology()?;
    println!(
        "word,trial,m,k,n,format,phases,depth,stages,method,banks,ports,row_noc,tile,complete,b_end,unpack,matrix,pack,a_dma,b_dma,a_send,b_send,signal_wait_ns,verification"
    );
    if args.get(1).is_some_and(|v| v == "--sweep") {
        return sweep(&mut d, &top, args.get(2).is_some_and(|v| v == "--full"));
    }
    if args.get(1).is_some_and(|v| v == "--auto") {
        let full = args.get(2).is_some_and(|v| v == "--full");
        let problem = (if full { 12 } else { 8 }) | (63 << 4) | (11 << 10);
        let p = layout(problem);
        let t = p.tile();
        let cfg = top
            .tuned_summa(p.grid(), t.format(), t.fidelity(), t.depth(), p.steps())
            .ok_or_else(|| tt_bare::Error::other("no N05 result for this placement"))?;
        let port = match cfg.ports {
            Ports::Fixed(v) => v,
            _ => unreachable!(),
        };
        let word = problem
            | ((cfg.stages - 1) << 16)
            | ((cfg.distribution as u32) << 18)
            | ((cfg.banks as u32) << 20)
            | (port << 22)
            | ((cfg.row_noc as u32) << 24)
            | (cfg.roots[0] << 25)
            | (cfg.roots[1] << 28);
        let plan = layout(word);
        assert_eq!(plan.schedule(), cfg);
        let prob = Problem::new(plan, 1618033);
        prob.upload(plan, &mut d)?;
        for trial in 0..30 {
            prob.test(&mut d, word, trial)?;
        }
        return Ok(());
    }
    let word = if let Some(arg) = args.get(1) {
        arg.parse::<u32>().unwrap()
    } else {
        0
    };
    let p = layout(word);
    let prob = Problem::new(p, 3141592);
    prob.upload(p, &mut d)?;
    for trial in 0..args.get(2).map_or(1, |s| s.parse().unwrap()) {
        prob.test(&mut d, word, trial)?;
    }
    Ok(())
}
