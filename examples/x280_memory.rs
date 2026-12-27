//! X02 and X03. Only run on an exclusive card. Test regions are read-only
//! for the CPU cached aliases and remain unchanged until the last flush.
use std::time::Duration;
use tt_bare::{
    Device, Error, Memory, Result, X280, X280Prefetch, X280Target as Target, X280Window as Window,
};
const OFFSET: usize = 0x24000000;
const LOCAL: u64 = 0x30000000 + OFFSET as u64;
const CACHE: u64 = 1 << 46;
const PAIRS: usize = 1024;

#[tt_bare::x280]
fn ping(arg: u64) -> u64 {
    let partner = arg as usize & 0xffffffffffff;
    let initiator = arg >> 63 != 0;
    let inbox = if initiator { 0x08010000 } else { 0x08010040 };
    let out = 0x08011000 as *mut u32;
    let read = |p: usize| unsafe { (p as *const u32).read_volatile() };
    let send = |v: u32| unsafe {
        core::arch::asm!("fence iorw,iorw", options(nostack));
        (partner as *mut u32).write_volatile(v);
        core::arch::asm!("fence iorw,iorw", options(nostack));
    };
    let time = || unsafe { (0x0200bff8 as *const u64).read_volatile() };
    let start = time();
    if initiator {
        while read(inbox) != 0xface {
            if time().wrapping_sub(start) > 25_000_000 {
                return 1;
            }
        }
    } else {
        send(0xface);
    }
    for n in 1..=1024 {
        let t = time();
        if initiator {
            send(n);
        }
        while read(inbox) != n {
            if time().wrapping_sub(start) > 50_000_000 {
                return 2;
            }
        }
        if initiator {
            unsafe {
                out.add(n as usize - 1)
                    .write_volatile(time().wrapping_sub(t) as u32);
            }
        } else {
            send(n);
        }
    }
    0
}

fn notifications(x: &mut X280<'_>) -> Result<String> {
    let mut samples = String::from("sender,receiver,iteration,roundtrip_ticks,verification\n");
    for i in 0..4 {
        for j in 0..4 {
            if x.clusters() & (1 << i) == 0 || x.clusters() & (1 << j) == 0 {
                continue;
            }
            x.write_data(i, 0, &[0; 128])?;
            x.write_data(j, 0, &[0; 128])?;
            let (to, back) = if i == j {
                (X280::DATA + 64, X280::DATA)
            } else {
                unsafe {
                    (
                        x.map_window(i, Window::Small(6), Target::Cluster(j), X280::DATA + 64)?,
                        x.map_window(j, Window::Small(6), Target::Cluster(i), X280::DATA)?,
                    )
                }
            };
            let job = ping();
            let b = unsafe { x.submit(4 * j + 1, job, back)? };
            let a = unsafe { x.submit(4 * i, job, to | (1 << 63))? };
            let va = x.wait(a, Duration::from_secs(2))?;
            let vb = x.wait(b, Duration::from_secs(2))?;
            if va != 0 || vb != 0 {
                return Err(Error::other(format!("ping {i} to {j} failed: {va} {vb}")));
            }
            let mut data = [0u8; PAIRS * 4];
            x.read_data(i, 4096, &mut data)?;
            let mut ticks = vec![];
            for (k, &v) in data.as_chunks::<4>().0.iter().enumerate() {
                let dt = u32::from_le_bytes(v);
                ticks.push(dt);
                samples.push_str(&format!("{i},{j},{k},{dt},pass\n"));
            }
            ticks.sort_unstable();
            println!(
                "ping {i}->{j}: median {} ns p99 {} ns",
                20 * ticks[512],
                20 * ticks[1013]
            );
        }
    }
    Ok(samples)
}

#[tt_bare::x280]
fn word(addr: u64) -> u64 {
    unsafe { (addr as *const u64).read_volatile() }
}
#[tt_bare::x280]
fn chase(arg: u64) -> u64 {
    let p = (arg & 0xffffffffffff) as *const u64;
    let lines = 1usize << (arg >> 48);
    let mask = lines - 1;
    let now = || unsafe { (0x0200bff8 as *const u64).read_volatile() };
    let mut index = 0usize;
    let n = lines.max(8192);
    let mut t = 0;
    for pass in 0..2 {
        let start = now();
        for _ in 0..n {
            index = unsafe { p.add(index * 8).read_volatile() } as usize & mask;
        }
        if pass == 1 {
            t = now().wrapping_sub(start);
        }
    }
    core::hint::black_box(index);
    (index as u64) << 32 | t
}
#[tt_bare::x280]
fn stream(arg: u64) -> u64 {
    let base = arg & 0xffffffffffff;
    let bytes = 64u64 << (arg >> 48);
    let clock = 0x0200bff8 as *const u64;
    let repeats = (1048576 / bytes).max(1);
    let mut sum = 0u64;
    let mut ticks = 0u64;
    for _ in 0..2 {
        let start = unsafe { clock.read_volatile() };
        for _ in 0..repeats {
            unsafe {
                core::arch::asm!(
                    "vsetvli {vl},zero,e64,m8,ta,ma","vmv.v.i v8,0",
                    "2:","vle64.v v16,({p})","vadd.vv v8,v8,v16",
                    "addi {p},{p},512","addi {n},{n},-512","bnez {n},2b",
                    "vmv.s.x v4,zero","vredsum.vs v4,v8,v4","vmv.x.s {sum},v4",
                    sum=out(reg)sum,vl=out(reg)_,p=inout(reg)base=>_,n=inout(reg)bytes=>_,
                    out("v4")_,out("v8")_,out("v9")_,out("v10")_,out("v11")_,out("v12")_,out("v13")_,out("v14")_,out("v15")_,out("v16")_,out("v17")_,out("v18")_,out("v19")_,out("v20")_,out("v21")_,out("v22")_,out("v23")_,options(nostack));
            }
        }
        ticks = unsafe { clock.read_volatile() }.wrapping_sub(start);
    }
    unsafe {
        (0x0801ff00 as *mut u64).write_volatile(sum);
    }
    ticks
}
#[tt_bare::x280]
fn flush(base: u64) -> u64 {
    unsafe {
        for i in 0..65536 {
            (0x02010200 as *mut u64).write_volatile(base + 64 * i);
        }
        core::arch::asm!("fence iorw,iorw", options(nostack));
    }
    0
}
fn data(bank: usize) -> Vec<u8> {
    let mut out = vec![0u8; 4194304];
    for (i, line) in out.as_chunks_mut::<64>().0.iter_mut().enumerate() {
        let value = (i * 5 + 1) as u64 | ((bank + 1) as u64) << 32;
        line[..8].copy_from_slice(&value.to_le_bytes());
    }
    out
}
fn reads(x: &mut X280<'_>) -> Result<String> {
    let mut csv = String::from(
        "cluster,bank,region,bytes,prefetch,iteration,chase_ticks,loads,stream_ticks,stream_bytes,verification\n",
    );
    let first = data(0);
    x.write_data(0, 0, &first[..32768])?;
    let mut local = 0;
    for i in 0..4 {
        if x.clusters() & (1 << i) == 0 {
            continue;
        }
        let value = unsafe { x.run(i * 4, word(), LOCAL)? };
        if value as u32 != 1 || !(1..=8).contains(&(value >> 32)) {
            return Err(Error::other(format!("cluster {i} local mapping {value:x}")));
        }
        let bank = (value >> 32) - 1;
        if i == 0 {
            local = bank;
        }
        println!("local GDDR cluster {i} -> bank {bank}");
    }
    let remote_bank = if local == 0 { 1 } else { 0 };
    let remote = unsafe {
        x.map_window(
            0,
            Window::Large(2),
            Target::Gddr(remote_bank as usize),
            OFFSET as u64,
        )?
    };
    let saved = x.prefetch(0)?;
    let mask = x.way_mask(0)?;
    x.set_way_mask(0, 1)?;
    assert_eq!(x.way_mask(0)?, 1);
    x.set_way_mask(0, mask)?;
    for (region, bank, ptr) in [
        ("lim", 0, X280::DATA),
        ("local", local, LOCAL),
        ("remote", remote_bank, remote),
        ("local_cached", local, LOCAL | CACHE),
        ("remote_cached", remote_bank, remote | CACHE),
    ] {
        let cached = ptr & CACHE != 0;
        for (pf, setting) in [
            ("off", X280Prefetch::OFF),
            ("on", X280Prefetch::RECOMMENDED),
        ] {
            if !cached && pf == "on" {
                continue;
            }
            x.set_prefetch(0, setting)?;
            for exp in 6..=16 {
                let lines = 1usize << exp;
                let bytes = lines * 64;
                if region == "lim" && bytes > 32768 {
                    break;
                }
                if !cached && region != "lim" && ![6, 10, 14, 16].contains(&exp) {
                    continue;
                }
                let arg = ptr | ((exp as u64) << 48);
                let n = lines.max(8192);
                let stream_bytes = bytes.max(1048576);
                let expected = lines as u64
                    + 5 * (lines as u64 - 1) * (lines as u64) / 2
                    + ((bank + 1) << 32) * lines as u64;
                for iteration in 0..3 {
                    let ct = unsafe { x.run(0, chase(), arg)? };
                    assert_eq!(ct >> 32, 0);
                    let st = unsafe { x.run(0, stream(), arg)? };
                    let mut sum = [0; 8];
                    x.read_data(0, 0xff00, &mut sum)?;
                    assert_eq!(
                        u64::from_le_bytes(sum),
                        expected,
                        "stream {region} {lines} lines"
                    );
                    csv.push_str(&format!("0,{bank},{region},{bytes},{pf},{iteration},{ct},{n},{st},{stream_bytes},pass\n"));
                    if iteration == 1 && [4096, 32768, 262144, 4194304].contains(&bytes) {
                        println!(
                            "{region} {pf} {bytes} B: {:.2} ns/load {:.2} GB/s",
                            ct as f64 * 20.0 / n as f64,
                            stream_bytes as f64 / st as f64 / 20.0
                        );
                    }
                }
            }
        }
        if cached {
            unsafe { x.run(0, flush(), ptr)? };
        }
    }
    x.set_prefetch(0, saved)?;
    Ok(csv)
}
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let dir = std::env::args()
        .nth(1)
        .ok_or_else(|| Error::other("pass output directory"))?;
    println!("status {:?}", d.x280_status()?);
    for bank in 0..8 {
        unsafe {
            d.write_memory(Memory::Gddr(bank), OFFSET, &data(bank))?;
        }
    }
    let mut x = d.attach_x280()?;
    let write = |name: &str, csv: String| {
        std::fs::write(format!("{dir}/{name}.csv"), csv).map_err(|e| Error::other(e.to_string()))
    };
    write("notifications", notifications(&mut x)?)?;
    write("samples", reads(&mut x)?)?;
    Ok(())
}
