//! The host-side cross compiler. No objcopy, objdump, C driver or SDK
//! required. Cached ELF files go through exactly the same audit on every hit.
use super::{audit, elf::Program};
use std::{
    collections::hash_map::DefaultHasher,
    env, fs,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Clone, Copy, Default, Hash)]
pub struct Tuning {
    pub opt: Option<&'static str>,
    pub inline_threshold: Option<u32>,
    pub unroll_threshold: Option<u32>,
    pub lto: Option<bool>,
    pub relax: Option<bool>,
}
impl Tuning {
    fn flags(self) -> Vec<String> {
        let mut flags = Vec::new();
        if let Some(opt) = self.opt {
            flags.push(format!("-Copt-level={opt}"))
        }
        for (key, value) in [
            ("inline", self.inline_threshold),
            ("unroll", self.unroll_threshold),
        ] {
            if let Some(n) = value {
                flags.push(format!("-Cllvm-args=-{key}-threshold={n}"))
            }
        }
        if let Some(on) = self.relax {
            flags.push(
                if on {
                    "-Ctarget-feature=+relax"
                } else {
                    "-Ctarget-feature=-relax"
                }
                .into(),
            );
            flags.push(
                if on {
                    "-Clink-arg=--relax"
                } else {
                    "-Clink-arg=--no-relax"
                }
                .into(),
            );
        }
        match self.lto {
            Some(true) => {
                // Size-optimized images benefit from partitioning before fat LTO.
                if matches!(self.opt, Some("s" | "z")) {
                    flags.push("-Ccodegen-units=16".into())
                }
                flags.extend(["-Clto=fat".into(), "-Cembed-bitcode=yes".into()]);
            }
            Some(false) => flags.push("-Clto=off".into()),
            None => {}
        }
        flags
    }
}
#[derive(Clone, Copy)]
pub enum Target {
    Baby { bits: bool, tuning: Tuning },
    X280 { scalar: bool, no_jump_tables: bool },
}
impl Target {
    fn args(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Baby { bits, .. } => (
                "riscv32im-unknown-none-elf",
                if bits {
                    "-Ctarget-feature=+zba,+zbb"
                } else {
                    "-Ctarget-feature=-zba,-zbb"
                },
                include_str!("kernel.ld"),
            ),
            Self::X280 { scalar, .. } => (
                "riscv64gc-unknown-none-elf",
                if scalar {
                    "-Ctarget-cpu=generic-rv64"
                } else {
                    "-Ctarget-cpu=sifive-x280"
                },
                include_str!("job.ld"),
            ),
        }
    }
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
static NEXT: AtomicUsize = AtomicUsize::new(0);
fn unique() -> String {
    format!(
        "tt-bare-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}
pub(super) fn hash<T: Hash + ?Sized>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
fn rustc() -> Command {
    Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
}
fn toolchain() -> io::Result<&'static str> {
    static INFO: OnceLock<String> = OnceLock::new();
    if let Some(id) = INFO.get() {
        return Ok(id);
    }
    let run = |args: &[&str]| {
        let out = rustc().args(args).output()?;
        if !out.status.success() {
            return Err(io::Error::other("cannot identify rustc"));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let id = run(&["-vV"])? + &run(&["--print", "sysroot"])?;
    Ok(INFO.get_or_init(|| id))
}
struct Artifact {
    elf: Vec<u8>,
    asm: Vec<u8>,
    map: Vec<u8>,
    regalloc: Vec<u8>,
}
impl Artifact {
    fn checksum(&self) -> String {
        format!(
            "{:016x}",
            hash(&(&self.elf, &self.asm, &self.map, &self.regalloc))
        )
    }
    fn load(dir: &Path, key: &str) -> Option<Self> {
        if fs::read(dir.join("key")).ok()? != key.as_bytes() {
            return None;
        }
        let a = Self {
            elf: fs::read(dir.join("device.elf")).ok()?,
            asm: fs::read(dir.join("device.s")).ok()?,
            map: fs::read(dir.join("device.map")).ok()?,
            regalloc: fs::read(dir.join("device.regalloc")).ok()?,
        };
        (a.checksum() == fs::read_to_string(dir.join("checksum")).ok()?).then_some(a)
    }
    fn save(&self, dir: &Path, key: &str) -> io::Result<()> {
        let parent = dir.parent().unwrap();
        fs::create_dir_all(parent)?;
        let temp = Scratch(parent.join(unique()));
        fs::create_dir(&temp.0)?;
        for (f, b) in [
            ("key", key.as_bytes()),
            ("device.elf", &self.elf),
            ("device.s", &self.asm),
            ("device.map", &self.map),
            ("device.regalloc", &self.regalloc),
            ("checksum", self.checksum().as_bytes()),
        ] {
            fs::write(temp.0.join(f), b)?;
        }
        // Quarantine a broken entry only when it has our exact key.
        // A hash collision must never evict another kernel.
        let stale = Scratch(parent.join(unique()));
        if fs::read(dir.join("key")).ok().as_deref() == Some(key.as_bytes())
            && Self::load(dir, key).is_none()
        {
            let _ = fs::rename(dir, &stale.0);
        }
        // Same-key compilations may complete concurrently. Only publish
        // a complete directory, never an ELF alongside an old key.
        match fs::rename(&temp.0, dir) {
            Ok(()) => Ok(()),
            Err(_) if dir.exists() => Ok(()),
            Err(e) => Err(e),
        }
    }
}
fn generate(source: &str, script: &str, args: &[&str]) -> io::Result<Artifact> {
    let tmp = Scratch(env::temp_dir().join(unique()));
    fs::create_dir(&tmp.0)?;
    fs::write(tmp.0.join("device.rs"), source)?;
    fs::write(tmp.0.join("device.ld"), script)?;
    let out = rustc().current_dir(&tmp.0).args(args).output()?;
    if !out.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    Ok(Artifact {
        elf: fs::read(tmp.0.join("device.elf"))?,
        asm: fs::read(tmp.0.join("device.s"))?,
        map: fs::read(tmp.0.join("device.map"))?,
        regalloc: String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter_map(|l| {
                l.split_once("regalloc (missed): ")
                    .map(|(_, s)| s.to_owned() + "\n")
            })
            .collect::<String>()
            .into_bytes(),
    })
}
fn cache_root() -> PathBuf {
    if let Some(p) = env::var_os("TT_BARE_CACHE_DIR") {
        return p.into();
    }
    let root = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default()).join("target")
        });
    root.join("tt-bare-cache")
}
pub fn build(name: &str, source: &str, target: Target) -> io::Result<(Vec<u8>, bool)> {
    let (triple, cpu, script) = target.args();
    let rv64 = matches!(target, Target::X280 { .. });
    let mut args = vec![
        "--edition=2024",
        "--target",
        triple,
        "-O",
        cpu,
        "-Cpanic=abort",
        "-Cstrip=none",
        "-Cremark=regalloc",
        "-Cllvm-args=-pass-remarks-missed=regalloc",
        "-Clink-arg=-Tdevice.ld",
        "-Clink-arg=-Map=device.map",
        "--emit=asm=device.s,link",
        "device.rs",
        "-o",
        "device.elf",
    ];
    if rv64 {
        args.push("-Clink-arg=--no-relax")
    }
    if !rv64
        || matches!(
            target,
            Target::X280 {
                no_jump_tables: true,
                ..
            }
        )
    {
        args.push("-Cjump-tables=no")
    }
    let flags;
    if let Target::Baby { tuning, .. } = target {
        flags = tuning.flags();
        if tuning.lto == Some(true) && matches!(tuning.opt, Some("s" | "z")) {
            // -o would force a single codegen unit with assembly output.
            args.retain(|a| !matches!(*a, "--emit=asm=device.s,link" | "-o" | "device.elf"));
            args.push("--emit=asm,link=device.elf");
        }
        args.extend(flags.iter().map(String::as_str));
    }
    let key = format!("v1\n{}\n{args:?}\n{script}\n{source}", toolchain()?);
    let id = format!("{:016x}", hash(&key));
    let dir = cache_root().join(&id);
    // File and environment macros can introduce dependencies unknown to
    // this wrapper. Module files passed as attributes are embedded in source.
    let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    let can_cache = env::var_os("TT_BARE_NO_CACHE").is_none()
        && ![
            "include!",
            "include_str!",
            "include_bytes!",
            "env!",
            "option_env!",
        ]
        .iter()
        .any(|pat| compact.contains(pat));
    let cached = if can_cache {
        Artifact::load(&dir, &key)
    } else {
        None
    };
    let hit = cached.is_some();
    let files = match cached {
        Some(a) => a,
        None => generate(source, script, &args)?,
    };
    let p = Program::from_elf(&files.elf, rv64)?;
    let mut report = audit::check(&p).inspect_err(|_| {
        // Diagnostics only. Never publish a rejected image to the cache.
        if let Some(root) = env::var_os("TT_BARE_EMIT_DIR") {
            let root = PathBuf::from(root);
            let _ = fs::create_dir_all(&root);
            let _ = fs::write(root.join(format!("{name}.rejected.s")), &files.asm);
        }
    })?;
    report += &format!("writable_sections={}\n", p.writable);
    // Function remarks already include the loops. Don't double-count.
    let remarks = String::from_utf8_lossy(&files.regalloc);
    let count = |what: &str| -> usize {
        remarks
            .lines()
            .filter(|l| l.ends_with("generated in function"))
            .filter_map(|l| {
                l.split_once(what)?
                    .0
                    .split_ascii_whitespace()
                    .next_back()?
                    .parse::<usize>()
                    .ok()
            })
            .sum()
    };
    report += &format!(
        "llvm_regalloc_function_remarks spills={} reloads={}\n",
        count(" spills "),
        count(" reloads ")
    );
    if can_cache
        && !hit
        && let Err(e) = files.save(&dir, &key)
    {
        eprintln!("tt-bare cache {}: {e}", dir.display())
    }
    if let Some(root) = env::var_os("TT_BARE_EMIT_DIR") {
        let root = PathBuf::from(root);
        // Opt in to per-key directories for builds with duplicate module
        // names across crates or examples. Keep the flat default for tools.
        let root = if env::var_os("TT_BARE_EMIT_KEYED").is_some() {
            root.join(&id)
        } else {
            root
        };
        fs::create_dir_all(&root)?;
        let report = format!(
            "target={triple}\noptions={args:?}\ncache_key={id}\ncache_hit={hit}\nimage_checksum={:016x}\n{}\n{report}",
            hash(&p.image),
            toolchain()?
        );
        for (ext, data) in [
            ("s", files.asm.as_slice()),
            ("elf", &files.elf),
            ("map", &files.map),
            ("regalloc", &files.regalloc),
            ("bin", &p.image),
            ("rs", source.as_bytes()),
            ("ld", script.as_bytes()),
            ("report", report.as_bytes()),
        ] {
            fs::write(root.join(format!("{name}.{ext}")), data)?;
        }
    }
    Ok((p.image, !p.writable))
}
