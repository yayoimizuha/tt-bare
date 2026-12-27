//! M02/M03. Interleave auto copies with unrelated code, GDDR6 writes,
//! L1 writes, a different worker and a host DMA descriptor on the same tile.
//! Overwrites 64..65 and 128..129 MiB in the eight banks.
use tt_bare::{
    Device, GddrPath, Memory, Result, Tiles,
    dataflow::{Dram, Noc},
};

#[tt_bare::kernel]
fn other(tile: u32, hart: u32, input: u32) -> u32 {
    input.wrapping_add(tile + hart)
}

const A: u32 = 64 << 20;
const B: u32 = 128 << 20;

fn main() -> Result<()> {
    println!("wc,uc,repeat,case,stage,launches,code,arguments,host_ns");
    let mut d = Device::open()?;
    let paths = d.gddr_paths()?;
    for bank in 0..8 {
        unsafe {
            d.write_memory(Memory::Gddr(bank), A as usize, &[0; 4096])?;
        }
    }
    for (wc, uc) in [(0, 0), (3, 2), (120, 64)] {
        d.set_launch_window_limit(wc)?;
        d.set_control_window_limit(uc)?;
        for repeat in 0..32usize {
            let p = paths[repeat % 8];
            let q = paths[(repeat + 1) % 8];
            let slot = p.tile;
            for case in 0..13 {
                let n = (1 + ((case * 3 + repeat) % 13)) * 64;
                let src = A + (case * 64) as u32;
                let dst = B + (repeat * 64) as u32;
                let data: Vec<u8> = (0..n)
                    .map(|i| (i * 133 + case + repeat * 13) as u8)
                    .collect();
                let target = Memory::Gddr(p.bank);
                unsafe {
                    d.write_memory(target, src as usize, &data)?;
                    d.write_memory(target, dst as usize, &vec![0x73; n])?;
                }
                match case {
                    2 | 7 => unsafe { d.write_memory(Memory::L1(slot), 0x10000, &[0x53u8; 64])? },
                    4 | 10 => {
                        let out = other_on(&mut d, Tiles::new([slot])?, &[1; 120])?;
                        assert_eq!(out[slot][4], slot as u32 + 5);
                    }
                    3 => {
                        let t = d.traffic();
                        assert!(unsafe { d.copy_gddr(A, A, 64) }.is_err());
                        assert_eq!(t.code, d.traffic().code);
                    }
                    _ => (),
                }
                let (_, r) = d.measure_tensix(|d| {
                    match case {
                        0..=4 | 11..=12 => unsafe {
                            d.copy_gddr(src, dst, n as u32)?;
                        },
                        5..=8 => {
                            let worker = if case == 8 { q.tile } else { slot };
                            let mut x = d.prepare_host_dma(worker, 4096)?;
                            let span = |a| Dram::new(p.bank as u32, a, n as u32).unwrap();
                            x.buffer()?.fill(0x69);
                            unsafe {
                                x.download(span(src), 64, Noc::Zero)?;
                            }
                            assert_eq!(&x.buffer()?[64..64 + n], data);
                            unsafe {
                                x.upload(64, span(dst), Noc::One)?;
                            }
                        }
                        9..=10 => {
                            let one = GddrPath { tile: q.tile, ..p };
                            let mut x = d.prepare_gddr_copy(&[one])?;
                            unsafe {
                                x.copy(src, dst, n as u32)?;
                            }
                        }
                        _ => unreachable!(),
                    }
                    Ok(())
                })?;
                // Replacing a known image on an already configured tile
                // costs a code write, not a new boot or return descriptor.
                // Case 10 runs other code on a disjoint worker.
                let expect_stage = match case {
                    0 => repeat == 0 && wc == 0,
                    2 | 7 | 8 | 11 => true,
                    _ => false,
                };
                assert_eq!(
                    r.traffic.code != 0,
                    expect_stage || matches!(case, 4 | 5 | 9),
                    "case {case}, {wc}, {repeat}"
                );
                assert_eq!(
                    r.preparations, expect_stage as usize,
                    "case {case}, {wc}, {repeat}"
                );
                assert_eq!(r.launches, if (5..=8).contains(&case) { 2 } else { 1 });
                let mut got = vec![0; n];
                unsafe {
                    d.read_memory(target, dst as usize, &mut got)?;
                }
                assert_eq!(data, got, "case {case} bank {}", p.bank);
                println!(
                    "{wc},{uc},{repeat},{case},{},{},{},{},{}",
                    r.preparations,
                    r.launches,
                    r.traffic.code,
                    r.traffic.arguments,
                    r.host.as_nanos()
                );
            }
        }
        d.verify_idle(Tiles::ALL)?;
    }
    Ok(())
}
