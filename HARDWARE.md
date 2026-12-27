# Blackhole P150a Hardware Notes

This document records the hardware and Linux kernel-driver (KMD) behavior that `tt-bare` relies on. It covers PCIe TLB windows, write ordering and completion, Tensix reset semantics, NoC routing and deadlock boundaries, Matrix/SFPU overlap, host storage paths, and known differences between Blackhole silicon and `ttsim`.

Where a claim comes from published documentation, it cites the pinned commit. Normative rules enforced by `tt-bare` are separated from silicon observations and unresolved questions. See [benches/README.md](benches/README.md) for benchmark methodology and reproduction commands.

## Scope and verified environment

All silicon measurements referenced here were collected on a single Tenstorrent Blackhole P150a card running firmware `19.17.2.0` with Tenstorrent Linux KMD `2.13.0` on x86-64 Linux.

## Rules at a glance

| Area | Implementation rules and caller responsibilities | Consequence if violated | Reference |
| --- | --- | --- | --- |
| PCIe TLB mapping | Keep WC (code/data) and UC (MMIO/reset) on separate windows; map only required pages | Window exhaustion or slow/broken readback | [PCIe TLB windows](#1-pcie-tlb-windows-and-host-delivery) |
| Multicast delivery | Partition arbitrary tile sets into disjoint gap-free rectangles; do not rely on non-rectangular hardware broadcast fields | Silent loss of target tiles | [Delivery and targeting](#1-pcie-tlb-windows-and-host-delivery) |
| Write completion | Never infer arrival of a 64 B line from its final word alone; rely on PCIe ordering, fences, and image/argument checks | Stale or partially written kernel image | [Write ordering](#2-write-ordering-and-completion) |
| Soft reset | Require kernels to finish outstanding NoC writes and wait states before returning; do not rely on reset to quiesce in-flight traffic | Corruption or stuck wait-gate state on next launch | [Reset semantics](#3-reset-and-kernel-switching) |
| NoC concurrency | Separate read and write NoCs (`Read0Write1`) for 120-tile GDDR6 traffic; cap same-NoC paths to 48 workers with single-packet write drain | NoC stall or PCIe configuration loss | [NoC deadlock boundaries](#5-known-noc-stall-conditions-and-pcie-faults) |
| PCIe fault handling | Stop all BAR accesses immediately if PCIe config space reports lost memory decode or missing device ID | Host bus faults / system instability | [PCIe configuration loss](#5-known-noc-stall-conditions-and-pcie-faults) |

## 1. PCIe TLB windows and host delivery

### TLB window layout

- **Specification:** On Blackhole, BAR0 exposes 202 2 MiB TLB windows (`0..=201`, with window `201` reserved by KMD), and BAR4 exposes 4 GiB windows (`202..=209`, availability depends on system configuration). See [HostToDeviceTLBs.md][tlb-spec], [KMD definitions][kmd-defs], and [KMD init][kmd-init].
- **Implementation:** [`native/device/windows.rs`](native/device/windows.rs) keeps one permanent UC window and one permanent WC window for normal operations, and may pin up to 199 additional BAR0 windows (reduced by any windows held by other clients). Each launch window maps only from offset 0 through the required pages ([KMD mmap][kmd-mmap]). If BAR0 windows are exhausted, `tt-bare` borrows BAR4 windows for individual L1 transfers and maps only the first 64 KiB.

### Rectangular multicast and receiver verification

- **Specification:** The first 32 hardware TLB windows have extra non-rectangular broadcast fields, which KMD `2.13.0` zeroes ([KMD config][kmd-cfg]) and `ttsim` treats as unimplemented ([ttsim BAR0][ttsim-bar0]). Broadcast destination filtering depends on NoC 0 coordinates, coordinate translation, and exclusion masks ([Broadcast receivers][noc-bcast], [ttsim routing][ttsim-route]).
- **Implementation:** `tt-bare` splits any selected tile subset into disjoint gap-free rectangles so no unselected tile is written. At startup, [`native/device/topology/receivers.rs`](native/device/topology/receivers.rs) queries NoC 0 coordinates, translation state, clock state, and exclusion masks from silicon rather than hardcoding the disabled-column layout used by single-chip `ttsim` ([ttsim tile.cpp][ttsim-cols]). Routers in harvested/disabled columns still participate in transit routing.

## 2. Write ordering and completion

- **Specification:** With default ordering (posted writes disabled, linked disabled), PCIe completes an AXI write only after receiving NoC acknowledgements from all destinations ([Blackhole NoC ordering][bh-order], [PCIe interaction][wh-pcie]). Within a single 64 B L1 line, writes split into four 16 B lanes with no ordering guarantee between lanes.
- **Implementation:** `tt-bare` groups non-overlapping WC writes to pinned windows, issues a host fence, and reads completion state through a separate unicast window (never through a multicast window). Because observing the final word of a 64 B write does not prove earlier words arrived, `tt-bare` combines PCIe write ordering with image-boundary/descriptor checks in [`macros/src/ticket.rs`](macros/src/ticket.rs). Full L1 image readback (excluding ARC-reserved `0x10..0x1f`) is exercised by [`examples/launch_integrity.rs`](examples/launch_integrity.rs).
- **Clean device and memory initialization:** Whenever X280 is inactive, `Device::open()` (and `Device::clean()`) runs [`native/device/clean.rs`](native/device/clean.rs) (~140 ms). After verifying all 120 tiles are in `STOP` (`0x47800`) with zero active NIU commands or outgoing writes, it restores `NIU_CFG_0` bit 15 (GDDR6 AXI subordinate mode) across all 24 DRAM endpoints, clears all 16 NIU transaction-ID counters and RTZ state, pulses a safe Tensix soft reset (`0x00ff_fbff`, strictly excluding FPU bit 10 to avoid the Blackhole `Dst` write erratum), restores `DEST_CG_CTRL` (`0xffff_ff01`), and runs a parallel 120-tile scrub kernel to zero `Config[0/1]`, `ThreadConfig[0..2]`, semaphores, ADCs/RWCs, `Dst`, `SrcA`/`SrcB`, SFPU state (restoring `LReg[11..14]` reset constants), NIU command lanes, application L1 (`0..0x10`, `0x20..0x180000`, preserving ARC-reserved `0x10..0x20`), and all eight GDDR6 banks (`64 MiB..4,000,000,000`). This removes both cold-boot residue and leftover TT-NN / TT-Metalium state without requiring `tt-smi -r`.

## 3. Reset and kernel switching

- **Specification:** Holding a Tensix tile in soft reset (`0x47800`) prevents new RISC-V instruction issue and invalidates the instruction cache on release, but does **not** guarantee completion of in-flight NoC writes or full clearing of Tensix execution/wait-gate state ([SoftReset.md][soft-reset]).
- **Implementation:** Every kernel is responsible for draining its own NoC writes and wait-gate state before returning. [`native/device.rs`](native/device.rs) collects completion results, asserts reset, and confirms stop state on the final target tile. Calling `verify_idle(tiles)` checks PCIe state and reads the soft-reset register of every selected worker.
- **Code reuse:** Only verified read-only images (with empty `.data` and `.bss`) are tracked per tile so they can be reused without uploading the image again. The one-shot startup probe ([`native/device/probe.rs`](native/device/probe.rs)) exits before normal execution; no resident dispatcher stays running between launches. Repeated launch and kernel-switch benchmarks include full reset cycles.

## 4. On-chip network bandwidth and routing

- **Specification:** Each Blackhole NoC link carries 64 B/cycle per direction, with 9 cycles between adjacent routers and ~5 cycles between each NIU and its local router ([NoC README][noc-readme], [RoutingPaths.md][noc-paths]). At 1.35 GHz, raw single-link ceiling is 86.4 GB/s; for a 16 KiB packet (1 header flit + 256 data flits), theoretical payload ceiling is `86.4 × 256 / 257 ≈ 86.06 GB/s`.
- **Observations:**
  - **L1-to-L1 direct transfers:** Single adjacent-pair write reached **85.95 GB/s** (read **85.62 GB/s**). Across all 120 tiles reading from both column neighbors on both NoCs, aggregate L1 bandwidth reached **18.56 TB/s** without touching GDDR6. By contrast, a 6-hop row-stride pattern dropped to **1.21 TB/s** for the same volume ([`examples/l1_links.rs`](examples/l1_links.rs)).
  - **Concurrent L1 + GDDR6 traffic:** 112 tiles transferring L1-to-L1 (224 TiB total, both NoCs) concurrently with 8 tiles copying GDDR6 (3 TiB total, directionally split NoCs) completed 4,096 launches without error.
  - **GDDR6 streaming and copy:** Separating read and write NoCs on the measured per-bank routes reached **510.51 GB/s** read, **510.59 GB/s** write, and **253.18 GB/s** copy (98.9% of the theoretical 256 GB/s payload ceiling). Forcing a single outstanding packet on small worker sets or assigning separate GDDR6 ports to reads and writes degraded throughput.
  - **Path reservation hazard (`NOC_CTRL` bit 8):** A reserved multicast rejected two or more hops from the sender due to virtual-channel contention can drop flits and hang the NoC ([MemoryMap.md][noc-memmap], [ttsim BH-85 note][ttsim-bh85]). Neither PCIe multicast nor device-side [`q.multicast`](device/dataflow.rs) sets bit 8; callers remain responsible for keeping concurrent multicast trees link-disjoint on the same virtual channel.

## 5. Known NoC stall conditions and PCIe faults

### Unicast mixed read/write stalls on a single NoC

- **Observations:**
  - When all 120 tiles issued both GDDR6 reads and writes over NoC 1 simultaneously, execution stalled with 237 outstanding transactions across 86 tiles after 30 seconds; PCIe config space and ARC heartbeat remained intact.
  - Pinning requests to VC 1 passed an initial 1,040-launch test but stalled on launch 28 of an extended endurance test. VC pinning alone is not sufficient to lift concurrency limits.
  - Separating reads and writes onto distinct GDDR6 ports on NoC 1 completed 7.5 TiB cleanly. With both directions sharing two ports, 1-read / 4-write in-flight still stalled, whereas 4-read / 1-write completed 7.5 TiB.
  - Additional 120-tile mixed-traffic tests stalled across 1-port (split VC, depth 8), 2-port, and 3-port (default VC, depth 4) configurations on both `x = 7` and `x = 16` GDDR6 endpoints, leaving unsent read responses and missing write ACKs on the same GDDR6 side.
- **Implementation:** Automatic selection in [`native/gemm/resident/view.rs`](native/gemm/resident/view.rs) uses directional separation (`Read0Write1`, up to 120 tiles, 1 initiator per tile). When a caller explicitly requests a single NoC for both directions, `view.rs` caps host-staged waves to 48 concurrent workers, while [`device/stream_io.rs`](device/stream_io.rs) and [`device/gddr_stream.rs`](device/gddr_stream.rs) drain writes to depth 1. With directional separation, cast and transpose views completed 3,072 launches at 120-tile concurrency cleanly, and sustained default transfers passed 32 TiB.
- **Unresolved:** The exact internal router or GDDR6-endpoint deadlock trigger has not been isolated.

### PCIe configuration loss

- **Observation:** In one experimental 120-tile mixed-NoC activation test (prior to the concurrency cap), the card lost its PCIe configuration space (device ID / memory decode). ARC watchdog timeout is a candidate cause, though the saved ARC PC pointed to a routine GDDR6 management read that also appears during healthy operation.
- **Implementation:** [`native/device/pci.rs`](native/device/pci.rs) checks PCIe device ID and memory-decode state via `PciState::read()` and immediately aborts further BAR accesses if configuration is lost. `tt-bare` never triggers an automatic card reset. For correlated PCIe/AER/ARC-heartbeat monitoring during stress tests, see [`examples/pci_watch.rs`](examples/pci_watch.rs).

## 6. Matrix/SFPU concurrency and NVMe topology

- **Matrix + SFPU overlap:** In a BF16 HiFi4 overlap test across 120 tiles ([`examples/matrix_sfpu_overlap.rs`](examples/matrix_sfpu_overlap.rs)), interpreting FPU performance counters as `MATRIX + SFPU - MATH` yielded 0 overlap cycles serially and 1,536 overlap cycles across all 720 samples in concurrent mode (13.61 µs resident compute vs 114.26 µs including GDDR6 transfer at 413.0 GB/s). Attributing the remaining wait cycles between GDDR6 and NoC requires additional profiling.
- **NVMe-to-GDDR6 P2P:** On the tested host, the NVMe drive (WD SN850X) and P150a sit on separate PCIe root ports (IOMMU groups 15 and 22, no shared PCIe switch). No standard Linux NVMe path imported the card's DMA-BUF, so direct SSD-to-GDDR6 P2P remains unproven; `tt-bare` streams `O_DIRECT` files through pinned host RAM via `HostDma` ([`examples/nvme_stream.rs`](examples/nvme_stream.rs)). `Device::export_gddr` has been verified through DMA-BUF export and release ([`examples/peer_windows.rs`](examples/peer_windows.rs)).

## 7. Differences between silicon and `ttsim`

- **Limitations of `ttsim`:** As documented in [`ttsim`'s README][ttsim-readme], simulator cycle counters and timing do not reflect silicon performance. In addition, `ttsim` does not reproduce BH-85 multicast hangs and rejects `NOC_CTRL` bit 16 (Y-first multicast routing; [ttsim tile.cpp][ttsim-bh85]), which was tested directly on silicon.
- **Cross-validation scope:** [`native/device/broadcast/destinations.rs`](native/device/broadcast/destinations.rs) runs the same destination-set suite on both silicon and `ttsim`, verifying 11,550 tile subsets (all full rectangles plus 1- and 2-tile exclusions) including untouched tiles. Normal builds and hardware runs have zero dependency on `libttsim.so`; simulator tests run only via [`tools/check-ttsim`](tools/check-ttsim).

[tlb-spec]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/BlackholeA0/PCIExpressTile/HostToDeviceTLBs.md
[kmd-defs]: https://github.com/tenstorrent/tt-kmd/blob/bfdd0333462c38e05c360386734d56c9f822bcf1/blackhole.c#L26-L46
[kmd-init]: https://github.com/tenstorrent/tt-kmd/blob/bfdd0333462c38e05c360386734d56c9f822bcf1/blackhole.c#L705-L735
[kmd-mmap]: https://github.com/tenstorrent/tt-kmd/blob/bfdd0333462c38e05c360386734d56c9f822bcf1/memory.c#L1668-L1758
[kmd-cfg]: https://github.com/tenstorrent/tt-kmd/blob/bfdd0333462c38e05c360386734d56c9f822bcf1/blackhole.c#L176-L211
[ttsim-bar0]: https://github.com/tenstorrent/ttsim/blob/71a685c91f864223682680df021f779042f7135d/src/pcie.cpp#L640-L645
[ttsim-route]: https://github.com/tenstorrent/ttsim/blob/71a685c91f864223682680df021f779042f7135d/src/pcie.cpp#L265-L349
[ttsim-cols]: https://github.com/tenstorrent/ttsim/blob/71a685c91f864223682680df021f779042f7135d/src/tile.cpp#L40-L48
[ttsim-bh85]: https://github.com/tenstorrent/ttsim/blob/71a685c91f864223682680df021f779042f7135d/src/tile.cpp#L1395-L1421
[ttsim-readme]: https://github.com/tenstorrent/ttsim/blob/71a685c91f864223682680df021f779042f7135d/README.md#numerical-accuracy-timing-and-ordering
[noc-bcast]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/BlackholeA0/NoC/README.md#broadcast-receivers
[noc-readme]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/BlackholeA0/NoC/README.md#L69-L80
[noc-paths]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/BlackholeA0/NoC/RoutingPaths.md
[noc-memmap]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/BlackholeA0/NoC/MemoryMap.md#noc_ctrl
[bh-order]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/BlackholeA0/NoC/Ordering.md
[wh-pcie]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/WormholeB0/NoC/Ordering.md#interaction-with-pcie
[soft-reset]: https://github.com/tenstorrent/tt-isa-documentation/blob/892cadf549428e709b2585c863eec08e28268bc7/BlackholeA0/TensixTile/SoftReset.md#L114-L119
