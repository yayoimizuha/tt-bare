//! D01. Measure first use on a fresh Session, repeated public calls,
//! and short sequences that alternate generated and transfer kernels.
use std::time::Instant;
use tt_bare::{CompletionMode, Device, Result};

fn main() -> Result<()> {
    let flag = |s: &str| std::env::args().any(|v| v == s);
    let number = |key: &str, default: usize| {
        std::env::args()
            .find_map(|v| v.strip_prefix(key).map(|x| x.parse().unwrap()))
            .unwrap_or(default)
    };
    let rounds = number("--rounds=", 3);
    let trials = number("--trials=", 17);
    assert!((1..=64).contains(&rounds) && (1..=128).contains(&trials));
    let ns = if flag("--unseen") {
        [17usize, 1153, 24577, 65536]
    } else {
        [1, 127, 4096, 32768]
    };
    let ops = [
        "add",
        "sum",
        "neg_sum",
        "add_sum",
        "add_copy_sum",
        "add_read",
    ];
    println!(
        "round,op,n,trial,open_ns,host_ns,launches,preparations,active_ns,setup_ns,code_ns,args_ns,windows_ns,routing_ns,release_ns,reset_ns,code,arguments,status,download"
    );
    for round in 0..rounds {
        for i in 0..ns.len() * ops.len() {
            let j = (i + round * 7) % (ns.len() * ops.len());
            let n = ns[j % ns.len()];
            let op = ops[j / ns.len()];
            let t = Instant::now();
            let mut d = Device::open()?;
            let open = t.elapsed().as_nanos();
            if flag("--shared") {
                d.set_launch_window_limit(0)?;
                d.set_control_window_limit(0)?;
            }
            if flag("--baseline") {
                d.set_kernel_reuse(false);
                d.set_launch_broadcast(false)?;
                d.set_completion_mode(CompletionMode::Mailbox)?;
            } else if flag("--mailbox") {
                d.set_completion_mode(CompletionMode::Mailbox)?;
            } else if flag("--dma") {
                d.set_completion_mode(CompletionMode::Dma)?;
            }
            let s = d.into_session();
            let mut results = Vec::with_capacity(trials + 1);
            let values = (0..n)
                .map(|i| (1 + (i + round) % 23) as f64)
                .collect::<Vec<_>>();
            let sum = values.iter().sum::<f64>();
            let x = s.from_slice([1, n], &values)?;
            let mut buf = vec![0.; n];
            for trial in 0..=trials {
                let a = (trial + 1) as f64;
                let (y, r) = s.measure_tensix(|| match op {
                    "sum" => x.sum(),
                    "add" => x.add(a),
                    "neg_sum" => x.neg()?.sum(),
                    "add_sum" => x.add(a)?.sum(),
                    "add_copy_sum" => x.add(a)?.copy()?.sum(),
                    "add_read" => {
                        let v = x.add(a)?;
                        v.copy_to(&mut buf)?;
                        Ok(v)
                    }
                    _ => unreachable!(),
                })?;
                assert_eq!(r.traffic.upload, 0);
                if op == "add_read" {
                    assert!(r.traffic.download >= n * 8);
                    assert!(values.iter().zip(&buf).all(|(x, y)| *y == x + a));
                } else {
                    assert_eq!(r.traffic.download, 0);
                }
                let p = r.phases;
                println!(
                    "{round},{op},{n},{trial},{open},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    r.host.as_nanos(),
                    r.launches,
                    r.preparations,
                    r.active.as_nanos(),
                    p.setup.as_nanos(),
                    p.code.as_nanos(),
                    p.arguments.as_nanos(),
                    p.windows.as_nanos(),
                    p.routing.as_nanos(),
                    p.release.as_nanos(),
                    p.reset.as_nanos(),
                    r.traffic.code,
                    r.traffic.arguments,
                    r.traffic.status,
                    r.traffic.download
                );
                results.push(y);
            }
            for (trial, y) in results.into_iter().enumerate() {
                let a = (trial + 1) as f64;
                let actual = y.to_vec()?;
                match op {
                    "add" | "add_read" => {
                        assert_eq!(actual.len(), n);
                        assert!(values.iter().zip(actual).all(|(x, y)| y == x + a))
                    }
                    "sum" => assert_eq!(actual, [sum]),
                    "neg_sum" => assert_eq!(actual, [-sum]),
                    _ => assert_eq!(actual, [sum + n as f64 * a]),
                }
            }
        }
    }
    Ok(())
}
