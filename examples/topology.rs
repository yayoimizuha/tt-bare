use tt_bare::{Device, TILES, dataflow::Noc};
fn main() -> tt_bare::Result<()> {
    let mut d = Device::open()?;
    let t = d.topology()?;
    println!("type,index,port,noc,x,y,excluded_columns,excluded_rows");
    for n in [Noc::Zero, Noc::One] {
        let (xs, ys) = t.excluded(n);
        for i in 0..TILES {
            let p = t.worker(i, n).unwrap();
            println!("worker,{i},0,{},{},{},{xs},{ys}", n as u32, p.x, p.y);
        }
        for b in 0..8 {
            for j in 0..3 {
                let p = t.port(b, j, n).unwrap();
                println!("gddr,{b},{j},{},{},{},{xs},{ys}", n as u32, p.x, p.y);
            }
        }
    }
    Ok(())
}
