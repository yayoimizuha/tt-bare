use tt_bare::{Device, Result};
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let size: usize = std::env::args()
        .nth(1)
        .unwrap_or("4096".into())
        .parse()
        .unwrap();
    assert!(d.reserve_host_dma(0).is_err());
    let start = std::time::Instant::now();
    let n = d.reserve_host_dma(size)?;
    let setup = start.elapsed();
    assert_eq!(n, d.reserve_host_dma(64)?);
    assert!(d.reserve_host_dma(n + 1).is_err());
    println!("{size},{n},{}", setup.as_nanos());
    Ok(())
}
