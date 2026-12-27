use tt_bare::{Device, TILES, Tiles};
#[tt_bare::tile]
mod math {
    #[brisc]
    fn reader(tile: u32, input: u32) -> u32 {
        tile + input
    }
    #[trisc2]
    fn vector(tile: u32, input: u32) -> u32 {
        let x = rvv_add!([tile, 1, 2, u32::MAX], [input, 2, 5, 1]);
        if x == [tile + input, 3, 7, 0] { 1 } else { 0 }
    }
    #[trisc1]
    fn add(_tile: u32, input: u32) -> u32 {
        let mut dst = unsafe { tt::Dst::acquire() };
        for i in 0..32 {
            dst.write(0, i, 0x3f800000 + i * 0x10000);
            dst.write(2, i, 0x3f800000);
        }
        dst.publish();
        sfpu!(4, load(0) + load(2));
        sfpu! {
            let a: Sfpu<f32> = dst.load(0);
            let b: Sfpu<f32> = dst.load(2);
            dst.store(6, a + (b + b));
        }
        dst.wait();
        for i in 0..32 {
            if dst.read(6, i) != 0x40400000 + i * 0x8000
                || dst.read(4, i) != 0x40000000 + i * 0x8000
            {
                return 0xff000000 + i;
            }
        }
        input
    }
}
fn main() -> tt_bare::Result<()> {
    let mut dev = Device::open()?;
    let out = math_on(&mut dev, Tiles::ALL, &[42; TILES])?;
    println!("tile 0: {:08x?}", out[0]);
    for (i, row) in out.iter().enumerate() {
        assert_eq!(*row, [42 + i as u32, 0, 0, 42, 1], "tile {i}");
    }
    println!("120 tiles, 7680 SFPU lanes and 480 RVV elements verified");
    Ok(())
}
