# Using the SiFive X280 Cores on P150a

The Blackhole P150a includes four SiFive X280 clusters (16 RV64GCV cores total). Support is opt-in behind `--features x280`; ordinary Tensix workloads do not require booting the X280 clusters or installing the RV64 target.

When booted, `tt-bare` installs a 434-byte bare-metal monitor on each core. After finishing a job, each core returns to the monitor loop and waits for the next submission, persisting across host process exits until the card is reset.

> [!CAUTION]
> **Irreversible cluster release and shared clock control.**
> - Releasing an X280 cluster from reset can be done **only once** per card boot; returning clusters to reset requires a full card reset (`tt-smi -r 0`), which destroys all running work and GDDR6 contents on the card.
> - Increasing L3 `WayEnable` is likewise one-way until card reset. Boot configurations reject setting all 16 ways to L3 because doing so removes the LIM holding the monitor (ECC priming temporarily enables all 16 ways while all clusters are in reset).
> - **PLL4 is shared across all clusters.** Stop any management or telemetry daemons before running `prime` or `boot`, and never interrupt `prime` or `boot` while they are modifying PLL4.
> - All procedures below assume exclusive access to PCI index 0 (`/dev/tenstorrent/0`).

## 1. Prerequisites and build

```sh
rustup target add riscv64gc-unknown-none-elf
cargo build --locked --release --features x280 --examples --bin tt-bare
```

The management CLI example is built at `target/release/examples/x280`.

## 2. Inspect current card state

Always inspect state first before modifying any cluster:

```sh
X280=target/release/examples/x280
"$X280" status
```

`status` prints cluster bitmasks and register values in hexadecimal (the leading telemetry frequency is decimal MHz).

Choose your next step based on the observed state:

| Observed state (`status`) | Action |
| --- | --- |
| `running == 0`, `primed` does **not** cover all active clusters | Run `"$X280" check`, then follow [Step 3A: Prime ECC](#3a-prime-lim-ecc) |
| `running == 0`, `primed` covers all active clusters | Run `"$X280" check`, then proceed to [Step 3B: Boot clusters](#3b-boot-clusters) |
| `running != 0`, compatible `tt-bare` monitor already loaded | Proceed to [Step 4: Attach](#4-attach-to-a-running-monitor) |
| `running != 0`, unknown image or unresolved in-flight work | Stop; do not overwrite. See [Section 8: Recovery](#8-memory-map-and-recovery) |

`"$X280" check` requires all clusters to be in reset (`running == 0`) and fails if any cluster is already running. It performs a read-only 2.5-second watch for other processes opening or closing the device, though it cannot detect processes that already hold the device open or open it afterward.

## 3. Initialize and boot

### 3A. Prime LIM ECC

Run this only while all X280 clusters are in reset:

```sh
"$X280" prime
```

`prime` lowers all active clusters to 200 MHz (verifying each register readback), raises `WayEnable` to initialize 128 KiB from the Zero Device, and restores the original PLL4 settings.

If `prime` returns a non-zero mask, close all handles, verify the target card with `tt-smi -ls`, reset card 0 with `tt-smi -r 0`, and re-run `"$X280" status` to confirm `primed` before continuing.

### 3B. Boot clusters

Boot cluster 0 only (`mask = 1`) or all 16 cores across 4 clusters (`mask = 15`):

```sh
"$X280" boot 15
```

Optional trailing flags:
- `wfi` — wait for interrupt instead of polling (default: polling).
- `l3-15` — configure 15 L3 ways (default: 1 way). L3 ways cannot be reduced without a card reset.

## 4. Attach to a running monitor

From any subsequent host process:

```sh
"$X280" attach
"$X280" jobs timing.csv
```

`attach` verifies the resident monitor binary, entry vector, ABI version, generation, and sequence number. It refuses to overwrite a mismatched image.

When finished with X280 experiments and ready to return the card to a clean state, confirm exclusive ownership, reset the card, and run the Tensix self-test:

```sh
tt-smi -r 0
./target/release/tt-bare demo
```

## 5. Writing and submitting X280 jobs

`#[tt_bare::x280]` cross-compiles a standalone `fn(u64) -> u64` for `sifive-x280` (use `#[tt_bare::x280(scalar)]` for generic RV64GC comparison, or `#[tt_bare::x280(no_jump_tables)]` to enable direct-call static stack auditing). Set `TT_BARE_EMIT_DIR` during compilation to inspect the generated Rust, assembly, and ELF output.

```rust,ignore
use tt_bare::Device;

#[tt_bare::x280]
fn twice(x: u64) -> u64 {
    x.wrapping_mul(2)
}

fn main() -> tt_bare::Result<()> {
    let mut dev = Device::open()?;
    let mut x280 = dev.attach_x280()?;
    let answer = unsafe { x280.run(0, twice(), 21)? };
    assert_eq!(answer, 42);
    Ok(())
}
```

### ABI and safety rules

- **ABI:** Each job accepts one `u64` argument and returns one `u64`. Never pass host pointers. Place buffer descriptors in per-cluster LIM via `write_data`; `read_data` rejects access while the cluster has uncollected jobs.
- **Concurrency and tickets:** The same job image can be submitted to multiple cores concurrently. `wait` checks generation and sequence numbers and invalidates the ticket on collection. A timeout does not overwrite running code; after reconnecting, inspect `pending()` and collect remaining tickets.
- **Unsafe contract:** X280 jobs execute in M-mode with unrestricted card access. The caller must guarantee stack bounds (3,968 B budget after the 128 B monitor reserve), valid memory ranges, cross-core synchronization, and DMA completion.
- **NoC windows and caches:** `map_window` configures cluster-shared 2 MiB or 128 GiB windows over NoC 0 Strict AXI and returns an uncached physical address. When using cached mappings, never alias the same cache line across different attributes, and flush before handing data to another writer.

See [`examples/x280.rs`](../examples/x280.rs) and [`examples/x280_math.rs`](../examples/x280_math.rs).

## 6. Hybrid X280 and Tensix tensor execution

`unsafe` [`Session::x280_tensors(mask)`](../native/gemm/resident/x280_tensor.rs) attaches to running monitors (bit `i` selects cluster `i / 4`, core `i % 4`) and executes FP64 unary (`Exp`, `Log`, `Sqrt`, `Gelu`) and normalization (`Softmax`, `LayerNorm`, `RmsNorm`) operations on VRAM-resident tensors. The caller must guarantee exclusive ownership of the booted clusters, large TLB windows `0..=7`, job memory, and LIM data areas, and ensure prior DMA/jobs are complete with no stale cache aliases.

- `set_auto_split()` splits rows between Tensix and X280 RVV based on empirical thresholds for 16-core `Inputs` mode (256–8,192 rows, 512–2,048 columns along the last axis).
- `set_tensix_rows(rows, schedule)` manually assigns leading 128-row blocks to Tensix while leaving at least one row for X280 (`0` disables splitting).
- `set_vectorized(false)` switches math evaluation to scalar while retaining RVV for transfers.

| `X280TensorCache` | Scratch space | Tensor inputs / outputs |
| --- | --- | --- |
| `Lim` | Per-core LIM (16 KiB) | Uncached |
| `Work` | Cached local GDDR6 | Uncached |
| `Inputs` | Cached local GDDR6 | Cached inputs, uncached output |
| `InputsAndOutput` | Cached local GDDR6 | Cached inputs and output |

Cached matrix bases must be 4 KiB-aligned; each core processes all four rows sharing a page and flushes prefetched pages. Vectors must use `Lim` or `Work`. Re-configure the engine if any intervening operation alters monitors or shared windows. See [`examples/x280_tensor.rs`](../examples/x280_tensor.rs) and [`examples/x280_auto.rs`](../examples/x280_auto.rs).

## 7. GDDR6 and LIM copies

Booted clusters can copy asynchronously within their local GDDR6 bank or between GDDR6 and LIM via `X280CopyPlan` ([`examples/x280_dma.rs`](../examples/x280_dma.rs)):

```rust,ignore
use std::time::Duration;
use tt_bare::{X280Address, X280CopyMethod, X280CopyPlan};

let plan = X280CopyPlan::between(
    X280Address::Local(0x1000_0000),
    X280Address::Lim(4096),
    16384,
)?
.using(X280CopyMethod::Dma)?;
let ticket = unsafe { x280.submit_copy(0, plan)? };
let report = x280.wait_copy(&ticket, Duration::from_secs(1))?;
assert_eq!(report.plan.bytes(), 16384);
```

- `X280Address::Local` offsets into the cluster's local GDDR6 bank (banks `5, 6, 7, 7` for clusters `0..4`, range `64 MiB..4,000,000,000 B`). `X280Address::Lim` spans `64..65536 B` relative to `X280::DATA` (the first 64 B hold arguments).
- `Auto` selects direct RVV for short or LIM-endpoint copies and LIM-staged RVV (up to 60 KiB starting at `X280::DATA + 4096 B`, i.e., `0x0801_1000`) for in-bank copies over 1 KiB. Manual methods: `Rvv`, `Staged(bytes)`, `Dma`. Across 4 clusters copying 4 MiB each in-bank, `Auto` measured **4.95 GB/s** aggregate.
- `x280.copy_group(plans, timeout)` runs up to four cluster copies concurrently and rejects overlapping writes or read/write dependencies on shared bank 7 (concurrent read-only sharing is allowed). Copies run on hart 0 of each cluster (global hart index `4 * cluster`, i.e., `0`, `4`, `8`, or `12`).
- **Timeouts:** A wait timeout does **not** cancel an in-flight copy. Re-wait using the same ticket (or `pending()` → `ticket(4 * cluster)` → `finish_copy` after reconnect). Never reuse buffers until completion is confirmed; if a DMA controller cannot be confirmed idle, reset the card.

## 8. Memory map and recovery

| LIM address range | Contents |
| --- | --- |
| `0x0800_0000..0x0800_0800` | 434 B resident monitor (reset, RNMI, and RNMI-exception vectors at offset 0) |
| `0x0800_0800..0x0800_0810` | Initialization marker and bounds (read-only) |
| `0x0800_1000..0x0800_1400` | 4 × 64 B per-core mailboxes, wait mode, isolation flags, trap record |
| `0x0800_2000..0x0800_6000` | 4 × 4 KiB stacks |
| `0x0800_8000..0x0801_0000` | Shared job code (`fence.i` executed before entry) |
| `0x0801_0000..0x0802_0000` | 64 KiB shared data area |

**Mailbox protocol:** The host writes arguments and sequence number, reads back to confirm visibility, then publishes `Ready`. The monitor transitions to `Running`, writes result and completion sequence, then publishes `Done`. Under `WFI`, cores clear `MSIP` and re-check `Ready` to avoid missed wakeups.

**RNMI recovery:** `"$X280" recover`, `disconnect`, and `collect` exercise infinite loops, exceptions, and host disconnects. RNMI aborts the active job; a new generation is resumed **only** when the core is confirmed to have no pending external writes. Otherwise the core is marked isolated and a full card reset is required. [`examples/x280_interrupt.rs`](../examples/x280_interrupt.rs) intentionally triggers this isolated state and should be run separately from normal tests.

For offline monitor verification under `qemu-riscv64` (1,000 valid jobs and 5 rejected requests without hardware), run [`tools/check-x280`](../tools/check-x280).

## References

- [Tenstorrent Blackhole L2CPU Tile documentation](https://github.com/tenstorrent/tt-isa-documentation/tree/main/BlackholeA0/L2CPUTile)
- [tt-metal experimental X280 bring-up](https://github.com/tenstorrent/tt-metal/tree/d4d16dd690418d7c5cd6a9de8c3f178504df12c4/tt_metal/fabric/experimental/x280) (referenced for ECC priming and PLL4 control)
- [Benchmarks](../benches/README.md)
