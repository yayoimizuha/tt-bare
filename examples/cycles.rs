// B01/B02 and M01. One translated tile, all five harts; inactive harts
// return immediately. Counts include two rdcycle boundaries and loop control.
use tt_bare::{Device, TILES, Tiles};
#[tt_bare::kernel]
fn cycles(_tile: u32, hart: u32, case: u32) -> u32 {
    use core::arch::asm;
    if case >> 8 & (1 << hart) == 0 {
        return 0;
    }
    let op = case & 255;
    let start: u32;
    let end: u32;
    let addr = 0x20000 + hart * 0x20000;
    let stride = if op == 9 { 128 } else { 4 };
    if op >= 7 {
        for i in 0..64 {
            unsafe {
                ((addr + i * stride) as *mut u32).write_volatile(addr + ((i + 1) % 64) * stride);
            }
        }
        unsafe {
            asm!("fence rw,rw");
        }
    }
    macro_rules! measure {
        ($($body:literal),*)=>{unsafe{
            asm!(
                "li t0, 256","li t1, 3","li t2, 5","li t3, 7","li t4, 11","li t5, 13",
                "mv t6, {addr}","rdcycle {start}","2:",".rept 16",
                $($body,)*
                ".endr","addi t0,t0,-1","bnez t0,2b","rdcycle {end}",
                addr=in(reg) addr,start=out(reg) start,end=out(reg) end,
                out("t0") _,out("t1") _,out("t2") _,out("t3") _,out("t4") _,out("t5") _,out("t6") _,
                options(nostack)
            );
        }};
    }
    match op {
        0 => measure!(),
        1 => measure!(
            "add t1,t1,t5",
            "add t1,t1,t5",
            "add t1,t1,t5",
            "add t1,t1,t5"
        ),
        2 => measure!(
            "add t1,t1,t5",
            "add t2,t2,t5",
            "add t3,t3,t5",
            "add t4,t4,t5"
        ),
        3 => measure!(
            "mul t1,t1,t5",
            "mul t1,t1,t5",
            "mul t1,t1,t5",
            "mul t1,t1,t5"
        ),
        4 => measure!(
            "mul t1,t1,t5",
            "mul t2,t2,t5",
            "mul t3,t3,t5",
            "mul t4,t4,t5"
        ),
        5 => measure!(
            "sll t1,t1,t5",
            "sll t1,t1,t5",
            "sll t1,t1,t5",
            "sll t1,t1,t5"
        ),
        6 => measure!(
            "divu t1,t6,t5",
            "divu t2,t6,t5",
            "divu t3,t6,t5",
            "divu t4,t6,t5"
        ),
        7 => measure!("lw t1,0(t6)", "lw t2,4(t6)", "lw t3,8(t6)", "lw t4,12(t6)"),
        _ => measure!("lw t6,0(t6)", "lw t6,0(t6)", "lw t6,0(t6)", "lw t6,0(t6)"),
    }
    end.wrapping_sub(start)
}

macro_rules! rotate_test {
    ($name:ident,$($attr:tt)*)=>{
        #[tt_bare::kernel($($attr)*)]
        fn $name(_tile:u32,hart:u32,seed:u32)->u32{
            use core::arch::asm;
            let (start,end):(u32,u32);
            let seed=core::hint::black_box(seed); let mut x=seed & 255;
            unsafe{asm!("rdcycle {}",out(reg) start);}
            for i in 0u32..16384 {
                x=(x^i).rotate_left(hart+seed);
            }
            unsafe{asm!("rdcycle {end}","# {x}",end=out(reg) end,x=in(reg)x);}
            if seed>255{x}else{end.wrapping_sub(start)}
        }
    }
}
rotate_test!(baseline,);
rotate_test!(extended, zba_zbb);
fn main() -> tt_bare::Result<()> {
    let mut d = Device::open()?;
    let tile = Tiles::new([0])?;
    let expected = core::array::from_fn(|h| {
        (0..16384u32).fold(7u32, |x, i| (x ^ i).rotate_left(h as u32 + 7))
    });
    assert_eq!(baseline_on(&mut d, tile, &[263; TILES])?[0], expected);
    assert_eq!(extended_on(&mut d, tile, &[263; TILES])?[0], expected);
    println!("kind,mask,hart,sample,iterations,cycles");
    for (op, name) in [
        "empty",
        "add_dep",
        "add_ind",
        "mul_dep",
        "mul_ind",
        "shift_dep",
        "div_ind",
        "load_ind",
        "load_dep4",
        "load_dep128",
        "rotate_base",
        "rotate_zbb",
    ]
    .iter()
    .enumerate()
    {
        for mask in [1u32, 2, 4, 8, 16, 31] {
            if !(7..10).contains(&op) && mask != 31 {
                continue;
            }
            for j in 0..21 {
                let out = match op {
                    10 => baseline_on(&mut d, tile, &[7; TILES])?,
                    11 => extended_on(&mut d, tile, &[7; TILES])?,
                    _ => cycles_on(&mut d, tile, &[(mask << 8) | op as u32; TILES])?,
                };
                for (h, val) in out[0].iter().enumerate() {
                    if mask & (1 << h) != 0 {
                        assert!(*val > 0);
                        println!("{name},{mask},{h},{j},16384,{val}");
                    }
                }
            }
        }
    }
    Ok(())
}
