//! T01. A 64 x K x 64 product with resident operands. The destination
//! alternates halves and is packed to the same L1 address after each product.
#[path = "support/matrix_ref.rs"]
mod reference;
use tt_bare::{Device, Memory, Result, TILES, Tiles, dataflow::Local, matrix::*};
#[tt_bare::kernel(zba_zbb)]
fn product(tile: u32, hart: u32, job: u32) -> u32 {
    if hart < 2 && job >> 30 != 2 {
        return 0;
    }
    use tt::matrix::*;
    let k = job & 2047;
    let fmt = Format::from_code((job >> 11) & 15).unwrap();
    let fidelity = Fidelity::new((job >> 15) & 7).unwrap();
    let count = (job >> 18) & 4095;
    let isolated = job >> 30 == 1;
    let local = |addr, len| tt::Local::new(addr, len).unwrap();
    let sem = |addr| unsafe { tt::Semaphore::new(local(addr, 64)).unwrap() };
    let gate = tt::Barrier::new(sem(0x10000), sem(0x10040), 3).unwrap();
    let layout = Tile::new(
        fmt,
        fidelity,
        k,
        Left::new(local(0x20000, 0x20000)),
        Right::new(local(0x40000, 0x20000)),
        Output::new(local(0x60000, 0x4000)),
    )
    .unwrap();
    unsafe {
        if job >> 30 == 2 {
            let io = tt::Barrier::new(sem(0x10080), sem(0x100c0), 4).unwrap();
            let slot = 0x4000000 + (tile >> 3) * 0x80000;
            let bytes = fmt.bytes(k);
            let a = tt::Dram::new(tile & 7, slot, bytes).unwrap();
            let b = tt::Dram::new((tile + 4) & 7, slot + 0x20000, bytes).unwrap();
            let c = tt::Dram::new(tile & 7, slot + 0x40000, Tile::OUTPUT_BYTES).unwrap();
            use tt::Noc::{One, Zero};
            layout
                .in_gddr(a, b, c, [Zero, One, One])
                .unwrap()
                .run(tile, hart, gate, io)
        } else if isolated {
            layout.isolated(hart, gate, count)
        } else {
            layout.pipeline(hart, gate, count)
        }
    }
}
struct Inputs {
    a: Vec<u8>,
    b: Vec<u8>,
    c: Vec<u32>,
    nerr: u32,
    peak: f64,
}
fn data(k: u32, fmt: Format, fidelity: Fidelity, wide: bool) -> Inputs {
    let local = |addr, len| Local::new(addr, len).unwrap();
    let layout = Tile::new(
        fmt,
        fidelity,
        k,
        Left::new(local(0x20000, 0x20000)),
        Right::new(local(0x40000, 0x20000)),
        Output::new(local(0x60000, 0x4000)),
    )
    .unwrap();
    let size = layout.format().bytes(k) as usize;
    let head = layout.format().header_bytes(k) as usize;
    let mut a = vec![0u8; size];
    a[..head].fill(if fmt == Format::Bfp4 { 129 } else { 133 });
    let mut b = a.clone();
    let mut c = vec![0u32; 4096];
    let (ma, mb) = match fmt {
        Format::Bfp4 => (7, 7),
        Format::Fp8 => (15, 15),
        Format::Bfp8 if wide => (127, 127),
        Format::F16 if wide => (1023, 1023),
        Format::Bf16 if wide => (255, 255),
        Format::I8 => (127, 127),
        _ => (17, 23),
    };
    let left =
        |i: u32, l: u32| ((i * 43 + l * 13 + i * l * 5 + 27) % (2 * ma + 1)) as i32 - ma as i32;
    let right =
        |l: u32, j: u32| ((j * 97 + l * 17 + j * l * 3 + 11) % (2 * mb + 1)) as i32 - mb as i32;
    let encode = |buf: &mut [u8], i: usize, x: i32| {
        let u = x.unsigned_abs();
        let sign = u8::from(x < 0);
        match fmt {
            Format::Bfp4 => buf[head + i / 2] |= (u as u8 | (sign << 3)) << ((i & 1) * 4),
            Format::Bfp8 | Format::I8 => buf[head + i] = u as u8 | (sign << 7),
            Format::Fp8 => {
                if u != 0 {
                    let e = 31 - u.leading_zeros();
                    buf[i] = (sign << 7) | (((e + 7) << 3) | (((u << 3) >> e) & 7)) as u8;
                }
            }
            Format::Bf16 | Format::F16 => {
                let f = (x as f32).to_bits();
                let bits = if fmt == Format::Bf16 {
                    f >> 16
                } else if u == 0 {
                    0
                } else {
                    ((sign as u32) << 15) | ((((f >> 23) & 255) - 112) << 10) | ((f >> 13) & 1023)
                };
                buf[2 * i..2 * i + 2].copy_from_slice(&(bits as u16).to_le_bytes());
            }
        }
    };
    let mut nerr = 0;
    let mut peak = 0f64;
    for i in 0..64 {
        for l in 0..k {
            encode(&mut a, layout.left_index(i, l), left(i, l));
            encode(&mut b, layout.right_index(l, i), right(l, i));
        }
        for j in 0..64 {
            let v: i32 = (0..k).map(|l| left(i, l) * right(l, j)).sum();
            c[Tile::output_index(i, j)] = if fmt == Format::I8 {
                v.unsigned_abs() | (u32::from(v < 0) << 31)
            } else {
                let model = reference::dot(k, fidelity.phases(), |l| (left(i, l), right(l, j)));
                let err = (f32::from_bits(model) as f64 - v as f64).abs();
                nerr += u32::from(err != 0.);
                peak = peak.max(err);
                model
            };
        }
    }
    Inputs {
        a,
        b,
        c,
        nerr,
        peak,
    }
}
#[derive(Clone, Copy, Debug)]
enum Scope {
    Local,
    Isolated,
    Gddr,
}
#[derive(Clone, Copy, Debug)]
struct Case {
    fmt: Format,
    fidelity: Fidelity,
    k: u32,
    wide: bool,
}
fn output(scope: Scope, i: usize) -> (Memory, usize) {
    if matches!(scope, Scope::Gddr) {
        (Memory::Gddr(i % 8), 0x4040000 + (i / 8) * 0x80000)
    } else {
        (Memory::L1(i), 0x60000)
    }
}
impl Case {
    fn run(
        self,
        dev: &mut Device,
        tiles: Tiles,
        scope: Scope,
        count: u32,
        reps: u32,
    ) -> Result<()> {
        let Self {
            k,
            fmt,
            fidelity,
            wide,
        } = self;
        assert!((1..=4095).contains(&count));
        assert!(!matches!(scope, Scope::Isolated) || k == 16);
        assert!(!matches!(scope, Scope::Gddr) || count == 1);
        let Inputs {
            a,
            b,
            c,
            nerr,
            peak,
        } = data(k, fmt, fidelity, wide);
        if !wide || fmt == Format::I8 {
            assert_eq!(nerr, 0)
        }
        let gddr = matches!(scope, Scope::Gddr);
        let job = k
            | ((fmt as u32) << 11)
            | (fidelity.phases() << 15)
            | (count << 18)
            | ((scope as u32) << 30);
        let head = fmt.header_bytes(k) as usize;
        let panel = (a.len() - head) * 16 / k as usize;
        let mut lhs = a.clone();
        let mut rhs = b.clone();
        for i in tiles.indices() {
            // Give each source pair a unique row and column permutation.
            for (p, q) in a[head..]
                .chunks_exact(panel)
                .zip(lhs[head..].chunks_exact_mut(panel))
            {
                q.copy_from_slice(p);
                q.rotate_left((i % 64) * panel / 64);
            }
            for (p, q) in b[head..]
                .chunks_exact(panel)
                .zip(rhs[head..].chunks_exact_mut(panel))
            {
                q.copy_from_slice(p);
                q.rotate_left((i / 64) * panel / 4);
            }
            unsafe {
                dev.write_memory(Memory::L1(i), 0x10000, &[0; 256])?;
                if gddr {
                    let base = 0x4000000 + (i / 8) * 0x80000;
                    dev.write_memory(Memory::Gddr(i % 8), base, &lhs)?;
                    dev.write_memory(Memory::Gddr((i + 4) % 8), base + 0x20000, &rhs)?;
                } else {
                    dev.write_memory(Memory::L1(i), 0x20000, &lhs)?;
                    dev.write_memory(Memory::L1(i), 0x40000, &rhs)?;
                }
            }
        }
        eprintln!(
            "{scope:?}, {self:?} count={count} tiles={} trials={reps}, vs integer {nerr}/4096 different, max={peak}",
            tiles.indices().count()
        );
        let mut out = [0u8; 16384];
        for rep in 0..reps {
            for i in tiles.indices() {
                let (bank, addr) = output(scope, i);
                unsafe { dev.write_memory(bank, addr, &[0xba; 16384])? }
            }
            let values = product_on(dev, tiles, &[job; TILES])?;
            let timing = dev.last_launch();
            let wall_ns = (timing.signal + timing.wait).as_nanos();
            for i in tiles.indices() {
                let (bank, addr) = output(scope, i);
                unsafe { dev.read_memory(bank, addr, &mut out)? }
                let got = out.as_chunks::<4>().0;
                for row in 0..64 {
                    for col in 0..64 {
                        let word = u32::from_le_bytes(got[Tile::output_index(row, col)]);
                        let v = c[Tile::output_index(
                            (row + i as u32) % 64,
                            (col + (i / 64 * 16) as u32) % 64,
                        )];
                        if word != v {
                            return Err(tt_bare::Error::other(format!(
                                "{self:?} {scope:?} trial {rep}, tile {i} ({row},{col}) got {word:08x}, expected {v:08x}"
                            )));
                        }
                    }
                }
                let [io, _, u, m, p] = values[i];
                assert!(u > 0 && m > 0 && p > 0 && (io > 0) == gddr);
                println!(
                    "{scope:?},{fmt:?},{},{k},{wide},{count},{rep},{i},{io},{u},{m},{p},{wall_ns},{nerr},{peak},pass",
                    fidelity.phases()
                );
            }
        }
        Ok(())
    }
}
fn main() -> Result<()> {
    let mut dev = Device::open()?;
    let mut args = std::env::args().skip(1).peekable();
    let full = args.peek().is_some_and(|s| s == "--sweep");
    println!(
        "scope,format,phases,k,wide,repeats,rep,tile,io_cycles,unpack_cycles,matrix_cycles,pack_cycles,launch_ns,different_from_integer,max_abs_vs_integer,verification"
    );
    eprintln!("{} B", product_image().bytes().len());
    if !full {
        let mut next = |v: u32| args.next().map(|s| s.parse().unwrap()).unwrap_or(v);
        let k = next(16);
        let count = next(1);
        let n = next(1) as usize;
        let tiles = Tiles::new(0..n)?;
        let fmt = Format::from_code(next(6)).unwrap();
        let fidelity = Fidelity::new(next(1)).unwrap();
        let scope = [Scope::Local, Scope::Isolated, Scope::Gddr][next(0) as usize];
        let wide = next(0) != 0;
        Case {
            fmt,
            fidelity,
            k,
            wide,
        }
        .run(&mut dev, tiles, scope, count, 1)?;
    } else {
        use Format::*;
        let six = Tiles::new([0, 11, 52, 67, 108, 119])?;
        for fmt in [Bfp8, Bfp4, Fp8, Bf16, F16, I8] {
            for fidelity in [
                Fidelity::LoFi,
                Fidelity::HiFi2,
                Fidelity::HiFi3,
                Fidelity::HiFi4,
            ] {
                if !fmt.supports(fidelity) {
                    continue;
                }
                let test = Case {
                    fmt,
                    fidelity,
                    k: 16,
                    wide: false,
                };
                test.run(&mut dev, six, Scope::Isolated, 256, 6)?;
                for k in [16, 128, 1024] {
                    let shape = Case { k, ..test };
                    shape.run(
                        &mut dev,
                        if k == 1024 { Tiles::ALL } else { six },
                        Scope::Local,
                        129,
                        6,
                    )?;
                    if k == 1024 {
                        shape.run(&mut dev, Tiles::ALL, Scope::Gddr, 1, 3)?;
                    }
                }
                if matches!(fmt, Bfp8 | Bf16 | F16) {
                    for k in [16, 128, 1024] {
                        Case {
                            k,
                            wide: true,
                            ..test
                        }
                        .run(&mut dev, six, Scope::Local, 2, 1)?;
                    }
                }
            }
        }
    }
    eprintln!("all outputs matched the arithmetic reference");
    Ok(())
}
