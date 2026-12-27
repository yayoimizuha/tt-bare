//! Compare forced DMA including KMD allocation with PCIe windows and
//! the normal selection. No launch window or DMA reservation on entry.
use tt_bare::{Device, Result, Session};

struct Run {
    round: usize,
    trials: usize,
    cap: usize,
    auto: bool,
}

impl Run {
    fn compare<T: PartialEq>(
        &self,
        s: &Session,
        name: &str,
        expected: &[T],
        read: impl Fn() -> Result<Vec<T>>,
    ) -> Result<()> {
        assert_eq!(s.host_dma_capacity(), None);
        for trial in 0..self.trials {
            let flip = (trial + self.round) % 2 == 1;
            for window in [flip, !flip] {
                let mode = if window {
                    "windows"
                } else if self.auto {
                    "auto"
                } else {
                    "dma"
                };
                let (output, t) = s.measure_tensix(|| {
                    if window {
                        s.set_dma_readback(None)?;
                    } else if self.auto {
                        s.auto_readback();
                    } else {
                        s.set_dma_readback(Some(self.cap))?;
                    }
                    read()
                })?;
                assert!(output == expected, "{name} {mode} trial {trial}");
                assert_eq!(t.traffic.upload, 0);
                assert!(!window || t.launches == 0);
                if !window && !self.auto {
                    assert!(t.launches > 0);
                }
                println!(
                    "{name},{},{},{},{trial},{mode},{},{},{},{},{},{},{},{}",
                    core::mem::size_of_val(expected),
                    t.traffic.download,
                    self.round,
                    t.host.as_nanos(),
                    t.launches,
                    t.preparations,
                    t.traffic.code,
                    t.traffic.arguments,
                    t.phases.setup.as_nanos(),
                    t.active.as_nanos(),
                    s.host_dma_capacity().unwrap_or(0)
                );
            }
        }
        Ok(())
    }
}

fn main() -> Result<()> {
    let flag = |s: &str| std::env::args().any(|v| v == s);
    let number = |k: &str, default: usize| {
        std::env::args()
            .find_map(|v| v.strip_prefix(k).map(|v| v.parse::<usize>().unwrap()))
            .unwrap_or(default)
    };
    let trials = number("--trials=", 9);
    let rounds = number("--rounds=", 5);
    let cap = number("--kib=", 1024) * 1024;
    assert!(
        (1..=128).contains(&trials)
            && (1..=64).contains(&rounds)
            && (4096..=256 << 20).contains(&cap)
    );
    let auto = flag("--auto");
    let grid = if flag("--unseen") {
        [
            3, 5, 7, 9, 11, 13, 15, 17, 23, 27, 33, 49, 63, 65, 73, 81, 95, 127, 143, 193,
        ]
    } else {
        [
            1usize, 2, 4, 6, 8, 10, 12, 16, 20, 24, 32, 40, 48, 56, 64, 72, 80, 96, 128, 256,
        ]
    };
    println!(
        "kind,logical,bytes,round,trial,policy,host_ns,launches,preparations,code,arguments,setup_ns,active_ns,capacity"
    );
    for round in 0..rounds {
        let cfg = Run {
            round,
            trials,
            cap,
            auto,
        };
        for i in 0..grid.len() {
            let n = grid[(i + 7 * round) % grid.len()] * 1024;
            let tail = if flag("--unseen") {
                (round * 17 + 3) % 117
            } else {
                0
            };
            let s = Device::open()?.into_session();
            if flag("--typed") {
                if flag("--wide") {
                    let x: Vec<i32> = (0..n / 4 - tail)
                        .map(|i| (i as i32).wrapping_mul(75671))
                        .collect();
                    let t = s.from_typed([x.len(), 1], &x)?;
                    cfg.compare(&s, "i32", &x, || t.to_typed_vec::<i32>())?;
                } else {
                    let x: Vec<u8> = (0..n - tail).map(|i| (i as u8).wrapping_mul(117)).collect();
                    let t = s.from_typed([1, x.len()], &x)?;
                    cfg.compare(&s, "u8", &x, || t.to_typed_vec::<u8>())?;
                }
            } else {
                let x: Vec<f64> = (0..n / 8 - tail).map(|i| (i as f64 - 1.) * 0.25).collect();
                let t = s.from_slice([1, x.len()], &x)?;
                cfg.compare(&s, "f64", &x, || t.to_vec())?;
            }
        }
    }
    Ok(())
}
