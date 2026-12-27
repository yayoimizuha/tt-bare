//! Wave 3 only. Exclusive P150a with all four tt-bare monitors already
//! running, 15 ways, RVV, polling. Never boots or resets a cluster.
#[cfg(feature = "x280")]
fn main() -> tt_bare::Result<()> {
    use tt_bare::{
        Device, Unary,
        offload::{Operation, Placement, X280DispatchPolicy},
    };
    fn snapshot() -> tt_bare::Result<Vec<tt_bare::X280Prefetch>> {
        let mut d = Device::open()?;
        let mut x = d.attach_x280()?;
        (0..16).map(|h| x.prefetch(h)).collect()
    }
    let before = snapshot()?;
    for manage_prefetch in [false, true] {
        let policy = X280DispatchPolicy {
            manage_prefetch,
            ..Default::default()
        };
        for (m, n) in [(513, 575), (1024, 1024)] {
            let s = Device::open()?.into_session();
            let data: Vec<_> = (0..m * n)
                .map(|i| ((i % 257) as f64 - 128.) / 64.)
                .collect();
            let x = s.from_slice([m, n], &data)?;
            let op = Operation::Unary(Unary::Gelu);
            let (reference, host) = policy.run(&x, op, None)?;
            assert_eq!(host.placement, Placement::Tensix);
            // SAFETY: the HW lane owns LIM, job areas and TLB slots 0..8,
            // with no outstanding DMA/NoC accesses or cached aliases.
            let engine = unsafe { s.x280_tensors(u16::MAX)? };
            let start = std::time::Instant::now();
            let (result, decision) = policy.run(&x, op, Some(&engine))?;
            println!(
                "managed={manage_prefetch} {m}x{n} {:?} {decision:?}",
                start.elapsed()
            );
            assert_eq!(
                decision.placement,
                if m == 513 {
                    Placement::X280
                } else {
                    Placement::Split(128)
                }
            );
            assert!(
                reference
                    .to_vec()?
                    .iter()
                    .zip(result.to_vec()?)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            drop((result, reference, engine, x));
            drop(s);
            assert_eq!(snapshot()?, before);
            println!(
                "16 prefetch settings preserved, {} differ from recommendation",
                before.iter().filter(|&&v| v != decision.prefetch).count()
            );
        }
    }
    Ok(())
}
#[cfg(not(feature = "x280"))]
fn main() {
    eprintln!("enable feature x280");
}
