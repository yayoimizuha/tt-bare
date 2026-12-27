// Software binary64 for the RV32IM workers. Inputs are finite. Domain
// errors and overflows propagate as nonfinite results to the caller.
// No hardware denormal mode, FMA contraction or external libm required.

const FRACTION: u64 = (1 << 52) - 1;
// ln(2) split so that k * HIGH is exact for all binary64 exponents.
pub(crate) const HIGH: f64 = f64::from_bits(0x3fe62e42fee00000);
pub(crate) const LOW: f64 = 1.9082149292705877e-10;

pub(crate) const LOG_POLY: [f64; 12] = [
    1. / 25.,
    1. / 23.,
    1. / 21.,
    1. / 19.,
    1. / 17.,
    1. / 15.,
    1. / 13.,
    1. / 11.,
    1. / 9.,
    1. / 7.,
    1. / 5.,
    1. / 3.,
];
pub(crate) const EXP_POLY: [f64; 16] = [
    1. / 1307674368000.,
    1. / 87178291200.,
    1. / 6227020800.,
    1. / 479001600.,
    1. / 39916800.,
    1. / 3628800.,
    1. / 362880.,
    1. / 40320.,
    1. / 5040.,
    1. / 720.,
    1. / 120.,
    1. / 24.,
    1. / 6.,
    0.5,
    1.,
    1.,
];

// x = m * 2^(e-52), 2^52 <= m < 2^53. Positive and nonzero.
fn normalized(x: f64) -> (u64, i32) {
    let u = x.to_bits();
    let m = u & FRACTION;
    let e = (u >> 52) as i32;
    if e == 0 {
        let n = m.leading_zeros() - 11;
        (m << n, -1022 - n as i32)
    } else {
        ((1 << 52) | m, e - 1023)
    }
}

pub fn sqrt(x: f64) -> f64 {
    if x == 0. {
        return x;
    }
    if x < 0. {
        return f64::NAN;
    }
    let (m, e) = normalized(x);
    // Integer square root of m * 2^(52 + parity), two bits per step.
    let mut stream = m << (10 + (e & 1));
    let mut rem = 0u64;
    let mut root = 0u64;
    for _ in 0..53 {
        rem = (rem << 2) | (stream >> 62);
        stream <<= 2;
        let trial = (root << 2) + 1;
        root <<= 1;
        if rem >= trial {
            rem -= trial;
            root += 1;
        }
    }
    // rem is integral and the half-way square ends in .25.
    root += u64::from(rem > root);
    f64::from_bits(((((e >> 1) + 1022) as u64) << 52) + root)
}

pub fn log(x: f64) -> f64 {
    if x <= 0. {
        return f64::NAN;
    }
    let (m, mut e) = normalized(x);
    let mut y = f64::from_bits((1023 << 52) | (m & FRACTION));
    if y > core::f64::consts::SQRT_2 {
        y *= 0.5;
        e += 1;
    }
    // z is at most 0.171573 in magnitude. 2 atanh(z) = log(y).
    let t = y - 1.;
    let d = 2. + t;
    let z = t / d;
    let zz = z * z;
    let mut p = LOG_POLY[0];
    for &c in &LOG_POLY[1..] {
        p = c + zz * p;
    }
    let head = 2. * z;
    // Recover the exact rounding error of the denominator.
    let tail = head * (zz * p + ((d - 2.) - t) / d);
    let e = e as f64;
    e * HIGH + (head + (e * LOW + tail))
}

fn power(k: i32) -> f64 {
    f64::from_bits(((1023 + k) as u64) << 52)
}

fn exp_scaled(x: f64, residual: f64, factor: f64) -> f64 {
    if x < -746. {
        return 0.;
    }
    if x > 710. {
        return f64::INFINITY;
    }
    let k = (x * core::f64::consts::LOG2_E + if x < 0. { -0.5 } else { 0.5 }) as i32;
    let r = (x - k as f64 * HIGH) + (residual - k as f64 * LOW);
    // exp(r), |r| <= log(2)/2. Tail beyond degree 15 < 2.3e-21.
    let mut p = EXP_POLY[0];
    for &c in &EXP_POLY[1..] {
        p = c + r * p;
    }
    let value = factor * p;
    if k < -1022 {
        (value * power(k + 128)) * power(-128)
    } else if k > 1023 {
        (value * power(k - 1)) * 2.
    } else {
        value * power(k)
    }
}

pub fn exp(x: f64) -> f64 {
    exp_scaled(x, 0., 1.)
}

// Mills ratio R(t) = integral from t to infinity of exp((t²-u²)/2) du.
// R(k) rounded to Q122 at k=1..8. Reproduce by evaluating the fraction
// 1/(k+1/(k+2/(k+...))) backwards from depth 8500 at 90 decimal digits.
// R'(x)=x R(x)-1 gives the Taylor coefficients of R(k-d) recursively.
// We evaluate them for 0<=d<=1, so all terms have the same sign.
pub(crate) const fn mills_coefficients() -> [[f64; 32]; 8] {
    const ANCHORS: [u128; 8] = [
        0x29f6a753d614387ce89ffc7e96d7dbc,
        0x1af7b6a4d54e8cdc4f2e6b46f52c227,
        0x137e684ee8e185159d67caa83d55061,
        0xf2550094896ef1538abcb9214a7969,
        0xc56f7ce09fc4e9b16c08b7f31f1878,
        0xa646545c9cb243dcd39eab84d17760,
        0x8f777897dac32b7f19805d9ab046de,
        0x7e164e2d23ef5fa0c2107eef60f594,
    ];
    let mut out = [[0.; 32]; 8];
    let scale = 1u128 << 122;
    let mut i = 0;
    while i < 8 {
        let k = (i + 1) as u128;
        let mut a = ANCHORS[i];
        let mut b = scale - k * a;
        let mut j = 0;
        while j < 32 {
            out[i][j] = a as f64 / scale as f64;
            let c = (a - k * b) / (j as u128 + 2);
            a = b;
            b = c;
            j += 1;
        }
        i += 1;
    }
    out
}
static MILLS: [[f64; 32]; 8] = mills_coefficients();

fn mills(z: f64) -> f64 {
    if z < 8. {
        let i = z as usize;
        let d = (i + 1) as f64 - z;
        let row = &MILLS[i];
        let mut p = row[31];
        for j in (0..31).rev() {
            p = row[j] + d * p;
        }
        p
    } else {
        let mut t = 0.;
        for j in (1..=18).rev() {
            t = j as f64 / (z + t);
        }
        1. / (z + t)
    }
}

// Gaussian GELU x*Phi(x), including the small negative tail.
pub fn gelu(x: f64) -> f64 {
    if x >= 9. {
        return x;
    }
    if x <= -39. {
        return -0.;
    }
    let z = x.abs();
    // For tiny inputs x*Phi(x) = x/2 + a strictly positive correction.
    // If x/2 is halfway between subnormals, choose the upper neighbour.
    if z < f64::from_bits(2 << 52) {
        let u = z.to_bits();
        return f64::from_bits((x.to_bits() & (1 << 63)) | ((u + u64::from(x > 0.)) >> 1));
    }
    if z < 1e-17 {
        return x * 0.5;
    }
    let square = z * z;
    // Dekker split avoids amplifying the error of z² in exp(-z²/2).
    let c = 134217729. * z;
    let hi = c - (c - z);
    let lo = z - hi;
    let error = (((hi * hi - square) + 2. * (hi * lo)) + lo * lo) * -0.5;
    let tail = exp_scaled(-0.5 * square, error, (z * mills(z)) * 0.3989422804014327);
    if x < 0. { -tail } else { x - tail }
}
