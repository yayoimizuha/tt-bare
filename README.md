# tt-bare

English | [日本語](README_ja.md)

**Write and run Rust kernels on the Tenstorrent Blackhole P150a.**

`tt-bare` lets you program the RISC-V cores inside a Tenstorrent accelerator directly from a Rust application. You can write individual device kernels, control how data moves across tiles and GDDR6, or use the higher-level tensor library for operations such as matrix multiplication, reductions, and normalizations.

Cargo builds the host program and the device kernels together. During compilation, procedural macros invoke `rustc` and the bundled `rust-lld` linker to produce `no_std` RISC-V machine code, inspect the resulting instructions and memory layout, and embed the binary inside the Linux host executable. Building requires no TT-Metalium, Python, SFPI, or external C/C++ compiler (host builds and tests still use Bash and standard Linux system libraries via `tools/rust-lld`). The host library is `#![no_std]` with `rustix` as its sole external runtime dependency, and the CLI builds as a single statically linked ELF binary.

The project currently targets a single Blackhole P150a card on x86-64 Linux.

> [!WARNING]
> `tt-bare` requires exclusive access to `/dev/tenstorrent/0`. It controls tile resets and writes directly to L1 SRAM and GDDR6. Stop TT-NN, TT-Metalium, or any other process using the card before running. `Device::open()` checks an advisory file lock, NoC coordinate translation, and worker reset state, and automatically scrubs all 120 Tensix tiles, NIU counters/lanes, DRAM port configs, L1 SRAM, and application GDDR6 (~140 ms; also available via `Device::clean()`), so switching from TT-NN or TT-Metalium requires no manual card reset — but it cannot prevent interference from processes that ignore the lock.

## A first kernel

Each Tensix tile on a P150a contains five RISC-V hardware threads (*harts*): BRISC, NCRISC, TRISC0, TRISC1, and TRISC2. The following kernel runs on all five harts across all 120 tiles:

```rust
use tt_bare::{Device, TILES};

#[tt_bare::kernel]
fn rotate(tile: u32, hart: u32, value: u32) -> u32 {
    (value ^ tile).rotate_left(hart)
}

fn main() -> tt_bare::Result<()> {
    let mut device = Device::open()?;
    let output = rotate(&mut device, &[7; TILES])?;
    assert_eq!(output[0], [7, 14, 28, 56, 112]);
    Ok(())
}
```

The body of `rotate` executes on the accelerator, while the call inside `main` runs on the host. `#[tt_bare::kernel]` transforms the scalar device function into host entry points (`rotate`, `rotate_on` for a tile subset, and `rotate_image` for explicit staging). You supply one `u32` input per tile and receive five `u32` results per tile — 600 results from a single launch.

For a complete runnable example that runs multiple kernels on one open device, see [examples/harts.rs](examples/harts.rs).

## How it works

The Blackhole P150a has 120 Tensix tiles connected by two 2D torus on-chip networks (NoC 0 and NoC 1). Each tile contains five RISC-V harts, local L1 SRAM, and dedicated Matrix, SFPU, and TRISC2 RVV vector units. Tiles communicate directly over the NoCs and share eight banks of GDDR6 memory.

```text
Build time                                Run time
──────────                                ────────
#[tt_bare::kernel] / #[tt_bare::tile]     Host application (Device / Session)
        │                                         │
        ▼                                         ▼
rustc + rust-lld (riscv32im)              Tenstorrent Linux KMD (PCIe TLB / DMA)
        │                                         │
        ▼                                         ▼
ELF / ISA / stack audit                   Blackhole P150a
        │                                   ├── 120 Tensix tiles (5 harts + L1 + Matrix/SFPU/RVV)
        ▼                                   ├── NoC 0 / NoC 1 ──► 8 × GDDR6 banks
Embedded in host ELF                        └── 4 × SiFive X280 clusters (optional)
```

### Choosing the level of control

You can stay at a high level or drop down to individual hardware units, and custom kernels can operate directly on existing `Tensor` allocations in GDDR6:

| Layer | Interface | What you control |
| --- | --- | --- |
| Tensors | `Session`, `Tensor`, `TypedTensor` | Operations, views, and explicit host transfers while intermediates stay in GDDR6 |
| Execution plans | `Schedule`, `prepare_matmul`, `bind_right` | Layout conversion, workspace limits, tile selection, and weight/encoding reuse |
| Uniform kernels | `#[tt_bare::kernel]`, `PreparedKernel`, `run_batch` | A single Rust function executed by all five harts on selected tiles |
| Role-specific kernels | `#[tt_bare::tile]` | Separate functions for `brisc`, `ncrisc`, `trisc0`, `trisc1` (`sfpu!`), and `trisc2` (`rvv!`) |
| Device primitives | `tt::transfers`, `tt::Semaphore`, `tt::Mesh`, `matrix::Tile` | Explicit L1/GDDR6 data movement, synchronization, multicast, collectives, and Matrix pipelines |

The P150a also includes 16 SiFive X280 cores (four clusters of four cores). Ordinary Tensix workflows do not require booting the X280 clusters. Enabling `--features x280` adds RV64GCV job execution, on-device command graphs, and hybrid Tensix/X280 tensor ops; read [x280/README.md](x280/README.md) before booting any cluster.

## Getting started

Tested on x86-64 Linux with Rust 1.100.1, Tenstorrent KMD 2.13.0, and P150a firmware 19.17.2.0.

```sh
rustup target add riscv32im-unknown-none-elf
cargo build --release --locked
cargo test --release
```

The build and host unit tests require no Tenstorrent hardware. To verify on a machine with an idle P150a card at `/dev/tenstorrent/0`:

```sh
./target/release/tt-bare demo
```

Expected output:

```text
Rust: 120 tiles x 5 harts passed
```

To inspect generated RISC-V assembly, linker maps, and post-link audit reports for any kernel, set `TT_BARE_EMIT_DIR` when building. For offline verification scripts (`tools/check-build`, `tools/check-roles`, `tools/check-compiler`) and hardware tests, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Working with tensors

A `Session` owns the device handle and allocates memory across all eight GDDR6 banks. Intermediate tensors stay in device memory between operations; uploading inputs and reading results back to the host are explicit (control messages and kernel code are still exchanged over PCIe).

```rust
use tt_bare::Device;

fn main() -> tt_bare::Result<()> {
    let session = Device::open()?.into_session();

    let a = session.from_slice([1, 2], &[1., 2.])?;
    let b = session.from_slice([2, 1], &[3., 4.])?;

    let c = a.matmul(&b)?;
    assert_eq!(c.to_vec()?, [11.]);
    Ok(())
}
```

The tensor API also supports zero-copy views (`slice`, `transpose`, `reshape`, `broadcast_to`, materialized explicitly via `contiguous()`), weight and encoding reuse via `Prepared::bind_left` / `bind_right`, batched matrix multiplication, 13 `TypedTensor` storage formats (including `Bf16`, `F16`, `F8E4M3Fn`, `Bfp8`, and `Bfp4`), exact reductions, elementwise ops, activations, normalizations, and gather/scatter. Autotuning and roofline tracking are provided through `Tuner` ([examples/autotune.rs](examples/autotune.rs)).

See [examples/automatic.rs](examples/automatic.rs), [examples/views.rs](examples/views.rs), [examples/reuse.rs](examples/reuse.rs), [examples/reduce.rs](examples/reduce.rs), and [examples/moe_block.rs](examples/moe_block.rs).

### FP64 matrix multiplication modes

`matmul` implements Ozaki-scheme FP64 matrix multiplication across all 120 tiles using lower-precision hardware units, with four accuracy modes:

- `Mode::Fast` and `Mode::Accu` run without a dot-product repair pass.
- `Mode::Guarded` (the default) detects dot products at risk of precision loss and recomputes them. It does not guarantee correctly rounded results for every input.
- `Mode::Exact` accumulates each dot product exactly in integer arithmetic and rounds once to nearest-even at the end (using either the Ozaki pipeline or a direct exact-dot-product path for small outputs or constrained workspace).

The standalone CLI runs the same paths on headerless row-major little-endian binary64 files:

```sh
./target/release/tt-bare matmul guarded 1280 1024 1536 A.f64 B.f64 C.f64
```

## Performance

Representative measurements on one Blackhole P150a (KMD 2.13.0, FW 19.17.2.0, Rust 1.100.1). Full methodology, reproduction commands, and additional workloads (PCIe DMA, NVMe streaming, X280 graphs, MoE) are in [benches/README.md](benches/README.md).

| Workload | Measurement | Conditions |
| --- | --- | --- |
| 120-tile kernel launch | **10.66 µs** repeat, **12.37 µs** switch | Median host wall time; first launch **210.43 µs** (excludes `Device::open`) |
| GDDR6 streaming (2 GiB) | **510.51 GB/s** read, **510.59 GB/s** write | 8 banks; in-VRAM copy **253.18 GB/s** (split NoC 0/1) |
| Direct L1-to-L1 transfer | **18.56 TB/s** aggregate ring read | 120 tiles across both NoCs; single adjacent pair **85.95 GB/s** write / **85.62 GB/s** read |
| FP64-equivalent GEMM (`Guarded`) | **21.65 TFLOP/s** pre-packed, **20.99 TFLOP/s** with repack | Median of 3 runs, M = N = 23,040, K = 19,456 (`2MNK / elapsed`), opt-in Rust Ozaki (`matmul_rust_ozaki`); default assembly path: **21.51 / 20.91 TFLOP/s** |

In the 54-case adversarial accuracy suite (13,824 elements), `Guarded` differed from the correctly rounded CPU reference on 1,593 elements (maximum 263 ULP on `disjoint_peaks_25`, K = 32,768), while `Exact` matched bit-for-bit across all 54 cases. Use `Mode::Exact` when correctly rounded output is required.

## Scope and limitations

- **Platform:** Verified only on x86-64 Linux with a single Blackhole P150a card.
- **API stability:** Currently at `0.1.0`; public interfaces are still evolving.
- **No isolation on device:** Generated RISC-V code runs directly on the card with full access to L1, NoC, and GDDR6. Run only trusted kernels. The post-link auditor checks ISA constraints, memory bounds, and direct-call stack usage, but marks functions with indirect branches or non-constant stack updates as `unverified`.
- **Known hardware failure modes:** Mixed high-concurrency reads and writes on a single NoC have been observed to stall on silicon. `tt-bare` avoids this by separating read/write networks by default and capping same-NoC concurrency; see [HARDWARE.md](HARDWARE.md).
- **X280 reset behavior:** Releasing an X280 cluster from reset is irreversible without a full card reset. See [x280/README.md](x280/README.md) for safe bring-up and recovery.

## Documentation

| Document | Contents |
| --- | --- |
| [HARDWARE.md](HARDWARE.md) | Verified P150a hardware and KMD rules, write ordering, reset semantics, NoC stall findings, and `ttsim` differences |
| [x280/README.md](x280/README.md) | SiFive X280 cluster initialization, monitor ABI, hybrid tensor execution, DMA/RVV copies, and recovery |
| [device/README.md](device/README.md) | Device kernel families, `build.rs` pipeline, L1 memory map, SFPI provenance, and SHA-256 verification manifests |
| [benches/README.md](benches/README.md) | Test system, measurement methodology, results by subsystem, and reproduction commands |
| [ROADMAP.md](ROADMAP.md) | Current status, active engineering priorities, and project scope |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Offline compiler/role audits, build reproducibility checks, hardware test procedures, and benchmark logging |
| [examples/](examples/) | Runnable examples covering kernels, SFPU, RVV, Matrix Engine, collectives, DMA, MoE, profiling, and X280 |

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
