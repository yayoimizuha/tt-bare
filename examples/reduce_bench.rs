use std::time::Instant;
use tt_bare::{Device, Error, Network, Reduction as R, Result, Schedule};
fn main() -> Result<()> {
    let s = Device::open()?.into_session();
    let mut csv = String::from(
        "m,n,dim,policy,network,parts,tiles,iteration,kernel_ns,host_ns,bytes_of_partials,verified\n",
    );
    for (m, n) in [
        (1, 1),
        (17, 129),
        (129, 257),
        (512, 4096),
        (1024, 1024),
        (1031, 2053),
    ] {
        let v: Vec<_> = (0..m * n)
            .map(|i| ((i * 17 + 11) % 257) as f64 - 128.)
            .collect();
        let x = s.from_slice([m, n], &v)?;
        for dim in [0, 1, 2] {
            let expected = match dim {
                0 => (0..n)
                    .map(|c| v[c..].iter().step_by(n).sum::<f64>())
                    .collect::<Vec<_>>(),
                1 => v.chunks(n).map(|r| r.iter().sum()).collect(),
                _ => vec![v.iter().sum()],
            };
            for (label, policy, net) in [
                ("auto", R::Auto, Network::Auto),
                ("whole", R::Whole, Network::Auto),
                ("tree2", R::Tree(2), Network::Auto),
                ("tree4", R::Tree(4), Network::Auto),
                ("tree8", R::Tree(8), Network::Auto),
                ("tree16", R::Tree(16), Network::Auto),
                ("chain4", R::Chain(4), Network::Auto),
                ("noc0", R::Auto, Network::Noc0),
                ("noc1", R::Auto, Network::Noc1),
            ] {
                let sched = Schedule::auto().reduction(policy).noc(net);
                let prep = if dim == 2 {
                    x.prepare_sum(sched)
                } else {
                    x.prepare_sum_dim(dim, sched)
                };
                let Ok(p) = prep else {
                    if label == "auto" {
                        return Err(Error::other("automatic schedule failed"));
                    }
                    continue;
                };
                let mut out = p.allocate_output()?;
                let meta = p.plan();
                let before = s.traffic();
                for rep in 0..4 {
                    let t = Instant::now();
                    let r = p.run_into(&x, &mut out)?;
                    let ns = t.elapsed().as_nanos();
                    csv.push_str(&format!(
                        "{m},{n},{dim},{label},{:?},{},{},{rep},{},{ns},{},pass\n",
                        meta.noc,
                        meta.parts,
                        meta.tiles.indices().count(),
                        r.elapsed.as_nanos(),
                        r.partial_bytes
                    ));
                }
                let after = s.traffic();
                assert_eq!(
                    (before.upload, before.download),
                    (after.upload, after.download)
                );
                assert_eq!(out.to_vec()?, expected);
            }
        }
        println!("{m} x {n} all reductions verified");
    }
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| Error::other("expected output CSV path"))?;
    std::fs::write(path, csv).map_err(|e| Error::other(e.to_string()))
}
