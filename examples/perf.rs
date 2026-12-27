//! Compare identical SFPU work with and without tile-local counters.
use tt_bare::{Device, Memory, Result, TILES, Tiles};

macro_rules! workload {
    ($name:ident,$enabled:literal) => {
        #[tt_bare::tile]
        mod $name {
            #[trisc1]
            fn run(_:u32,job:u32)->u32{
                use tt::perf::{Bank,Event};
                fn cycles()->u32{
                    let t:u32;
                    unsafe{core::arch::asm!("rdcycle {}",out(reg)t,options(nostack))}
                    t
                }
                let mut dst=unsafe{tt::Dst::acquire()};
                for lane in 0..32 {for row in 0..6{dst.write(row*2,lane,0x3f800000)}}
                dst.publish();
                let begin=cycles();
                let active=if $enabled {Some(unsafe{Bank::FPU.start()})} else {None};
                let start=cycles();
                for _ in 0..job {
                    sfpu_loop!{
                        let x=load(0);let y=load(2);let a=load(4);let b=load(6);let c=load(8);let d=load(10);
                        auto(1024){a=mad(x,y,a);b=mad(x,y,b);c=mad(x,y,c);d=mad(x,y,d);};
                        store(4,a);store(6,b);store(8,c);store(10,d);
                    }
                }
                dst.wait();
                let inner=cycles().wrapping_sub(start);
                let mut data=[0;6];
                if let Some(a)=active {
                    let frozen=a.stop();
                    let Some((cycles,events))=frozen.read_many([Event::MATRIX,Event::SFPU,Event::MATH]) else {return 2};
                    data[0]=cycles;
                    data[1..4].copy_from_slice(&events);
                    if frozen.read(Event::PACK_BUSY).is_some(){return 4}
                }
                data[4]=inner;
                data[5]=cycles().wrapping_sub(begin);
                for (i,v) in data.into_iter().enumerate(){unsafe{(0x20000 as *mut u32).add(i).write_volatile(v)}}
                let n=1+job*1024;
                let e=31-n.leading_zeros();
                let expected=((127+e)<<23)|((n<<(23-e))&0x7fffff);
                for lane in 0..32 {for row in 2..6{
                    if dst.read(row*2,lane)!=expected{return 5}
                }}
                1
            }
        }
    }
}
workload!(bare, false);
workload!(counted, true);

fn main() -> Result<()> {
    let quick = std::env::args().any(|x| x == "--quick");
    let n = if quick { 1 } else { TILES };
    let tiles = Tiles::new(0..n)?;
    let mut dev = Device::open()?;
    println!("trial,tile,enabled,mad,cycles,matrix,sfpu,math,inner,total");
    for trial in 0..if quick { 1 } else { 9 } {
        for reps in [0, 1, 4, 16] {
            for on in [trial % 2 == 0, trial % 2 != 0] {
                let run = if on { counted_on } else { bare_on };
                let result = run(&mut dev, tiles, &[reps; TILES])?;
                for (i, tile) in result.iter().enumerate().take(n) {
                    assert_eq!(tile[3], 1, "trial {trial} tile {i} reps {reps} on {on}");
                    let mut data = [0; 24];
                    unsafe { dev.read_memory(Memory::L1(i), 0x20000, &mut data)? };
                    let [cycles, matrix, sfpu, math, inner, total] = data
                        .as_chunks::<4>()
                        .0
                        .try_into()
                        .map(|x: [[u8; 4]; 6]| x.map(u32::from_le_bytes))
                        .unwrap();
                    let mad = reps * 4096;
                    println!(
                        "{trial},{i},{on},{mad},{cycles},{matrix},{sfpu},{math},{inner},{total}"
                    );
                    assert!(total >= inner && inner >= mad);
                    if on {
                        assert!(cycles >= sfpu && sfpu >= mad && matrix == 0 && math >= sfpu)
                    } else {
                        assert_eq!([cycles, matrix, sfpu, math], [0; 4])
                    }
                }
            }
        }
    }
    Ok(())
}
