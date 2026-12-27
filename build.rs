// Assemble the tuned Blackhole schedules with the integrated assembler in rustc.
// Each list fixes the section order, including the encoder overlay.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rustc-check-cfg=cfg(ttbare_ttsim)");
    println!("cargo:rerun-if-changed=device");
    let rustc = env::var_os("RUSTC").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // A one-shot unicast probe can verify the recipients of a subsequent
    // multicast. It must not depend on the DMA return path it helps set up.
    emit_tensor(
        &rustc,
        &out,
        "receiver_probe",
        concat!(
            "\nmod probe_common {\n",
            include_str!("device/probe_common.rs"),
            "\n}\nmod receiver_scan {\n",
            include_str!("device/receiver_scan.rs"),
            "\n}\n",
            "pub(super) fn receiver_probe(tile:u32,hart:u32,args:u32)->u32 {\n",
            "if hart != 0 {return 0}\n",
            "receiver_scan::scan(tile,args>>8,args&255)\n}\n",
        ),
        false,
    );
    emit_tensor(
        &rustc,
        &out,
        "setup_probe",
        concat!(
            "\nmod probe_common {\n",
            include_str!("device/probe_common.rs"),
            "\n}\nmod probe {\n",
            include_str!("device/setup_probe.rs"),
            include_str!("device/setup_reply.rs"),
            "\n}\n",
            "pub(super) fn setup_probe(tile:u32,hart:u32,args:u32)->u32 {\n",
            "if hart != 0 {return 0}\n",
            "probe::verify(tile,args)\n}\n",
        ),
        false,
    );
    for height in [128, 192] {
        assert!(
            Command::new(&rustc)
                .args([
                    "device/ozaki_rs/kernel.rs",
                    "--edition=2024",
                    "--target=riscv32im-unknown-none-elf",
                    "-Ctarget-feature=+m,+zba,+zbb",
                    "-Cpanic=abort",
                    "-Copt-level=3",
                    "-Cjump-tables=no",
                    "-Clink-arg=-Tdevice/ozaki_rs/layout.ld",
                    "-Clink-arg=--oformat=binary",
                    "--cfg",
                    if height == 192 { "tall" } else { "short" },
                    "-o"
                ])
                .arg(out.join(format!("ozaki-{height}.bin")))
                .status()
                .unwrap()
                .success()
        );
    }
    tensor_image(&rustc, &out, "repack", include_str!("device/repack.rs"));
    tensor_image(
        &rustc,
        &out,
        "pointwise",
        concat!(
            include_str!("device/pointwise_ops.rs"),
            include_str!("device/pointwise_io.rs"),
            include_str!("device/pointwise.rs"),
            include_str!("device/stream_map.rs")
        ),
    );
    tensor_image(
        &rustc,
        &out,
        "activation",
        concat!(
            include_str!("device/pointwise_ops.rs"),
            include_str!("device/pointwise_io.rs"),
            "mod math {\n",
            include_str!("device/math.rs"),
            "}\n",
            include_str!("device/team.rs"),
            include_str!("device/activation.rs")
        ),
    );
    tensor_image(
        &rustc,
        &out,
        "normalize",
        concat!(
            include_str!("device/pointwise_io.rs"),
            "mod math {\n",
            include_str!("device/math.rs"),
            "}\n",
            include_str!("device/team.rs"),
            include_str!("device/statistics.rs"),
            include_str!("device/normalize.rs")
        ),
    );
    tensor_image(
        &rustc,
        &out,
        "extrema",
        concat!(
            include_str!("device/pointwise_io.rs"),
            include_str!("device/sum.rs"),
            include_str!("device/extrema.rs")
        ),
    );
    tensor_image(
        &rustc,
        &out,
        "indexing",
        concat!(
            include_str!("device/pointwise_io.rs"),
            include_str!("device/indexing.rs")
        ),
    );
    tensor_image(
        &rustc,
        &out,
        "batch_dot",
        concat!(
            include_str!("device/pointwise_io.rs"),
            include_str!("device/exact_dot.rs"),
            include_str!("device/batch_dot.rs")
        ),
    );
    tensor_image(
        &rustc,
        &out,
        "cast",
        concat!(
            include_str!("device/pointwise_io.rs"),
            include_str!("device/dtype.rs"),
            include_str!("device/storage.rs"),
            include_str!("device/cast.rs")
        ),
    );
    if env::var_os("CARGO_FEATURE_X280").is_some() {
        monitor_image(&rustc, &out);
    }
    let sysroot = Command::new(&rustc)
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    let lld = PathBuf::from(String::from_utf8(sysroot.stdout).unwrap().trim())
        .join("lib/rustlib")
        .join(env::var("HOST").unwrap())
        .join("bin/rust-lld");
    for mode in [
        "0-128", "0-192", "1-128", "1-192", "2-128", "2-192", "3-128", "direct",
    ] {
        let mut asm = String::from(".option arch,+zba,+zbb,+f\n");
        let list = fs::read_to_string(format!("device/{mode}.list")).unwrap();
        for path in ["tensix.s", "boot.s"].into_iter().chain(list.lines()) {
            asm.push_str(&fs::read_to_string(format!("device/{path}")).unwrap());
            asm.push('\n');
        }
        let schedule = |name: &str, code: &str| {
            link(&rustc, &lld, &out, name, code);
            if mode.starts_with("0-") {
                link(&rustc, &lld, &out, &format!("{name}-staged"), code);
            }
        };
        schedule(mode, &asm);
        if mode != "direct" {
            schedule(&format!("{mode}-reuse"), &reuse_panels(&asm, mode));
        }
        if env::var_os("CARGO_FEATURE_PROFILE").is_some() && mode.starts_with("0-") {
            let instrumented = profile_matrix(asm);
            schedule(&format!("{mode}-profile"), &instrumented);
            schedule(
                &format!("{mode}-profile-reuse"),
                &reuse_panels(&instrumented, mode),
            );
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "linux" {
        println!("cargo:rustc-link-arg-bin=tt-bare=-nostdlib");
        println!("cargo:rustc-link-arg-bin=tt-bare=-static");
    }
}

// Reuse the five-hart mailbox entry. Device arguments after word 13 are private.
fn tensor_image(rustc: &std::ffi::OsStr, out: &std::path::Path, name: &str, kernel: &str) {
    for path in [
        "macros/src/entry.rs",
        "macros/src/kernel.ld",
        "macros/src/ticket.rs",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    // Keep the raw entry available for launch_on and its reference hashes.
    // Library images also have a direct-launch variant. The linker rejects
    // mutable data in images which Session retains across calls.
    emit_tensor(rustc, out, name, kernel, false);
    if name != "batch_dot" {
        emit_tensor(rustc, out, name, kernel, true);
    }
    // Preserve the reference images (including their source-derived tickets).
    // Only the resident stream variants wrap the original block transport.
    if matches!(name, "cast" | "pointwise" | "activation" | "normalize") {
        let io = include_str!("device/stream_io.rs");
        let stream = format!(
            "mod stream {{ use super::*;\n{io}\n{kernel}\n}}\npub use stream::{name} as {name}_stream;\n"
        );
        emit_tensor(rustc, out, &format!("{name}_stream"), &stream, true);
    }
}
fn emit_tensor(
    rustc: &std::ffi::OsStr,
    out: &std::path::Path,
    name: &str,
    kernel: &str,
    ticket: bool,
) {
    let entry = if ticket {
        include_str!("macros/src/ticket.rs")
            .replace("__TTBARE_COMMAND__!();", include_str!("device/command.rs"))
    } else {
        include_str!("macros/src/entry.rs").to_owned()
    };
    let src = entry.replace("__KERNEL__", &format!("user::{name}"))
        + "\nmod user {\n"
        + include_str!("device/blocks.rs")
        + include_str!("device/block_io.rs")
        + kernel
        + "\n}";
    let (file, src) = if ticket {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        src.hash(&mut h);
        (
            format!("{name}_direct"),
            src.replace("__TTBARE_TAG__", &format!("{}u32", h.finish() as u32)),
        )
    } else {
        (name.to_owned(), src)
    };
    let source = out.join(format!("{file}.rs"));
    fs::write(&source, src).unwrap();
    let mut compiler = Command::new(rustc);
    if ticket {
        compiler.arg("-Clink-arg=--defsym=ttbare_readonly=1");
    }
    if name != "repack" {
        compiler.args(["-Cjump-tables=no", "-Ctarget-feature=+zba,+zbb"]);
    }
    assert!(
        compiler
            .args([
                "--edition=2024",
                "--target=riscv32im-unknown-none-elf",
                // Keep this temporary program smaller than the shortest
                // ticketed image. Level 3 unrolls the loop over the mask words.
                if name == "setup_probe" {
                    "-Copt-level=2"
                } else {
                    "-O"
                },
                "-Cpanic=abort",
                "-Clink-arg=-Tmacros/src/kernel.ld",
                "-Clink-arg=--oformat=binary"
            ])
            // The panic path can refer to the location of the generated source.
            // Keep random target and workspace names out of the image.
            .arg(format!("--remap-path-prefix={}=/ttbare", out.display()))
            .arg(source)
            .arg("-o")
            .arg(out.join(format!("{file}.bin")))
            .status()
            .unwrap()
            .success()
    );
}

// Keep rv64 optional for applications that only use Tensix.
fn monitor_image(rustc: &std::ffi::OsStr, out: &std::path::Path) {
    println!("cargo:rerun-if-changed=x280/monitor.rs");
    println!("cargo:rerun-if-changed=x280/monitor.ld");
    assert!(
        Command::new(rustc)
            .args([
                "--edition=2024",
                "--target=riscv64gc-unknown-none-elf",
                "-Cpanic=abort",
                "-Ctarget-cpu=sifive-x280",
                "-Copt-level=s",
                "-Crelocation-model=static",
                "-Clink-arg=--no-relax",
                "-Clink-arg=-Tx280/monitor.ld",
                "-Clink-arg=--oformat=binary",
                "x280/monitor.rs",
                "-o"
            ])
            .arg(out.join("monitor.bin"))
            .status()
            .unwrap()
            .success(),
        "building monitor (rustup target add riscv64gc-unknown-none-elf)"
    );
}

fn link(
    rustc: &std::ffi::OsStr,
    lld: &std::path::Path,
    out: &std::path::Path,
    mode: &str,
    asm: &str,
) {
    let src = out.join(format!("kernel_{mode}.rs"));
    let obj = src.with_extension("o");
    let bin = out.join(format!("{mode}.bin"));
    let mut src_asm = asm.to_owned();
    let mut helper = "";
    if mode.ends_with("-staged") {
        let label = "\nload_pair:\n";
        assert_eq!(asm.matches(label).count(), 1);
        src_asm = asm.replace(
            label,
            "\nload_pair:\n    beqz a3,1f\n    tail tiled_column\n1:\n",
        );
        helper = include_str!("device/repair_tiled.rs");
    }
    fs::write(
        &src,
        format!("#![no_std]\ncore::arch::global_asm!({src_asm:?},options(raw));\n{helper}"),
    )
    .unwrap();
    assert!(
        Command::new(rustc)
            .args([
                "--target",
                "riscv32im-unknown-none-elf",
                "--crate-name",
                "tensix",
                "--crate-type",
                "lib",
                "--emit=obj",
                "-O"
            ])
            .arg(&src)
            .arg("-o")
            .arg(&obj)
            .status()
            .unwrap()
            .success(),
        "assembling {mode}"
    );
    assert!(
        Command::new(lld)
            .args([
                "-flavor",
                "gnu",
                "-m",
                "elf32lriscv",
                "-T",
                "device/layout.ld",
                "--gc-sections",
                "--oformat=binary"
            ])
            .arg(format!(
                "--Map={}",
                out.join(format!("{mode}.map")).display()
            ))
            .arg(&obj)
            .arg("-o")
            .arg(bin)
            .status()
            .unwrap()
            .success(),
        "linking {mode}"
    );
}

// Only the matrix_worker section in the two Guarded schedules changes.
// Save three callee-saved registers in the unused words of its 112 B frame.
fn profile_matrix(asm: String) -> String {
    let start = asm.find("\nmatrix_worker:\n").unwrap();
    let end = asm[start..].find("    .size matrix_worker").unwrap() + start;
    let mut f = asm[start..end].to_owned();
    for word in ["s8", "s9", "s10", "64(sp)", "68(sp)", "72(sp)"] {
        assert!(!f.contains(word));
    }
    for (from, to) in [
        (
            "    sw s7,76(sp)",
            "    sw s7,76(sp)\n    sw s8,64(sp)\n    sw s9,68(sp)\n    sw s10,72(sp)",
        ),
        (
            "    lw s7,76(sp)",
            "    lw s7,76(sp)\n    lw s8,64(sp)\n    lw s9,68(sp)\n    lw s10,72(sp)",
        ),
        (
            "    tensix 0xb2010000",
            "    rdcycle s8\n    li s9,0\n    tensix 0xb2010000",
        ),
        (
            ".Lmatrix_worker_14:\n",
            "    rdcycle s10\n.Lmatrix_worker_14:\n",
        ),
        (
            ".Lmatrix_worker_14\n    fence rw, rw",
            ".Lmatrix_worker_14\n    fence rw, rw\n    rdcycle t5\n    sub t5,t5,s10\n    add s9,s9,t5",
        ),
        (
            "    fence rw, rw\n    fence rw, rw",
            "    fence rw, rw\n    fence rw, rw\n    rdcycle s10\n    sub s10,s10,s8\n    lw t5,468(s0)\n    add t5,t5,s10\n    sw t5,468(s0)\n    lw t5,472(s0)\n    add t5,t5,s9\n    sw t5,472(s0)",
        ),
    ] {
        assert_eq!(f.matches(from).count(), 1, "profile point {from}");
        f = f.replace(from, to);
    }
    format!("{}{}{}", &asm[..start], f, &asm[end..])
}

// The ordinary images are kept byte-for-byte. These extra schedules
// remove only *whole panels* from the encoder's work list. The data
// layout, all 120 tiles' barriers, stream and rounding remain identical.
//
// Mailbox 123 = first uncached panel + tile id, 124 = exclusive end.
// Mailbox 125 = prior effective scale policy when both inputs are fixed.
// For one fixed operand the other can change the diagonal transform.
// If a new transform is proposed, BRISC resets both limits *before*
// publishing 109. Both the first pass and any retry visit all panels.
fn reuse_panels(asm: &str, mode: &str) -> String {
    let start = asm.find("\nencode_all:\n").unwrap();
    let end = start + asm[start..].find("    .size encode_all,").unwrap();
    let mut body = asm[start..end].to_owned();
    let exact = mode.starts_with("3-");
    let (first, last, limit) = if exact {
        ("a7", "a5", 60)
    } else {
        ("a5", "a4", 72)
    };
    let original = format!("    lw {first},216(a5)\n    lw {last},{limit}(sp)");
    // Both entry paths use a5 as the mailbox base. Use only registers
    // already clobbered here, and preserve the limit for the loop backedge.
    let shorter = if exact {
        format!("    lw a7,492(a5)\n    lw a5,496(a5)\n    sw a5,{limit}(sp)")
    } else {
        format!("    lw a4,496(a5)\n    sw a4,{limit}(sp)\n    lw a5,492(a5)")
    };
    assert_eq!(body.matches(&original).count(), 2, "{mode} first panel");
    body = body.replace(&original, &shorter);
    if exact || mode.starts_with("0-") {
        let call = "    call propose_shifts\n    addi a5,a0,1";
        assert_eq!(body.matches(call).count(), 1);
        body = body.replace(
            call,
            &format!(
                "    li a4,45056
    lw a5,500(a4)
    bnez a5,.Larchive_policy
    call propose_shifts
    addi a5,a0,1
    beqz a0,.Larchive_policy
    li a4,45056
    lw a3,216(a4)
    sw a3,492(a4)
    lw a3,{limit}(sp)
    sw a3,496(a4)
.Larchive_policy:"
            ),
        );
    }
    format!("{}{}{}", &asm[..start], body, &asm[end..])
}
