//! Instruction family checks for linked device applications. This is a
//! compiler diagnostic, not a sandbox for privileged code or MMIO.
use std::io;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Integer,
    Branch,
    Load,
    Store,
    Atomic,
    System,
    Float,
    Vector,
    Tensix,
}
use Class::*;
#[derive(Debug, Clone, Copy)]
pub struct Insn {
    // Compressed instructions are expanded for register and CFG analysis.
    pub word: u32,
    pub len: usize,
    pub class: Class,
}
pub fn signed(n: u32, bits: u32) -> i64 {
    ((n << (32 - bits)) as i32 >> (32 - bits)) as i64
}
pub fn branch_offset(w: u32) -> i64 {
    signed(
        ((w >> 31) << 12) | ((w & 128) << 4) | ((w >> 20) & 0x7e0) | ((w >> 7) & 30),
        13,
    )
}
pub fn jump_offset(w: u32) -> i64 {
    signed(
        ((w >> 31) << 20) | (w & 0xff000) | ((w >> 9) & 0x800) | ((w >> 20) & 0x7fe),
        21,
    )
}
// Translate RV64C to the corresponding uncompressed encoding. All paths
// use the original instruction length for links and fall-through.
fn compressed(h: u32) -> Option<u32> {
    let bit = |i: u32| (h >> i) & 1;
    let d = h >> 7 & 31;
    let b = h >> 2 & 31;
    let x = 8 + (h >> 7 & 7);
    let y = 8 + (h >> 2 & 7);
    let small = signed((bit(12) << 5) | b, 6) as u32;
    let op = |code: u32, rd: u32, a: u32, c: u32| code | (rd << 7) | (a << 15) | (c << 20);
    let imm = |code: u32, rd: u32, a: u32, k: u32| code | (rd << 7) | (a << 15) | (k << 20);
    let store = |code: u32, a: u32, b: u32, k: u32| {
        code | ((k & 31) << 7) | (a << 15) | (b << 20) | ((k & 0xfe0) << 20)
    };
    let w = match (h & 3, h >> 13) {
        (0, 0) => {
            let n = ((h >> 1) & 0x3c0) | ((h >> 7) & 0x30) | (bit(5) << 3) | (bit(6) << 2);
            if n == 0 {
                return None;
            }
            imm(0x13, y, 2, n)
        }
        (0, kind @ (1..=3 | 5..=7)) => {
            let code = match kind & 3 {
                1 => 0x3007,
                2 => 0x2003,
                _ => 0x3003,
            };
            let low = if kind & 3 == 2 {
                (bit(6) << 2) | (bit(5) << 6)
            } else {
                (h << 1) & 0xc0
            };
            let k = low | ((h >> 7) & 56);
            if kind < 4 {
                imm(code, y, x, k)
            } else {
                store(code | 0x20, x, y, k)
            }
        }
        (1, 0) => imm(0x13, d, d, small),
        (1, 1) if d != 0 => imm(0x1b, d, d, small),
        (1, 2) => imm(0x13, d, 0, small),
        (1, 3) if d == 2 => {
            let n =
                (bit(12) << 9) | ((h << 4) & 0x180) | (bit(5) << 6) | (bit(2) << 5) | (bit(6) << 4);
            if n == 0 {
                return None;
            }
            imm(0x13, 2, 2, signed(n, 10) as u32)
        }
        (1, 3) if small != 0 => 0x37 | (d << 7) | (small << 12),
        (1, 4) => match h >> 10 & 3 {
            0 => imm(0x5013, x, x, small & 63),
            1 => imm(0x5013, x, x, 0x400 | (small & 63)),
            2 => imm(0x7013, x, x, small),
            _ => op(
                match (bit(12) << 2) | (h >> 5 & 3) {
                    0 => 0x40000033,
                    1 => 0x4033,
                    2 => 0x6033,
                    3 => 0x7033,
                    4 => 0x4000003b,
                    5 => 0x3b,
                    _ => return None,
                },
                x,
                x,
                y,
            ),
        },
        (1, 5) => {
            let n = (bit(12) << 11)
                | (bit(8) << 10)
                | ((h >> 1) & 0x300)
                | (bit(6) << 7)
                | (bit(7) << 6)
                | (bit(2) << 5)
                | (bit(11) << 4)
                | ((h >> 2) & 14);
            let off = signed(n, 12) as u32;
            0x6f | ((off & 0x100000) << 11)
                | (off & 0xff000)
                | ((off & 0x800) << 9)
                | ((off & 0x7fe) << 20)
        }
        (1, 6 | 7) => {
            let n = (bit(12) << 8)
                | ((h << 1) & 0xc0)
                | (bit(2) << 5)
                | ((h >> 7) & 24)
                | ((h >> 2) & 6);
            let off = signed(n, 9) as u32;
            0x63 | (bit(13) << 12)
                | (x << 15)
                | ((off & 0x1000) << 19)
                | ((off & 0x800) >> 4)
                | ((off & 0x7e0) << 20)
                | ((off & 30) << 7)
        }
        (2, 0) => imm(0x1013, d, d, small & 63),
        (2, k @ (1..=3)) if k == 1 || d != 0 => {
            let n = (bit(12) << 5)
                | if k == 2 {
                    ((h >> 2) & 28) | ((h << 4) & 0xc0)
                } else {
                    ((h >> 2) & 24) | ((h << 4) & 0x1c0)
                };
            imm(
                match k {
                    1 => 0x3007,
                    2 => 0x2003,
                    _ => 0x3003,
                },
                d,
                2,
                n,
            )
        }
        (2, 4) if b == 0 && d != 0 => imm(0x67, bit(12), d, 0),
        (2, 4) if b == 0 && bit(12) != 0 => 0x00100073,
        (2, 4) if b != 0 => op(0x33, d, if bit(12) == 0 { 0 } else { d }, b),
        (2, k @ (5..=7)) => {
            let n = if k == 6 {
                ((h >> 7) & 60) | ((h >> 1) & 0xc0)
            } else {
                ((h >> 7) & 56) | ((h >> 1) & 0x1c0)
            };
            store(
                match k {
                    5 => 0x3027,
                    6 => 0x2023,
                    _ => 0x3023,
                },
                2,
                b,
                n,
            )
        }
        _ => return None,
    };
    Some(w)
}

pub(crate) fn tensix(w: u32, role: usize) -> Result<Class, &'static str> {
    let raw = w.rotate_right(2);
    let op = raw >> 24;
    if role == 1 {
        return Err("NCRISC has no Tensix instruction port");
    }
    if role == 0 && matches!(op, 1 | 3) {
        return Err("MOP requires a TRISC");
    }
    match op {
        1..=5
        | 8..=12
        | 0x10..=0x13
        | 0x17
        | 0x18
        | 0x1a..=0x1e
        | 0x22..=0x29
        | 0x30..=0x3a
        | 0x40..=0x43
        | 0x45
        | 0x46
        | 0x48..=0x4a
        | 0x50..=0x5e
        | 0x61..=0x64
        | 0x66..=0x68
        | 0x70..=0x99
        | 0xa0..=0xa7
        | 0xb0..=0xb8 => {}
        _ => return Err("unknown Tensix opcode"),
    }
    if op == 4 {
        let index = (raw >> 14) & 31;
        let count = (raw >> 4) & 63;
        if super::replay::ReplaySpan::new(index, count).is_none() {
            return Err("REPLAY exceeds its 32-word buffer");
        }
        if raw & 0x00f8_3c0c != 0 || raw & 3 == 2 {
            return Err("REPLAY contains reserved flags");
        }
        if raw & 3 == 1 {
            return Err("non-executing REPLAY load is unsafe with fused instruction pushes");
        }
    }
    Ok(Tensix)
}
fn vector(w: u32, rv64: bool, role: usize) -> Result<Class, &'static str> {
    if !rv64 && role != 4 {
        return Err("vector instructions require TRISC2");
    }
    let f = (w >> 12) & 7;
    if w & 127 != 0x57 {
        if !rv64 && (f == 7 || (w >> 28) & 1 != 0) {
            return Err("TRISC2 vector elements exceed 32 bits");
        }
        return Ok(Vector);
    }
    if f == 7 {
        if w >> 31 == 0 || w >> 30 == 3 {
            let typ = w >> 20 & 0x3ff;
            if typ & 7 == 4 || typ >> 8 != 0 {
                return Err("reserved vtype");
            }
            if typ >> 3 & 7 > if rv64 { 3 } else { 2 } {
                return Err("unsupported vector element width");
            }
        } else if w >> 25 != 0x40 {
            return Err("reserved vector configuration");
        }
    } else if !rv64 {
        let fun = w >> 26;
        if matches!(f, 2 | 6) && matches!(fun, 0x20..=0x23)
            || matches!(f, 1 | 5) && matches!(fun, 0x20 | 0x21)
            || f == 1 && fun == 0x13 && matches!((w >> 15) & 31, 0 | 4 | 5)
        {
            return Err(
                "TRISC2 does not implement vector division, remainder, square root or reciprocal",
            );
        }
    }
    Ok(Vector)
}

// Classify linked words, including inline assembly. Check families that
// differ on Blackhole explicitly rather than relying on an LLVM feature
// string (e.g. neither +a nor +f is valid for a Baby).
fn classify(w: u32, rv64: bool, role: usize) -> Result<Class, &'static str> {
    let op = w & 127;
    let f = w >> 12 & 7;
    let g = w >> 25;
    let imm = w >> 20;
    let fmt = w >> 25 & 3;
    let fp = fmt == 0 || fmt == 2 || rv64 && fmt == 1;
    match op {
        0x37 | 0x17 => Ok(Integer),
        0x6f => Ok(Branch),
        0x67 if f == 0 => Ok(Branch),
        0x63 if !matches!(f, 2 | 3) => Ok(Branch),
        0x03 if f < 3 || matches!(f, 4 | 5) || rv64 && matches!(f, 3 | 6) => Ok(Load),
        0x23 if f < 3 || rv64 && f == 3 => Ok(Store),
        0x13 if !matches!(f, 1 | 5)
            || (g == 0 || rv64 && g == 1)
            || f == 1 && matches!(imm, 0x600..=0x602 | 0x604 | 0x605)
            || f == 5
                && (matches!(g, 0x20 | 0x30)
                    || imm == 0x287
                    || !rv64 && g == 0x34
                    || rv64 && matches!(g, 0x21 | 0x31)
                    || rv64 && imm == 0x6b8) =>
        {
            Ok(Integer)
        }
        0x33 if matches!(g, 0 | 1)
            || g == 0x20 && matches!(f, 0 | 4..=7)
            || g == 0x10 && matches!(f, 2 | 4 | 6)
            || g == 5 && f >= 4
            || g == 0x30 && matches!(f, 1 | 5)
            || !rv64 && g == 4 && f == 4 =>
        {
            Ok(Integer)
        }
        0x3b if rv64
            && (g == 0 && matches!(f, 0 | 1 | 5)
                || g == 1 && (f == 0 || f >= 4)
                || g == 0x20 && matches!(f, 0 | 5)
                || g == 4 && matches!(f, 0 | 4)
                || g == 0x30 && matches!(f, 1 | 5)
                || g == 0x10 && matches!(f, 2 | 4 | 6)) =>
        {
            Ok(Integer)
        }
        0x1b if rv64
            && (f == 0
                || f == 1 && (matches!(g, 0 | 4 | 5) || matches!(imm, 0x600..=0x602))
                || f == 5 && matches!(g, 0 | 0x20 | 0x30)) =>
        {
            Ok(Integer)
        }
        0x0f if f == 0 || rv64 && matches!(f, 1 | 2) => Ok(System),
        0x73 if f == 0 => match w {
            0x00100073 => Ok(System),
            0x30200073 if role < 2 || rv64 => Ok(System),
            0x73 | 0x10500073 if rv64 => Ok(System),
            _ => Err("unsupported privileged instruction"),
        },
        0x73 if f != 4 => {
            if !rv64 {
                match imm {
                    1 | 2 | 15 | 0xc01 | 0xc81 => return Err("CSR not implemented on Baby RISC-V"),
                    8..=10 | 0xc20..=0xc22 if role != 4 => {
                        return Err("vector CSR requires TRISC2");
                    }
                    3
                    | 8..=10
                    | 0x300
                    | 0x301
                    | 0x320
                    | 0x323
                    | 0x324
                    | 0x7c0..=0x7c6
                    | 0xb00
                    | 0xb02..=0xb04
                    | 0xb80
                    | 0xb82..=0xb84
                    | 0xbc0..=0xbca
                    | 0xc00
                    | 0xc02
                    | 0xc20..=0xc22
                    | 0xc80
                    | 0xc82
                    | 0xf14 => {}
                    _ => return Err("unknown Baby RISC-V CSR"),
                }
            }
            Ok(System)
        }
        0x2f if f == 2 || rv64 && f == 3 => match g >> 2 {
            2 | 3 if !rv64 => Err("Baby RISC-V has Zaamo but no LR/SC"),
            0..=4 | 8 | 12 | 16 | 20 | 24 | 28 => Ok(Atomic),
            _ => Err("unknown atomic instruction"),
        },
        0x07 | 0x27 if f == 1 || f == 2 || rv64 && f == 3 => Ok(Float),
        0x07 | 0x27 if matches!(f, 0 | 5..=7) => vector(w, rv64, role),
        0x57 => vector(w, rv64, role),
        0x43 | 0x47 | 0x4b | 0x4f if fp => Ok(Float),
        0x53 if fp => match g >> 2 {
            3 | 11 if !rv64 => Err("Baby RISC-V has no floating division or square root"),
            8 if !rv64 && !matches!((w >> 20) & 31, 0 | 2) => {
                Err("unsupported floating conversion")
            }
            24 | 26 if (w >> 20) & 31 > if rv64 { 3 } else { 1 } => {
                Err("unsupported integer conversion")
            }
            0..=5 | 8 | 11 | 20 | 24 | 26 | 28 | 30 => Ok(Float),
            _ => Err("unknown floating instruction"),
        },
        _ => Err("unsupported instruction or operand format"),
    }
}
pub fn decode(data: &[u8], rv64: bool, role: usize) -> io::Result<Insn> {
    let short = || io::Error::other("truncated instruction");
    let lo = u16::from_le_bytes(data.get(..2).ok_or_else(short)?.try_into().unwrap()) as u32;
    let (word, len) = if rv64 && lo & 3 != 3 {
        (
            compressed(lo).ok_or_else(|| {
                io::Error::other(format!("{lo:#06x}: reserved compressed instruction"))
            })?,
            2,
        )
    } else {
        (
            u32::from_le_bytes(data.get(..4).ok_or_else(short)?.try_into().unwrap()),
            4,
        )
    };
    let class = if word & 3 != 3 {
        tensix(word, role)
    } else {
        classify(word, rv64, role)
    }
    .map_err(|s| io::Error::other(format!("{word:#010x}: {s}")))?;
    Ok(Insn { word, len, class })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subset() {
        let ok = |w: u32, r| decode(&w.to_le_bytes(), r == 5, r).is_ok();
        for role in 0..=5 {
            assert!(!ok(0x20053033, role));
            assert!(ok(0x0000202f, role));
            for w in [
                0x1000202f, 0x1800202f, 0xc0102073, 0x18000053, 0x58000053, 0x00003003, 0x02000053,
            ] {
                assert_eq!(ok(w, role), role == 5, "{w:#x}");
            }
            for w in [0x01007057, 0x00006007, 0x02000057] {
                assert_eq!(ok(w, role), role >= 4);
            }
            for w in [0x01807057, 0x00007007, 0x82002057, 0x82001057, 0x4e001057] {
                assert_eq!(ok(w, role), role == 5);
            }
            assert_eq!(ok(0x30200073, role), role < 2 || role == 5);
            assert!(!ok(0xffffffff, role));
        }
        assert_eq!(compressed(0x8082), Some(0x00008067));
        assert_eq!(compressed(0x1141), Some(0xff010113));
        assert_eq!(compressed(0x9002), Some(0x00100073));
        assert!(decode(&[0, 0], true, 5).is_err());
    }
}
