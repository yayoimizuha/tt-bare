# Roadmap

`tt-bare` is at version `0.1.0`. The core Tensix kernel compiler, host runtime, VRAM-resident tensor engine, FP64 Ozaki GEMM paths, collective communication primitives, and optional X280 monitor all run on Blackhole P150a hardware, but the public API is still evolving and may change between releases.

## Current priorities

### 1. On-chip network reliability

Mixed high-concurrency reads and writes on a single NoC have produced reproducible stalls on silicon, and one experimental full-concurrency run also triggered PCIe configuration loss (see [HARDWARE.md](HARDWARE.md)). Until the root cause is isolated, `tt-bare` keeps directional NoC separation as the default and retains conservative concurrency and write-window limits for same-NoC paths.

### 2. Numerical accuracy

- Characterize the remaining precision gap in `Mode::Accu` across adversarial inputs.
- Expand documentation of the exact numerical guarantees and repair-cost tradeoffs across `Fast`, `Accu`, `Guarded`, and `Exact`, as well as between the assembly and pure-Rust (`ozaki_rs`) Guarded schedules.

### 3. Real-world workload validation

- Exercise the Top-2 MoE pipeline across a wider range of token counts, expert counts, and routing skews, measuring the overlap between explicit host/NVMe weight uploads and device compute.
- Validate the autotuner (`Tuner::tune`) and hybrid X280/Tensix dispatch policies on unseen matrix shapes outside the initial calibration set.

### 4. Ergonomics and documentation

- Organize runnable examples by learning path and add dedicated subsystem guides (kernels, tensors, dataflow, profiling).
- Keep host-side verification (`cargo test`, `tools/check-build`, `tools/check-roles`, `tools/check-compiler`) fast and reproducible.

## Longer-term investigations

- Direct NVMe-to-GDDR6 peer-to-peer transfers (currently unproven on the tested host PCIe/IOMMU topology; see [HARDWARE.md](HARDWARE.md)).
- Expanding the pure-Rust Ozaki GEMM implementation (`device/ozaki_rs/`) beyond `Guarded` to cover `Fast`, `Accu`, `Exact`, and panel-encoding reuse.
- Broader X280 command-graph scheduling patterns and cache-configuration policies.

## Out of scope for the `0.1.x` series

- Multi-card execution or distributed multi-host fabrics.
- Non-Linux hosts or Tenstorrent architectures other than Blackhole P150a.
- Integration with TT-NN or TT-Metalium.
- Automatic whole-graph fusion or compiler-level memory planning.
