//! Read the final little-endian RISC-V ELF produced by rust-lld. Keeping
//! sections and symbols lets us distinguish instructions from constants and
//! the five entry points from the zero-filled gaps between them.
use std::{collections::BTreeMap, io, ops::Range};

pub(crate) struct Section {
    pub name: String,
    pub range: Range<usize>,
    pub executable: bool,
}
pub(crate) struct Program {
    pub base: usize,
    pub image: Vec<u8>,
    pub sections: Vec<Section>,
    pub functions: BTreeMap<usize, (String, usize)>,
    pub rv64: bool,
    pub writable: bool,
}
fn bad() -> io::Error {
    io::Error::other("invalid linked RISC-V ELF or section bounds")
}
fn range(data: &[u8], at: usize, n: usize) -> io::Result<&[u8]> {
    data.get(at..at.checked_add(n).ok_or_else(bad)?)
        .ok_or_else(bad)
}
fn word(data: &[u8], at: usize, len: usize) -> io::Result<usize> {
    let mut b = [0u8; 8];
    b[..len].copy_from_slice(range(data, at, len)?);
    Ok(u64::from_le_bytes(b) as usize)
}
fn name(data: &[u8], start: usize) -> io::Result<String> {
    let rest = data.get(start..).ok_or_else(bad)?;
    let len = rest.iter().position(|&x| x == 0).ok_or_else(bad)?;
    Ok(String::from_utf8_lossy(&rest[..len]).into_owned())
}
impl Program {
    pub fn from_elf(data: &[u8], rv64: bool) -> io::Result<Self> {
        if range(data, 0, 4)? != b"\x7fELF"
            || data.get(4) != Some(&(if rv64 { 2 } else { 1 }))
            || data.get(5) != Some(&1)
            || word(data, 16, 2)? != 2
            || word(data, 18, 2)? != 243
        {
            return Err(bad());
        }
        let base = if rv64 { 0x08008000 } else { 0 };
        let limit = if rv64 { 0x8000 } else { 0xb000 };
        let w = if rv64 { 8 } else { 4 };
        if word(data, 24, w)? != base {
            return Err(io::Error::other("unexpected entry point"));
        }
        let shoff = word(data, 24 + 2 * w, w)?;
        let header_size = if rv64 { 64 } else { 52 };
        let size = word(data, header_size - 6, 2)?;
        let count = word(data, header_size - 4, 2)?;
        if size != if rv64 { 64 } else { 40 } {
            return Err(bad());
        }
        let all = range(data, shoff, size * count)?;
        let sh = |i| range(all, i * size, size);
        let payload = |h: &[u8]| range(data, word(h, 8 + 2 * w, w)?, word(h, 8 + 3 * w, w)?);
        let names = payload(sh(word(data, header_size - 2, 2)?)?)?;
        let mut sections: Vec<Section> = Vec::new();
        let mut functions = BTreeMap::new();
        let mut image = Vec::new();
        let mut writable = false;
        for i in 0..count {
            let h = sh(i)?;
            let flags = word(h, 8, w)?;
            let kind = word(h, 4, 4)?;
            let len = word(h, 8 + 3 * w, w)?;
            if kind == 2 {
                let strs = payload(sh(word(h, 8 + 4 * w, 4)?)?)?;
                let entsize = if rv64 { 24 } else { 16 };
                for symbol in payload(h)?.chunks_exact(entsize) {
                    let info = symbol[if rv64 { 4 } else { 12 }];
                    if info & 15 != 2 {
                        continue;
                    }
                    let addr = word(symbol, w, w)?;
                    let n = word(symbol, 2 * w, w)?;
                    let sym = name(strs, word(symbol, 0, 4)?)?;
                    functions.insert(addr, (sym, n));
                }
            }
            if flags & 2 == 0 || len == 0 {
                continue;
            }
            let addr = word(h, 8 + w, w)?;
            let start = addr.checked_sub(base).ok_or_else(bad)?;
            let end = start
                .checked_add(len)
                .filter(|&v| v <= limit)
                .ok_or_else(bad)?;
            let sec = name(names, word(h, 0, 4)?)?;
            // SHF_WRITE in any loaded section prevents automatic reuse.
            // The linker script's one-byte .end padding has no user state.
            writable |= flags & 1 != 0 && sec != ".end";
            if kind == 8 {
                return Err(io::Error::other(format!(
                    "{sec} requires uninitialized storage"
                )));
            }
            if sections
                .iter()
                .any(|s| start < s.range.end && s.range.start < end)
            {
                return Err(io::Error::other(format!("overlap at {sec}")));
            }
            if end > image.len() {
                image.resize(end, 0)
            }
            image[start..end].copy_from_slice(payload(h)?);
            sections.push(Section {
                name: sec,
                range: start..end,
                executable: flags & 4 != 0,
            });
        }
        if image.is_empty() || !sections.iter().any(|s| s.executable && s.range.start == 0) {
            return Err(bad());
        }
        if !rv64 && range(&image, 0x10, 16)?.iter().any(|&v| v != 0) {
            return Err(io::Error::other(
                "entry point overlaps ARC reservation 0x10..0x20",
            ));
        }
        image.resize(image.len().next_multiple_of(4), 0);
        Ok(Self {
            image,
            base,
            sections,
            functions,
            rv64,
            writable,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_truncation_and_wrong_class() {
        for n in 0..128 {
            let d = vec![0; n];
            assert!(Program::from_elf(&d, false).is_err());
            assert!(Program::from_elf(&d, true).is_err());
        }
        assert!(range(&[0], usize::MAX, 1).is_err());
    }
}
