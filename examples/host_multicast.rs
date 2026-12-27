//! D01. Exercise every payload byte and the nonparticipants on either
//! side of the translation gap. Overwrites 0x18000..0x1c100 on all tiles.
use std::time::Instant;
use tt_bare::{Device, Memory, Result, TILES, Tiles, dataflow::Mesh};
const AT: usize = 0x18000;
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let smoke = std::env::args().any(|v| v == "--smoke");
    println!("case,first,rows,cols,size,tiles,write_ns,traffic");
    let tests = [
        (0, 1, 2),
        (42, 2, 2),
        (7, 10, 5),
        (0, 10, 12),
        (119, 1, 1),
        (34, 7, 2),
        (61, 4, 8),
        (0, 10, 1),
        (36, 1, 12),
        (106, 2, 2),
    ];
    let sentinel = vec![0xca; 16448 + 128];
    let mut got = sentinel.clone();
    for (j, (first, rows, cols)) in tests.into_iter().enumerate() {
        let mesh = Mesh::new(first, rows, cols).unwrap();
        for n in [64, 4, 12, 256, 4160, 16384, 16448] {
            for t in 0..TILES {
                unsafe {
                    d.write_memory(Memory::L1(t), AT, &sentinel[..n + 128])?;
                }
            }
            let input: Vec<u8> = (0..n).map(|i| (i * 13 + j * 53 + 23) as u8).collect();
            let before = d.traffic();
            let start = Instant::now();
            unsafe {
                d.write_l1_multicast(mesh, AT + 64, &input)?;
            }
            let write = start.elapsed().as_nanos();
            let bytes = d.traffic().upload - before.upload;
            assert_eq!(bytes, n);
            for t in 0..TILES {
                got.fill(0x09);
                unsafe {
                    d.read_memory(Memory::L1(t), AT, &mut got[..n + 128])?;
                }
                let member = mesh.rank(t as u32).is_ok();
                let want = if member { &input } else { &sentinel[..n] };
                assert!(
                    got[..64] == sentinel[..64]
                        && got[64..64 + n] == *want
                        && got[64 + n..128 + n] == sentinel[..64],
                    "case {j}, tile {t}, {n} bytes"
                );
            }
            println!(
                "{j},{first},{rows},{cols},{n},{},{write},{bytes}",
                mesh.size()
            );
            if smoke {
                return d.verify_idle(Tiles::ALL);
            }
        }
    }
    d.verify_idle(Tiles::ALL)
}
