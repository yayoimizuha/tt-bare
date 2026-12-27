//! M03 independent checks in both directions. Uses the first 2 MiB
//! of application memory in each bank, including guards.
use tt_bare::{Device, Memory, Result, dataflow::Dram};
fn main() -> Result<()> {
    let small = std::env::args().any(|s| s == "--small");
    let mut d = Device::open()?;
    let paths = d.gddr_paths()?;
    let cap = if small { 4096 } else { 2 << 20 };
    d.reserve_host_dma(cap)?;
    let mut got = vec![0; cap];
    println!("bank,port,bytes,host_offset,upload_ns,download_ns");
    for p in &paths[..if small { 1 } else { 8 }] {
        let b = p.bank;
        let lengths = if small {
            &[64usize, 128, 1024][..]
        } else {
            &[
                64, 192, 4032, 4096, 4160, 16320, 16384, 16448, 32768, 32832, 65536, 131072,
                131136, 1048640,
            ][..]
        };
        for (i, &n) in lengths.iter().enumerate() {
            let port = (i + p.port) % 3;
            let offset = if i % 2 == 0 { 64 } else { cap - n - 64 };
            let start = 0x4000000 + 64 + (i % 3) * 1984;
            let span = Dram::via(b as u32, port as u32, start as u32, n as u32).unwrap();
            let src: Vec<_> = (0..n / 4)
                .flat_map(|j| {
                    ((b as u32) << 28 ^ (i as u32) << 24 ^ (j as u32).wrapping_mul(0x9e3779b9))
                        .to_le_bytes()
                })
                .collect();
            got[..n + 128].fill(0xea);
            unsafe {
                d.write_memory(Memory::Gddr(b), start - 64, &got[..n + 128])?;
            }
            let mut q = d.prepare_host_dma(p.tile, cap)?;
            q.set_gddr_vc1(std::env::args().any(|s| s == "--vc1"));
            let host = q.buffer()?;
            host.fill(0xd5);
            host[offset..offset + n].copy_from_slice(&src);
            assert!(unsafe { q.upload(1, span, p.write) }.is_err());
            assert!(unsafe { q.download(span, cap as u32, p.read) }.is_err());
            assert!(q.set_sizes(4096, 512).is_err());
            unsafe {
                q.upload(offset as u32, span, p.write)?;
            }
            let s = q.last_launch();
            drop(q);
            got[..n + 128].fill(0);
            unsafe {
                d.read_memory(Memory::Gddr(b), start - 64, &mut got[..n + 128])?;
            }
            assert!(got[64..n + 64] == src, "host to device mismatch, {b} {n}");
            assert!(
                got[..64]
                    .iter()
                    .chain(&got[n + 64..n + 128])
                    .all(|&a| a == 0xea)
            );
            for v in &mut got[64..64 + n] {
                *v = !*v;
            }
            unsafe {
                d.write_memory(Memory::Gddr(b), start, &got[64..64 + n])?;
            }
            let mut q = d.prepare_host_dma(p.tile, cap)?;
            q.set_gddr_vc1(std::env::args().any(|s| s == "--vc1"));
            q.buffer()?.fill(0x5e);
            unsafe {
                q.download(span, offset as u32, p.read)?;
            }
            let t = q.last_launch();
            let host = q.buffer()?;
            assert!(
                host[offset..offset + n] == got[64..64 + n],
                "device to host mismatch, {b} {n}"
            );
            assert!(
                host[..offset]
                    .iter()
                    .chain(&host[offset + n..])
                    .all(|&x| x == 0x5e)
            );
            println!(
                "{b},{port},{n},{offset},{},{}",
                (s.signal + s.wait).as_nanos(),
                (t.signal + t.wait).as_nanos()
            );
        }
    }
    d.verify_idle(tt_bare::Tiles::ALL)
}
