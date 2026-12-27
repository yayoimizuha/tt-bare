//! X08. X280 DesignWare DMA controller. Defaults to read-only status.
use std::time::Duration;
use tt_bare::X280Address::{self as Address, Lim, Local};
use tt_bare::{Device, Memory, Result, X280CopyMethod as Method, X280CopyPlan as Plan};

#[tt_bare::x280]
fn reg(arg: u64) -> u64 {
    unsafe { (arg as *const u32).read_volatile() as u64 }
}
// Only write CTL with both global and channel enables held clear.
#[tt_bare::x280]
fn disabled(arg: u64) -> u64 {
    let base = 0x20080000usize;
    let read = |i: usize| unsafe { ((base + i) as *const u32).read_volatile() };
    let write = |i: usize, v: u32| unsafe {
        ((base + i) as *mut u32).write_volatile(v);
        core::arch::asm!("fence iorw,iorw", options(nostack));
    };
    if read(0x3f8) != 0x44571110
        || read(0x3fc) != 0x3232332a
        || read(0x398) != 0
        || read(0x3a0) != 0
    {
        return !0;
    }
    let ct = read(0x18);
    let n = read(0x1c);
    write(0x18, arg as u32 & 0x0781f87e);
    write(0x1c, (arg >> 32) as u32 & 0xfff);
    let value = (read(0x1c) as u64) << 32 | read(0x18) as u64;
    write(0x1c, n);
    write(0x18, ct);
    if read(0x18) != ct || read(0x1c) != n || read(0x398) != 0 || read(0x3a0) != 0 {
        return !0;
    }
    value
}
#[tt_bare::x280(no_jump_tables)]
fn channel_spec(arg: u64) -> u64 {
    let base = 0x20080000usize;
    let read = |i: usize| unsafe { ((base + i) as *const u32).read_volatile() };
    let write = |i: usize, v: u32| unsafe {
        ((base + i) as *mut u32).write_volatile(v);
        core::arch::asm!("fence iorw,iorw", options(nostack));
    };
    if arg >= 8
        || read(0x3f8) != 0x44571110
        || read(0x3fc) != 0x3232332a
        || read(0x398) != 0
        || read(0x3a0) != 0
    {
        return !0;
    }
    let ch = arg as usize * 0x58;
    let ctl = read(ch + 0x18);
    let low = read(ch + 0x40);
    let high = read(ch + 0x44);
    write(ch + 0x18, 0x0781f85a);
    write(ch + 0x40, 0x3ff00c00);
    write(ch + 0x44, 0x1e);
    let value = read(ch + 0x18) as u64
        | ((read(ch + 0x40) as u64 >> 20) << 32)
        | ((read(ch + 0x44) as u64 & 0x1f) << 48);
    write(ch + 0x44, high);
    write(ch + 0x40, low);
    write(ch + 0x18, ctl);
    if read(ch + 0x18) != ctl
        || read(ch + 0x40) != low
        || read(ch + 0x44) != high
        || read(0x398) != 0
        || read(0x3a0) != 0
    {
        return !0;
    }
    value
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let mode = std::env::args().nth(1);
    if mode.as_deref() == Some("--resume") {
        return resume(&mut d);
    }
    if mode.as_deref() == Some("--hold") {
        println!(
            "path,engine,mask,clusters,bytes_each,trial,device_max_ns,host_ns,payload,device_gbs,host_gbs,verification"
        );
        for n in [65536, 1048576, 2097280, 3211264, 5111808] {
            for mask in [1, 15] {
                for block in [1, 2, 32768, 61440] {
                    group(&mut d, "GG", n, mask, block)?;
                }
            }
        }
        return Ok(());
    }
    if mode.as_deref() == Some("--blocks") {
        println!(
            "path,engine,mask,clusters,bytes_each,trial,device_max_ns,host_ns,payload,device_gbs,host_gbs,verification"
        );
        for n in [262144, 4194304] {
            for mask in [1, 12, 15] {
                for block in [1, 32768, 36864, 40960, 45056, 49152, 53248, 57344, 61440] {
                    group(&mut d, "GG", n, mask, block)?;
                }
            }
        }
        return Ok(());
    }
    if mode.as_deref() == Some("--staged") {
        println!(
            "path,engine,mask,clusters,bytes_each,trial,device_max_ns,host_ns,payload,device_gbs,host_gbs,verification"
        );
        for n in [24576, 262144, 4194304] {
            for mask in [1, 3, 12, 7, 15] {
                for block in [0, 1, 2, 1024, 2048, 4096, 8192, 16384, 32768, 61440] {
                    group(&mut d, "GG", n, mask, block)?;
                }
            }
        }
        return Ok(());
    }
    if mode.as_deref() == Some("--parallel") {
        return parallel(&mut d);
    }
    if mode.as_deref() == Some("--lim-probe") {
        return lim_probe(&mut d);
    }
    if mode.as_deref() == Some("--lim-dest") {
        return lim_dest(&mut d);
    }
    if mode.as_deref() == Some("--channels") {
        let mut x = d.attach_x280()?;
        println!("cluster,channel,ctl,max_burst,cfg_hi,restored");
        for c in 0..4 {
            for ch in 0..8 {
                let r = unsafe { x.run(c * 4, channel_spec(), ch)? };
                assert_ne!(r, !0);
                println!(
                    "{c},{ch},{:#010x},{},{:#x},true",
                    r as u32,
                    r >> 32 & 0x3ff,
                    r >> 48
                );
            }
        }
        return Ok(());
    }
    if let Some(opt) = mode.as_deref()
        && opt != "--width"
    {
        return suite(&mut d, opt);
    }
    let mut x = d.attach_x280()?;
    if std::env::args().nth(1).as_deref() == Some("--width") {
        println!("cluster,width,burst,control,max_count,readback,restored");
        for c in 0..4 {
            if x.clusters() & (1 << c) == 0 {
                continue;
            }
            for width in 0..=5 {
                for burst in 0..=7 {
                    let ctrl = (width << 1) | (width << 4) | (burst << 11) | (burst << 14);
                    let v = unsafe { x.run(4 * c, disabled(), 0xfff00000000 | ctrl)? };
                    assert_ne!(v, !0);
                    println!(
                        "{c},{},{},{ctrl:#010x},{},{:#010x},true",
                        1 << width,
                        [1, 4, 8, 16, 32, 64, 128, 256][burst as usize],
                        v >> 32,
                        v as u32
                    );
                }
            }
        }
        return Ok(());
    }
    println!("cluster,base,offset,name,value");
    for c in 0..4 {
        if x.clusters() & (1 << c) == 0 {
            continue;
        }
        for base in [0x20080000u64, 0x2ff80000] {
            for (off, name) in [
                (0x3fc, "version"),
                (0x3f8, "type"),
                (0x3f4, "params"),
                (0x3f0, "max_block"),
                (0x3ec, "multiblock"),
                (0x3e8, "channel0"),
                (0x3a8, "id"),
                (0x3a0, "enabled"),
                (0x398, "config"),
                (0x2c0, "transfer"),
                (0x2e0, "error"),
                (0x360, "irq"),
                (0x0, "src"),
                (0x8, "dst"),
                (0x18, "control"),
                (0x1c, "count"),
                (0x40, "cfg_lo"),
                (0x44, "cfg_hi"),
            ] {
                let value = unsafe { x.run(c * 4, reg(), base + off)? };
                println!("{c},{base:#010x},{off:#05x},{name},{value:#010x}");
            }
        }
    }
    Ok(())
}

const BANKS: [usize; 4] = [5, 6, 7, 7];
fn bounds(address: u32, n: u32) -> (usize, usize, usize) {
    let offset = 64 + address as usize % 4;
    (
        address as usize - offset,
        offset,
        (offset + n as usize).next_multiple_of(4) + 64,
    )
}
fn data(len: usize, seed: u32) -> Vec<u8> {
    (0..len.div_ceil(4) as u32)
        .flat_map(|i| {
            i.wrapping_mul(0xb4593f7b)
                .rotate_left(15)
                .wrapping_add(seed.wrapping_mul(0x21233111))
                .to_le_bytes()
        })
        .take(len)
        .collect()
}
fn put(d: &mut Device, c: usize, region: Address, base: usize, bytes: &[u8]) -> Result<()> {
    match region {
        Local(_) => unsafe { d.write_memory(Memory::Gddr(BANKS[c]), base, bytes) },
        Lim(_) => d.attach_x280()?.write_data(c, base, bytes),
    }
}
fn get(d: &mut Device, c: usize, region: Address, base: usize, bytes: &mut [u8]) -> Result<()> {
    match region {
        Local(_) => unsafe { d.read_memory(Memory::Gddr(BANKS[c]), base, bytes) },
        Lim(_) => d.attach_x280()?.read_data(c, base, bytes),
    }
}
fn verify(d: &mut Device, c: usize, p: Plan, trial: usize) -> Result<()> {
    let (src, a, ns) = bounds(p.source().offset(), p.bytes());
    let (dst, b, nd) = bounds(p.destination().offset(), p.bytes());
    let n = p.bytes() as usize;
    let input = data(ns, trial as u32 + 1);
    let mut gold = vec![0xcc; nd];
    put(d, c, p.source(), src, &input)?;
    put(d, c, p.destination(), dst, &gold)?;
    gold[b..b + n].copy_from_slice(&input[a..a + n]);
    let mut x = d.attach_x280()?;
    let t = unsafe { x.submit_copy(c, p)? };
    assert!(unsafe { x.submit_copy(c, p) }.is_err());
    let r = x.wait_copy(&t, Duration::from_secs(3))?;
    assert!(x.wait_copy(&t, Duration::ZERO).is_err());
    drop(x);
    let mut out = vec![0; nd];
    let mut orig = vec![0; ns];
    get(d, c, p.destination(), dst, &mut out)?;
    get(d, c, p.source(), src, &mut orig)?;
    for (name, expected, actual) in [("source", &input, &orig), ("destination", &gold, &out)] {
        if let Some(i) = expected.iter().zip(actual).position(|(a, b)| a != b) {
            panic!(
                "{name} at {i} for {p:?} expected {} got {}",
                expected[i], actual[i]
            );
        }
    }
    println!(
        "{trial},{c},{},{},{},{},{},{},{},{},{},{},{},{},{},pass",
        BANKS[c],
        p.source().offset(),
        p.destination().offset(),
        p.bytes(),
        p.width(),
        p.burst(),
        p.blocks(),
        r.device.as_nanos(),
        r.elapsed.as_nanos(),
        usize::from(matches!(p.source(), Lim(_))),
        usize::from(matches!(p.destination(), Lim(_))),
        p.fifo(),
        p.channels()
    );
    Ok(())
}
fn suite(d: &mut Device, mode: &str) -> Result<()> {
    println!(
        "trial,cluster,bank,source,destination,bytes,width,burst,blocks,device_ns,host_ns,read_master,write_master,fifo,channels,verification"
    );
    let src = 0x0801a000;
    let dst = 0x0c01c000;
    let mut trial = 0;
    let mut run = |c, p: Plan| {
        let i = trial;
        trial += 1;
        verify(
            d,
            c,
            if mode == "--bytes" {
                p.using(Method::Rvv)?
            } else if mode == "--tails" {
                p.using(Method::Staged(61440))?
            } else if mode == "--auto" {
                p
            } else {
                p.using(Method::Dma)?
            },
            i,
        )
    };
    match mode {
        "--local" => {
            for (w, b) in [(4, 4), (8, 4), (16, 4), (32, 1), (32, 16)] {
                run(0, Plan::new(src, dst, 64)?.transfer(w, b)?)?;
            }
        }
        "--routes" => {
            for c in 0..4 {
                for slot in 0..15 {
                    run(
                        c,
                        Plan::new(src + (slot << 28), dst + ((14 - slot) << 28), 512)?,
                    )?;
                }
            }
        }
        "--masters" => {
            for c in 0..4 {
                for w in [8, 16, 32] {
                    for mode in 0..8 {
                        for b in [1, 4, 16, 64, 256] {
                            let from = if mode & 1 == 0 {
                                Local(src)
                            } else {
                                Lim(0x1000)
                            };
                            let to = if mode & 2 == 0 {
                                Local(dst)
                            } else {
                                Lim(0x9000)
                            };
                            run(
                                c,
                                Plan::between(from, to, 24576)?
                                    .transfer(w, b)?
                                    .fifo_threshold(mode & 4 != 0),
                            )?;
                        }
                    }
                }
            }
        }
        "--two" => {
            for c in 0..4 {
                for n in [64, 1024, 24576, 262144, 1048576] {
                    for channels in [1, 2] {
                        for _ in 0..3 {
                            let limit = if n <= 24576 { n / 64 } else { 4080 };
                            run(
                                c,
                                Plan::new(src, dst, n)?
                                    .block_items(limit)?
                                    .dma_channels(channels)?,
                            )?;
                        }
                    }
                }
            }
        }
        "--transfer" => {
            for c in 0..4 {
                for width in [1, 2, 4, 8, 16, 32] {
                    for burst in [1, 4, 8, 16, 32, 64, 128, 256] {
                        run(c, Plan::new(src, dst, 128 * 1024)?.transfer(width, burst)?)?;
                    }
                }
            }
        }
        "--verify" | "--auto" | "--bytes" | "--tails" => {
            for c in 0..4 {
                for n in [
                    1, 2, 3, 4, 7, 8, 13, 16, 31, 32, 64, 127, 128, 257, 1023, 4097, 131072,
                    1048576,
                ] {
                    let a = 0x0fff_ffe0;
                    let b = 0x2fff_ff80;
                    for (i, j) in [(0, 0), (1, 3), (16, 32)] {
                        run(c, Plan::new(a + i, b + j, n)?)?;
                    }
                }
                run(c, Plan::new(src, dst, 131104)?.block_items(4095)?)?;
                run(c, Plan::new(src, dst, 257)?.block_items(1)?)?;
            }
        }
        _ => return Err(tt_bare::Error::other("unknown DMA experiment")),
    }
    Ok(())
}

fn lim_probe(d: &mut Device) -> Result<()> {
    let (a, b) = (0x08012000, 0x0801c000);
    println!("cluster,trial,bytes,device_ns,lim_source,gddr_source,guard,first");
    for (i, bank) in BANKS.iter().copied().enumerate() {
        for j in 0..3 {
            let n = 4096;
            let src = data(n, 99 + j);
            let local = data(n, 85 + j);
            let guard = vec![0xcc; n + 128];
            let mem = Memory::Gddr(bank);
            unsafe {
                d.write_memory(mem, a, &local)?;
                d.write_memory(mem, b - 64, &guard)?;
            }
            let mut x = d.attach_x280()?;
            x.write_data(i, 0x2000, &src)?;
            let p = Plan::between(Lim(0x2000), Local(b as u32), n as u32)?;
            let t = unsafe { x.submit_copy(i, p.using(Method::Dma)?)? };
            let r = x.wait_copy(&t, Duration::from_secs(3))?;
            drop(x);
            let mut out = vec![0; n + 128];
            unsafe {
                d.read_memory(mem, b - 64, &mut out)?;
            }
            let check = out[..64] == guard[..64] && out[n + 64..] == guard[n + 64..];
            let y = &out[64..n + 64];
            println!(
                "{i},{j},{n},{},{},{},{check},{:016x}",
                r.device.as_nanos(),
                src == y,
                local == y,
                u64::from_le_bytes(y[..8].try_into().unwrap())
            );
            if !check || y != src {
                return Ok(());
            }
        }
    }
    Ok(())
}

fn lim_dest(d: &mut Device) -> Result<()> {
    let (a, b) = (0x08012000, 0x0801c000);
    println!("cluster,trial,bytes,device_ns,lim_ok,other_unchanged,guard");
    for (i, bank) in BANKS.iter().copied().enumerate() {
        for j in 0..3 {
            let n = 4096;
            let src = data(n, 99 + j);
            let guard = vec![0xcc; n + 128];
            let mem = Memory::Gddr(bank);
            unsafe {
                d.write_memory(mem, a, &src)?;
                d.write_memory(mem, b - 64, &guard)?;
            }
            let mut x = d.attach_x280()?;
            x.write_data(i, 0xc000 - 64, &guard)?;
            let p = Plan::between(Local(a as u32), Lim(0xc000), n as u32)?;
            let t = unsafe { x.submit_copy(i, p.using(Method::Dma)?)? };
            let r = x.wait_copy(&t, Duration::from_secs(3))?;
            let mut out = vec![0; n + 128];
            let mut untouched = vec![0; n + 128];
            x.read_data(i, 0xc000 - 64, &mut out)?;
            drop(x);
            unsafe {
                d.read_memory(mem, b - 64, &mut untouched)?;
            }
            let check = out[..64] == guard[..64] && out[n + 64..] == guard[n + 64..];
            let y = &out[64..n + 64];
            println!(
                "{i},{j},{n},{},{},{},{check}",
                r.device.as_nanos(),
                src == y,
                untouched == guard
            );
            assert!(check && y == src && untouched == guard);
        }
    }
    Ok(())
}

fn parallel(d: &mut Device) -> Result<()> {
    println!(
        "path,engine,mask,clusters,bytes_each,trial,device_max_ns,host_ns,payload,device_gbs,host_gbs,verification"
    );
    for (kind, n) in [
        ("GG", 64),
        ("GG", 1024),
        ("GG", 24576),
        ("GL", 24576),
        ("LG", 24576),
        ("LL", 24576),
        ("GG", 262144),
        ("GG", 4194304),
    ] {
        for mask in [1, 3, 12, 7, 15] {
            for dma in [0, 1] {
                group(d, kind, n, mask, dma)?;
            }
        }
    }
    Ok(())
}
fn group(d: &mut Device, kind: &str, n: usize, mask: u8, dma: usize) -> Result<()> {
    let channels = (0..4)
        .filter(|c| mask & (1 << c) != 0)
        .collect::<Vec<usize>>();
    let count = channels.len();
    let pad = vec![0xcc; n + 128];
    let inputs: [_; 4] = std::array::from_fn(|i| data(n + 128, 0x1234 + i as u32));
    let from = |c: usize| {
        if kind.starts_with('L') {
            Lim(0x1000)
        } else {
            Local(0x10000000 + c as u32 * 0x02000000)
        }
    };
    let to = |c: usize, j: usize| {
        if kind.ends_with('L') {
            Lim(0x9000)
        } else {
            Local(0x20000000 + c as u32 * 0x02000000 + ((n + 128) * j) as u32)
        }
    };
    let offset = |a: Address| a.offset() as usize - 64;
    let check = |c: usize, output: &[u8]| {
        assert!(output[..64] == pad[..64] && output[n + 64..] == pad[n + 64..]);
        assert!(
            output[64..n + 64] == inputs[c][64..n + 64],
            "{kind} dma {dma} cluster {c}, {n} bytes"
        );
    };
    for &c in &channels {
        put(d, c, from(c), offset(from(c)), &inputs[c])?;
        if !kind.ends_with('L') {
            for j in 0..6 {
                put(d, c, to(c, j), offset(to(c, j)), &pad)?;
            }
        }
    }
    let mut x = d.attach_x280()?;
    let mut samples = vec![];
    let mut buf = vec![0; n + 128];
    for trial in 0..6 {
        if kind.ends_with('L') {
            for &c in &channels {
                x.write_data(c, offset(to(c, trial)), &pad)?;
            }
        }
        let timeout = Duration::from_secs(3);
        let mut longest = Duration::ZERO;
        let mut plans = [None; 4];
        let method = match dma {
            0 => Method::Dma,
            1 => Method::Rvv,
            2 => Method::Auto,
            n => Method::Staged(n as u32),
        };
        let begin = std::time::Instant::now();
        for &c in &channels {
            let p = Plan::between(from(c), to(c, trial), n as u32)?;
            plans[c] = Some(p.using(method)?);
        }
        let reports = unsafe { x.copy_group(plans, timeout)? };
        for r in reports.into_iter().flatten() {
            longest = longest.max(r.device);
        }
        samples.push((longest.as_nanos(), begin.elapsed().as_nanos()));
        if kind.ends_with('L') {
            for &c in &channels {
                x.read_data(c, offset(to(c, trial)), &mut buf)?;
                check(c, &buf);
            }
        }
    }
    drop(x);
    for &c in &channels {
        get(d, c, from(c), offset(from(c)), &mut buf)?;
        assert!(buf == inputs[c]);
        if !kind.ends_with('L') {
            for j in 0..6 {
                get(d, c, to(c, j), offset(to(c, j)), &mut buf)?;
                check(c, &buf);
            }
        }
    }
    let engine = match dma {
        0 => "DMA".to_owned(),
        1 => "RVV".to_owned(),
        2 => "Auto".to_owned(),
        b => format!("LIM{b}"),
    };
    let bytes = n * count;
    for (j, (dev, wall)) in samples.into_iter().enumerate() {
        println!(
            "{kind},{engine},{mask},{count},{n},{j},{dev},{wall},{bytes},{:.6},{:.6},pass",
            bytes as f64 / dev as f64,
            bytes as f64 / wall as f64
        );
    }
    Ok(())
}

fn resume(d: &mut Device) -> Result<()> {
    // Drop the connection while the DMA controller is copying. The first
    // cache line in LIM belongs to the job until completion is acknowledged.
    const N: usize = 1 << 20;
    let mut plans = [None; 4];
    let mut dst = vec![0xcc; N + 128];
    for (c, slot) in plans.iter_mut().enumerate() {
        let a = 0x10000000 + c as u32 * 0x02000000;
        let b = a + 0x10000000;
        put(
            d,
            c,
            Local(a),
            a as usize - 64,
            &data(N + 128, c as u32 + 1),
        )?;
        put(d, c, Local(b), b as usize - 64, &dst)?;
        *slot = Some(Plan::new(a, b, N as u32)?.dma_channels(1 + c as u32 % 2)?);
    }
    let mut x = d.attach_x280()?;
    assert_eq!(x.pending(), 0);
    let error = unsafe { x.copy_group(plans, Duration::ZERO) }.unwrap_err();
    assert!(error.to_string().contains("timeout"), "{error}");
    assert_eq!(x.pending(), 0x1111);
    let tickets = (0..4)
        .map(|c| x.ticket(c * 4))
        .collect::<Result<Vec<_>>>()?;
    drop(x);
    let mut x = d.attach_x280()?;
    assert_eq!(x.pending(), 0x1111);
    println!("cluster,channels,bytes,device_ns,reconnected,verification");
    let mut times = [0; 4];
    for (c, t) in tickets.into_iter().enumerate().rev() {
        assert_eq!(x.ticket(c * 4)?, t);
        assert!(x.write_data(c, 0, &[0; 4]).is_err());
        times[c] = x.finish_copy(t, Duration::from_secs(3))?.as_nanos();
        assert!(x.finish_copy(t, Duration::ZERO).is_err());
    }
    assert_eq!(x.pending(), 0);
    drop(x);
    for (c, plan) in plans.into_iter().enumerate() {
        let p = plan.unwrap();
        let mut src = vec![0; N + 128];
        get(
            d,
            c,
            p.source(),
            p.source().offset() as usize - 64,
            &mut src,
        )?;
        get(
            d,
            c,
            p.destination(),
            p.destination().offset() as usize - 64,
            &mut dst,
        )?;
        assert_eq!(src, data(N + 128, c as u32 + 1));
        assert!(dst[..64] == [0xcc; 64] && dst[64 + N..] == [0xcc; 64]);
        assert!(dst[64..64 + N] == src[64..64 + N]);
        println!("{c},{},{N},{},true,pass", p.channels(), times[c]);
    }
    Ok(())
}
