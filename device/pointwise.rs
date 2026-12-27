fn ordered(bits: u64) -> u64 {
    if bits >> 63 != 0 {
        !bits
    } else {
        bits ^ (1 << 63)
    }
}
fn apply(op: u32, a: u64, b: u64) -> u64 {
    let x = f64::from_bits(a);
    let y = f64::from_bits(b);
    match op {
        v if v == Unary::Copy as u32 => a,
        v if v == Unary::Neg as u32 => a ^ (1 << 63),
        v if v == Unary::Abs as u32 => a & !(1 << 63),
        v if v == Unary::Relu as u32 => {
            if a >> 63 != 0 {
                0
            } else {
                a
            }
        }
        v if v == Binary::Add as u32 => (x + y).to_bits(),
        v if v == Binary::Sub as u32 => (x - y).to_bits(),
        v if v == Binary::Mul as u32 => (x * y).to_bits(),
        v if v == Binary::Div as u32 => (x / y).to_bits(),
        v if v == Binary::Min as u32 => {
            if ordered(a) <= ordered(b) {
                a
            } else {
                b
            }
        }
        v if v == Binary::Max as u32 => {
            if ordered(a) >= ordered(b) {
                a
            } else {
                b
            }
        }
        _ => f64::NAN.to_bits(),
    }
}
