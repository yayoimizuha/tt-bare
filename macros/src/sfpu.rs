//! Explicit Blackhole SFPU expressions inside a TRISC1 function.
//! One block reads a snapshot of DST, then commits its distinct outputs.
//! Leave scalar control flow and the rest of the function to rustc.
use super::replay::{LoopStrategy, ReplayPlan};
use proc_macro::{Delimiter, Group, TokenStream, TokenTree};
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, String>;
type Id = usize;
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Ty {
    F32,
    U32,
    Mask,
    SignMag,
}
use Ty::*;
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Op {
    Load(u32),
    Imm(u32),
    Add,
    Sub,
    Mul,
    Mad,
    Abs,
    Neg,
    Reciprocal,
    Exp,
    CondReciprocal,
    IAdd,
    ISub,
    And,
    Or,
    Xor,
    Not,
    Shl(i32),
    MulLow,
    MulHigh,
    Greater,
    LessEqual,
    CastSm,
    ToFloat,
    Copy,
}
use Op::*;
#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    op: Op,
    ty: Ty,
    args: Vec<Id>,
}

#[derive(Default)]
struct Block {
    nodes: Vec<Node>,
    names: BTreeMap<String, Id>,
    stores: Vec<(u32, Id)>,
    optimize: bool,
}

fn uint(t: &[TokenTree]) -> Result<u32> {
    if let [TokenTree::Literal(v)] = t {
        let s = v.to_string().replace('_', "");
        let s = s.strip_suffix("u32").unwrap_or(&s);
        let parsed = if let Some(x) = s.strip_prefix("0x") {
            u32::from_str_radix(x, 16)
        } else if let Some(x) = s.strip_prefix("0b") {
            u32::from_str_radix(x, 2)
        } else {
            s.parse()
        };
        if let Ok(x) = parsed {
            return Ok(x);
        }
    }
    Err("expected u32 literal".into())
}
fn offset(t: &[TokenTree]) -> Result<u32> {
    uint(t)
        .ok()
        .filter(|v| *v < 512 && v.is_multiple_of(2))
        .ok_or("expected even FP32 DST offset 0..510".into())
}
fn parts(g: &Group, sep: char) -> Result<Vec<Vec<TokenTree>>> {
    let mut v = Vec::new();
    let mut cur = Vec::new();
    for t in g.stream() {
        if matches!(&t,TokenTree::Punct(p) if p.as_char()==sep) {
            if cur.is_empty() {
                return Err(format!("empty item before {sep}"));
            }
            v.push(std::mem::take(&mut cur))
        } else {
            cur.push(t)
        }
    }
    if !cur.is_empty() {
        v.push(cur)
    }
    Ok(v)
}
fn tokens(t: &[TokenTree]) -> String {
    t.iter().map(ToString::to_string).collect()
}
fn dst_prefix(t: &[TokenTree]) -> &[TokenTree] {
    if t.len() >= 2 && tokens(&t[..2]) == "dst." {
        &t[2..]
    } else {
        t
    }
}
impl Block {
    fn push(&mut self, op: Op, ty: Ty, args: &[Id]) -> Id {
        if self.optimize {
            // Keep bitcasts typed, including the internal bit operations of
            // select, whose inputs can have different types from the result.
            if let [a] = args {
                let x = &self.nodes[*a];
                if matches!(op, Copy | Shl(0)) && x.ty == ty {
                    return *a;
                }
                if matches!((op, x.op), (Copy, Copy) | (Not, Not)) && self.ty(x.args[0]) == ty {
                    return x.args[0];
                }
            }
            if let [a, b] = args {
                if a == b && matches!(op, And | Or) && self.ty(*a) == ty {
                    return *a;
                }
                if a == b && matches!(op, Xor | ISub) {
                    return self.push(Imm(0), ty, &[]);
                }
                for (v, c) in [(*a, *b), (*b, *a)] {
                    if self.ty(v) == ty
                        && matches!(
                            (op, self.nodes[c].op),
                            (Or | Xor | IAdd, Imm(0)) | (And, Imm(u32::MAX))
                        )
                    {
                        return v;
                    }
                }
                if matches!(op, And | Or | Xor | IAdd) && a > b {
                    return self.push(op, ty, &[*b, *a]);
                }
            }
            let imm = |i: usize| match self.nodes[args[i]].op {
                Imm(x) => Some(x),
                _ => None,
            };
            // Exact bit arithmetic only. In particular never fold FP32, whose
            // handling of subnormals and partially fused MAD differs from Rust.
            let value = match args.len() {
                1 => imm(0).and_then(|x| match op {
                    Not => Some(!x),
                    Shl(n) => Some(if n >= 0 { x << n } else { x >> (-n) }),
                    Copy => Some(x),
                    _ => None,
                }),
                2 => imm(0).zip(imm(1)).and_then(|(a, b)| match op {
                    IAdd => Some(a.wrapping_add(b)),
                    ISub => Some(a.wrapping_sub(b)),
                    And => Some(a & b),
                    Or => Some(a | b),
                    Xor => Some(a ^ b),
                    MulLow => Some(a.wrapping_mul(b) & 0x7fffff),
                    MulHigh => Some((((a & 0x7fffff) as u64 * (b & 0x7fffff) as u64) >> 23) as u32),
                    _ => None,
                }),
                _ => None,
            };
            if let Some(v) = value {
                return self.push(Imm(v), ty, &[]);
            }
            if let Some(id) = self
                .nodes
                .iter()
                .position(|n| n.op == op && n.ty == ty && n.args == args)
            {
                return id;
            }
        }
        self.nodes.push(Node {
            op,
            ty,
            args: args.to_vec(),
        });
        self.nodes.len() - 1
    }
    fn ty(&self, id: Id) -> Ty {
        self.nodes[id].ty
    }
    fn expression(&mut self, t: &[TokenTree]) -> Result<Id> {
        if t.is_empty() {
            return Err("missing SFPU operand".into());
        }
        // Groups are already delimited by Rust. Search from the weakest
        // binding operator, and keep the written order of FP32 operations.
        for level in ["|", "^", "&", "+-", "*"] {
            if let Some(i) = (1..t.len()).rev().find(|&i| {
                matches!(&t[i],TokenTree::Punct(p) if level.contains(p.as_char()))
                    && !matches!(t[i - 1], TokenTree::Punct(_))
            }) {
                let a = self.expression(&t[..i])?;
                let b = self.expression(&t[i + 1..])?;
                let ty = self.ty(a);
                if ty != self.ty(b) {
                    return Err("mixed SFPU operand types require an explicit conversion".into());
                }
                let op = match (ty, t[i].to_string().as_str()) {
                    (F32, "+") => Add,
                    (F32, "-") => Sub,
                    (F32, "*") => Mul,
                    (U32, "+") => IAdd,
                    (U32, "-") => ISub,
                    (U32 | Mask, "&") => And,
                    (U32 | Mask, "|") => Or,
                    (U32 | Mask, "^") => Xor,
                    _ => return Err("unsupported SFPU operator for this type".into()),
                };
                return Ok(self.push(op, ty, &[a, b]));
            }
        }
        if matches!(&t[0],TokenTree::Punct(p) if matches!(p.as_char(),'-'|'!')) {
            let a = self.expression(&t[1..])?;
            let ty = self.ty(a);
            let op = match (ty, t[0].to_string().as_str()) {
                (F32, "-") => Neg,
                (U32 | Mask, "!") => Not,
                _ => return Err("invalid SFPU unary operator".into()),
            };
            return Ok(self.push(op, ty, &[a]));
        }
        match dst_prefix(t) {
            [TokenTree::Group(g)] if g.delimiter() == Delimiter::Parenthesis => {
                self.expression(&g.stream().into_iter().collect::<Vec<_>>())
            }
            [TokenTree::Ident(id)] => self
                .names
                .get(&id.to_string())
                .copied()
                .ok_or_else(|| format!("unknown SFPU value {id}")),
            [TokenTree::Ident(name), TokenTree::Group(g)]
                if g.delimiter() == Delimiter::Parenthesis =>
            {
                self.function(&name.to_string(), parts(g, ',')?)
            }
            _ => Err("unsupported SFPU expression, use explicit load, f32 or u32 operands".into()),
        }
    }
    fn function(&mut self, name: &str, args: Vec<Vec<TokenTree>>) -> Result<Id> {
        match (name, args.as_slice()) {
            ("load" | "load_bits" | "load_sm", [t]) => {
                let ty = match name {
                    "load" => F32,
                    "load_sm" => SignMag,
                    _ => U32,
                };
                return Ok(self.push(Load(offset(t)?), ty, &[]));
            }
            ("u32", [t]) => return Ok(self.push(Imm(uint(t)?), U32, &[])),
            ("f32", [t]) => {
                let s = tokens(t).replace('_', "");
                let val = s
                    .strip_suffix("f32")
                    .unwrap_or(&s)
                    .parse::<f32>()
                    .map_err(|_| "expected f32 literal")?;
                return Ok(self.push(Imm(val.to_bits()), F32, &[]));
            }
            ("shl" | "shr", [t, s]) => {
                let a = self.expression(t)?;
                let n = uint(s)?;
                if n >= 32 || self.ty(a) != U32 {
                    return Err("shift requires u32 and count 0..31".into());
                }
                return Ok(self.push(
                    Shl(if name == "shl" { n as i32 } else { -(n as i32) }),
                    U32,
                    &[a],
                ));
            }
            _ => {}
        }
        let ids = args
            .iter()
            .map(|t| self.expression(t))
            .collect::<Result<Vec<_>>>()?;
        let types = ids.iter().map(|&i| self.ty(i)).collect::<Vec<_>>();
        let (op, ty) = match (name, types.as_slice()) {
            ("mad", [F32, F32, F32]) => (Mad, F32),
            ("abs", [F32]) => (Abs, F32),
            ("recip_approx", [F32]) => (Reciprocal, F32),
            ("exp_approx", [F32]) => {
                // EXP by itself returns copysign(exp(abs(x)), x).
                let v = self.push(Exp, F32, &ids);
                return Ok(self.push(CondReciprocal, F32, &[v, v]));
            }
            ("mul23_lo", [U32, U32]) => (MulLow, U32),
            ("mul23_hi", [U32, U32]) => (MulHigh, U32),
            ("gt", [F32, F32] | [SignMag, SignMag]) => (Greater, Mask),
            ("le", [F32, F32] | [SignMag, SignMag]) => (LessEqual, Mask),
            ("to_sm", [U32]) => (CastSm, SignMag),
            ("to_twos", [SignMag]) => (CastSm, U32),
            ("float_sm", [SignMag]) => (ToFloat, F32),
            ("bits", [_]) => (Copy, U32),
            ("from_bits", [U32]) => (Copy, F32),
            ("select", [Mask, x, y]) if x == y => {
                if self.optimize && ids[1] == ids[2] {
                    return Ok(ids[1]);
                }
                // No changes to Enable, Flags, or the condition stack.
                let delta = self.push(Xor, U32, &[ids[1], ids[2]]);
                let masked = self.push(And, U32, &[ids[0], delta]);
                return Ok(self.push(Xor, *x, &[masked, ids[2]]));
            }
            _ => {
                return Err(format!(
                    "unsupported SFPU operation {name} with types {types:?}"
                ));
            }
        };
        Ok(self.push(op, ty, &ids))
    }
    fn store(&mut self, args: Vec<Vec<TokenTree>>) -> Result<()> {
        let [addr, value] = args.as_slice() else {
            return Err("expected store(dst_offset, expression)".into());
        };
        let addr = offset(addr)?;
        if self.stores.iter().any(|&(a, _)| a == addr) {
            return Err("duplicate SFPU destination".into());
        }
        let v = self.expression(value)?;
        self.stores.push((addr, v));
        Ok(())
    }
    fn parse(&mut self, g: &Group) -> Result<()> {
        if g.delimiter() != Delimiter::Brace {
            return self.store(parts(g, ',')?);
        }
        for t in parts(g, ';')? {
            match dst_prefix(&t) {
                [name, TokenTree::Group(args)] if name.to_string() == "store" => {
                    self.store(parts(args, ',')?)?
                }
                [keyword, TokenTree::Ident(name), rest @ ..] if keyword.to_string() == "let" => {
                    let eq = rest
                        .iter()
                        .position(|t| t.to_string() == "=")
                        .ok_or("expected let name = expression")?;
                    let id = self.expression(&rest[eq + 1..])?;
                    match (tokens(&rest[..eq]).as_str(), self.ty(id)) {
                        ("", _)
                        | (":Sfpu<f32>", F32)
                        | (":Sfpu<u32>", U32)
                        | (":Mask", Mask)
                        | (":SignMag", SignMag) => {}
                        _ => return Err("SFPU binding type does not match expression".into()),
                    }
                    if self.names.insert(name.to_string(), id).is_some() {
                        return Err("duplicate SFPU binding".into());
                    }
                }
                _ => return Err("expected let or store inside sfpu! block".into()),
            }
        }
        if self.stores.is_empty() {
            return Err("sfpu! block requires at least one store".into());
        }
        Ok(())
    }
}

// Encodings are in Tensix bit order, as in device/tensix.s. Rotate once
// when embedding an instruction in the Baby RISC-V stream.
fn extra_cycle(op: Op) -> usize {
    usize::from(matches!(op, Add | Sub | Mul | Mad | MulLow | MulHigh))
}
fn encode(op: Op, d: u32, src: &[u32], out: &mut Vec<u32>) {
    let dest = d << 4;
    let imm = d << 20;
    let unary = |code: u32| code | src[0] << 8 | dest;
    let binary = |code: u32| code | src[0] << 12 | src[1] << 8 | dest;
    let word = match op {
        Load(a) => 0x7003e000 | imm | a,
        Imm(x) if x & 65535 == 0 => 0x71000000 | imm | (x >> 16),
        Imm(x) if x <= 65535 => 0x71020000 | imm | x,
        Imm(x) => {
            out.push(0x71020000 | imm | (x & 65535));
            0x71080000 | imm | (x >> 16)
        }
        Add => binary(0x850a0000),
        Sub => binary(0x850a0002),
        // Subtract zero to preserve the sign of a negative zero product.
        Mul => 0x86000902 | src[0] << 16 | src[1] << 12 | dest,
        Mad => 0x84000000 | src[0] << 16 | src[1] << 12 | src[2] << 8 | dest,
        Abs => unary(0x7d000001),
        Neg => unary(0x7c000001),
        Reciprocal => unary(0x99000000),
        Exp => unary(0x99000002),
        CondReciprocal => binary(0x99000001),
        And => binary(0x7e000001),
        Or => binary(0x7f000001),
        Not => unary(0x80000000),
        CastSm => unary(0x90000003),
        ToFloat => unary(0x90000000),
        MulLow | MulHigh => {
            0x98000900 | src[0] << 16 | src[1] << 12 | dest | u32::from(op == MulHigh)
        }
        Copy if d == src[0] => return,
        Copy => unary(0x7c000000),
        // In these encodings VD doubles as an input. Preserve the old
        // operand if it remains live, including when both inputs coincide.
        IAdd | ISub | Greater | LessEqual | Shl(_) | Xor => {
            let index = usize::from(op == ISub);
            if d != src[index] {
                out.push(0x7c000000 | src[index] << 8 | dest)
            }
            if let Shl(n) = op {
                0x7a000001 | ((n as u32 & 4095) << 12) | dest
            } else {
                let code = match op {
                    IAdd => 0x79000004,
                    ISub => 0x79000006,
                    Greater => 0x97000008,
                    LessEqual => 0x96000008,
                    Xor => 0x8d000000,
                    _ => unreachable!(),
                };
                code | src[1 - index] << 8 | dest
            }
        }
    };
    out.push(word);
}
// Check the encoded stream independently of virtual lifetimes, including
// moves inserted during destructive lowering. The delayed producer's VD
// cannot be read or overwritten by the next word. Audit the expanded body
// before compressing it, including the last-to-first transition.
fn check_spacing(words: &[u32], cyclic: bool) -> Result<()> {
    for (i, &word) in words.iter().enumerate() {
        if !matches!(word >> 24, 0x84..=0x86 | 0x98) {
            continue;
        }
        let next = match words.get(i + 1) {
            Some(&w) => w,
            None if cyclic => words[0],
            None => continue,
        };
        let reg = (word >> 4) & 15;
        let fields: &[u32] = match next >> 24 {
            0x70..=0x72 => &[20],
            0x7a => &[4],
            0x79 | 0x7c | 0x7d | 0x80 | 0x8d | 0x90 | 0x96 | 0x97 => &[4, 8],
            0x7e | 0x7f | 0x85 => &[4, 8, 12],
            0x99 if next & 15 == 1 => &[4, 8, 12],
            0x99 => &[4, 8],
            0x84 => &[4, 8, 12, 16],
            0x86 | 0x98 => &[4, 12, 16],
            0x8f => &[],
            _ => return Err("unknown instruction following delayed SFPU operation".into()),
        };
        if fields.iter().any(|&shift| (next >> shift) & 15 == reg) {
            return Err(format!("SFPU issue hazard after word {i} on LReg {reg}"));
        }
    }
    Ok(())
}
impl Block {
    fn lower(&self) -> Result<Vec<u32>> {
        let baseline = self.schedule(false);
        if !self.optimize {
            return baseline;
        }
        match (baseline, self.schedule(true)) {
            (Ok(a), Ok(b)) => Ok(if b.len() < a.len() { b } else { a }),
            (a, b) => a.or(b),
        }
    }
    fn schedule(&self, heavy_first: bool) -> Result<Vec<u32>> {
        let n = self.nodes.len();
        let mut uses = vec![0usize; n];
        for &(_, v) in &self.stores {
            uses[v] += 1
        }
        for (i, node) in self.nodes.iter().enumerate().rev() {
            if uses[i] != 0 {
                for &arg in &node.args {
                    uses[arg] += 1
                }
            }
        }
        let mut out = Vec::new();
        let mut reg = vec![None; n];
        let mut ready = vec![0; n];
        let mut owners = [None; 8];
        let mut pending: Vec<usize> = (0..n).filter(|&i| uses[i] != 0).collect();
        if heavy_first {
            // Sethi-Ullman order for trees. For shared DAGs try both orders
            // with actual liveness and latency costs. Never permute FP inputs.
            let mut need = vec![1usize; n];
            let mut children = Vec::with_capacity(n);
            for (i, node) in self.nodes.iter().enumerate() {
                let mut args = node.args.clone();
                args.sort_by_key(|&a| std::cmp::Reverse(need[a]));
                for (offset, &a) in args.iter().enumerate() {
                    need[i] = need[i].max(need[a] + offset);
                }
                children.push(args);
            }
            pending.clear();
            let mut seen = vec![false; n];
            for &(_, root) in &self.stores {
                let mut stack = vec![(root, false)];
                while let Some((i, emit)) = stack.pop() {
                    if emit {
                        pending.push(i)
                    } else if !std::mem::replace(&mut seen[i], true) {
                        stack.push((i, true));
                        stack.extend(children[i].iter().rev().map(|&a| (a, false)));
                    }
                }
            }
        }
        // A simple list scheduler. Fill the second cycle of a multiply or
        // add with independent work when possible. Do not rely on hardware
        // interlocks for SFPIADD or SFPAND with USE_VB.
        let mut stores = self.stores.clone();
        while !pending.is_empty() || !stores.is_empty() {
            let cycle = out.len();
            if let Some(j) = stores.iter().position(|&(addr, i)| {
                reg[i].is_some()
                    && ready[i] <= cycle
                    && !pending.iter().any(|&k| self.nodes[k].op == Load(addr))
            }) {
                let (addr, i) = stores.remove(j);
                let r = reg[i].unwrap();
                // INT32 is a bit-preserving store even for FP32 payloads.
                // FP32 mode would flush small integers and subnormals to zero.
                out.push(0x7204e000 | (r as u32) << 20 | addr);
                uses[i] -= 1;
                if uses[i] == 0 {
                    owners[r] = None
                }
                continue;
            }
            let free = owners.iter().position(Option::is_none);
            let mut blocked = false;
            let mut next = None;
            for (j, &id) in pending.iter().enumerate() {
                let node = &self.nodes[id];
                if node.args.iter().any(|&a| reg[a].is_none()) {
                    continue;
                }
                if node.args.iter().any(|&a| ready[a] > cycle) {
                    blocked = true;
                    continue;
                }
                let mut args = node.args.clone();
                let last = |a: Id| uses[a] == node.args.iter().filter(|&&x| x == a).count();
                if matches!(node.op, IAdd | Xor) && !last(args[0]) && last(args[1]) {
                    args.swap(0, 1)
                }
                let in_place = match node.op {
                    Xor | IAdd | Greater | LessEqual | Shl(_) => Some(0),
                    ISub => Some(1),
                    _ => None,
                };
                let reuse = match in_place {
                    Some(k) => last(args[k]).then_some(args[k]),
                    None => args.iter().copied().find(|&a| last(a)),
                };
                if let Some(d) = reuse.and_then(|a| reg[a]).or(free) {
                    next = Some((j, d, args));
                    break;
                }
            }
            if let Some((j, d, args)) = next {
                let id = pending.remove(j);
                let op = self.nodes[id].op;
                let src = args
                    .iter()
                    .map(|&a| reg[a].unwrap() as u32)
                    .collect::<Vec<_>>();
                encode(op, d as u32, &src, &mut out);
                for a in args {
                    uses[a] -= 1;
                    if uses[a] == 0 {
                        owners[reg[a].unwrap()] = None
                    }
                }
                owners[d] = Some(id);
                reg[id] = Some(d);
                ready[id] = out.len() + extra_cycle(op);
            } else if blocked || stores.iter().any(|&(_, i)| ready[i] > cycle) {
                out.push(0x8f000000);
            } else {
                return Err("expression needs more than eight LRegs, split the sfpu! block".into());
            }
        }
        check_spacing(&out, false)?;
        Ok(out)
    }
}

pub(crate) fn expand(g: &Group, optimize: bool) -> Result<TokenStream> {
    let mut block = Block {
        optimize,
        ..Block::default()
    };
    block.parse(g)?;
    emit(block.lower()?, "")
}
fn emit(words: Vec<u32>, prefix: &str) -> Result<TokenStream> {
    let asm = words
        .into_iter()
        .map(|w| format!(".4byte {:#x}", w.rotate_left(2)))
        .collect::<Vec<_>>()
        .join("\n");
    format!("unsafe {{{prefix} core::arch::asm!({asm:?},options(nostack))}}")
        .parse()
        .map_err(|_| "invalid SIMD block".into())
}

// Explicit register loop. Unlike the expression form, each binding names
// one LReg that survives across iterations. Each assignment performs one
// elementary operation with named operands. Keep the update order visible.
pub(crate) fn expand_loop(g: &Group) -> Result<TokenStream> {
    let mut b = Block::default();
    let mut words = Vec::new();
    let mut prefix = String::new();
    let mut loops = 0;
    let mut outputs = Vec::new();
    let mut last_pending = None;
    for t in parts(g, ';')? {
        match dst_prefix(&t) {
            [kw, TokenTree::Ident(name), eq, rest @ ..]
                if kw.to_string() == "let" && eq.to_string() == "=" && loops == 0 =>
            {
                let reg = b.nodes.len();
                if reg >= 8 {
                    return Err("more than eight LRegs in sfpu_loop!".into());
                }
                let id = b.expression(rest)?;
                if id != reg || !matches!(b.nodes[id].op, Load(_) | Imm(_)) {
                    return Err("sfpu_loop! bindings require a DST load or a constant".into());
                }
                if b.names.insert(name.to_string(), reg).is_some() {
                    return Err("duplicate SFPU binding".into());
                }
                encode(b.nodes[id].op, reg as u32, &[], &mut words)
            }
            [op, TokenTree::Group(args), TokenTree::Group(body)] if loops == 0 => {
                let (strategy, count, first) = loop_args(op, args)?;
                if !(2..=1024).contains(&count) {
                    return Err("SFPU loop count must be 2..1024".into());
                }
                let mut seq = Vec::new();
                let mut ready = [0usize; 8];
                let mut first_use = [usize::MAX; 8];
                let regs = b.nodes.len();
                for assign in parts(body, ';')? {
                    let [TokenTree::Ident(name), eq, expr @ ..] = &assign[..] else {
                        return Err("expected SFPU register assignment".into());
                    };
                    if eq.to_string() != "=" {
                        return Err("expected SFPU register assignment".into());
                    }
                    let &dst = b
                        .names
                        .get(&name.to_string())
                        .ok_or("unknown SFPU destination register")?;
                    let id = b.expression(expr)?;
                    let node = &b.nodes[id];
                    if id != regs || node.args.is_empty() || node.ty != b.ty(dst) {
                        return Err(
                            "expected one type-preserving operation on named registers".into()
                        );
                    }
                    // No overlap hazards between two writes to the same
                    // register, including the back edge of the loop.
                    for &a in node.args.iter().chain([&dst]) {
                        while seq.len() < ready[a] {
                            seq.push(0x8f000000)
                        }
                        first_use[a] = first_use[a].min(seq.len());
                    }
                    let mut input = node.args.iter().map(|&a| a as u32).collect::<Vec<_>>();
                    // Source-preserving moves cannot destroy a second source.
                    if matches!(node.op, IAdd | Xor) && node.args[1] == dst {
                        input.swap(0, 1)
                    }
                    if matches!(node.op, Greater | LessEqual)
                        && node.args[1] == dst
                        && node.args[0] != dst
                        || node.op == ISub && node.args[0] == dst && node.args[1] != dst
                    {
                        return Err("in-place SFPU destination would overwrite an input".into());
                    }
                    encode(node.op, dst as u32, &input, &mut seq);
                    ready[dst] = seq.len() + extra_cycle(node.op);
                    b.nodes.truncate(regs);
                }
                if seq.is_empty() {
                    return Err("empty SFPU loop".into());
                }
                for i in 0..regs {
                    while seq.len().saturating_add(first_use[i]) < ready[i] {
                        seq.push(0x8f000000)
                    }
                }
                check_spacing(&seq, true)?;
                let len = seq.len();
                if len > 32 {
                    return Err("SFPU loop body exceeds 32 instructions".into());
                }
                // A short record window can make playback more expensive
                // than straight-line issue. Keep explicit strategies intact.
                let plan = ReplayPlan::at(len as u32, count, strategy, first)
                    .and_then(|p| {
                        if strategy == LoopStrategy::Auto
                            && p.strategy() == LoopStrategy::Replay
                            && p.issued_words() >= len as u32 * count
                        {
                            ReplayPlan::new(len as u32, count, LoopStrategy::Unroll)
                        } else {
                            Some(p)
                        }
                    })
                    .ok_or(
                        "unrolled loop exceeds 4096 instructions or REPLAY span is out of range",
                    )?;
                prefix = emit_loop(plan, &seq, count, &mut words);
                last_pending = ready.iter().position(|&r| r > len);
                loops += 1;
            }
            [op, TokenTree::Group(args)] if op.to_string() == "store" && loops == 1 => {
                let kv = parts(args, ',')?;
                let [at, key] = &kv[..] else {
                    return Err("expected store(offset, register)".into());
                };
                let addr = offset(at)?;
                if outputs.contains(&addr) {
                    return Err("duplicate SFPU destination".into());
                }
                outputs.push(addr);
                let &reg = b
                    .names
                    .get(&tokens(key))
                    .ok_or("unknown SFPU output register")?;
                if last_pending.take() == Some(reg) {
                    words.push(0x8f000000)
                }
                words.push(0x7204e000 | (reg as u32) << 20 | addr);
            }
            _ => return Err("expected bindings, one SFPU loop and output stores".into()),
        }
    }
    if outputs.is_empty() {
        return Err("sfpu_loop! requires output stores".into());
    }
    emit(words, &prefix)
}

fn loop_args(op: &TokenTree, args: &Group) -> Result<(LoopStrategy, u32, u32)> {
    let strategy = match op.to_string().as_str() {
        "unroll" => LoopStrategy::Unroll,
        "mop" => LoopStrategy::Mop,
        "replay" => LoopStrategy::Replay,
        "auto" => LoopStrategy::Auto,
        _ => return Err("expected unroll, replay, mop or auto".into()),
    };
    let parts = parts(args, ',')?;
    let (count, first) = match &parts[..] {
        [n] => (uint(n)?, 0),
        [n, i] if strategy != LoopStrategy::Unroll => (uint(n)?, uint(i)?),
        _ => return Err("expected count and optional REPLAY offset".into()),
    };
    Ok((strategy, count, first))
}
fn emit_loop(plan: ReplayPlan, seq: &[u32], count: u32, words: &mut Vec<u32>) -> String {
    let start = words.len();
    let mut prefix = String::new();
    if let Some(span) = plan.span() {
        words.push(span.record());
        for _ in 0..plan.copies() {
            words.extend_from_slice(seq);
        }
        if plan.strategy() == LoopStrategy::Mop {
            prefix = format!("tt::configure_mop({},{});", span.play(), plan.plays());
            words.push(0x01800000);
        } else {
            words.extend(std::iter::repeat_n(span.play(), plan.plays() as usize));
        }
        if let Some(tail) = plan.tail() {
            words.push(tail.play());
        }
    } else {
        for _ in 0..count {
            words.extend_from_slice(seq);
        }
    }
    debug_assert_eq!(words.len() - start, plan.issued_words() as usize);
    prefix
}

/// Low-level escape hatch with one indivisible inline assembly block.
/// The caller supplies raw, unrotated logical Tensix instruction words.
/// The hardware ingress cannot record its own frontend operations.
pub(crate) fn raw_loop(g: &Group, role: usize) -> Result<TokenStream> {
    if role == 1 {
        return Err("NCRISC has no Tensix instruction port".into());
    }
    let parts = parts(g, ',')?;
    let [spec, body] = &parts[..] else {
        return Err("expected tensix_repeat!(strategy(count), [words])".into());
    };
    let ([op, TokenTree::Group(args)], [TokenTree::Group(instructions)]) = (&spec[..], &body[..])
    else {
        return Err("expected a loop strategy and Tensix instruction list".into());
    };
    let (strategy, count, first) = loop_args(op, args)?;
    let seq = super::sfpu::parts(instructions, ',')?
        .iter()
        .map(|arg| uint(arg))
        .collect::<Result<Vec<_>>>()?;
    for &w in &seq {
        if matches!(w >> 24, 1 | 3 | 4) {
            return Err("nested REPLAY and MOP instructions are forbidden".into());
        }
        super::isa::tensix(w.rotate_left(2), role)?;
    }
    let plan = ReplayPlan::at(seq.len() as u32, count, strategy, first)
        .ok_or("invalid REPLAY span, count or unrolled length")?;
    if role == 0 && plan.strategy() == LoopStrategy::Mop {
        return Err("MOP requires a TRISC".into());
    }
    let mut words = Vec::new();
    let prefix = emit_loop(plan, &seq, count, &mut words);
    let asm = words
        .into_iter()
        .map(|w| format!(".4byte {:#x}", w.rotate_left(2)))
        .collect::<Vec<_>>()
        .join("\n");
    // No implicit unsafe block for raw instructions.
    format!("{{{prefix} core::arch::asm!({asm:?}, options(nostack))}}")
        .parse()
        .map_err(|_| "invalid raw Tensix loop".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encoded_hazards_include_replay_edges() {
        let mul = 0x86000912;
        let dependent = 0x7204e000 | (1 << 20);
        assert!(check_spacing(&[mul, dependent], false).is_err());
        assert!(check_spacing(&[dependent, mul], true).is_err());
        assert!(check_spacing(&[mul, 0x8f000000, dependent], false).is_ok());
        assert!(check_spacing(&[mul, 0x7013e000], false).is_err());
    }
    #[test]
    fn bit_identity_cse_and_dead_load() {
        let mut b = Block {
            optimize: true,
            ..Block::default()
        };
        let a = b.push(Load(0), U32, &[]);
        let z = b.push(Imm(0), U32, &[]);
        assert_eq!(a, b.push(Xor, U32, &[a, z]));
        let c = b.push(Load(2), U32, &[]);
        let x = b.push(And, U32, &[a, c]);
        assert_eq!(x, b.push(And, U32, &[c, a]));
        b.stores.push((0, a));
        assert_eq!(b.lower().unwrap().len(), 2);
    }
    #[test]
    fn pressure_and_fp_dependencies() {
        let mut b = Block {
            optimize: true,
            ..Block::default()
        };
        let ids: Vec<_> = (0..12).map(|i| b.push(Load(2 * i), F32, &[])).collect();
        let mut v = ids[11];
        for &a in ids[..11].iter().rev() {
            v = b.push(Add, F32, &[a, v]);
        }
        b.stores.push((0, v));
        assert!(b.schedule(false).is_err());
        let code = b.lower().unwrap();
        assert_eq!(code.iter().filter(|&&w| w >> 24 == 0x85).count(), 11);
        b.stores.clear();
        let m = b.push(Mul, F32, &[ids[0], ids[1]]);
        let sum = b.push(Add, F32, &[m, ids[0]]);
        b.stores.push((0, sum));
        let ops: Vec<_> = b.lower().unwrap().iter().map(|w| w >> 24).collect();
        assert_eq!(ops, [0x70, 0x70, 0x86, 0x8f, 0x85, 0x8f, 0x72]);
    }
}
