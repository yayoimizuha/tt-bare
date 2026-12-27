//! Compile a self-contained function for the five Blackhole RISC-V harts.
use proc_macro::{TokenStream, TokenTree};
use std::io;
#[allow(dead_code)]
mod replay {
    include!("../../device/replay.rs");
}
mod audit;
mod compiler;
mod elf;
mod isa;
mod modules;
use compiler::Target;
use modules::Options;
fn compile(
    name: &str,
    body: TokenStream,
    bits: bool,
    modules: &str,
    tuning: compiler::Tuning,
) -> io::Result<(Vec<u8>, bool)> {
    // A separate module keeps user names out of the startup code's namespace.
    let source = include_str!("ticket.rs")
        .replace("__KERNEL__", &format!("user::{name}"))
        .replace(
            "__TTBARE_COMMAND__!();",
            include_str!("../../device/command.rs"),
        )
        + "\n#[allow(dead_code)] mod tt {\n"
        + "\npub mod perf {\n"
        + include_str!("../../device/perf.rs")
        + include_str!("../../device/perf_hw.rs")
        + "\n}\n"
        + include_str!("../../device/replay.rs")
        + include_str!("../../device/ranges.rs")
        + include_str!("../../device/niu.rs")
        + include_str!("../../device/mesh.rs")
        + "\nmod mapping {\n"
        + include_str!("../../device/blocks.rs")
        + "\n}\n"
        + include_str!("../../device/bindings.rs")
        + include_str!("../../device/dataflow.rs")
        + include_str!("../../device/batch_io.rs")
        + include_str!("../../device/gddr_stream.rs")
        + include_str!("../../device/sync.rs")
        + include_str!("../../device/collective.rs")
        + include_str!("../../device/dst.rs")
        + include_str!("../../device/tensix.rs")
        + "\npub mod trisc2 {\n"
        + rvv::PRIMITIVES
        + "\n}\n"
        + "\npub mod matrix {\n"
        + include_str!("../../device/matrix.rs")
        + include_str!("../../device/summa.rs")
        + include_str!("../../device/matrix_hw.rs")
        + include_str!("../../device/summa_hw.rs")
        + "\n}\n"
        + &format!(
            "\n}} #[allow(unused_imports)] use tt as tt_bare; mod user {{#[allow(unused_imports)]use super::{{tt,tt_bare}};{modules}#[inline(never)] #[unsafe(link_section=\".ttbare_user\")] pub(super) fn {name} {body}}}"
        );
    // A diagnostic tag for stale-image detection. The host compares
    // complete bytes when deciding if staging can be skipped.
    let tag = compiler::hash(&(&source, bits, tuning)) as u32;
    let source = source.replacen("__TTBARE_TAG__", &tag.to_string(), 1);
    let (code, immutable) = compiler::build(name, &source, Target::Baby { bits, tuning })?;
    if !code.ends_with(&tag.to_le_bytes()) {
        return Err(io::Error::other("missing image trailer"));
    }
    Ok((code, immutable))
}
/// Compiles a function with signature (u32, u32, u32) -> u32 on the device.
/// Only self-contained, safe, synchronous functions are supported.
#[proc_macro_attribute]
pub fn kernel(attr: TokenStream, item: TokenStream) -> TokenStream {
    let error = |s: &str| format!("compile_error!({s:?});").parse().unwrap();
    let mut tokens = item.clone().into_iter().peekable();
    let vis = if tokens.peek().is_some_and(|x| x.to_string() == "pub") {
        tokens.next();
        "pub"
    } else {
        ""
    };
    let opts = match Options::parse(attr, "zba_zbb") {
        Ok(o) => o,
        Err(s) => return error(&s),
    };
    let dependencies = opts.dependencies;
    if tokens.next().is_none_or(|x| x.to_string() != "fn") {
        return error(
            "expected #[tt_bare::kernel] [pub] fn name(tile:u32, hart:u32, input:u32) -> u32",
        );
    }
    let Some(TokenTree::Ident(name)) = tokens.next() else {
        return error("expected a function name");
    };
    let (code, readonly) = match compile(
        &name.to_string(),
        tokens.collect(),
        opts.flag,
        &opts.source,
        opts.tuning,
    ) {
        Ok(code) => code,
        Err(e) => return error(&format!("compiling {name} for Blackhole: {e}")),
    };
    let ctor = if readonly {
        "from_readonly_bytes"
    } else {
        "from_generated_bytes"
    };
    format!(
        "{dependencies} {vis} fn {name}(card:&mut ::tt_bare::Device, input:&[u32;::tt_bare::TILES])
        -> ::tt_bare::Result<[[u32;5];::tt_bare::TILES]> {{
        {name}_on(card,::tt_bare::Tiles::ALL,input)
    }}
    {vis} fn {name}_on(card:&mut ::tt_bare::Device,tiles: ::tt_bare::Tiles,input:&[u32;::tt_bare::TILES])
        -> ::tt_bare::Result<[[u32;5];::tt_bare::TILES]> {{
        unsafe {{ card.run_generated(tiles,{name}_image(),input) }}
    }}
    {vis} fn {name}_image()-> ::tt_bare::Kernel {{
        const CODE:&[u8]=&{code:?};
        unsafe {{ ::tt_bare::Kernel::{ctor}(CODE) }}
    }}"
    )
    .parse()
    .unwrap()
}

mod rvv;
mod sfpu;
mod tile;
/// Emit a sequence of logical Tensix words, optionally prefixed by
/// `repeat COUNT;`. Operands are constant expressions. Use in an unsafe
/// block on a hart that owns the relevant Tensix pipeline.
#[proc_macro]
pub fn tensix_seq(input: TokenStream) -> TokenStream {
    tile::sequence(input).unwrap_or_else(|e| format!("compile_error!({e:?})").parse().unwrap())
}
/// Compile an inline module of role-specific functions into one five-hart image.
/// Optional tuning: `opt = "3" | "s" | "z"`, integer `inline_threshold` and
/// `unroll_threshold`, boolean `lto` and `relax`. Size modes with fat LTO
/// use 16 codegen units. Omitted options preserve rustc defaults at -O.
#[proc_macro_attribute]
pub fn tile(attr: TokenStream, item: TokenStream) -> TokenStream {
    tile::expand(attr, item)
        .unwrap_or_else(|msg| format!("compile_error!({msg:?});").parse().unwrap())
}

/// Cross-build a self-contained fn(u64) -> u64 for the X280 monitor.
/// Calling the host function returns an image. Dispatch is explicitly unsafe.
#[proc_macro_attribute]
pub fn x280(attr: TokenStream, item: TokenStream) -> TokenStream {
    let error = |s: &str| format!("compile_error!({s:?});").parse().unwrap();
    let mut ts = item.into_iter().peekable();
    let vis = if ts.peek().is_some_and(|t| t.to_string() == "pub") {
        ts.next();
        "pub"
    } else {
        ""
    };
    let opts = match Options::parse(attr, "scalar") {
        Ok(o) => o,
        Err(s) => return error(&s),
    };
    let dependencies = opts.dependencies;
    let scalar = opts.flag;
    let modules = opts.source;
    if ts.next().is_none_or(|t| t.to_string() != "fn") {
        return error("expected #[tt_bare::x280] [pub] fn name(arg:u64) -> u64");
    }
    let Some(TokenTree::Ident(name)) = ts.next() else {
        return error("expected a job name");
    };
    let source = format!(
        r#"#![no_std]
#![no_main]
#[unsafe(no_mangle)]
#[unsafe(link_section=".text.start")]
pub extern "C" fn _start(arg:u64)->u64 {{
    let job:fn(u64)->u64=user::{name};
    job(arg)
}}
#[panic_handler] fn panic(_: &core::panic::PanicInfo)->! {{
    unsafe {{ core::arch::asm!("ebreak", options(noreturn)) }}
}}
#[allow(dead_code)] mod tt {{ {dot} pub mod queue {{ {queue} }} }}
mod user {{#[allow(unused_imports)] use super::tt; {modules} pub(super) fn {name} {body}}}
"#,
        dot = include_str!("../../device/exact_dot.rs"),
        queue = include_str!("../../device/queue.rs"),
        body = ts.collect::<TokenStream>()
    );
    let (code, _) = match compiler::build(
        &name.to_string(),
        &source,
        Target::X280 {
            scalar,
            no_jump_tables: opts.no_jump_tables,
        },
    ) {
        Ok(code) => code,
        Err(e) => return error(&format!("compiling {name} for X280: {e}")),
    };
    format!(
        "{dependencies} {vis} fn {name}()->::tt_bare::X280Job {{
        unsafe {{ ::tt_bare::X280Job::from_bytes(&{code:?}) }}
    }}"
    )
    .parse()
    .unwrap()
}
/// Compile a BRISC worker job fn(tile:u32, sequence:u32, input:u32)->u32.
#[proc_macro_attribute]
pub fn worker(attr: TokenStream, item: TokenStream) -> TokenStream {
    let error = |s: &str| format!("compile_error!({s:?});").parse().unwrap();
    let mut ts = item.into_iter().peekable();
    let vis = if ts.peek().is_some_and(|t| t.to_string() == "pub") {
        ts.next();
        "pub"
    } else {
        ""
    };
    let opts = match Options::parse(attr, "") {
        Ok(o) => o,
        Err(s) => return error(&s),
    };
    let dependencies = opts.dependencies;
    if ts.next().is_none_or(|t| t.to_string() != "fn") {
        return error(
            "expected #[tt_bare::worker] [pub] fn name(tile:u32,sequence:u32,input:u32)->u32",
        );
    }
    let Some(TokenTree::Ident(name)) = ts.next() else {
        return error("expected a worker name");
    };
    let source =
        include_str!("worker.rs").replace("__BODY__", &ts.collect::<TokenStream>().to_string());
    let (code, _) = match compile(
        &name.to_string(),
        source.parse().unwrap(),
        true,
        &opts.source,
        opts.tuning,
    ) {
        Ok(code) => code,
        Err(e) => return error(&format!("compiling {name} for BRISC: {e}")),
    };
    format!(
        "{dependencies} {vis} fn {name}()->::tt_bare::WorkerImage {{
        unsafe {{ ::tt_bare::WorkerImage::from_bytes(&{code:?}) }}
    }}"
    )
    .parse()
    .unwrap()
}

/// Replace the local loop of an exact binary64 reduction. The standalone
/// device function receives (&SumBlock, &mut [ExactSum]) and returns bool.
#[proc_macro_attribute]
pub fn sum_kernel(attr: TokenStream, item: TokenStream) -> TokenStream {
    let error = |s: &str| format!("compile_error!({s:?});").parse().unwrap();
    let mut ts = item.into_iter().peekable();
    let vis = if ts.peek().is_some_and(|t| t.to_string() == "pub") {
        ts.next();
        "pub"
    } else {
        ""
    };
    let opts = match Options::parse(attr, "") {
        Ok(o) => o,
        Err(s) => return error(&s),
    };
    let dependencies = opts.dependencies;
    if ts.next().is_none_or(|t| t.to_string() != "fn") {
        return error(
            "expected #[tt_bare::sum_kernel] [pub] fn name(block:&SumBlock,sums:&mut [ExactSum])->bool",
        );
    }
    let Some(TokenTree::Ident(name)) = ts.next() else {
        return error("expected a kernel name");
    };
    let mut src = "(tile:u32,hart:u32,rank:u32)->u32 {mod reduce {".to_owned();
    for module in [
        include_str!("../../device/blocks.rs"),
        include_str!("../../device/block_io.rs"),
        include_str!("../../device/pointwise_io.rs"),
        include_str!("../../device/exact_sum.rs"),
        "type Accumulator = ExactSum;",
        include_str!("../../device/sum.rs"),
    ] {
        src.push_str(module);
        src.push('\n');
    }
    src.push_str("fn local ");
    src.push_str(&ts.collect::<TokenStream>().to_string());
    src.push_str("} reduce::run(tile,hart,rank)}");
    let (code, readonly) = match compile(
        &name.to_string(),
        src.parse().unwrap(),
        true,
        &opts.source,
        opts.tuning,
    ) {
        Ok(code) => code,
        Err(e) => return error(&format!("compiling {name} for BRISC: {e}")),
    };
    let ctor = if readonly {
        "from_readonly_bytes"
    } else {
        "from_generated_bytes"
    };
    format!(
        "{dependencies} {vis} fn {name}()->::tt_bare::SumKernel {{
        unsafe {{ ::tt_bare::SumKernel::from_kernel(::tt_bare::Kernel::{ctor}(&{code:?})) }}
    }}"
    )
    .parse()
    .unwrap()
}
