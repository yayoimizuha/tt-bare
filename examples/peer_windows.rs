//! M03. Verify the P150a side of DMA-BUF export only. No external
//! importers, peer transactions, device resets, or disk writes.
use rustix::{
    fs::{SeekFrom, seek},
    io::{FdFlags, fcntl_getfd},
    mm::{MapFlags, ProtFlags, mmap, munmap},
};
use std::time::Instant;
use tt_bare::{Device, Result, Tiles, dataflow::Dram};
#[tt_bare::kernel]
fn echo(tile: u32, hart: u32, x: u32) -> u32 {
    x.wrapping_add(5 * tile + hart)
}

fn check(d: &mut Device, tiles: Tiles) -> Result<()> {
    let r = echo_on(d, tiles, &[42; tt_bare::TILES])?;
    for i in tiles.indices() {
        assert_eq!(r[i], std::array::from_fn(|h| 42 + (5 * i + h) as u32));
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut d = Device::open()?;
    let pressure = std::env::args().any(|s| s == "--pressure");
    let region = |bank, off: u32, n| Dram::via(bank, bank % 3, 0x4000000 + off, n).unwrap();
    let a = region(0, 0, 4096);
    let b = Dram::via(0, 1, a.address(), a.bytes()).unwrap();
    assert!(unsafe { d.export_gddr(&[a, b]) }.is_err());
    assert!(unsafe { d.export_gddr(&[region(0, 64, 4096)]) }.is_err());
    println!("bytes,count,trial,export_ns,close_ns");
    for (off, n, count) in [
        (4096, 4096, 1),
        (0, 2 << 20, 8),
        ((2 << 20) - 4096, 8192, 1),
        (0, 32 << 20, 8),
    ] {
        if pressure {
            for (n, start) in [(120, 0), (43, 9), (81, 31)] {
                // First a compact group, then independent mailboxes so
                // that a card with BAR4 can spill into those slots.
                d.set_argument_broadcast(n == 120);
                check(
                    &mut d,
                    Tiles::new((0..n).map(|i| (43 * i + start) % tt_bare::TILES))?,
                )?;
            }
            eprintln!(
                "pinned wc={} (bar4={}) uc={}",
                d.launch_windows(),
                d.bar4_launch_windows(),
                d.control_windows()
            );
        }
        let spans: Vec<_> = (0..count).map(|b| region(b, off, n)).collect();
        for trial in 0..33 {
            let start = Instant::now();
            let w = unsafe { d.export_gddr(&spans)? };
            let export = start.elapsed().as_nanos();
            assert_eq!(w.descriptors().len(), count as usize);
            for fd in w.descriptors() {
                assert!(fcntl_getfd(fd)?.contains(FdFlags::CLOEXEC));
                assert_eq!(seek(fd, SeekFrom::End(0))?, n as u64);
                seek(fd, SeekFrom::Start(0))?;
                if trial == 0 {
                    match unsafe {
                        mmap(
                            core::ptr::null_mut(),
                            4096,
                            ProtFlags::READ,
                            MapFlags::SHARED,
                            fd,
                            0,
                        )
                    } {
                        Ok(p) => {
                            unsafe { munmap(p, 4096)? };
                            eprintln!("CPU mapping accepted for {n}")
                        }
                        Err(e) => eprintln!(
                            "CPU mapping refused for {n} bytes, errno={}",
                            e.raw_os_error()
                        ),
                    }
                }
            }
            let t = Instant::now();
            drop(w);
            let close = t.elapsed().as_nanos();
            println!("{n},{count},{trial},{export},{close}");
        }
    }
    if pressure {
        eprintln!("after export bar4={}", d.bar4_launch_windows());
        assert_eq!(d.bar4_launch_windows(), 0);
        d.set_argument_broadcast(true);
        check(&mut d, Tiles::ALL)?;
    }
    d.verify_idle(Tiles::ALL)
}
