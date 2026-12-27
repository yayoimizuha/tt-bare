//! D01. Include session dispatch, tensor descriptor checks and allocation.
//! Inputs and outputs stay on the card throughout each measured call.
use std::time::Instant;
use tt_bare::{Binding, CompletionMode, Device, Result, Session, TILES, Tiles};

#[tt_bare::kernel]
fn inspect(tile: u32, hart: u32, x: u32) -> u32 {
    let n = x & 15;
    let mut v = tile ^ (hart << 16) ^ x;
    for i in 0..n {
        let a = unsafe { tt::binding(i as usize).unwrap() };
        v = v.rotate_left(3) ^ a.shape()[1] ^ a.range().start;
    }
    v
}
fn report(op: &str, n: usize, t: usize, elapsed: u128, s: &Session, before: tt_bare::Traffic) {
    let p = s.last_launch();
    let after = s.traffic();
    assert_eq!(
        (before.upload, before.download),
        (after.upload, after.download)
    );
    println!(
        "{op},{n},{t},{elapsed},{},{},{},{},{},{},{}",
        (p.wait + p.signal).as_nanos(),
        p.setup.as_nanos(),
        p.counters.as_nanos(),
        p.reset.as_nanos(),
        after.code - before.code,
        after.arguments - before.arguments,
        after.status - before.status
    );
}
fn main() -> Result<()> {
    let flag = |key: &str| std::env::args().any(|s| s == key);
    let trials = std::env::args()
        .find_map(|s| {
            s.strip_prefix("--trials=")
                .map(|x| x.parse::<usize>().unwrap())
        })
        .unwrap_or(23);
    assert!((1..=512).contains(&trials));
    let mut d = Device::open()?;
    if flag("--reload") {
        d.set_kernel_reuse(false);
    }
    if flag("--mailbox") {
        d.set_completion_mode(CompletionMode::Mailbox)?;
    }
    if flag("--dma") {
        d.set_completion_mode(CompletionMode::Dma)?;
    }
    if flag("--shared") {
        d.set_launch_window_limit(0)?;
        d.set_control_window_limit(0)?;
    }
    let s = d.into_session();
    println!("op,n,trial,host_ns,active_ns,setup_ns,read_ns,reset_ns,code,arguments,status");
    let data = (0..8)
        .map(|j| s.from_slice([1, j + 7], &vec![1.; j + 7]))
        .collect::<Result<Vec<_>>>()?;
    for (kind, count) in [
        ("bindings", 1),
        ("bindings", 3),
        ("bindings", 8),
        ("bindings", 24),
        ("bindings", 120),
        ("scattered", 8),
        ("scattered", 43),
        ("scattered", 119),
    ] {
        let tiles = Tiles::new((0..count).map(|i| {
            if kind == "bindings" {
                i
            } else {
                (i * 43 + 19) % TILES
            }
        }))?;
        let mut selected = [false; TILES];
        for i in tiles.indices() {
            selected[i] = true;
        }
        for t in 0..=trials * 2 {
            let num = t % 8 + 1;
            let off = 64 * (t % 7);
            let input = core::array::from_fn(|i| ((t as u32 * 257 + i as u32) << 4) | num as u32);
            let before = s.traffic();
            let begin = Instant::now();
            let mut bindings = (0..num)
                .map(|i| Binding::read(&data[(i + t) % 8])?.range(off..off + 64))
                .collect::<Result<Vec<_>>>()?;
            // inspect uses only immutable descriptors. It does not issue
            // any memory transactions to the backing allocations.
            let r = unsafe { s.launch_kernel(inspect_image(), tiles, &input, &mut bindings)? };
            report(kind, count, t, begin.elapsed().as_nanos(), &s, before);
            for (i, values) in r.values.iter().enumerate() {
                for (h, &actual) in values.iter().enumerate() {
                    let mut v = i as u32 ^ ((h as u32) << 16) ^ input[i];
                    for j in 0..num {
                        v = v.rotate_left(3) ^ ((j + t) % 8 + 7) as u32 ^ off as u32;
                    }
                    assert_eq!(actual, if selected[i] { v } else { 0 });
                }
            }
        }
    }
    for n in if flag("--unseen") {
        &[17, 1153, 24577, 65536][..]
    } else {
        &[1, 127, 4096, 16385][..]
    } {
        let vals = (0..*n).map(|i| ((i % 31) + 1) as f64).collect::<Vec<_>>();
        let x = s.from_slice([1, *n], &vals)?;
        let total = vals.iter().sum::<f64>();
        for mode in ["neg", "add", "sum", "switch"] {
            let mut out = Vec::with_capacity(trials + 1);
            for t in 0..=trials {
                let before = s.traffic();
                let begin = Instant::now();
                let op = if mode == "switch" {
                    ["neg", "sum"][t % 2]
                } else {
                    mode
                };
                let y = match op {
                    "neg" => x.neg()?,
                    "add" => x.add(t as f64)?,
                    _ => x.sum()?,
                };
                report(mode, *n, t, begin.elapsed().as_nanos(), &s, before);
                out.push((op, y));
            }
            for (t, (op, y)) in out.into_iter().enumerate() {
                let got = y.to_vec()?;
                if op == "sum" {
                    assert_eq!(got, [total]);
                } else {
                    assert_eq!(got.len(), *n);
                    for (x, y) in vals.iter().zip(got) {
                        assert_eq!(y, if op == "neg" { -*x } else { *x + t as f64 });
                    }
                }
            }
        }
    }
    Ok(())
}
