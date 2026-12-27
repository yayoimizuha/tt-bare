# Benchmarks

This page summarizes measured Blackhole P150a performance for `tt-bare` and explains how to reproduce each workload using the runnable examples under [`examples/`](../examples/).

## Test system and methodology

- **Hardware:** Single Tenstorrent Blackhole P150a (`/dev/tenstorrent/0`, 120 Tensix tiles, 8 GDDR6 banks, 4 SiFive X280 clusters), PCIe Gen4 ×8, WD SN850X NVMe SSD (separate PCIe root port).
- **Software:** x86-64 Linux, Tenstorrent KMD `2.13.0`, card firmware `19.17.2.0`, Rust `1.100.1`.
- **Timing boundaries:**
  - **FP64 GEMM:** `2MNK / elapsed`, where `elapsed` spans from first launch submission with FP64 inputs already in GDDR6 until host confirmation that all tiles finished writing FP64 outputs (including any in-VRAM layout conversion and Guarded repairs; excluding initial host-to-card upload, NaN output fill, PCIe readback, and file I/O).
  - **Kernel dispatch:** Host wall-clock time around the launch call, excluding `Device::open()`. First launch includes window/routing setup; repeat and switch measure steady-state execution including soft reset.
  - **Telemetry:** ARC power, temperature, and AI clock samples are polled every 2 ms; firmware updates every 100 ms.

## Representative results by subsystem

### Kernel dispatch and command graphs

| Benchmark | Conditions | Result | Example |
| --- | --- | --- | --- |
| Direct launch (120 tiles) | Small kernel, changing args, median | **210.43 µs** first · **10.66 µs** repeat · **12.37 µs** switch | [`launch_default.rs`](../examples/launch_default.rs) |
| Batched launch (120 tiles, 16 jobs) | Prepared kernel, DMA completion | **22.79 µs** total (**1.42 µs/job**; down from 160.28 µs serial) | [`launch_batch.rs`](../examples/launch_batch.rs) |
| Mixed launch + batch of 16 jobs | Release check, 120 tiles | **10.33 µs** repeat · **11.99 µs** switch · **1.33 µs/job** (batch of 16) | [`launch_mixed.rs`](../examples/launch_mixed.rs) |
| 1,000 sequential dependent jobs | 2 BRISC queues, host vs X280 controller | **5.134 ms** (Host) vs **1.919 ms** (X280) | [`queues.rs`](../examples/queues.rs) |
| 1,000 sequential echo jobs | Resident BRISC worker | **1.342 ms** (Host) vs **0.524 ms** (X280) | [`dispatch.rs`](../examples/dispatch.rs) |

### Memory, PCIe DMA, and NVMe streaming

| Benchmark | Conditions | Result | Example |
| --- | --- | --- | --- |
| GDDR6 sequential read / write | 2 GiB across 8 banks, tuned paths | **510.51 GB/s** read · **510.59 GB/s** write | [`gddr.rs`](../examples/gddr.rs) |
| GDDR6 in-VRAM copy | 2 GiB, split NoC 0/1 | **253.18 GB/s** payload (**506.4 GB/s** R+W) | [`gddr_copy.rs`](../examples/gddr_copy.rs) |
| Short in-VRAM copy (1 MiB) | Default repeated call / prepared steady state | **15.31 µs** (default) · **13.55 µs** (prepared) | [`copy_latency.rs`](../examples/copy_latency.rs) |
| PCIe Gen4 ×8 `HostDma` | 16 MiB pre-staged in KMD buffer | **14.36 GB/s** write · **14.85 GB/s** read | [`host_dma.rs`](../examples/host_dma.rs) |
| NVMe → Host RAM → GDDR6 | 1 GiB, `O_DIRECT`, 4 MiB × 4 pipeline slots | **6.51 GB/s** (256 MiB: **6.45 GB/s**; separate expert-load test: **6.72 GB/s**) | [`nvme_stream.rs`](../examples/nvme_stream.rs) |
| Adaptive `Session` readback | 2,048 × 2,048 FP64 into existing slice | **4.26 ms** first · **3.86 ms** repeat | [`readback.rs`](../examples/readback.rs) |

### On-chip NoC, multicast, and collectives

| Benchmark | Conditions | Result | Example |
| --- | --- | --- | --- |
| L1-to-L1 direct transfer | Adjacent pair / 120-tile dual-NoC column ring | **85.95 GB/s** write (**85.62 GB/s** read) · **18.56 TB/s** aggregate ring read | [`l1_links.rs`](../examples/l1_links.rs) |
| Concurrent L1 + GDDR6 stress | 112 tiles L1 (224 TiB) + 8 tiles GDDR6 (3 TiB) | **4,096 launches passed**, 0 errors | [`l1_links.rs`](../examples/l1_links.rs) |
| Multicast vs unicast (128 KiB → 119 tiles) | Hardware rectangle multicast | **3,252 cycles** vs **251,667 cycles** (77.4×) | [`multicast.rs`](../examples/multicast.rs) |
| `ReduceScatter` (TRISC2 RVV vs scalar) | 120-tile `Mesh` collective | **~3.3×** faster with RVV combine | [`collectives.rs`](../examples/collectives.rs) |

### Compute engines (Matrix, SFPU, Baby RISC-V, TRISC2 RVV)

| Benchmark | Conditions | Result | Example |
| --- | --- | --- | --- |
| Matrix Engine L1 throughput | K = 1,024, 6 formats / 13 configs | **99.2–99.8%** of MVMUL issue ceiling | [`matrix.rs`](../examples/matrix.rs) |
| SFPU `sfpu!` / `sfpu_loop!` | 1,024 MAD (generated vs hand-written) / 16,384 independent | **1,124 cycles** (parity) · **1.006 cycles/MAD** | [`sfpu_bench.rs`](../examples/sfpu_bench.rs) |
| Matrix + SFPU concurrent overlap | BF16 HiFi4, port-spread, single tile / 120 tiles | **1.714×** (1 tile) · **1.055×** (120 tiles) vs serial | [`matrix_sfpu_overlap.rs`](../examples/matrix_sfpu_overlap.rs) |
| BRISC prefetch + TRISC1 SFPU overlap | 8-bank read + independent SFPU compute | **444.86 µs** overlapped vs **833.50 µs** serial | [`overlap.rs`](../examples/overlap.rs) |
| TRISC2 RVV vs scalar | 4,096-element L1 `u32` add | **5.00×** speedup | [`rvv.rs`](../examples/rvv.rs) |
| Baby RISC-V Zba/Zbb | `rotate` inner loop | **5.00 cycles/iter** vs **7.00** (base RV32IM) | [`cycles.rs`](../examples/cycles.rs) |

### FP64 Ozaki GEMM and numerical accuracy

All throughput figures below are medians of 3 runs at M = N = 23,040, K = 19,456 (`20,656,108,339,200` FP64-equivalent FLOPs, seed 42, 192-row schedule, 1 repair per run; [`examples/ozaki_rust_bench.rs`](../examples/ozaki_rust_bench.rs)):

| Implementation | Input layout | Elapsed (ms) | FP64-equiv TFLOP/s |
| --- | --- | ---: | ---: |
| Pure-Rust `Guarded` (`matmul_rust_ozaki`) | Pre-packed (`Left`/`Right`) | **954.23** | **21.65** |
| Assembly `Guarded` (default `matmul`) | Pre-packed (`Left`/`Right`) | **960.23** | **21.51** |
| Pure-Rust `Guarded` (`matmul_rust_ozaki`) | Auto-repack from `Tiled` | **983.89** | **20.99** |
| Assembly `Guarded` (default `matmul`) | Auto-repack from `Tiled` | **987.82** | **20.91** |

- **Adversarial accuracy (54 cases, K ∈ {1024, 19456, 32768}, 13,824 elements):** `Exact` matched exact CPU rounding bit-for-bit (54/54). `Guarded` matched 12,231 / 13,824 elements (1,593 differences, max 263 ULP on `disjoint_peaks_25`, K = 32,768), with pure-Rust and assembly schedules producing identical outputs and repair counts.
- **Panel-encoding reuse (`bind_right`):** Fixed 15,360-column right operand reduced elapsed time from **17.031 ms** to **14.277 ms** ([`examples/reuse.rs`](../examples/reuse.rs)).
- **Repair scaling:** Forcing ~1.97M repairs at K = 1,024 took **339.52 ms** ([`examples/corrections.rs`](../examples/corrections.rs)).

### Tensor ops, MoE, and SiFive X280

| Benchmark | Conditions | Result | Example |
| --- | --- | --- | --- |
| Top-2 MoE block (10/16 experts) | 8 tokens, VRAM-resident vs `O_DIRECT` NVMe | **190.08 ms** (VRAM) · **196.81 ms** (NVMe) · 0 B implicit transfer | [`moe_block.rs`](../examples/moe_block.rs) |
| FP64 LayerNorm (1,024 × 1,024) | 5-hart fused vs split | **10.099 ms** (fused) vs **19.594 ms** (split) | [`normalize.rs`](../examples/normalize.rs) |
| FP64 exact row sum (512 × 4,096) | Auto schedule | **4.353 ms** | [`reduce_bench.rs`](../examples/reduce_bench.rs) |
| X280 empty job round-trip (hart 0, 16 cores booted) | Polling vs WFI | **7.54 µs** (poll) · **11.00 µs** (WFI) | [`x280.rs`](../examples/x280.rs) |
| Hybrid X280 + Tensix FP64 (1,024 × 1,024) | `Exp` / `Gelu`, 2,136 runs matched Tensix bit-for-bit | **7.351 ms** (`Exp`) · **11.988 ms** (`Gelu`) | [`x280_tensor.rs`](../examples/x280_tensor.rs) |
| X280 4-cluster GDDR6 copy (4 MiB/cluster) | DMA vs direct RVV vs `Auto` (LIM-staged RVV) | **0.848** / **2.985** / **4.953 GB/s** | [`x280_dma.rs`](../examples/x280_dma.rs) |

## Reproducing headline benchmarks

Run from the repository root with exclusive access to `/dev/tenstorrent/0`:

```sh
# 1. Dispatch latency (--all-features requires riscv64gc-unknown-none-elf)
cargo build --locked --release --all-features \
    --example launch_default --example launch_tensor --example launch_batch
./target/release/examples/launch_default --rounds=11 --trials=58
./target/release/examples/launch_tensor --trials=111
./target/release/examples/launch_batch --trials=69

# 2. GDDR6 streaming and in-VRAM copy (256 MiB per bank = 2 GiB total)
cargo run --release --locked --example gddr -- --mib=256 --trials=256
cargo run --release --locked --example gddr_copy -- --west --mib=256 --trials=129

# 3. Top-2 MoE block in VRAM
cargo run --release --locked --example moe_block -- --in-vram --check-stages
```

For NVMe streaming, supply an empty directory on an `O_DIRECT` + `O_TMPFILE` filesystem:

```sh
mkdir /var/tmp/tt-bare-moe-bench
cargo run --release --locked --example moe_block -- --dir=/var/tmp/tt-bare-moe-bench --check-stages
rmdir /var/tmp/tt-bare-moe-bench
```

See [HARDWARE.md](../HARDWARE.md) for documented NoC stall boundaries and endurance findings.
