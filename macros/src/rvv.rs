//! TRISC2 has 128-bit vector registers and only a subset of RVV.
//! Use one explicit, closed instruction list. rustc still targets RV32IM.
use proc_macro::{Delimiter, Group, TokenStream, TokenTree};

type Result<T> = std::result::Result<T, String>;
pub(crate) fn expand(g: &Group, short: bool) -> Result<TokenStream> {
    if g.delimiter() != Delimiter::Parenthesis {
        return Err("expected rvv!(operation, LMUL, left, right, output)".into());
    }
    let mut args = g.stream().into_iter();
    let (op, lmul, actual) = if short {
        ("add".to_string(), "m1".to_string(), g.stream())
    } else {
        let (Some(TokenTree::Ident(op)), Some(a), Some(TokenTree::Ident(lmul)), Some(b)) =
            (args.next(), args.next(), args.next(), args.next())
        else {
            return Err("expected rvv!(operation, LMUL, left, right, output)".into());
        };
        if a.to_string() != "," || b.to_string() != "," {
            return Err("expected commas after RVV operation and LMUL".into());
        }
        (op.to_string(), lmul.to_string(), args.collect())
    };
    let width = match lmul.as_str() {
        "m1" => 4,
        "m2" => 8,
        "m4" => 16,
        "m8" | "auto" => 32,
        _ => return Err("TRISC2 LMUL must be auto, m1, m2, m4 or m8".into()),
    };
    let (ty, instr) = match op.as_str() {
        "add" => ("u32", "vadd"),
        "sub" => ("u32", "vsub"),
        "mul" => ("u32", "vmul"),
        "mul_high" => ("u32", "vmulhu"),
        "and" => ("u32", "vand"),
        "or" => ("u32", "vor"),
        "xor" => ("u32", "vxor"),
        "shl" => ("u32", "vsll"),
        "shr" => ("u32", "vsrl"),
        "min" => ("u32", "vminu"),
        "max" => ("u32", "vmaxu"),
        "min_i" => ("i32", "vmin"),
        "max_i" => ("i32", "vmax"),
        "sar" => ("i32", "vsra"),
        "fadd" => ("f32", "vfadd"),
        "fsub" => ("f32", "vfsub"),
        "fmul" => ("f32", "vfmul"),
        "fmad" => ("f32", "vfmacc"),
        _ => return Err(format!("unsupported TRISC2 vector operation {op}")),
    };
    let extension = if ty == "f32" { "+f,+zve32f" } else { "+zve32x" };
    let extra = if instr == "vfmacc" {
        "vle32.v v24, ({out})\n"
    } else {
        ""
    };
    // Same-width RVV operations can overwrite vs2. Only the accumulating
    // instruction needs a third group to retain the original output.
    let dst = if instr == "vfmacc" { "v24" } else { "v8" };
    let body = format!(
        "{extra}vle32.v v8, ({{a}})\nvle32.v v16, ({{b}})\n{instr}.vv {dst}, v8, v16\nvse32.v {dst}, ({{out}})"
    );
    let call = if short {
        format!(
            "fn add4(a:[u32;4],b:[u32;4])->[u32;4]{{let mut out=[0;4]; apply(&a,&b,&mut out);out}} add4({actual})"
        )
    } else {
        format!("apply({actual})")
    };
    let bytes = width * 4;
    // vsetvli has a long serialization penalty on this core. Set VL once
    // for the whole full-width loop and once for a nonempty final tail.
    // The device compiler does not allocate vector registers outside asm.
    // When the length is unknown, use m8 for the bulk and the smallest
    // LMUL fitting the tail. A scalar add wins for a single element.
    let automatic = lmul == "auto";
    let lmul = if automatic { "m8" } else { &lmul };
    let small = if automatic && op == "add" {
        "if a.len()<2{if !a.is_empty(){out[0]=a[0].wrapping_add(b[0])}return}"
    } else {
        ""
    };
    let tail = if automatic {
        "li t0,4
bgtu {n},t0,5f
vsetvli zero,{n},e32,m1,ta,ma
j 8f
5:
li t0,8
bgtu {n},t0,6f
vsetvli zero,{n},e32,m2,ta,ma
j 8f
6:
li t0,16
bgtu {n},t0,7f
vsetvli zero,{n},e32,m4,ta,ma
j 8f
7:
vsetvli zero,{n},e32,m8,ta,ma
8:"
        .to_owned()
    } else {
        format!("vsetvli zero,{{n}},e32,{lmul},ta,ma")
    };
    let asm = format!(
        ".option push
.option arch,{extension}
.option norvc
li t0,{width}
bltu {{n}},t0,3f
vsetvli zero,t0,e32,{lmul},ta,ma
2:
{body}
addi {{a}},{{a}},{bytes}
addi {{b}},{{b}},{bytes}
addi {{out}},{{out}},{bytes}
addi {{n}},{{n}},-{width}
bgeu {{n}},t0,2b
3:
beqz {{n}},4f
{tail}
{body}
4:
.option pop"
    );
    format!(
        r#"{{
        #[inline(always)]
        fn apply(a:&[{ty}],b:&[{ty}],out:&mut [{ty}]) {{
            assert!(a.len()==b.len()&&b.len()==out.len());
            {small}
            unsafe {{core::arch::asm!({asm:?},
                a=inout(reg)a.as_ptr()=>_,b=inout(reg)b.as_ptr()=>_,
                out=inout(reg)out.as_mut_ptr()=>_,n=inout(reg)a.len()=>_,
                out("t0") _, options(nostack))}}
        }}
        {call}
    }}"#
    )
    .parse()
    .map_err(|_| "invalid RVV arguments".into())
}
pub(crate) const PRIMITIVES: &str = include_str!("../../device/trisc2.rs");
