//! C1. Compare the same MAD loop on all TRISC1s. Each lane and
//! register has an exactly representable initial value and increment.
use tt_bare::{Device, LoopStrategy as Strategy, ReplayPlan, Result, TILES, Tiles};

fn show(
    dev: &mut Device,
    run: impl Fn(&mut Device, Tiles, &[u32; TILES]) -> Result<[[u32; 5]; TILES]>,
    cases: &[(u32, u32, u32, Strategy)],
    tag: &str,
) -> Result<()> {
    let quick = std::env::args().any(|v| v == "--quick");
    let count = if quick { 1 } else { TILES };
    let tiles = Tiles::new(0..count)?;
    for trial in 0..if quick { 1 } else { 6 } {
        for i in 0..cases.len() {
            let j = (i + trial) % cases.len();
            let (body, n, first, requested) = cases[j];
            let plan = ReplayPlan::at(body, n, requested, first).unwrap();
            let out = run(dev, tiles, &[j as u32; TILES])?;
            let mut data: Vec<u32> = out[..count].iter().map(|r| r[3]).collect();
            assert!(
                data.iter().all(|&v| v >= body * n && v < 1000000),
                "{tag} {j} {plan:?} cycles or mismatch {data:x?}"
            );
            data.sort_unstable();
            println!(
                "{tag},{body},{n},{first},{requested:?},{:?},{},{},{},{},{},{},{trial},{count},{},{},{},pass",
                plan.strategy(),
                plan.copies(),
                plan.span().map_or(0, |s| s.words()),
                plan.plays(),
                plan.tail().map_or(0, |s| s.words()),
                plan.issued_words(),
                n * body,
                data[0],
                (data[(count - 1) / 2] + data[count / 2]) / 2,
                data[count - 1]
            );
        }
    }
    Ok(())
}
macro_rules! strategy {
    (auto) => {
        Strategy::Auto
    };
    (unroll) => {
        Strategy::Unroll
    };
    (mop) => {
        Strategy::Mop
    };
    (replay) => {
        Strategy::Replay
    };
}
macro_rules! suite {
    ($name:ident,$run:ident,$bench:ident,$len:tt,$body:tt,$($id:literal=>$kind:ident($n:tt $(,$slot:tt)?)),+ $(,)?)=>{
        #[tt_bare::tile]
        mod $name {
            #[trisc1]
            fn measure(_:u32,case:u32)->u32{
                fn cycles()->u32{
                    let n:u32;
                    unsafe{core::arch::asm!("rdcycle {}",out(reg)n,options(nostack))}
                    n
                }
                fn bits(v:u32)->u32 {
                    let e=31-v.leading_zeros();
                    ((127+e)<<23) | ((v<<(23-e))&0x7fffff)
                }
                let mut dst=unsafe{tt::Dst::acquire()};
                for i in 0..32 {
                    dst.write(0,i,bits(i+1));
                    dst.write(2,i,bits(1));
                    for j in 0..4{
                        dst.write(4+j*2,i,bits(1<<j));
                        dst.write(16+j*2,i,0x7fc00000);
                    }
                }
                dst.publish();
                let (dt,n)=match case{
                    $($id=>{
                        let start=cycles();
                        sfpu_loop!{
                            let x=load(0);let y=load(2);let a=load(4);let b=load(6);let c=load(8);let d=load(10);
                            $kind($n $(,$slot)?)$body;
                            store(16,a);store(18,b);store(20,c);store(22,d);
                        }
                        dst.wait();
                        (cycles().wrapping_sub(start),$n)
                    },)+
                    _=>return 0,
                };
                for j in 0..4{
                    for i in 0..32 {
                        let expected=(1<<j)+(i+1)*n*($len/4+u32::from(j<$len%4));
                        if dst.read(16+j*2,i)!=bits(expected){return 0x80000000|j<<8|i;}
                    }
                }
                dt
            }
        }
        fn $bench(dev:&mut Device)->Result<()>{
            let cases=[$(($len,$n,0 $(+$slot)?,strategy!($kind))),+];
            show(dev,$run,&cases,"sfpu")
        }
    }
}
suite!(word2,word2_on,bench2,2,{
    a=mad(x,y,a);
    b=mad(x,y,b);
},
    0 => unroll(2),
    1 => replay(2),
    2 => mop(2),
    3 => auto(2),
    4 => unroll(5),
    5 => replay(5),
    6 => mop(5),
    7 => auto(5),
    8 => unroll(11),
    9 => replay(11),
    10 => mop(11),
    11 => auto(11),
    12 => unroll(19),
    13 => replay(19),
    14 => mop(19),
    15 => auto(19),
    16 => replay(257),
    17 => mop(257),
    18 => auto(257),
);
suite!(word4,word4_on,bench4,4,{
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
},
    0 => unroll(4),
    1 => replay(4),
    2 => mop(4),
    3 => auto(4),
    4 => unroll(7),
    5 => replay(7),
    6 => mop(7),
    7 => auto(7),
    8 => unroll(16),
    9 => replay(16,8),
    10 => mop(16,8),
    11 => auto(16,8),
    12 => unroll(31),
    13 => replay(31),
    14 => mop(31),
    15 => auto(31),
    16 => unroll(64),
    17 => replay(64),
    18 => mop(64),
    19 => auto(64),
    20 => unroll(127),
    21 => replay(127),
    22 => mop(127),
    23 => auto(127),
    24 => replay(256),
    25 => mop(256),
    26 => auto(256),
    27 => replay(257,23),
    28 => mop(257,23),
    29 => auto(257,23),
    30 => replay(1024),
    31 => mop(1024),
    32 => auto(1024),
    33 => unroll(8),
    34 => replay(8),
    35 => mop(8),
    36 => auto(8),
    37 => unroll(11),
    38 => replay(11),
    39 => mop(11),
    40 => auto(11),
    41 => unroll(47),
    42 => replay(47),
    43 => mop(47),
    44 => auto(47),
    45 => unroll(83),
    46 => replay(83,1),
    47 => mop(83,1),
    48 => auto(83,1),
    49 => replay(179),
    50 => mop(179),
    51 => auto(179),
);
suite!(word8,word8_on,bench8,8,{
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
},
    0 => unroll(11),
    1 => replay(11,2),
    2 => mop(11,2),
    3 => auto(11,2),
    4 => replay(71),
    5 => mop(71),
    6 => auto(71),
    7 => replay(256),
    8 => mop(256),
    9 => auto(256),
    10 => unroll(4),
    11 => replay(4),
    12 => mop(4),
    13 => auto(4),
    14 => unroll(5),
    15 => replay(5),
    16 => mop(5),
    17 => auto(5),
    18 => unroll(36),
    19 => replay(36),
    20 => mop(36),
    21 => auto(36),
);
suite!(word16,word16_on,bench16,16,{
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
},
    0 => unroll(16),
    1 => replay(16),
    2 => mop(16),
    3 => auto(16),
    4 => replay(511),
    5 => mop(511),
    6 => auto(511),
    7 => unroll(3),
    8 => replay(3),
    9 => mop(3),
    10 => auto(3),
    11 => unroll(17),
    12 => replay(17,8),
    13 => mop(17,8),
    14 => auto(17,8),
    15 => replay(311),
    16 => mop(311),
    17 => auto(311),
);
suite!(word32,word32_on,bench32,32,{
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
    a=mad(x,y,a);
    b=mad(x,y,b);
    c=mad(x,y,c);
    d=mad(x,y,d);
},
    0 => unroll(7),
    1 => replay(7),
    2 => mop(7),
    3 => auto(7),
    4 => replay(1024),
    5 => mop(1024),
    6 => auto(1024),
    7 => replay(41),
    8 => mop(41),
    9 => auto(41),
    10 => replay(149),
    11 => mop(149),
    12 => auto(149),
);

// Use the same logical opcode order as the low-level assembly source.
// The loop owns LRegs 0..5, DST and the indicated local REPLAY entries.
#[tt_bare::tile]
mod manual {
    #[trisc1]
    fn raw(_: u32, case: u32) -> u32 {
        fn cycles() -> u32 {
            let n: u32;
            unsafe { core::arch::asm!("rdcycle {}",out(reg)n,options(nostack)) }
            n
        }
        fn bits(v: u32) -> u32 {
            let e = 31 - v.leading_zeros();
            ((127 + e) << 23) | ((v << (23 - e)) & 0x7fffff)
        }
        let mut dst = unsafe { tt::Dst::acquire() };
        for i in 0..32 {
            dst.write(0, i, bits(i + 1));
            dst.write(2, i, bits(1));
            for j in 0..4 {
                dst.write(4 + j * 2, i, bits(1 << j));
                dst.write(16 + j * 2, i, 0x7fc00000);
            }
        }
        dst.publish();
        let t = cycles();
        let n = unsafe {
            core::arch::asm!(
                ".4byte 0xc00f8001",
                ".4byte 0xc04f8009",
                ".4byte 0xc08f8011",
                ".4byte 0xc0cf8019",
                ".4byte 0xc10f8021",
                ".4byte 0xc14f8029",
                options(nostack)
            );
            let n = match case {
                0 => {
                    tensix_repeat!(
                        auto(37, 8),
                        [0x84001220, 0x84001330, 0x84001440, 0x84001550]
                    );
                    37
                }
                1 => {
                    tensix_repeat!(
                        replay(37, 28),
                        [0x84001220, 0x84001330, 0x84001440, 0x84001550]
                    );
                    37
                }
                2 => {
                    tensix_repeat!(
                        mop(37, 28),
                        [0x84001220, 0x84001330, 0x84001440, 0x84001550]
                    );
                    37
                }
                3 => {
                    tensix_repeat!(unroll(37), [0x84001220, 0x84001330, 0x84001440, 0x84001550]);
                    37
                }
                _ => return 0,
            };
            core::arch::asm!(
                ".4byte 0xc8938041",
                ".4byte 0xc8d38049",
                ".4byte 0xc9138051",
                ".4byte 0xc9538059",
                options(nostack)
            );
            n
        };
        dst.wait();
        let dt = cycles().wrapping_sub(t);
        for j in 0..4 {
            for i in 0..32 {
                if dst.read(16 + j * 2, i) != bits((1 << j) + (i + 1) * n) {
                    return 0x80000000 | j << 8 | i;
                }
            }
        }
        dt
    }
}

fn main() -> Result<()> {
    let mut dev = Device::open()?;
    println!(
        "kind,body,iterations,first,requested,strategy,copies,span,plays,prefix,issued_words,mad,trial,tiles,min,median,max,verification"
    );
    bench2(&mut dev)?;
    bench4(&mut dev)?;
    bench8(&mut dev)?;
    bench16(&mut dev)?;
    bench32(&mut dev)?;
    show(
        &mut dev,
        manual_on,
        &[
            (4, 37, 8, Strategy::Auto),
            (4, 37, 28, Strategy::Replay),
            (4, 37, 28, Strategy::Mop),
            (4, 37, 0, Strategy::Unroll),
        ],
        "manual",
    )?;
    Ok(())
}
