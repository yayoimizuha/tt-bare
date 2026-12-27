use tt_bare::{Device, Layout};
fn main() -> tt_bare::Result<()> {
    let s = Device::open()?.into_session();
    for (m, n) in [(3, 5), (129, 133), (1291, 1541)] {
        let av: Vec<_> = (0..m).map(|i| (i % 7) as f64 - 3.).collect();
        let bv: Vec<_> = (0..n).map(|i| (i % 11) as f64 - 5.).collect();
        let a = s.tensor([m, 1], Layout::Left, &av)?;
        let b = s.tensor([1, n], Layout::Right, &bv)?;
        let x = s.tensor([n, 1], Layout::Right, &bv)?;
        let y = s.tensor([1, m], Layout::Left, &av)?;
        let before = s.traffic();
        let c = a.matmul(&b)?;
        let u = c.matmul(&x)?;
        let v = y.matmul(&c)?;
        let after = s.traffic();
        assert_eq!(
            (before.upload, before.download),
            (after.upload, after.download)
        );
        let aa = av.iter().map(|a| a * a).sum::<f64>();
        let bb = bv.iter().map(|b| b * b).sum::<f64>();
        assert_eq!(u.to_vec()?, av.iter().map(|a| a * bb).collect::<Vec<_>>());
        assert_eq!(v.to_vec()?, bv.iter().map(|b| b * aa).collect::<Vec<_>>());
        for (i, w) in c.to_vec()?.iter().enumerate() {
            assert_eq!(*w, av[i / n] * bv[i % n]);
        }
        println!(
            "{m}x{n} output reused on both sides, verified {} values, PCIe matrix bytes during chain: 0",
            m * n + m + n
        );
    }
    Ok(())
}
