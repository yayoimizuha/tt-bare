//! Visibility over strictly ordered uncached X280 NoC mappings.
use std::time::Instant;
use tt_bare::{Device, Memory, Result, TILES, Tiles, X280Target as Target, X280Window as Window};
const L1: usize = 0x20000;
const DRAM: usize = 0x20000000;
const BYTES: usize = 512;

#[tt_bare::x280]
fn probe(arg: u64) -> u64 {
    unsafe { (arg as *const u32).read_volatile() as u64 }
}

#[tt_bare::x280]
fn exchange(arg: u64) -> u64 {
    let p = (arg & !4095) as *mut u32;
    let g = (arg & 4095) as u32;
    let word = |i: u32, k: u32| i.wrapping_mul(0x1234567) ^ k.wrapping_mul(0x13579bdf);
    unsafe {
        core::arch::asm!("fence iorw,iorw", options(nostack));
        for i in 0..128 {
            let v = p.add(i).read_volatile();
            if v != word(i as u32, g) {
                return ((v as u64) << 32) | (i as u64 + 1);
            }
        }
        for i in 0..128 {
            p.add(i).write_volatile(word(i as u32, g + 1));
        }
        core::arch::asm!("fence iorw,iorw", options(nostack));
        if p.add(127).read_volatile() != word(127, g + 1) {
            return 129;
        }
    }
    0
}

#[tt_bare::kernel]
fn worker(_: u32, hart: u32, arg: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    let dram = arg >> 31 != 0;
    let g = arg & 4095;
    let bank = arg >> 16 & 7;
    let word = |i: u32, k: u32| i.wrapping_mul(0x1234567) ^ k.wrapping_mul(0x13579bdf);
    let read = |a: u32| unsafe { (a as *const u32).read_volatile() };
    let write = |a: u32, v: u32| unsafe { (a as *mut u32).write_volatile(v) };
    let fence = || unsafe { core::arch::asm!("fence rw,rw", options(nostack)) };
    let copy = |out: bool| {
        let n = 0xffb20000;
        let (a, b) = (0x20000, 0x20000000);
        let (xy, d) = (1 + (2 << 6), 17 + bank / 4 + ((12 + 3 * (bank % 4)) << 6));
        let (src, from, dst, to, counter, cmd) = if out {
            (a, xy, b, d, n + 0x204, 0x12)
        } else {
            (b, d, a, xy, n + 0x208, 0x10)
        };
        let start = read(counter);
        for (i, v) in [src, 0, from, dst, 0, to, 0, cmd, 512]
            .into_iter()
            .enumerate()
        {
            write(n + 4 * i as u32, v);
        }
        fence();
        write(n + 64, 1);
        while read(counter) == start {}
        fence();
    };
    if dram {
        copy(false);
    }
    for i in 0..128 {
        if read(0x20000 + 4 * i) != word(i, g) {
            return i + 1;
        }
    }
    for i in 0..128 {
        write(0x20000 + 4 * i, word(i, g + 1));
    }
    fence();
    if dram {
        copy(true);
    }
    0
}
fn fill(g: u32) -> Vec<u8> {
    (0..128u32)
        .flat_map(|i| (i.wrapping_mul(0x1234567) ^ g.wrapping_mul(0x13579bdf)).to_le_bytes())
        .collect()
}

fn main() -> Result<()> {
    let mut d = Device::open()?;
    let mut csv = String::from(
        "cluster,endpoint,window,iteration,bytes,first_us,tensix_us,second_us,verification\n",
    );
    let mask = d.x280_status()?.running;
    for i in 0..4 {
        if mask & (1 << i) == 0 {
            continue;
        }
        for e in 0u32..=8 {
            let bank = e.saturating_sub(1) as usize;
            let (mem, addr, dst) = if e == 0 {
                (Memory::L1(0), L1, Target::Tensix(0))
            } else {
                (Memory::Gddr(bank), DRAM, Target::Gddr(bank))
            };
            let win = if e % 2 == 0 {
                Window::Small(0)
            } else {
                Window::Large(0)
            };
            unsafe {
                d.write_memory(mem, addr, &fill(1))?;
            }
            let ptr = {
                let mut x = d.attach_x280()?;
                let p = unsafe { x.map_window(i, win, dst, addr as u64)? };
                let got = unsafe { x.run(4 * i, probe(), p)? };
                if got != 0x13579bdf {
                    return Err(tt_bare::Error::other(format!(
                        "probe cluster {i} {dst:?} ptr={p:x} got={got:x}"
                    )));
                }
                p
            };
            for j in 0..16 {
                let g = 1 + 4 * j;
                unsafe {
                    d.write_memory(mem, addr, &fill(g))?;
                }
                let mut x = d.attach_x280()?;
                let t = Instant::now();
                assert_eq!(unsafe { x.run(4 * i, exchange(), ptr + g as u64)? }, 0);
                let a = t.elapsed();
                drop(x);
                let mut input = [0u32; TILES];
                input[0] = (g + 1)
                    | if e == 0 {
                        0
                    } else {
                        1 << 31 | (bank as u32) << 16
                    };
                let t = Instant::now();
                let out = worker_on(&mut d, Tiles::new([0])?, &input)?;
                let b = t.elapsed();
                assert_eq!(out[0], [0; 5]);
                let mut x = d.attach_x280()?;
                let t = Instant::now();
                assert_eq!(unsafe { x.run(4 * i, exchange(), ptr + g as u64 + 2)? }, 0);
                let c = t.elapsed();
                drop(x);
                let mut buf = [0u8; BYTES];
                unsafe {
                    d.read_memory(mem, addr, &mut buf)?;
                }
                assert_eq!(buf.as_slice(), fill(g + 3));
                csv.push_str(&format!(
                    "{i},{dst:?},{win:?},{j},{BYTES},{:.3},{:.3},{:.3},pass\n",
                    a.as_secs_f64() * 1e6,
                    b.as_secs_f64() * 1e6,
                    c.as_secs_f64() * 1e6
                ));
            }
            println!("cluster {i} {dst:?} {win:?} full roundtrip passed");
        }
    }
    if let Some(path) = std::env::args().nth(1) {
        std::fs::write(path, csv).map_err(|e| tt_bare::Error::other(e.to_string()))?;
    }
    Ok(())
}
