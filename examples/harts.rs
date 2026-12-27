// Each hart sees its tile ID, hart ID, and the host input for its tile.
use tt_bare::{Device, TILES};

#[tt_bare::kernel]
fn rotate(tile: u32, hart: u32, value: u32) -> u32 {
    (value ^ tile).rotate_left(hart)
}

#[tt_bare::kernel(module = "examples/support/hart_ops.rs")]
pub fn invert(_tile: u32, _hart: u32, value: u32) -> u32 {
    hart_ops::invert(value)
}

fn main() -> tt_bare::Result<()> {
    let mut device = Device::open()?;
    let input = core::array::from_fn(|tile| (tile as u32).wrapping_mul(0x1234567));
    let rotated = rotate(&mut device, &input)?;
    let inverted = invert(&mut device, &input)?;
    for i in 0..TILES {
        assert_eq!(
            rotated[i],
            core::array::from_fn(|h| (input[i] ^ i as u32).rotate_left(h as u32))
        );
        assert_eq!(inverted[i], [!input[i]; 5]);
    }
    println!("Two kernels, {} checked results", TILES * 10);
    Ok(())
}
