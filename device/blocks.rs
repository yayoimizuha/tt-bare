// Each logical block is 128 by 128 binary64 values. Right operands
// transpose the contents and use a different bank permutation.
pub fn location(layout: u32, m: u32, n: u32, r: u32, c: u32) -> (u32, u32) {
    match layout {
        0 => (c % 8, r * n.div_ceil(1024) + c / 8),
        1 => {
            let slot = c / 12 * 12 + c % 6 * 2 + r % 2;
            (
                c % 12 / 6 * 4 + [1, 1, 3, 3, 2, 2, 0, 0][(r % 8) as usize],
                slot * m.div_ceil(1024) + r / 8,
            )
        }
        2 => {
            let index = r % 10 * 12 + c % 12;
            let wave = r / 10 * n.div_ceil(1536) + c / 12;
            (index % 8, wave * 15 + index / 8)
        }
        4 => ((r + c) % 8, (r + c) / 8),
        _ => {
            let block = r * n.div_ceil(128) + c;
            (block % 8, block / 8)
        }
    }
}
