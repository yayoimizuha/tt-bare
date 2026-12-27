//! Each declared helper becomes a nested module in the device crate.
//! The same paths appear in the host expansion so Cargo tracks file changes.
use proc_macro::{TokenStream, TokenTree};
use std::{collections::HashSet, env, fs, path::PathBuf};

#[derive(Default)]
pub struct Options {
    pub flag: bool,
    pub tuning: super::compiler::Tuning,
    pub no_jump_tables: bool,
    pub source: String,
    pub dependencies: String,
}
impl Options {
    pub fn parse(attr: TokenStream, flag: &str) -> Result<Self, String> {
        let mut opts = Self::default();
        let mut seen = HashSet::new();
        let mut names = HashSet::new();
        let mut ts = attr.into_iter();
        while let Some(arg) = ts.next() {
            let key = arg.to_string();
            if key == flag && !opts.flag {
                opts.flag = true;
            } else if flag == "scalar" && key == "no_jump_tables" && !opts.no_jump_tables {
                opts.no_jump_tables = true;
            } else if flag == "zba_zbb"
                && matches!(
                    key.as_str(),
                    "opt" | "inline_threshold" | "unroll_threshold" | "lto" | "relax"
                )
                && seen.insert(key.clone())
            {
                if ts.next().map(|t| t.to_string()).as_deref() != Some("=") {
                    return Err(format!("expected = after {key}"));
                }
                let v = ts.next().ok_or("expected optimization value")?.to_string();
                let err = format!("invalid {key} value {v}");
                match key.as_str() {
                    "opt" => {
                        opts.tuning.opt = Some(match v.as_str() {
                            r#""3""# => "3",
                            r#""s""# => "s",
                            r#""z""# => "z",
                            _ => return Err(err),
                        })
                    }
                    "inline_threshold" => {
                        opts.tuning.inline_threshold = Some(v.parse().map_err(|_| err)?)
                    }
                    "unroll_threshold" => {
                        opts.tuning.unroll_threshold = Some(v.parse().map_err(|_| err)?)
                    }
                    "lto" => opts.tuning.lto = Some(v.parse().map_err(|_| err)?),
                    _ => opts.tuning.relax = Some(v.parse().map_err(|_| err)?),
                }
            } else if key == "module" {
                let (Some(eq), Some(TokenTree::Literal(value))) = (ts.next(), ts.next()) else {
                    return Err("expected module = \"path/name.rs\"".into());
                };
                let lit = value.to_string();
                let path = lit
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .filter(|v| eq.to_string() == "=" && !v.contains('\\') && v.ends_with(".rs"))
                    .ok_or("expected a simple quoted Rust file name")?;
                let file = PathBuf::from(
                    env::var_os("CARGO_MANIFEST_DIR").ok_or("missing Cargo manifest")?,
                )
                .join(path);
                let name = file
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .filter(|s| {
                        !s.is_empty()
                            && s.chars().enumerate().all(|(i, c)| {
                                c == '_' || c.is_ascii_alphabetic() || i != 0 && c.is_ascii_digit()
                            })
                    })
                    .ok_or("module file stem must be a Rust identifier")?;
                if !names.insert(name.to_owned()) || name == "tt" {
                    return Err(format!("reserved or duplicate device module {name}"));
                }
                let src = fs::read_to_string(&file)
                    .map_err(|e| format!("reading {}: {e}", file.display()))?;
                opts.source += &format!("\nmod {name} {{\n{src}\n}}\n");
                opts.dependencies += &format!("const _: &str = include_str!({file:?});\n");
            } else {
                return Err(format!("unknown or duplicate device option {key}"));
            }
            if ts.next().is_some_and(|p| p.to_string() != ",") {
                return Err("expected comma between device options".into());
            }
        }
        Ok(opts)
    }
}
