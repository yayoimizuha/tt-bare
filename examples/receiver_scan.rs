//! D01. Compare NoC receiver discovery to independent PCIe reads.
use std::time::Instant;
use tt_bare::{CompletionMode, Device, Memory, Result, TILES, Tiles, dataflow::Noc};
#[tt_bare::kernel(
    zba_zbb,
    module = "device/probe_common.rs",
    module = "device/receiver_scan.rs"
)]
fn gather(tile: u32, hart: u32, args: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    receiver_scan::scan(tile, args >> 8, args & 255)
}
fn main() -> Result<()> {
    let number = |key: &str, default: usize| {
        std::env::args()
            .find_map(|v| v.strip_prefix(key).map(|x| x.parse().unwrap()))
            .unwrap_or(default)
    };
    let trials = number("--trials=", 3);
    let max = number("--max=", 120);
    assert!((1..=120).contains(&max) && (1..=1024).contains(&trials));
    let mut d = Device::open()?;
    d.set_completion_mode(CompletionMode::Mailbox)?;
    let t = d.topology()?;
    let masks = t.excluded(Noc::Zero);
    let mut data = [0u8; 16 * TILES];
    eprintln!("image_bytes={}", gather_image().bytes().len());
    println!("leader,first,count,trial,host_ns,active_ns,read_ns");
    for (leader, first, count) in [
        (0, 1, 1),
        (1, 0, 1),
        (0, 0, 1),
        (0, 0, 8),
        (1, 11, 17),
        (119, 0, 32),
        (0, 0, 64),
        (0, 0, 120),
        (79, 0, 120),
        (119, 0, 120),
    ] {
        if count > max {
            continue;
        }
        let one = Tiles::new([leader])?;
        for trial in 0..trials {
            let begin = Instant::now();
            let values = gather_on(&mut d, one, &[((first << 8) | count) as u32; TILES])?;
            assert_eq!(values[leader], [(count * 16) as u32, 0, 0, 0, 0]);
            let time = begin.elapsed().as_nanos();
            let s = d.last_launch();
            let start = Instant::now();
            unsafe { d.read_memory(Memory::L1(leader), 0xb800, &mut data[..16 * count])? }
            let read = start.elapsed().as_nanos();
            for i in 0..count {
                let xy = t.worker(first + i, Noc::Zero).unwrap();
                let [id, cfg, x, y] = core::array::from_fn(|j| {
                    let pos = 16 * i + 4 * j;
                    u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap())
                });
                assert_eq!(
                    [
                        id & 63,
                        (id >> 6) & 63,
                        (id >> 12) & 127,
                        (id >> 19) & 127,
                        (id >> 28) & 1
                    ],
                    [xy.x as u32, xy.y as u32, 17, 12, 1],
                    "worker {}",
                    first + i
                );
                assert_eq!(cfg & 0x15000, 0x4000);
                assert_eq!((x & 0x1ffff, y & 0xfff), masks);
            }
            println!(
                "{leader},{first},{count},{trial},{time},{},{read}",
                (s.signal + s.wait).as_nanos()
            );
        }
    }
    d.verify_idle(Tiles::ALL)
}
