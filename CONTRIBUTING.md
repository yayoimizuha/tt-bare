# Contributing and Verification

This guide covers building, offline testing, device-image verification, and hardware test procedures for `tt-bare`.

## Prerequisites

- Linux x86-64
- Rust toolchain with `riscv32im-unknown-none-elf`:
  ```sh
  rustup target add riscv32im-unknown-none-elf
  ```
- Optional, for `--features x280` and the full compiler audit suite:
  ```sh
  rustup target add riscv64gc-unknown-none-elf
  ```
- Standard GNU Linux userland tools (`bash`, `readelf`, `sha256sum`) for verification scripts. No C/C++ compiler, SFPI, or GNU `make` is needed; [`.cargo/config.toml`](.cargo/config.toml) links host binaries through Rust's bundled `rust-lld` via [`tools/rust-lld`](tools/rust-lld).

## Offline verification (no hardware required)

Run these checks before submitting changes:

```sh
# Unit tests
cargo test --release --locked

# Lint check
cargo clippy --release --locked --lib --bins -- -D warnings

# Compile-check all examples (including X280)
cargo check --release --locked --all-features --examples

# Clean static ELF build + SHA-256 verification of all 36 pre-verified device images
./tools/check-build

# Compile-time rejection tests for hart roles, SFPU, RVV, and REPLAY/MOP rules
./tools/check-roles

# Multi-module compilation, cache hit/invalidation, RV32/X280 ISA & stack audits
./tools/check-compiler
```

Additional offline scripts:

- `./tools/check-build --profile` — also verifies the 8 instrumented profiling GEMM images against `device/SHA256PROFILE`.
- `./tools/check-x280` — builds the X280 monitor (`x280/monitor.rs`), verifies its stack frame stays within the 128-byte reserve, and runs 1,000 mailbox round-trips plus 5 rejected requests under `qemu-riscv64`.
- `./tools/check-ttsim /path/to/blackhole/libttsim.so` — optional; compares multicast destination sets against a local Blackhole `libttsim.so` build without touching `/dev/tenstorrent/0`.

## Inspecting generated device code

`tt-bare-macros` caches compiled device artifacts in `target/tt-bare-cache` by default. Control the compiler via environment variables:

| Variable | Effect |
| --- | --- |
| `TT_BARE_EMIT_DIR=<dir>` | Dump `.rs`, `.ld`, `.s`, `.elf`, `.bin`, `.map`, `.report`, and `.regalloc` per compiled kernel |
| `TT_BARE_EMIT_KEYED=1` | Group emitted files into per-cache-key subdirectories under `TT_BARE_EMIT_DIR` |
| `TT_BARE_CACHE_DIR=<dir>` | Override the device compilation cache directory |
| `TT_BARE_NO_CACHE=1` | Disable the device compilation cache |

Example:

```sh
CARGO_TARGET_DIR=target/inspect TT_BARE_EMIT_DIR="$PWD/target/emit" \
    cargo build --locked --release --example matrix
cat target/emit/product.report
```

Set `TT_BARE_EMIT_KEYED=1` when building multiple examples at once so kernels that share a function name (such as `product`) do not overwrite each other in the flat output directory. Because Cargo skips proc-macro expansion when a crate is already up to date, point `CARGO_TARGET_DIR` to a fresh directory when you want a complete dump.

## Hardware tests (Blackhole P150a)

> [!WARNING]
> Hardware tests require exclusive access to `/dev/tenstorrent/0`. Stop any other software using the card before running them.

```sh
cargo build --release --locked
./target/release/tt-bare demo
cargo run --release --example harts
cargo test --release --lib -- --ignored --nocapture
```

Notes:
- Several low-level examples (`noc`, `pipeline`, `matrix -- --sweep`, `summa`) overwrite fixed GDDR6 regions starting at 64 MiB per bank. Do not run them concurrently with anything holding data on the card.
- Optional read-only PCIe/NVMe sysfs parsing tests can be enabled with `TT_BARE_SYSFS_TEST=1 cargo test --release --lib device::peer::topology_inputs`.

## Updating device images and SHA-256 manifests

If you intentionally change assembly or Rust device kernels under `device/` whose output hashes are tracked in `device/SHA256*`:

1. Verify numerical accuracy and functional behavior on hardware (see [device/README.md](device/README.md)).
2. Update the corresponding `device/SHA256*` manifest in the same commit and note why the binary changed.
3. Re-run `./tools/check-build` (and `./tools/check-build --profile` if Guarded GEMM images changed).
