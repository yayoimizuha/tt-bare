//! Snapshot every worker's NIU counters without launching a device program.
use tt_bare::{Device, Result, TILES, dataflow::Noc};

fn main() -> Result<()> {
    let mut d = Device::open()?;
    println!(
        "tile,noc,id,read_started,read_sent,responses,write_started,write_sent,acks,pending,outgoing"
    );
    for tile in 0..TILES {
        for n in [Noc::Zero, Noc::One] {
            for id in 0..16 {
                let [a, b, c, e, f, g, h, i] = d.niu_snapshot(tile, n, id)?;
                println!("{tile},{},{id},{a},{b},{c},{e},{f},{g},{h},{i}", n as u32);
            }
        }
    }
    Ok(())
}
