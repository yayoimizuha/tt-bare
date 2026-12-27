# Device Kernels and Build Process

This directory contains all device-side code compiled for Blackhole P150a: tuned assembly Ozaki GEMM schedules, the pure-Rust Ozaki GEMM implementation, Rust tensor kernels, reusable device programming modules (NoC transfers, synchronization, collectives, SFPU, RVV, Matrix Engine), and optional X280 helpers.

## Kernel families

| Family | Source location | Role |
| --- | --- | --- |
| Assembly Ozaki GEMM | `*.s`, `*.list`, `shared/`, `layout.ld`, `repair_tiled.rs` | Default `Fast`, `Accu`, `Guarded`, and `Exact` FP64 GEMM schedules, plus staged-B, panel-reuse, and profiled variants |
| Pure-Rust Ozaki GEMM | `ozaki_rs/` | Opt-in Rust `Guarded` GEMM schedules (128- and 192-row), selected via `Device::matmul_rust_ozaki` or `Prepared::run_rust_ozaki_into` |
| Rust tensor kernels | `repack.rs`, `pointwise*.rs`, `cast.rs`, `activation.rs`, `normalize.rs`, `extrema.rs`, `indexing.rs`, `batch_dot.rs`, `sum.rs` | Layout conversion, elementwise ops, format casts, activations, normalizations, exact reductions, gather/scatter, and small exact batched products |
| Device runtime library (`tt`) | Including `dataflow.rs`, `batch_io.rs`, `gddr_stream.rs`, `ranges.rs`, `niu.rs`, `mesh.rs`, `blocks.rs`, `bindings.rs`, `sync.rs`, `collective.rs`, `dst.rs`, `tensix.rs`, `trisc2.rs`, `matrix*.rs`, `summa*.rs`, `perf*.rs`, `replay.rs` | Included into every user `#[tt_bare::kernel]` and `#[tt_bare::tile]` crate |
| Startup probes | `probe_common.rs`, `receiver_scan.rs`, `setup_probe.rs`, `setup_reply.rs` | One-shot NoC coordinate and multicast verification images |
| X280 helpers | `x280_tensor.rs`, `x280_math.rs`, `x280_dma.rs`, `x280_copy.rs`, `exact_dot.rs`, `queue.rs` | RV64GCV tensor math, cluster DMA/RVV copy, exact dot-product refinement, and command queues |

## How `build.rs` builds device images

[`build.rs`](../build.rs) builds every built-in image using only `rustc` and Rust's bundled `rust-lld`:

1. **Assembly GEMM schedules:** For each `.list` file (`0-128`, `0-192`, `1-128`, `1-192`, `2-128`, `2-192`, `3-128`, `direct`), `build.rs` concatenates `tensix.s`, `boot.s`, and the listed `.s` files into a `global_asm!` wrapper, assembles with `rustc --target riscv32im-unknown-none-elf`, and links with `rust-lld -T device/layout.ld --oformat=binary`.
   - Prefix mapping: `0` = `Guarded`, `1` = `Fast`, `2` = `Accu`, `3` = `Exact`, `direct` = direct exact dot-product path.
   - Suffix `128` / `192` denotes output rows processed per worker wave.
   - Derived variants generated during build:
     - `*-staged` (`0-128-staged`, `0-192-staged`): temporarily stages repacked right-hand panels in the output buffer until encoding completes, reading original Tiled columns via `repair_tiled.rs` during Guarded repairs.
     - `*-reuse`: skips re-encoding unchanged panels when inputs are bound via `bind_left` / `bind_right` / `bind` (mailbox words `123..=125`).
     - `*-profile` (when `--features profile` is enabled): instruments `matrix_worker` on TRISC1 to record total Matrix cycles and SFPU wait cycles without altering numerical output.
2. **Pure-Rust Ozaki GEMM (`ozaki_rs/`):** Compiled directly from `device/ozaki_rs/kernel.rs` (`riscv32im-unknown-none-elf`, `+m,+zba,+zbb`, `-Copt-level=3`, `device/ozaki_rs/layout.ld`) for 128- and 192-row `Guarded` configurations.
3. **Rust tensor kernels:** Compiled with `macros/src/entry.rs` (raw mailbox entry) and `macros/src/ticket.rs` (`*_direct` ticketed/DMA-completion entry with `--defsym=ttbare_readonly=1` enforcing zero writable `.data`/`.bss`). Resident streaming variants (`*_stream`) wrap `stream_io.rs`.
4. **X280 monitor (`--features x280`):** Assembles [`x280/monitor.rs`](../x280/monitor.rs) for `riscv64gc-unknown-none-elf` (`-Ctarget-cpu=sifive-x280`).

### Assembly provenance

The assembly GEMM schedules originated from code emitted by SFPI 7.76.0, reorganized into shared per-function `.s` files with `tensix.s` macro encoding (`tensix 0x...` rotates each Tensix instruction word left by 2 bits into the RISC-V stream). All assembly sources required to build these schedules live in this repository; SFPI is not required to build or run `tt-bare`.

## L1 memory layout

For the assembly GEMM schedules (`boot.s` + `layout.ld`):

- `0x0000..0x0500` — Five hart entry vectors spaced at `0x100` bytes.
- `0x1000..0xb000` — Resident kernel code (checked at link time).
- `0xb000..` — Launch mailbox and synchronization words (for example, the host clears mailbox words `40..=44` at launch for `team.rs`; panel-reuse schedules use words `123..=125`).
- `0xd000..` — Encoder overlay code; overwritten by streaming data buffers once the encoding phase completes.

Note that buffer lifetimes in hand-assembled schedules are not automatically analyzed by the linker. Any edit to a shared `.s` file must be verified across all `.list` schedules that include it.

For `ozaki_rs/`, the resident region ends at `0xa55e` (128-row) / `0xa712` (192-row), preprocessing occupies `0xd000..0x10b87`, and scale scratch starts at `0x19000` before being reused as delivery buffers.

## Reproducibility manifests

`tools/check-build` performs a clean offline release build with only Rust tools on `PATH` and checks 36 built-in device images against the manifests below (44 images with `--profile`):

| Manifest | Covered images | Verified by |
| --- | --- | --- |
| [`SHA256SUMS`](SHA256SUMS) | 8 baseline assembly GEMM images (`0-128`, `0-192`, `1-128`, `1-192`, `2-128`, `2-192`, `3-128`, `direct`) | `tools/check-build` |
| [`SHA256EXTRA`](SHA256EXTRA) | `0-128-staged`, `0-192-staged`, and 8 baseline Rust tensor kernels (`repack`..`normalize`) | `tools/check-build` |
| [`SHA256REUSE`](SHA256REUSE) | 9 panel-reuse GEMM images | `tools/check-build` |
| [`SHA256DIRECT`](SHA256DIRECT) | 9 ticketed direct-launch tensor and probe images | `tools/check-build` |
| [`SHA256PROFILE`](SHA256PROFILE) | 8 instrumented `Guarded` profiling images | `tools/check-build --profile` |

When an intentional change modifies any covered image, verify correctness and numerical accuracy on hardware first, then update the manifest in the same commit.
