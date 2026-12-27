//! Independent register FMA streams. No unverified operations are counted.
use std::time::{Duration, Instant};
use tt_bare::{Device, Error, Result, X280};
const IT: usize = 8192;
const REPS: usize = 8;
const STREAMS: usize = 3;
macro_rules! kernel {
    ($id:ident,$sew:literal,$lmul:literal,$fill:literal,$one:expr,$rc:ident,$op:literal)=>{
        #[tt_bare::x280]
        fn $id(arg:u64)->u64 {
            let ptr=arg&!0xffff;
            let dst=ptr+((arg>>12)&15)*4096;
            let count=(arg&4095)*16;
            let clock=0x0200bff8 as *const u64;
            let ticks:u64;
            unsafe {
                core::arch::asm!(
                    concat!("vsetvli {vl},zero,e",stringify!($sew),",m",stringify!($lmul),",ta,ma"),
                    $fill,
                    "vmv.v.i v8,0","vmv.v.i v16,0","vmv.v.i v24,0",
                    "fence iorw,iorw","ld {t},0({clock})",
                    "2:",".rept 8",
                    concat!($op," v8,v0,v0"),concat!($op," v16,v0,v0"),concat!($op," v24,v0,v0"),
                    ".endr","addi {n},{n},-1","bnez {n},2b",
                    "fence iorw,iorw","ld {end},0({clock})","sub {t},{end},{t}",
                    concat!("vse",stringify!($sew),".v v8,({p})"),"addi {p},{p},512",
                    concat!("vse",stringify!($sew),".v v16,({p})"),"addi {p},{p},512",
                    concat!("vse",stringify!($sew),".v v24,({p})"),
                    p=inout(reg) dst=>_,vl=out(reg)_,n=inout(reg) count=>_,clock=in(reg)clock,
                    t=out(reg)ticks,end=out(reg)_,one=in($rc)$one,
                    out("v0") _,out("v1") _,out("v2") _,out("v3") _,out("v4") _,out("v5") _,out("v6") _,out("v7") _,out("v8") _,out("v9") _,out("v10") _,out("v11") _,out("v12") _,out("v13") _,out("v14") _,out("v15") _,out("v16") _,out("v17") _,out("v18") _,out("v19") _,out("v20") _,out("v21") _,out("v22") _,out("v23") _,out("v24") _,out("v25") _,out("v26") _,out("v27") _,out("v28") _,out("v29") _,out("v30") _,out("v31") _,
                    options(nostack));
            }
            ticks
        }
    }
}
kernel!(d1, 64, 1, "vfmv.v.f v0,{one}", 1.0f64, freg, "vfmacc.vv");
kernel!(f1, 32, 1, "vfmv.v.f v0,{one}", 1.0f32, freg, "vfmacc.vv");
kernel!(i1, 32, 1, "vmv.v.x v0,{one}", 1usize, reg, "vmacc.vv");
kernel!(d2, 64, 2, "vfmv.v.f v0,{one}", 1.0f64, freg, "vfmacc.vv");
kernel!(f2, 32, 2, "vfmv.v.f v0,{one}", 1.0f32, freg, "vfmacc.vv");
kernel!(i2, 32, 2, "vmv.v.x v0,{one}", 1usize, reg, "vmacc.vv");
kernel!(d4, 64, 4, "vfmv.v.f v0,{one}", 1.0f64, freg, "vfmacc.vv");
kernel!(f4, 32, 4, "vfmv.v.f v0,{one}", 1.0f32, freg, "vfmacc.vv");
kernel!(i4, 32, 4, "vmv.v.x v0,{one}", 1usize, reg, "vmacc.vv");
kernel!(d8, 64, 8, "vfmv.v.f v0,{one}", 1.0f64, freg, "vfmacc.vv");
kernel!(f8, 32, 8, "vfmv.v.f v0,{one}", 1.0f32, freg, "vfmacc.vv");
kernel!(i8, 32, 8, "vmv.v.x v0,{one}", 1usize, reg, "vmacc.vv");
fn main() -> Result<()> {
    let mut d = Device::open()?;
    let mut x = d.attach_x280()?;
    let harts: Vec<_> = x.harts().collect();
    let mut csv = String::from(
        "dtype,lmul,harts,iteration,ops,host_ns,min_ticks,max_ticks,host_gops,verification\n",
    );
    println!(
        "{} harts, WFI mask {:#x}, {:?}",
        harts.len(),
        x.wfi_clusters(),
        x.telemetry()?
    );
    for (kind, lmul, job) in [
        ("f64", 1, d1()),
        ("f32", 1, f1()),
        ("i32", 1, i1()),
        ("f64", 2, d2()),
        ("f32", 2, f2()),
        ("i32", 2, i2()),
        ("f64", 4, d4()),
        ("f32", 4, f4()),
        ("i32", 4, i4()),
        ("f64", 8, d8()),
        ("f32", 8, f8()),
        ("i32", 8, i8()),
    ] {
        let size = if kind == "f64" { 8 } else { 4 };
        let vl = 64 * lmul / size;
        for i in 0..4 {
            if x.clusters() & (1 << i) != 0 {
                x.load(i, job)?;
            }
        }
        for nh in [1, 4, 8, 16] {
            if nh > harts.len() {
                continue;
            }
            let mut samples = Vec::new();
            let mut rates = Vec::new();
            for iter in 0..6 {
                for &h in &harts[..nh] {
                    x.write_data(h / 4, h % 4 * 4096, &[0xa5; 1536])?;
                }
                let mut tickets = Vec::with_capacity(nh);
                let mut durations = Vec::with_capacity(nh);
                let t0 = Instant::now();
                for &h in &harts[..nh] {
                    let arg = X280::DATA + (h % 4 * 4096 + IT / 16) as u64;
                    tickets.push(unsafe { x.submit(h, job, arg)? });
                }
                for ticket in tickets {
                    durations.push(x.wait(ticket, Duration::from_secs(2))?);
                }
                let ns = t0.elapsed().as_nanos();
                durations.sort_unstable();
                let ops = 2 * STREAMS * vl * REPS * IT * nh;
                let gops = ops as f64 / ns as f64;
                let min = durations[0];
                let max = durations[nh - 1];
                if iter != 0 {
                    rates.push(ops as f64 / nh as f64 / (20 * max) as f64);
                    samples.push(gops);
                }
                let val = IT * REPS;
                for &h in &harts[..nh] {
                    let mut buf = [0u8; 1536];
                    x.read_data(h / 4, h % 4 * 4096, &mut buf)?;
                    for s in buf.as_chunks::<512>().0 {
                        for lane in s[..size * vl].chunks_exact(size) {
                            match kind {
                                "f64" => assert_eq!(lane, (val as f64).to_le_bytes()),
                                "f32" => assert_eq!(lane, (val as f32).to_le_bytes()),
                                _ => assert_eq!(lane, (val as u32).to_le_bytes()),
                            }
                        }
                        assert!(s[size * vl..].iter().all(|b| *b == 0xa5));
                    }
                }
                csv.push_str(&format!(
                    "{kind},{lmul},{nh},{iter},{ops},{ns},{min},{max},{gops:.6},pass\n"
                ));
            }
            rates.sort_by(f64::total_cmp);
            samples.sort_by(f64::total_cmp);
            if nh == 1 || nh == 16 {
                println!(
                    "{kind} m{lmul} harts={nh} host={:.2} Gop/s, slowest hart={:.2} Gop/s",
                    samples[2], rates[2]
                );
            }
        }
    }
    if let Some(path) = std::env::args().nth(1) {
        std::fs::write(path, csv).map_err(|e| Error::other(e.to_string()))?;
    }
    Ok(())
}
