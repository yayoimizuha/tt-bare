// One aligned partial per lane, including the first logical index of a tie.
#[repr(C, align(32))]
struct Accumulator {
    bits: u64,
    index: u64,
    valid: u32,
}
impl Accumulator {
    fn key(x: u64) -> u64 {
        if x >> 63 != 0 { !x } else { x ^ (1 << 63) }
    }
    #[inline(always)]
    fn update(&mut self, bits: u64, index: u64, max: bool) {
        let better = if max {
            Self::key(bits) > Self::key(self.bits)
        } else {
            Self::key(bits) < Self::key(self.bits)
        };
        if self.valid == 0 || better || (bits == self.bits && index < self.index) {
            self.valid = 1;
            self.bits = bits;
            self.index = index;
        }
    }
    fn merge(&mut self, other: &Self) {
        if other.valid != 0 {
            self.update(other.bits, other.index, arg(26) & 1 != 0);
        }
    }
    fn finish(&mut self) -> u64 {
        if arg(26) >= 3 {
            (self.index as f64).to_bits()
        } else {
            self.bits
        }
    }
}
fn local(block: &SumBlock, sums: &mut [Accumulator]) -> bool {
    let max = arg(26) & 1 != 0;
    let n = arg(17) as u64;
    for i in 0..block.rows {
        let row = (block.row0 + i) as u64;
        for j in 0..block.cols {
            let bits = block.bits(i, j);
            if bits >> 52 & 2047 == 2047 {
                return false;
            }
            let col = (block.col0 + j) as u64;
            let index = match block.dim {
                0 => row,
                1 => col,
                _ => row * n + col,
            };
            sums[block.slot(i, j)].update(bits, index, max);
        }
    }
    true
}
pub fn extrema(tile: u32, hart: u32, rank: u32) -> u32 {
    run(tile, hart, rank)
}
