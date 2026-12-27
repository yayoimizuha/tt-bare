//! Follow linked instructions from each actual reset PC. Constants are
//! joined at CFG merges. A call is analysed at its incoming stack depth,
//! with a separate fall-through edge only once the callee reaches a return.
//! As in the compiler, calls assume the RISC-V ABI. Raw code can still
//! corrupt memory or registers. No memory safety claim is implied.
use super::{
    elf::Program,
    isa::{self, Class, Insn, branch_offset, jump_offset, signed},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    fmt::Write,
    io,
};

const NAMES: [&str; 6] = ["BRISC", "NCRISC", "TRISC0", "TRISC1", "TRISC2", "X280"];
const STACK: u64 = 4096;
const MONITOR_RESERVE: u64 = 128;
type Regs = [Option<u64>; 32];
fn extend(x: u64) -> u64 {
    x as i32 as i64 as u64
}
fn width(x: u64, wide: bool) -> u64 {
    if wide { x } else { x & 0xffff_ffff }
}
fn lt(a: u64, b: u64, wide: bool) -> bool {
    if wide {
        (a as i64) < b as i64
    } else {
        (a as i32) < b as i32
    }
}
fn compare(f: u32, x: u64, y: u64, wide: bool) -> bool {
    match f {
        0 => x == y,
        1 => x != y,
        4 => lt(x, y, wide),
        5 => !lt(x, y, wide),
        6 => x < y,
        _ => x >= y,
    }
}
fn value(w: u32, pc: usize, regs: &Regs, wide: bool) -> Option<u64> {
    let op = w & 127;
    let imm = signed(w >> 20, 12) as u64;
    let g = w >> 25;
    let f = w >> 12 & 7;
    let x = regs[(w >> 15 & 31) as usize];
    let y = regs[(w >> 20 & 31) as usize];
    let n = match op {
        // The P150a X280 has 512-bit vectors. LLVM reads vlenb when
        // reserving spill slots. On a Baby the CSR is writable.
        0x73 if wide && w >> 20 == 0xc22 && f == 2 && w >> 15 & 31 == 0 => 64,
        0x37 => extend((w & 0xfffff000) as u64),
        0x17 => extend((w & 0xfffff000) as u64).wrapping_add(pc as u64),
        0x13 | 0x1b | 0x33 | 0x3b => {
            let word = op & 8 != 0;
            let immediate = op & 0x20 == 0;
            let full = wide && !word;
            let x = x?;
            let y = if immediate { width(imm, wide) } else { y? };
            let sh = y & if full { 63 } else { 31 };
            let z = match (immediate, g, f) {
                (true, _, 0) | (false, 0, 0) => x.wrapping_add(y),
                (false, 0x20, 0) => x.wrapping_sub(y),
                (false, 1, 0) => x.wrapping_mul(y),
                (false, 0x10, 2 | 4 | 6) => (x << (f / 2)).wrapping_add(y),
                (true, _, 2) | (false, 0, 2) => lt(x, y, wide) as u64,
                (true, _, 3) | (false, 0, 3) => (x < y) as u64,
                (true, _, 4) | (false, 0, 4) => x ^ y,
                (true, _, 6) | (false, 0, 6) => x | y,
                (true, _, 7) | (false, 0, 7) => x & y,
                (true, 0 | 1, 1) | (false, 0, 1) => x << sh,
                (true, 0 | 1, 5) | (false, 0, 5) => width(x, full) >> sh,
                (true, 0x20 | 0x21, 5) | (false, 0x20, 5) => {
                    ((if full { x } else { extend(x) } as i64) >> sh) as u64
                }
                _ => return None,
            };
            if word { extend(z) } else { z }
        }
        _ => return None,
    };
    Some(width(n, wide))
}

#[derive(Default)]
struct Summary {
    code: BTreeMap<usize, Insn>,
    stack: u64,
    unknown: BTreeSet<(usize, &'static str)>,
}
impl Summary {
    fn report(&self, role: usize, limit: u64) -> String {
        let mut classes = [0; 9];
        let mut xm = 0u32;
        let mut fm = 0u32;
        let mut vm = 0u32;
        let (mut loads, mut stores) = (0, 0);
        let (mut records, mut plays, mut mops, mut products, mut sfpu) =
            (0usize, 0usize, 0usize, 0usize, 0usize);
        let (mut high_water, mut recorded, mut replayed) = (0, 0usize, 0usize);
        for ins in self.code.values() {
            classes[ins.class as usize] += 1;
            let w = ins.word;
            let op = w & 127;
            let d = 1 << (w >> 7 & 31);
            let a = 1 << (w >> 15 & 31);
            let b = 1 << (w >> 20 & 31);
            let f = w >> 12 & 7;
            let g = w >> 25;
            if ins.class == Class::Tensix {
                let raw = w.rotate_right(2);
                match raw >> 24 {
                    1 => mops += 1,
                    4 => {
                        let first = (raw >> 14) & 31;
                        let words = (raw >> 4) & 63;
                        high_water = high_water.max(first + words);
                        if raw & 1 != 0 {
                            records += 1;
                            recorded += words as usize;
                        } else {
                            plays += 1;
                            replayed += words as usize;
                        }
                    }
                    0x26 => products += 1,
                    0x70..=0x99 => sfpu += 1,
                    _ => {}
                }
                continue;
            }
            if a == 4 {
                if matches!(op, 3 | 7) {
                    loads += 1
                }
                if matches!(op, 0x23 | 0x27) {
                    stores += 1
                }
            }
            match op {
                0x37 | 0x17 | 0x6f => xm |= d,
                0x63 | 0x23 => xm |= a | b,
                0x33 | 0x3b | 0x2f => xm |= a | b | d,
                0x73 if f != 0 => xm |= d | if f < 4 { a } else { 0 },
                0x73 | 0x0f => {}
                0x07 | 0x27 if ins.class == Class::Vector => {
                    xm |= a;
                    vm |= d;
                    match w >> 26 & 3 {
                        2 => xm |= b,
                        1 | 3 => vm |= b,
                        _ => {}
                    }
                }
                0x07 => {
                    xm |= a;
                    fm |= d
                }
                0x27 => {
                    xm |= a;
                    fm |= b
                }
                0x43 | 0x47 | 0x4b | 0x4f => fm |= d | a | b | 1 << (w >> 27),
                0x53 => {
                    if matches!(g >> 2, 20 | 24 | 28) {
                        xm |= d
                    } else {
                        fm |= d
                    }
                    if matches!(g >> 2, 26 | 30) {
                        xm |= a
                    } else {
                        fm |= a
                    }
                    if matches!(g >> 2, 0..=5 | 20) {
                        fm |= b
                    }
                }
                0x57 if f == 7 => {
                    xm |= d;
                    if w >> 30 != 3 {
                        xm |= a
                    }
                    if g == 0x40 {
                        xm |= b
                    }
                }
                0x57 => {
                    vm |= b;
                    match (w >> 26, f) {
                        (16, 2) | (16, 1) => {
                            if f == 2 {
                                xm |= d
                            } else {
                                fm |= d
                            }
                        }
                        _ => vm |= d,
                    }
                    match f {
                        4 | 6 => xm |= a,
                        5 => fm |= a,
                        3 => {}
                        _ if matches!(w >> 26, 16 | 18 | 19) && matches!(f, 1 | 2) => {}
                        _ => vm |= a,
                    }
                    if w >> 25 & 1 == 0 {
                        vm |= 1
                    }
                }
                _ => xm |= a | d,
            }
        }
        xm &= !1;
        let mut out = format!(
            "core={} analysis={} instructions={} stack_bytes={} stack_budget={} sp_loads={loads} sp_stores={stores} xregs={} xmask={xm:#010x} fmask={fm:#010x} vmask={vm:#010x}\n",
            NAMES[role],
            if self.unknown.is_empty() {
                "direct"
            } else {
                "unverified"
            },
            self.code.len(),
            self.stack,
            limit,
            xm.count_ones()
        );
        for (k, n) in [
            "integer", "branch", "load", "store", "atomic", "system", "float", "vector", "tensix",
        ]
        .into_iter()
        .zip(classes)
        {
            write!(out, " {k}={n}").unwrap();
        }
        out.push('\n');
        if classes[Class::Tensix as usize] != 0 {
            // Static sites only. Scalar branches and MOP may execute the
            // same instructions many times, and stores can push more.
            writeln!(out," static_tensix mop={mops} mvmul={products} sfpu={sfpu} replay_records={records} replay_plays={plays} recorded_words={recorded} played_words={replayed} replay_end={high_water}").unwrap();
        }
        for (pc, why) in &self.unknown {
            writeln!(out, " unverified at {pc:#x}: {why}").unwrap();
        }
        out
    }
}

#[derive(Default)]
struct Frame {
    returned: bool,
    callers: Vec<Edge>,
}
type Edge = (usize, usize, Regs);
fn inspect(p: &Program, role: usize) -> io::Result<String> {
    let wide = p.rv64;
    let entry = if wide { p.base } else { 256 * role };
    // Each X280 hart has a private 4 KiB monitor+job stack. Addresses
    // here represent a single hart. No absolute stack address is exported.
    let top = if wide {
        0x08003000 - MONITOR_RESERVE
    } else {
        0xffb01000
    };
    let budget = if wide { STACK - MONITOR_RESERVE } else { STACK };
    let mut init = [None; 32];
    init[0] = Some(0);
    if wide {
        init[2] = Some(top)
    }
    let mut visits: HashMap<(usize, usize), Regs> = HashMap::new();
    let mut todo = VecDeque::from([(0usize, entry, init)]);
    let mut frames = vec![Frame::default()];
    let mut ids = HashMap::from([((entry, init[2]), 0usize)]);
    let mut summary = Summary::default();
    while let Some((frame, pc, mut regs)) = todo.pop_front() {
        let err = |why: &str| io::Error::other(format!("{} at {pc:#x}: {why}", NAMES[role]));
        if visits.len() > 65000 {
            summary.unknown.insert((pc, "control-flow analysis limit"));
            break;
        }
        if let Some(old) = visits.get_mut(&(frame, pc)) {
            let mut change = false;
            for (a, b) in old.iter_mut().zip(regs) {
                if a.is_some() && *a != b {
                    *a = None;
                    change = true
                }
            }
            if !change {
                continue;
            }
            regs = *old;
        } else {
            visits.insert((frame, pc), regs);
        }
        if !pc.is_multiple_of(if wide { 2 } else { 4 }) || !wide && (16..32).contains(&pc) {
            return Err(err("misaligned branch or ARC reservation"));
        }
        let off = pc
            .checked_sub(p.base)
            .ok_or_else(|| err("target below code"))?;
        let sec = p
            .sections
            .iter()
            .find(|s| s.executable && s.range.contains(&off))
            .ok_or_else(|| err("branch outside executable sections"))?;
        let ins = isa::decode(&p.image[off..sec.range.end], wide, role)
            .map_err(|e| err(&e.to_string()))?;
        summary.code.insert(pc, ins);
        let w = ins.word;
        let next = pc + ins.len;
        if ins.class == Class::Tensix {
            todo.push_back((frame, next, regs));
            continue;
        }
        let op = w & 127;
        let d = (w >> 7 & 31) as usize;
        let a = (w >> 15 & 31) as usize;
        let b = (w >> 20 & 31) as usize;
        let f = w >> 12 & 7;
        if op == 0x63 {
            let taken = if a == b {
                Some(compare(f, 0, 0, wide))
            } else {
                regs[a].zip(regs[b]).map(|(x, y)| compare(f, x, y, wide))
            };
            if taken != Some(false) {
                todo.push_back((
                    frame,
                    pc.wrapping_add_signed(branch_offset(w) as isize),
                    regs,
                ))
            }
            if taken != Some(true) {
                todo.push_back((frame, next, regs))
            }
            continue;
        }
        if op == 0x6f || op == 0x67 {
            if op == 0x67 && d == 0 && a == 1 && w >> 20 == 0 {
                if !frames[frame].returned {
                    frames[frame].returned = true;
                    todo.extend(frames[frame].callers.drain(..));
                }
                continue;
            }
            let target = if op == 0x6f {
                Some(pc.wrapping_add_signed(jump_offset(w) as isize))
            } else {
                regs[a]
                    .map(|x| width(x.wrapping_add_signed(signed(w >> 20, 12)), wide) as usize & !1)
            };
            if target.is_none() {
                summary.unknown.insert((pc, "indirect transfer"));
            }
            if d == 0 {
                if let Some(target) = target {
                    todo.push_back((frame, target, regs))
                }
            } else {
                if d != 1 {
                    summary.unknown.insert((pc, "non-ABI link register"));
                }
                let mut after = regs;
                for i in [
                    1, 5, 6, 7, 10, 11, 12, 13, 14, 15, 16, 17, 28, 29, 30, 31, d,
                ] {
                    after[i] = None
                }
                let edge = (frame, next, after);
                if let Some(to) = target {
                    let child = *ids.entry((to, regs[2])).or_insert_with(|| {
                        frames.push(Frame::default());
                        frames.len() - 1
                    });
                    regs[d] = Some(next as u64);
                    todo.push_back((child, to, regs));
                    if frames[child].returned {
                        todo.push_back(edge)
                    } else {
                        frames[child].callers.push(edge)
                    }
                } else {
                    todo.push_back(edge)
                }
            }
            continue;
        }
        if matches!(w, 0x00100073 | 0x00000073 | 0x30200073) {
            continue;
        }
        if a == 2 && matches!(op, 3 | 7 | 0x23 | 0x27) && ins.class != Class::Vector {
            let disp = if op & 0x20 == 0 {
                w >> 20
            } else {
                (w >> 20 & 0xfe0) | d as u32
            };
            if let Some(sp) = regs[2] {
                let addr = sp.wrapping_add_signed(signed(disp, 12));
                if addr < top - budget || addr.wrapping_add(1 << (f & 3)) > top {
                    return Err(err("sp-relative access outside stack"));
                }
                summary.stack = summary.stack.max(top - addr);
            }
        }
        let writes = match op {
            0x23 | 0x27 | 0x07 | 0x0f | 0x43 | 0x47 | 0x4b | 0x4f => false,
            0x53 => matches!(w >> 27, 20 | 24 | 28),
            0x57 => f == 7 || f == 2 && w >> 26 == 16 && matches!(a, 0 | 16 | 17),
            _ => true,
        };
        if writes && d != 0 {
            regs[d] = value(w, pc, &regs, wide);
            if d == 2 {
                if let Some(sp) = regs[2] {
                    if sp > top || sp < top - budget {
                        return Err(err(&format!("stack exceeds {budget} bytes (sp={sp:#x})")));
                    }
                    summary.stack = summary.stack.max(top - sp)
                } else {
                    summary.unknown.insert((pc, "unknown stack pointer"));
                }
            }
        }
        todo.push_back((frame, next, regs));
    }
    Ok(summary.report(role, budget))
}

pub fn check(p: &Program) -> io::Result<String> {
    let mut out = format!(
        "rv64={} base={:#x} functions={} image_bytes={}\n",
        p.rv64,
        p.base,
        p.functions.len(),
        p.image.len()
    );
    for s in &p.sections {
        writeln!(
            out,
            "{} {} {:#x}..{:#x}",
            s.name,
            if s.executable { "code" } else { "data" },
            p.base + s.range.start,
            p.base + s.range.end
        )
        .unwrap();
    }
    if p.rv64 {
        out += "LIM monitor+stacks+mailboxes 0x08000000..0x08008000 job 0x08008000..0x08010000 data 0x08010000..0x08020000\n";
        out += &inspect(p, 5)?;
    } else {
        out += "L1 ARC 0x10..0x20 launch+reserved 0xb000..0x10000 scratch 0x10000..0x180000\n";
        for role in 0..5 {
            out += &inspect(p, role)?
        }
    }
    Ok(out)
}
