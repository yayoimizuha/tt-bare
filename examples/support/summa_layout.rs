// Include the same file in the host and freestanding device programs.
use crate::tt::{Local, Mesh, Noc, matrix::*};

pub(super) fn layout(word: u32) -> Summa {
    let (fmt, fid) = match word & 3 {
        0 => (Format::I8, Fidelity::HiFi4),
        1 => (Format::Bfp8, Fidelity::HiFi2),
        2 => (Format::Bfp8, Fidelity::LoFi),
        _ => (Format::Bfp4, Fidelity::LoFi),
    };
    let grid = match word >> 2 & 3 {
        0 => Mesh::new(0, 1, 1).unwrap(),
        1 => Mesh::new(5, 2, 3).unwrap(),
        2 => Mesh::new(16, 5, 6).unwrap(),
        _ => Mesh::ALL,
    };
    let depth = 16 * (1 + (word >> 4 & 63));
    let steps = 1 + (word >> 10 & 63);
    let schedule = GridSchedule {
        max_active: if word >> 31 == 0 { 60 } else { 30 },
        stages: 1 + (word >> 16 & 3),
        distribution: match word >> 18 & 3 {
            0 => Distribution::Independent,
            1 => Distribution::Unicast,
            2 => Distribution::Relay,
            _ => Distribution::Tree,
        },
        banks: match word >> 20 & 3 {
            0 => Banks::Single,
            1 => Banks::Striped,
            2 => Banks::Rotate,
            _ => Banks::Split,
        },
        ports: match word >> 22 & 3 {
            3 => Ports::RoundRobin,
            p => Ports::Fixed(p),
        },
        row_noc: if word >> 24 & 1 == 0 {
            Noc::Zero
        } else {
            Noc::One
        },
        roots: [word >> 25 & 7, word >> 28 & 7],
    };
    let region = |a, n| Local::new(a, n).unwrap();
    let len = fmt.bytes(depth) * schedule.stages;
    let desc = Tile::new(
        fmt,
        fid,
        depth,
        Left::new(region(0x20000, len)),
        Right::new(region(0xa0000, len)),
        Output::new(region(0x120000, Tile::OUTPUT_BYTES)),
    )
    .unwrap();
    Summa::new(
        desc,
        grid,
        steps,
        region(0x10000, Summa::CONTROL_BYTES),
        0x04000000,
        schedule,
    )
    .unwrap()
}
