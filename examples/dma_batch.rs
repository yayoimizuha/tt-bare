//! M03. Gather and scatter via a single coherent host span. Overwrites
//! application storage in [64, 96) MiB in each of the eight banks.
use std::time::Instant;
use tt_bare::{
    Device, HostDma, Memory, Result, Tiles,
    dataflow::{Dram, Noc},
};
const BASE: u32 = 64 << 20;
const CAP: usize = 16 << 20;
const START: usize = 4032;

fn guards(d: &mut Device) -> Result<()> {
    let a = Dram::via(7, 0, BASE + 64, 128).unwrap();
    let b = Dram::via(7, 2, BASE + 128, 128).unwrap();
    let mut bytes = [0x5eu8; 320];
    unsafe {
        d.write_memory(Memory::Gddr(7), BASE as usize, &bytes)?;
    }
    {
        let mut q = d.prepare_host_dma(119, CAP)?;
        q.set_gddr_vc1(std::env::args().any(|s| s == "--vc1"));
        let host = q.buffer()?;
        host[..128].fill(0x33);
        host[128..256].fill(0x44);
        host[CAP - 128..].fill(0x77);
        let before = q.traffic();
        unsafe {
            for list in [&[][..], &[a; HostDma::MAX_BATCH + 1], &[a, b]] {
                assert!(q.upload_batch((CAP - 128) as u32, list, Noc::One).is_err());
                assert!(
                    q.download_batch(list, (CAP - 128) as u32, Noc::One)
                        .is_err()
                );
            }
            assert!(q.upload_batch(1, &[a, b], Noc::Zero).is_err());
            assert!(q.download_batch(&[a, b], 1, Noc::Zero).is_err());
        }
        assert_eq!(q.traffic().arguments, before.arguments);
        assert!(q.buffer()?[CAP - 128..].iter().all(|&b| b == 0x77));
    }
    let mut got = [0; 320];
    unsafe {
        d.read_memory(Memory::Gddr(7), BASE as usize, &mut got)?;
    }
    assert_eq!(got, bytes);
    {
        let mut q = d.prepare_host_dma(119, CAP)?;
        q.set_gddr_vc1(std::env::args().any(|s| s == "--vc1"));
        unsafe {
            q.upload_batch(0, &[a, b], Noc::Zero)?;
        }
        bytes[64..128].fill(0x33);
        bytes[128..256].fill(0x44);
        q.buffer()?.fill(0xd9);
        unsafe {
            q.download_batch(&[b, a, b], 64, Noc::One)?;
        }
        let host = q.buffer()?;
        assert_eq!(&host[64..192], &bytes[128..256]);
        assert_eq!(&host[192..320], &bytes[64..192]);
        assert_eq!(&host[320..448], &bytes[128..256]);
        assert!(host[..64].iter().chain(&host[448..]).all(|&b| b == 0xd9));
    }
    unsafe {
        d.read_memory(Memory::Gddr(7), BASE as usize, &mut got)?;
    }
    assert_eq!(got, bytes);
    Ok(())
}

fn lists(count: usize, len: usize, vary: bool) -> Vec<Dram> {
    let mut cursor = [BASE + (2 << 20) - 64; 8];
    (0..count)
        .map(|i| {
            let b = (5 * i + 1) % 8;
            let size = if vary {
                64 * (1 + (i * 47) % (len / 64))
            } else {
                len
            };
            let a = cursor[b];
            cursor[b] += size as u32 + 64;
            assert!(cursor[b] <= 96 << 20);
            Dram::via(b as u32, (i % 3) as u32, a, size as u32).unwrap()
        })
        .collect()
}

fn main() -> Result<()> {
    let trials = std::env::args()
        .find_map(|s| {
            s.strip_prefix("--trials=")
                .map(|n| n.parse::<usize>().unwrap())
        })
        .unwrap_or(19);
    let check = std::env::args().any(|s| s == "--check");
    assert!((1..=1024).contains(&trials));
    let mut d = Device::open()?;
    guards(&mut d)?;
    eprintln!("overlap, duplicate, invalid last span, length and alignment passed");
    let pattern: Vec<u8> = (0..CAP as u32 / 4)
        .flat_map(|i| i.wrapping_mul(0x7feb352d).to_le_bytes())
        .collect();
    println!("count,max_bytes,variable,bytes,trial,mode,direction,host_ns,arguments,gb_s");
    let cases = [
        (1, 1024),
        (2, 64),
        (3, 4096),
        (8, 1024),
        (8, 4096),
        (8, 8192),
        (8, 16384),
        (8, 65536),
        (8, 131072),
        (8, 1048576),
        (13, 131136),
        (29, 32832),
        (256, 64),
        (256, 4160),
    ];
    for (i, (count, len)) in cases.into_iter().enumerate() {
        let variable = check || matches!(count, 13 | 29);
        let spans = lists(count, len, variable);
        let n = spans.iter().map(|s| s.bytes() as usize).sum::<usize>();
        assert!(n + START + 64 <= CAP);
        let worker = if check { (i * 37) % 120 } else { 119 };
        let mut q = d.prepare_host_dma(worker, CAP)?;
        q.set_gddr_vc1(std::env::args().any(|s| s == "--vc1"));
        if check {
            q.set_sizes(1024 << (i % 8), 1024 << (i % 5))?;
        }
        for trial in 0..if check { 2 } else { trials } {
            for flip in 0..2 {
                let batch = (flip + trial) % 2 == 0;
                let mode = if batch { "batch" } else { "serial" };
                let data = &mut q.buffer()?[START..START + n];
                data.copy_from_slice(&pattern[..n]);
                let mark = (trial * 2 + flip) as u8;
                data[0] = mark;
                data[n - 1] = !mark;
                for upload in [true, false] {
                    let dir = if upload { "upload" } else { "download" };
                    let noc = if check && trial == 1 {
                        Noc::One
                    } else {
                        Noc::Zero
                    };
                    if !upload {
                        q.buffer()?[START - 64..START + n + 64].fill(0xe4);
                    }
                    let before = q.traffic();
                    let t = Instant::now();
                    let mut at = START as u32;
                    for list in spans.chunks(if batch { count } else { 1 }) {
                        unsafe {
                            if upload {
                                q.upload_batch(at, list, noc)?;
                            } else {
                                q.download_batch(list, at, noc)?;
                            }
                        }
                        at += list.iter().map(|x| x.bytes()).sum::<u32>();
                    }
                    let ns = t.elapsed().as_nanos();
                    let after = q.traffic();
                    assert_eq!(after.upload - before.upload, if upload { n } else { 0 });
                    assert_eq!(
                        after.download - before.download,
                        if !upload { n } else { 0 }
                    );
                    let args = after.arguments - before.arguments;
                    assert_eq!(
                        args,
                        if batch && count > 1 {
                            64 + count * 8
                        } else {
                            64 * count
                        }
                    );
                    println!(
                        "{count},{len},{variable},{n},{trial},{mode},{dir},{ns},{args},{:.6}",
                        n as f64 / ns as f64
                    );
                }
                let got = &q.buffer()?[START - 64..START + n + 64];
                assert!(got[..64].iter().chain(&got[64 + n..]).all(|&b| b == 0xe4));
                assert_eq!(got[64], mark);
                assert_eq!(got[63 + n], !mark);
                assert!(got[65..63 + n] == pattern[1..n - 1]);
            }
        }
        if check {
            // Read every destination through PCIe windows after a list.
            drop(q);
            let mut pos = 0;
            for s in spans {
                let end = pos + s.bytes() as usize;
                let mut bytes = vec![0u8; end - pos];
                unsafe {
                    d.read_memory(
                        Memory::Gddr(s.bank() as usize),
                        s.address() as usize,
                        &mut bytes,
                    )?;
                }
                if pos == 0 {
                    assert_eq!(bytes[0], 3);
                    bytes[0] = pattern[0];
                }
                if end == n {
                    assert_eq!(bytes[end - pos - 1], !3);
                    bytes[end - pos - 1] = pattern[end - 1];
                }
                assert!(bytes == pattern[pos..end]);
                pos = end;
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}
