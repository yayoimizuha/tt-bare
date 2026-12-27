//! Probe a direct read into a KMD coherent buffer using a private XFS scratch file.
use rustix::{
    fs::{Mode, OFlags, fsync, open},
    io::{pread, pwrite},
};
use tt_bare::{Device, Result};
fn main() -> Result<()> {
    let n = 2usize << 20;
    let f = open(
        ".",
        OFlags::CLOEXEC | OFlags::TMPFILE | OFlags::DIRECT | OFlags::RDWR,
        Mode::RUSR | Mode::WUSR,
    )?;
    let mut d = Device::open()?;
    let mut q = d.prepare_host_dma(0, n)?;
    let mut src = vec![0u8; n + 4096];
    let skew = src.as_ptr().addr().wrapping_neg() & 4095;
    let src = &mut src[skew..skew + n];
    for (i, b) in src.iter_mut().enumerate() {
        *b = (i ^ (i >> 7)) as u8;
    }
    assert_eq!(pwrite(&f, &*src, 0)?, n);
    fsync(&f)?;
    let dest = q.buffer()?;
    let r = pread(&f, &mut *dest, 0);
    println!("coherent direct pread={r:?}");
    if let Ok(size) = r {
        assert_eq!(n, size);
        assert!(src == dest);
    }
    src.fill(0);
    assert_eq!(pread(&f, &mut *src, 0)?, n);
    assert!(
        src.iter()
            .enumerate()
            .all(|(i, &b)| b == (i ^ (i >> 7)) as u8)
    );
    println!("anonymous direct pread={n} verified");
    Ok(())
}
