// Shared scalar and block format definitions. Conversions here operate
// on integer bit patterns, so f64 -> f16 never rounds through an f32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum DType {
    F64,
    F32,
    Bf16,
    F16,
    F8E4M3Fn,
    Bfp8,
    Bfp4,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BfpRounding {
    /// Quantize the original value with round to nearest, ties to even.
    NearestEven,
    /// Quantize to BF16 first, round to BFP8 as a hardware packer
    /// does, then truncate the magnitude when BFP4 is requested.
    Packer,
}

impl DType {
    pub const ALL: [Self; 13] = [
        Self::F64,
        Self::F32,
        Self::Bf16,
        Self::F16,
        Self::F8E4M3Fn,
        Self::Bfp8,
        Self::Bfp4,
        Self::I8,
        Self::U8,
        Self::I16,
        Self::U16,
        Self::I32,
        Self::U32,
    ];
    pub const fn bits(self) -> u32 {
        match self {
            Self::F64 => 64,
            Self::F32 | Self::I32 | Self::U32 => 32,
            Self::F16 | Self::Bf16 | Self::I16 | Self::U16 => 16,
            Self::F8E4M3Fn | Self::Bfp8 | Self::I8 | Self::U8 => 8,
            Self::Bfp4 => 4,
        }
    }
    pub const fn block_float(self) -> bool {
        matches!(self, Self::Bfp4 | Self::Bfp8)
    }
    pub const fn header_bytes(self) -> u32 {
        if self.block_float() { 64 } else { 0 }
    }
    /// There are 1024 values in each physical page, including tail padding.
    pub const fn page_bytes(self) -> u32 {
        self.bits() * 128 + self.header_bytes()
    }
    pub const fn integer(self) -> bool {
        matches!(
            self,
            Self::I8 | Self::I16 | Self::I32 | Self::U8 | Self::U16 | Self::U32
        )
    }
    fn signed(self) -> bool {
        matches!(self, Self::I8 | Self::I16 | Self::I32)
    }
    /// Encode a finite scalar. Narrowing floats use nearest-even and finite
    /// saturation. Integers truncate toward zero and saturate at both ends.
    /// Sign-magnitude matrix instructions have their own explicit encoding.
    pub fn encode(self, x: f64) -> Option<u64> {
        if !x.is_finite() || self.block_float() {
            return None;
        }
        Some(self.encode_finite(x.to_bits()))
    }
    pub(crate) fn encode_finite(self, bits: u64) -> u64 {
        match self {
            Self::F64 => bits,
            Self::F32 => narrow(bits, 8, 23, false),
            Self::Bf16 => narrow(bits, 8, 7, false),
            Self::F16 => narrow(bits, 5, 10, false),
            Self::F8E4M3Fn => narrow(bits, 4, 3, true),
            Self::Bfp8 | Self::Bfp4 => unreachable!(),
            _ => {
                let width = self.bits();
                let limit = 1u64 << (width - u32::from(self.signed()));
                let e = ((bits >> 52) & 2047) as i32 - 1023;
                if e < 0 {
                    return 0;
                }
                let int = if e >= 32 {
                    1u64 << 32
                } else {
                    significand(bits) >> (52 - e)
                };
                if bits >> 63 == 0 {
                    int.min(limit - 1)
                } else if self.signed() {
                    0u64.wrapping_sub(int.min(limit)) & ((1u64 << width) - 1)
                } else {
                    0
                }
            }
        }
    }
    /// Decode a scalar of this exact width. Reserved encodings and
    /// nonfinite representations are rejected.
    pub fn decode(self, bits: u64) -> Option<f64> {
        if self.block_float() || (self.bits() < 64 && bits >> self.bits() != 0) {
            return None;
        }
        let value = match self {
            Self::F64 => bits,
            Self::F32 => widen(bits, 8, 23, false)?,
            Self::Bf16 => widen(bits, 8, 7, false)?,
            Self::F16 => widen(bits, 5, 10, false)?,
            Self::F8E4M3Fn => widen(bits, 4, 3, true)?,
            _ => {
                let sign = self.signed() && bits >> (self.bits() - 1) != 0;
                let mag = if sign {
                    (1u64 << self.bits()) - bits
                } else {
                    bits
                };
                scaled_integer(sign, mag, 0)
            }
        };
        let x = f64::from_bits(value);
        x.is_finite().then_some(x)
    }
}

fn significand(bits: u64) -> u64 {
    (1u64 << 52) | (bits & ((1u64 << 52) - 1))
}
fn even(m: u64, shift: u32) -> u64 {
    if shift >= 64 {
        return 0;
    }
    if shift == 0 {
        return m;
    }
    let n = m >> shift;
    let half = 1u64 << (shift - 1);
    n + u64::from(m & half != 0 && (n & 1 != 0 || m & (half - 1) != 0))
}
fn narrow(bits: u64, eb: u32, mb: u32, finite_only: bool) -> u64 {
    let sign = (bits >> 63) << (eb + mb);
    let field = ((bits >> 52) & 2047) as i32;
    if field == 0 {
        return sign;
    }
    let exp = field - 1023 + ((1i32 << (eb - 1)) - 1);
    let cap = if finite_only {
        126
    } else {
        ((1u64 << eb) - 1) * (1u64 << mb) - 1
    };
    let encoded = if exp <= 0 {
        even(significand(bits), 52 - mb + (1 - exp) as u32)
    } else {
        (((exp - 1) as u64) << mb) + even(significand(bits), 52 - mb)
    };
    sign | encoded.min(cap)
}
fn scaled_integer(negative: bool, mag: u64, scale: i32) -> u64 {
    let sign = u64::from(negative) << 63;
    if mag == 0 {
        return sign;
    }
    let bit = 63 - mag.leading_zeros();
    let exponent = bit as i32 + scale + 1023;
    sign | ((exponent as u64) << 52) | ((mag ^ (1u64 << bit)) << (52 - bit))
}
fn widen(bits: u64, eb: u32, mb: u32, finite_only: bool) -> Option<u64> {
    let sign = bits >> (eb + mb);
    let mask = (1u64 << eb) - 1;
    let exp = (bits >> mb) & mask;
    let frac = bits & ((1u64 << mb) - 1);
    if exp == mask && (!finite_only || frac == ((1u64 << mb) - 1)) {
        return None;
    }
    let bias = (1i32 << (eb - 1)) - 1;
    if exp == 0 {
        Some(scaled_integer(sign != 0, frac, 1 - bias - mb as i32))
    } else {
        Some((sign << 63) | (((exp as i32 - bias + 1023) as u64) << 52) | (frac << (52 - mb)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block16 {
    pub exponent: u8,
    /// Sign and magnitude. In BFP4 only the low nibble is used.
    pub values: [u8; 16],
}
impl DType {
    pub fn encode_block(self, values: [f64; 16], rounding: BfpRounding) -> Option<Block16> {
        if !self.block_float() || !values.iter().all(|v| v.is_finite()) {
            return None;
        }
        let bits = values.map(f64::to_bits);
        Some(self.encode_block_bits(&bits, rounding))
    }
    pub(crate) fn encode_block_bits(self, bits: &[u64; 16], rounding: BfpRounding) -> Block16 {
        let mut out = Block16 {
            exponent: 0,
            values: [0; 16],
        };
        if rounding == BfpRounding::Packer {
            let bf = bits.map(|x| narrow(x, 8, 7, false) as u16);
            for value in bf {
                out.exponent = out.exponent.max((value >> 7) as u8);
            }
            for (v, b) in out.values.iter_mut().zip(bf) {
                let e = (b >> 7) as u8;
                let d = out.exponent - e;
                let m = (b & 127) | (u16::from(e != 0) << 7);
                let mut mag = if d >= 8 {
                    0
                } else {
                    ((m + (1 << d)) >> (d + 1)).min(127) as u8
                };
                if self == Self::Bfp4 {
                    mag >>= 4;
                }
                if mag != 0 {
                    *v = mag | (((b >> 15) as u8) << (self.bits() - 1));
                }
            }
            return out;
        }
        for &x in bits {
            let e = ((x >> 52) & 2047) as i32 - 1023 + 127;
            out.exponent = out.exponent.max(e.clamp(0, 254) as u8);
        }
        let width = self.bits() - 1;
        for (v, &x) in out.values.iter_mut().zip(bits) {
            let e = ((x >> 52) & 2047) as i32 - 1023;
            let shift = 52 + out.exponent as i32 - 127 - e - (width - 1) as i32;
            let cap = (1u64 << width) - 1;
            let mag = if shift < 0 {
                cap
            } else {
                even(significand(x), shift as u32).min(cap)
            };
            if mag != 0 {
                *v = (mag as u8) | (((x >> 63) as u8) << width);
            }
        }
        out
    }
    pub fn decode_block_value(self, exponent: u8, value: u8) -> Option<f64> {
        if !self.block_float() || exponent == 255 || (value as u32) >> self.bits() != 0 {
            return None;
        }
        let sign = 1u8 << (self.bits() - 1);
        if value == sign {
            return None;
        }
        Some(f64::from_bits(scaled_integer(
            value & sign != 0,
            (value & (sign - 1)) as u64,
            exponent as i32 - 127 - (self.bits() as i32 - 2),
        )))
    }
}
