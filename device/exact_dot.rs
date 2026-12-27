// Shared by native tests and RV64 jobs. Finite products have units of
// 2^-2148 and need at most 4196 bits. Each sign fits into 66 words even
// after summing 32768 maximum-magnitude products (4211 bits).
const LIMBS: usize = 66;

pub struct ExactDot {
    bins: [[u64; LIMBS]; 2],
}
impl Default for ExactDot {
    fn default() -> Self {
        Self::ZERO
    }
}
impl ExactDot {
    pub const ZERO: Self = Self {
        bins: [[0; LIMBS]; 2],
    };
    /// Add the exact product of two finite binary64 values. Reject NaN
    /// and infinity before changing either bin.
    #[inline(always)]
    pub fn product(&mut self, x: u64, y: u64) -> bool {
        let e = ((x >> 52) & 2047) as usize;
        let f = ((y >> 52) & 2047) as usize;
        if e == 2047 || f == 2047 {
            return false;
        }
        let m = (x & ((1 << 52) - 1)) | (u64::from(e != 0) << 52);
        let n = (y & ((1 << 52) - 1)) | (u64::from(f != 0) << 52);
        if m == 0 || n == 0 {
            return true;
        }
        let offset = e.saturating_sub(1) + f.saturating_sub(1);
        let word = offset / 64;
        let shift = offset % 64;
        let v = m as u128 * n as u128;
        let (lo, hi) = (v as u64, (v >> 64) as u64);
        let carry = |w: u64| (w >> (63 - shift)) >> 1;
        let a = &mut self.bins[((x ^ y) >> 63) as usize];
        let (v, c) = a[word].overflowing_add(lo << shift);
        a[word] = v;
        let (v, c) = a[word + 1].carrying_add((hi << shift) | carry(lo), c);
        a[word + 1] = v;
        let (v, mut c) = a[word + 2].carrying_add(carry(hi), c);
        a[word + 2] = v;
        let mut j = word + 3;
        while c {
            (a[j], c) = a[j].overflowing_add(1);
            j += 1;
        }
        true
    }
    /// Return the correctly rounded result. A nonzero negative magnitude
    /// can round to -0. An exactly zero sum always becomes +0.
    pub fn finish(mut self) -> u64 {
        self.finish_in_place()
    }
    /// Destructive finish for caller-provided, cache-resident work memory.
    /// Reset the bins before reusing them.
    pub(crate) fn finish_in_place(&mut self) -> u64 {
        let Some(top) = (0..LIMBS)
            .rev()
            .find(|&i| self.bins[0][i] != self.bins[1][i])
        else {
            return 0;
        };
        let [positive, negative] = &mut self.bins;
        let (a, b, sign) = if positive[top] > negative[top] {
            (positive, negative, 0u64)
        } else {
            (negative, positive, 1u64 << 63)
        };
        let mut borrow = false;
        // Also subtract the equal high words so a pair of words straddling
        // the boundary of the result cannot retain cancelled high bits.
        for i in 0..LIMBS {
            (a[i], borrow) = a[i].borrowing_sub(b[i], borrow);
        }
        let mut i = top;
        while a[i] == 0 {
            i -= 1;
        }
        let highest = 64 * i + 63 - a[i].leading_zeros() as usize;
        if highest > 3171 {
            return sign | (2047 << 52);
        }
        // A subnormal has an ulp of 2^-1074. A normal retains 53 bits.
        let shift = highest.max(1126) - 52;
        let w = shift / 64;
        let s = shift % 64;
        let sig = (a[w] >> s) | ((a[w + 1] << (63 - s)) << 1);
        let raw = ((highest.saturating_sub(1126) as u64) << 52) + sig;
        let r = (shift - 1) / 64;
        let mask = 1u64 << ((shift - 1) % 64);
        let round = a[r] & mask != 0
            && (sig & 1 != 0 || a[r] & (mask - 1) != 0 || a[..r].iter().any(|&x| x != 0));
        sign | (raw + u64::from(round))
    }
}

#[cfg(test)]
mod dot_tests {
    use super::*;
    fn dot(values: &[(f64, f64)]) -> u64 {
        let mut d = ExactDot::ZERO;
        for &(x, y) in values {
            assert!(d.product(x.to_bits(), y.to_bits()));
        }
        d.finish()
    }
    #[test]
    fn boundaries() {
        let (min, big, one) = (f64::from_bits(1), f64::MAX, 1. + f64::EPSILON);
        assert_eq!(dot(&[(big, big), (-big, big), (min, min)]), 0);
        assert_eq!(dot(&[(-min, 0.5)]), 1 << 63);
        assert_eq!(dot(&[(min, 0.5), (min, min)]), 1);
        assert_eq!(dot(&[(min, 1.5)]), 2);
        assert_eq!(dot(&[(big, big), (-big, big), (min, 1.)]), 1);
        assert_eq!(dot(&[(big, one)]), f64::INFINITY.to_bits());
        assert_eq!(
            dot(&[(one, 1. - f64::EPSILON), (-1., 1.)]),
            (-2f64.powi(-104)).to_bits()
        );
        assert_eq!(
            dot(&[
                (big, big),
                (-big, big),
                (1., 1.),
                (2f64.powi(-53), 1.),
                (min, min)
            ]),
            one.to_bits()
        );
        let mut d = ExactDot::ZERO;
        for _ in 0..16383 {
            assert!(d.product(big.to_bits(), big.to_bits()));
            assert!(d.product((-big).to_bits(), big.to_bits()));
        }
        assert!(!d.product(f64::NAN.to_bits(), 1));
        assert!(!d.product(1, f64::INFINITY.to_bits()));
        assert_eq!(d.finish(), 0);
    }
    #[test]
    fn random_fma() {
        let mut state = 0x3e12ab04c5e1948du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            f64::from_bits(state)
        };
        for _ in 0..150_000 {
            let (x, y, z) = (next(), next(), next());
            if x.is_finite() && y.is_finite() && z.is_finite() {
                assert_eq!(dot(&[(x, y), (z, 1.)]), x.mul_add(y, z).to_bits());
                assert_eq!(dot(&[(x, y), (-x, y), (z, 1.)]), z.to_bits());
            }
        }
    }
}
