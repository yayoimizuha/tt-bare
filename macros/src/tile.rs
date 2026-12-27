// Parse only the role boundary and explicit SIMD expressions. Ordinary
// statements, control flow, and type checking remain with rustc.
use proc_macro::{Group, TokenStream, TokenTree};
type Result<T> = std::result::Result<T, String>;

fn lower(stream: TokenStream, role: usize) -> Result<TokenStream> {
    let mut tokens = stream.into_iter().peekable();
    let mut out = TokenStream::new();
    while let Some(t) = tokens.next() {
        if matches!(t.to_string().as_str(), "rvv_add" | "rvv")
            && tokens.peek().is_some_and(|v| v.to_string() == "!")
        {
            if role != 4 {
                return Err(format!("{}! requires TRISC2", t));
            }
            tokens.next();
            let Some(TokenTree::Group(g)) = tokens.next() else {
                return Err("expected RVV arguments".into());
            };
            out.extend(super::rvv::expand(&g, t.to_string() == "rvv_add")?);
        } else if t.to_string() == "tensix_seq"
            && tokens.peek().is_some_and(|v| v.to_string() == "!")
            && !out.to_string().ends_with(':')
        {
            tokens.next();
            let Some(TokenTree::Group(g)) = tokens.next() else {
                return Err("expected tensix_seq! arguments".into());
            };
            out.extend(sequence(g.stream())?);
        } else if t.to_string() == "tensix_repeat"
            && tokens.peek().is_some_and(|v| v.to_string() == "!")
        {
            tokens.next();
            let Some(TokenTree::Group(g)) = tokens.next() else {
                return Err("expected tensix_repeat! arguments".into());
            };
            out.extend(super::sfpu::raw_loop(&g, role)?);
        } else if matches!(
            t.to_string().as_str(),
            "sfpu" | "sfpu_unoptimized" | "sfpu_loop"
        ) && tokens.peek().is_some_and(|v| v.to_string() == "!")
        {
            if role != 3 {
                return Err("sfpu! requires the TRISC1 math role in this API".into());
            }
            tokens.next();
            let Some(TokenTree::Group(g)) = tokens.next() else {
                return Err("expected sfpu!(...)".into());
            };
            out.extend(if t.to_string() == "sfpu_loop" {
                super::sfpu::expand_loop(&g)?
            } else {
                super::sfpu::expand(&g, t.to_string() == "sfpu")?
            });
        } else if let TokenTree::Group(g) = t {
            out.extend([TokenTree::Group(Group::new(
                g.delimiter(),
                lower(g.stream(), role)?,
            ))]);
        } else {
            out.extend([t]);
        }
    }
    Ok(out)
}
pub fn expand(attr: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let mut it = item.into_iter().peekable();
    let vis = if it.peek().is_some_and(|x| x.to_string() == "pub") {
        it.next();
        "pub"
    } else {
        ""
    };
    let (Some(m), Some(TokenTree::Ident(name)), Some(TokenTree::Group(body)), None) =
        (it.next(), it.next(), it.next(), it.next())
    else {
        return Err("expected inline module".into());
    };
    if m.to_string() != "mod" {
        return Err("expected mod".into());
    }
    let mut f = body.stream().into_iter();
    let mut arms = [false; 5];
    let mut code = String::new();
    while let Some(hash) = f.next() {
        let (
            Some(TokenTree::Group(attr)),
            Some(keyword),
            Some(TokenTree::Ident(id)),
            Some(TokenTree::Group(args)),
            Some(arrow),
            Some(gt),
            Some(ret),
            Some(TokenTree::Group(body)),
        ) = (
            f.next(),
            f.next(),
            f.next(),
            f.next(),
            f.next(),
            f.next(),
            f.next(),
            f.next(),
        )
        else {
            return Err("expected #[role] fn name(tile:u32,input:u32)->u32 {...}".into());
        };
        if hash.to_string() != "#"
            || keyword.to_string() != "fn"
            || arrow.to_string() != "-"
            || gt.to_string() != ">"
            || ret.to_string() != "u32"
        {
            return Err("invalid role function".into());
        }
        let role = ["brisc", "ncrisc", "trisc0", "trisc1", "trisc2"]
            .iter()
            .position(|&s| s == attr.stream().to_string())
            .ok_or("unknown tile role")?;
        if arms[role] {
            return Err("duplicate tile role".into());
        }
        arms[role] = true;
        let body = lower(body.stream(), role)?;
        code.push_str(&format!(
            "{role}=>{{fn {id}{args}->u32{{{body}}} {id}(tile,input)}},"
        ));
    }
    if !arms.contains(&true) {
        return Err("at least one role required".into());
    }
    let fun =
        format!("{vis} fn {name}(tile:u32,hart:u32,input:u32)->u32{{match hart{{{code}_=>0}}}}")
            .parse()
            .map_err(|_| "invalid role source")?;
    let mut opts: TokenStream = "zba_zbb,".parse().unwrap();
    opts.extend(attr);
    Ok(super::kernel(opts, fun))
}

// Inline tile bodies are lowered before rustc sees them. Modules loaded
// from files use the equivalent device macro because the target crate
// has no host proc-macro dependencies.
pub(super) fn sequence(input: TokenStream) -> Result<TokenStream> {
    let mut tokens = input.into_iter().peekable();
    let mut templates = Vec::new();
    let mut operands = Vec::new();
    let repeat = tokens.peek().is_some_and(|t| t.to_string() == "repeat");
    if repeat {
        tokens.next();
        let Some(count) = tokens.next() else {
            return Err("expected repeat count".into());
        };
        if tokens.next().is_none_or(|v| v.to_string() != ";") {
            return Err("expected repeat COUNT;".into());
        }
        templates.push(r#"".rept {}""#);
        operands.push(format!("const {count}"));
    }
    while tokens.peek().is_some() {
        let word: TokenStream = tokens
            .by_ref()
            .take_while(|t| t.to_string() != ",")
            .collect();
        if word.is_empty() {
            return Err("expected Tensix instruction".into());
        }
        templates.push(r#"".4byte {}""#);
        operands.push(format!("const ({word}).rotate_left(2)"));
    }
    if operands.len() == usize::from(repeat) {
        return Err("empty Tensix sequence".into());
    }
    if repeat {
        templates.push(r#"".endr""#)
    }
    format!(
        "core::arch::asm!({},{},options(nostack))",
        templates.join(","),
        operands.join(",")
    )
    .parse()
    .map_err(|_| "invalid Tensix sequence".into())
}
