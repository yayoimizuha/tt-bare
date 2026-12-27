//! Elementwise FP64 and ordered accumulation in the uncached LIM.
use std::time::Duration;
use tt_bare::{Device, Error, Result, X280, X280Prefetch};

// Each hart owns 16 KiB. The high bits of the argument hold the address,
// and the low twelve bits hold the active count, up to 512.
macro_rules! elementwise {
    ($name:ident $(,$cpu:ident)?)=>{
        #[tt_bare::x280 $(($cpu))?]
        fn $name(arg:u64)->u64 {
            let n=(arg & 4095) as usize;
            let p=(arg & !4095) as *mut f64;
            unsafe {
                let a=core::slice::from_raw_parts(p,n);
                let b=core::slice::from_raw_parts(p.add(512),n);
                let c=core::slice::from_raw_parts_mut(p.add(1024),n);
                let clock=0x0200bff8 as *const u64;
                let t=clock.read_volatile();
                for _ in 0..64 {
                    core::arch::asm!("",options(nostack));
                    for i in 0..n { c[i]=a[i]*0.5+b[i]; }
                }
                core::arch::asm!("fence iorw,iorw",options(nostack));
                clock.read_volatile().wrapping_sub(t)
            }
        }
    }
}
elementwise!(baseline, scalar);
elementwise!(autovec);

#[tt_bare::x280]
fn vector(arg: u64) -> u64 {
    let n = arg & 4095;
    let p = arg & !4095;
    unsafe {
        let clock = 0x0200bff8 as *const u64;
        let t = clock.read_volatile();
        for _ in 0..64 {
            core::arch::asm!(
                "2:",
                "vsetvli {vl},{len},e64,m4,ta,ma",
                "vle64.v v8,({a})","vle64.v v12,({b})",
                "vfmul.vf v8,v8,{half}","vfadd.vv v8,v8,v12",
                "vse64.v v8,({c})",
                "sub {len},{len},{vl}","slli {vl},{vl},3",
                "add {a},{a},{vl}","add {b},{b},{vl}","add {c},{c},{vl}",
                "bnez {len},2b",
                vl=out(reg) _,len=inout(reg)n=>_,half=in(freg)0.5f64,
                a=inout(reg)p=>_,b=inout(reg)(p+4096)=>_,c=inout(reg)(p+8192)=>_,
                out("v8") _,out("v9") _,out("v10") _,out("v11") _,
                out("v12") _,out("v13") _,out("v14") _,out("v15") _,options(nostack));
        }
        core::arch::asm!("fence iorw,iorw", options(nostack));
        clock.read_volatile().wrapping_sub(t)
    }
}

#[tt_bare::x280]
fn ordered(arg: u64) -> u64 {
    let n = arg & 4095;
    let p = arg & !4095;
    let sum: f64;
    unsafe {
        core::arch::asm!(
            "vsetivli zero,1,e64,m1,ta,ma","vmv.s.x v4,zero",
            "2:","vsetvli {vl},{len},e64,m4,ta,ma",
            "vle64.v v8,({a})","vfredosum.vs v4,v8,v4",
            "sub {len},{len},{vl}","slli {vl},{vl},3",
            "add {a},{a},{vl}","bnez {len},2b",
            "vfmv.f.s {ans},v4",
            vl=out(reg) _,len=inout(reg)n=>_,a=inout(reg)p=>_,ans=out(freg)sum,
            out("v4") _,out("v8") _,out("v9") _,out("v10") _,out("v11") _,options(nostack));
    }
    sum.to_bits()
}
#[tt_bare::x280]
fn vector_bytes(_: u64) -> u64 {
    let v: u64;
    unsafe {
        core::arch::asm!("csrr {},vlenb",out(reg)v);
    }
    v
}

fn main() -> Result<()> {
    let mut d = Device::open()?;
    let mut x = d.attach_x280()?;
    let vlen = unsafe { x.run(0, vector_bytes(), 0)? } * 8;
    println!("VLEN={vlen}, clusters={:x}", x.clusters());
    let harts: Vec<_> = x.harts().collect();
    for &h in &harts {
        let original = x.prefetch(h)?;
        x.set_prefetch(h, X280Prefetch::RECOMMENDED)?;
        assert_eq!(x.prefetch(h)?, X280Prefetch::RECOMMENDED);
        x.set_prefetch(h, original)?;
        assert_eq!(x.prefetch(h)?, original);
        if h == 0 {
            println!("prefetch before and after {original:x?}");
        }
    }
    let mut csv = String::from("kernel,hart,n,iteration,repeats,ticks_50mhz,verification\n");
    let ptr = |h: usize, n: usize| X280::DATA + (h % 4 * 16384 + n) as u64;
    let a = |h: usize, i: usize| ((i * 913 + h * 11) % 1021) as f64 / 101.0 - 5.0;
    let b = |h: usize, i: usize| ((i * 13 + h * 913) % 127) as f64 / 23.0;
    for n in [1, 7, 8, 9, 31, 32, 33, 127, 257, 511, 512] {
        for &h in &harts {
            let mut v = Vec::new();
            for f in [a as fn(usize, usize) -> f64, b] {
                for i in 0..512 {
                    v.extend_from_slice(&f(h, i).to_le_bytes());
                }
            }
            x.write_data(h / 4, h % 4 * 16384, &v)?;
            let sum = (0..n).fold(0.0, |acc, i| acc + a(h, i));
            assert_eq!(unsafe { x.run(h, ordered(), ptr(h, n))? }, sum.to_bits());
        }
        for (name, job) in [
            ("scalar", baseline()),
            ("llvm", autovec()),
            ("rvv", vector()),
        ] {
            let mut times = vec![];
            for iter in 0..5 {
                for &h in &harts {
                    x.write_data(h / 4, h % 4 * 16384 + 8192, &[0xa5u8; 4096])?;
                }
                let mut tickets = vec![];
                for &h in &harts {
                    tickets.push(unsafe { x.submit(h, job, ptr(h, n))? });
                }
                for t in tickets {
                    let dt = x.wait(t, Duration::from_secs(2))?;
                    times.push(dt);
                    csv.push_str(&format!("{name},{},{n},{iter},64,{dt},pass\n", t.hart));
                }
                for &h in &harts {
                    let mut result = [0u8; 4096];
                    x.read_data(h / 4, h % 4 * 16384 + 8192, &mut result)?;
                    for (i, word) in result.as_chunks::<8>().0.iter().enumerate() {
                        if i < n {
                            assert_eq!(
                                *word,
                                (a(h, i) * 0.5 + b(h, i)).to_le_bytes(),
                                "{name} hart {h} n={n} index={i}"
                            );
                        } else {
                            assert_eq!(*word, [0xa5; 8]);
                        }
                    }
                }
            }
            if [1, 33, 257, 512].contains(&n) {
                times.sort_unstable();
                println!(
                    "{name} n={n} {:.3} ns/element",
                    times[times.len() / 2] as f64 * 20.0 / 64.0 / n as f64
                );
            }
        }
    }
    if let Some(path) = std::env::args().nth(1) {
        std::fs::write(path, csv).map_err(|e| Error::other(e.to_string()))?;
    }
    println!(
        "ordered sum and elementwise output including tail verified on {} harts",
        harts.len()
    );
    Ok(())
}
