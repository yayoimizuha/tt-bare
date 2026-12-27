//! D01. No resident firmware. Alternate full reload and retained direct launches.
use std::time::Instant;
use tt_bare::{Device, Result, TILES, Tiles};

#[tt_bare::kernel]
fn echo(tile: u32, hart: u32, input: u32) -> u32 {
    if hart == 0 && input == 0xdeadbeef {
        panic!()
    }
    input.wrapping_add(1 + tile * 5 + hart)
}
fn main() -> Result<()> {
    println!(
        "windows,tiles,block,trial,retained,prepare_ns,setup_ns,release_ns,signal_ns,wait_ns,read_ns,reset_ns,total_ns,code_bytes"
    );
    let mut d = Device::open()?;
    d.set_kernel_reuse(false);
    for limit in [0, 31, 120] {
        d.set_launch_window_limit(limit)?;
        for n in [1, 12, 120] {
            let tiles = Tiles::new(0..n)?;
            for block in 0..4 {
                for reuse in [block % 2 == 1, block % 2 == 0] {
                    let prep = Instant::now();
                    let mut staged = None;
                    let mut direct = None;
                    if reuse {
                        staged = Some(unsafe { d.prepare_kernel(tiles, echo_image())? })
                    } else {
                        direct = Some(&mut d)
                    }
                    let prep_ns = prep.elapsed().as_nanos();
                    for trial in 0..26 {
                        let input = core::array::from_fn(|i| {
                            u32::MAX - ((i as u32) << 12) - block * 64 - trial
                        });
                        let before = Instant::now();
                        let (out, time, s, bytes) = if let Some(p) = &mut staged {
                            let b = p.traffic();
                            let out = p.run(&input)?;
                            (
                                out,
                                before.elapsed(),
                                p.last_launch(),
                                p.traffic().code - b.code,
                            )
                        } else {
                            let dev = direct.as_deref_mut().unwrap();
                            let b = dev.traffic();
                            let out = echo_on(dev, tiles, &input)?;
                            (
                                out,
                                before.elapsed(),
                                dev.last_launch(),
                                dev.traffic().code - b.code,
                            )
                        };
                        assert_eq!(bytes == 0, reuse);
                        for (i, r) in out.iter().enumerate() {
                            assert_eq!(
                                *r,
                                if i < n {
                                    core::array::from_fn(|h| {
                                        input[i].wrapping_add((1 + i * 5 + h) as u32)
                                    })
                                } else {
                                    [0; 5]
                                }
                            );
                        }
                        println!(
                            "{limit},{n},{block},{trial},{reuse},{prep_ns},{},{},{},{},{},{},{},{bytes}",
                            s.setup.as_nanos(),
                            s.release.as_nanos(),
                            s.signal.as_nanos(),
                            s.wait.as_nanos(),
                            s.counters.as_nanos(),
                            s.reset.as_nanos(),
                            time.as_nanos()
                        );
                    }
                }
            }
        }
    }
    // Exercise the original status protocol even after an earlier launch
    // allocated a DMA return buffer. launch_integrity checks ticket faults.
    d.set_completion_mode(tt_bare::CompletionMode::Mailbox)?;
    // The handle must reject a second launch before any new transfer.
    {
        let mut p = unsafe { d.prepare_kernel(Tiles::new([0])?, echo_image())? };
        let err = p.run(&[0xdeadbeef; TILES]).unwrap_err();
        assert!(err.to_string().contains("status 0x2"), "{err}");
        let before = p.traffic().arguments;
        assert!(p.run(&[0; TILES]).is_err());
        assert_eq!(before, p.traffic().arguments);
    }
    assert!(echo(&mut d, &[0; TILES]).is_err());
    drop(d);
    tt_bare::demo()?;
    eprintln!("status 2 rejected, no retries, reopen and 600 harts passed");
    Ok(())
}
