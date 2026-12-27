// Reductions over one feature dimension. Valid finite data only.
// op is 0 for softmax, 1 for layer norm, 2 for RMS norm.
#[cfg(target_arch = "riscv64")]
use super::math;
#[derive(Clone, Copy)]
pub(crate) struct Stats {
    min: f64,
    pub(crate) max: f64,
    hi: f64,
    lo: f64,
    scale: f64,
    pivot: f64,
    mean: f64,
    residual: f64,
    pub(crate) inv: f64,
}
impl Stats {
    pub(crate) const EMPTY: Self = Self {
        min: f64::MAX,
        max: -f64::MAX,
        hi: 0.,
        lo: 0.,
        scale: 1.,
        pivot: 0.,
        mean: 0.,
        residual: 0.,
        inv: 0.,
    };
    pub(crate) fn observe(&mut self, x: f64) {
        if x < self.min {
            self.min = x;
        }
        if x > self.max {
            self.max = x;
        }
    }
    pub(crate) fn prepare(&mut self, op: u32, root_eps: f64) {
        if op == 0 {
            return;
        }
        // Make the largest element about 2^96. Leave room both for the
        // squared sum and for tiny values which might survive division.
        let top = self.min.abs().max(self.max.abs()).max(root_eps);
        let exponent = (top.to_bits() >> 52) as i32 - 1023;
        let shift = (96 - exponent).clamp(-1022, 1023);
        self.scale = f64::from_bits(((shift + 1023) as u64) << 52);
        if op == 1 {
            // Nearby data admit exact subtraction from an endpoint.
            let anchor = if self.min > 0. && self.min >= 0.5 * self.max {
                self.min
            } else if self.max < 0. && self.max <= 0.5 * self.min {
                self.max
            } else {
                0.
            };
            self.pivot = anchor * self.scale;
        }
    }
    pub(crate) fn accumulate(&mut self, x: f64) {
        let t = self.hi + x;
        self.lo += if self.hi.abs() >= x.abs() {
            (self.hi - t) + x
        } else {
            (x - t) + self.hi
        };
        self.hi = t;
    }
    pub(crate) fn add_mean(&mut self, x: f64) {
        self.accumulate(x * self.scale - self.pivot);
    }
    pub(crate) fn finish_mean(&mut self, n: f64) {
        self.mean = self.hi / n;
        // A compensated division keeps the fractional part of the mean
        // when a feature is separated from that mean by only one ulp.
        // n is an integer of at most 22 bits.
        let p = self.mean * n;
        let big = self.mean * 134217729.;
        let h = big - (big - self.mean);
        let l = self.mean - h;
        let err = (h * n - p) + l * n;
        self.residual = ((self.hi - p) - err + self.lo) / n;
        self.hi = 0.;
        self.lo = 0.;
    }
    pub(crate) fn numerator(&self, op: u32, x: f64) -> f64 {
        match op {
            0 => math::exp(x - self.max),
            1 => ((x * self.scale - self.pivot) - self.mean) - self.residual,
            _ => x * self.scale,
        }
    }
    pub(crate) fn add_square(&mut self, op: u32, x: f64) -> f64 {
        let y = self.numerator(op, x);
        self.accumulate(if op == 0 { y } else { y * y });
        y
    }
    pub(crate) fn finish(&mut self, op: u32, n: f64, eps: f64) -> bool {
        if op == 0 {
            self.inv = 1. / (self.hi + self.lo);
        } else if self.min == self.max && (op == 1 || self.max == 0.) {
            // Even when epsilon disappears after scaling, a constant
            // feature has a zero numerator and its answer is known.
            self.inv = 0.;
            return eps > 0.;
        } else {
            let variance = (self.hi + self.lo) / n;
            let d = variance + (eps * self.scale) * self.scale;
            if d <= 0. {
                return false;
            }
            self.inv = 1. / math::sqrt(d);
        }
        self.inv.is_finite()
    }
}
