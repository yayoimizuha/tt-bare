// Coefficients of 2^-1074. Each sign has 2176 bits. A maximum finite
// binary64 needs 2098 bits, leaving 78 bits for the term count.
const WORDS: usize = 68;
#[repr(C, align(32))]
pub struct ExactSum {
    positive: [u32; WORDS],
    negative: [u32; WORDS],
}
impl ExactSum {
    pub const ZERO: Self = Self {
        positive: [0; WORDS],
        negative: [0; WORDS],
    };
    #[inline(always)]
    pub fn add_bits(&mut self, v: u64) -> bool {
        let e = (v >> 52) as usize & 2047;
        if e == 2047 {
            return false;
        }
        let m = (v & ((1 << 52) - 1)) | (u64::from(e != 0) << 52);
        let a = if v >> 63 == 0 {
            &mut self.positive
        } else {
            &mut self.negative
        };
        let shift = e.saturating_sub(1);
        let i = shift / 32;
        let b = shift % 32;
        let lo = m << b;
        let top = (((m >> 32) << b) >> 32) as u32;
        let mut carry = false;
        for (j, part) in [lo as u32, (lo >> 32) as u32, top].into_iter().enumerate() {
            (a[i + j], carry) = a[i + j].carrying_add(part, carry);
        }
        let mut j = i + 3;
        while carry {
            (a[j], carry) = a[j].overflowing_add(1);
            j += 1;
        }
        true
    }
    pub fn merge(&mut self, other: &Self) {
        let mut pos = false;
        let mut neg = false;
        for i in 0..WORDS {
            (self.positive[i], pos) = self.positive[i].carrying_add(other.positive[i], pos);
            (self.negative[i], neg) = self.negative[i].carrying_add(other.negative[i], neg);
        }
    }
    /// Subtract once, then round magnitude to nearest with ties to even.
    /// Exact cancellation, including a collection of negative zeros, is +0.
    pub fn finish(&mut self) -> u64 {
        let Some(top) = (0..WORDS)
            .rev()
            .find(|&i| self.positive[i] != self.negative[i])
        else {
            return 0;
        };
        let negative = self.positive[top] < self.negative[top];
        let (a, b) = if negative {
            (&mut self.negative, &self.positive)
        } else {
            (&mut self.positive, &self.negative)
        };
        let mut borrow = false;
        for i in 0..=top {
            (a[i], borrow) = a[i].borrowing_sub(b[i], borrow);
        }
        let mut i = top;
        while a[i] == 0 {
            i -= 1;
        }
        let highest = 32 * i + 31 - a[i].leading_zeros() as usize;
        let sign = (negative as u64) << 63;
        if highest > 2097 {
            return sign | (2047 << 52);
        }
        if highest < 52 {
            return sign | a[0] as u64 | if i == 1 { (a[1] as u64) << 32 } else { 0 };
        }
        let shift = highest - 52;
        let word = shift / 32;
        let bit = shift % 32;
        let low = a[word] as u64 | ((a[word + 1] as u64) << 32);
        let mut mantissa = low >> bit;
        if bit > 11 {
            mantissa |= (a[word + 2] as u64) << (64 - bit);
        }
        // Exclude the implicit leading bit. This also masks high words
        // shared by both signs and cancelled by subtraction.
        let raw = (((highest - 51) as u64) << 52) | (mantissa & ((1 << 52) - 1));
        if shift == 0 {
            return sign | raw;
        }
        let pos = (shift - 1) / 32;
        let mask = 1u32 << ((shift - 1) % 32);
        let round = a[pos] & mask != 0
            && (raw & 1 != 0 || a[pos] & (mask - 1) != 0 || a[..pos].iter().any(|v| *v != 0));
        sign | (raw + u64::from(round))
    }
}
