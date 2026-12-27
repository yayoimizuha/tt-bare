#![no_std]
extern crate alloc;
extern crate self as tt_bare;
#[cfg(test)]
extern crate std;
use alloc::{string::String, vec};
use core::time::Duration;
pub use tt_bare_macros::{kernel, sum_kernel, tensix_seq, tile, worker};

#[derive(Debug)]
pub struct Error(String);
impl Error {
    pub fn other(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}
impl core::error::Error for Error {}
impl From<rustix::io::Errno> for Error {
    fn from(e: rustix::io::Errno) -> Self {
        Self(alloc::format!("{e}"))
    }
}
pub type Result<T> = core::result::Result<T, Error>;

#[cfg(feature = "x280")]
#[path = "device/x280/policy.rs"]
pub mod offload;
#[cfg(feature = "x280")]
pub use device::{
    X280, X280Address, X280Config, X280CopyMethod, X280CopyPlan, X280CopyReport, X280CopyTicket,
    X280Job, X280Prefetch, X280Target, X280Ticket, X280Trap, X280Window,
};
#[cfg(feature = "x280")]
pub use tt_bare_macros::x280;

/// Exact binary64 product accumulation, shared with X280 jobs.
#[cfg(any(feature = "x280", test))]
#[path = "../device/exact_dot.rs"]
pub mod exact;
#[cfg(test)]
#[path = "../device/math.rs"]
mod math;
#[cfg(test)]
mod math_tests;
#[cfg(test)]
mod replay_tests;

mod formats {
    include!("../device/dtype.rs");
    include!("../device/storage.rs");
    #[cfg(test)]
    mod tests;
}
pub use formats::{BfpRounding, Block16, DType, Order, Placement, Storage};
mod gemm;
pub use gemm::resident::{
    BatchReport, Binary, CastReport, Element, ElementwiseReport, ExactBatchReport, FixedMatmul,
    FixedOperand, IndexOp, IndexPlan, MatmulPlan, Network, Normalization, NormalizationPlan,
    NormalizationReport, Operand, PreparedBatch, PreparedIndex, PreparedReduction, PreparedSum,
    ReduceOp, Reduction, ReductionPlan, ReductionReport, StoragePlan, SumKernel, SumPlan,
    SumReport, TypedTensor, Unary, View,
};
pub use gemm::{
    GemmCost, GemmCounters, GemmLimit, GemmProfile, GemmWork, Layout, Mode, Prepared, Report,
    Schedule, Session, Tensor, TileCycles, matmul,
};
mod device;
/// Blackhole event selectors shared with device kernels using tt::perf.
pub mod perf {
    include!("../device/perf.rs");
    #[cfg(test)]
    #[test]
    fn select_bounds() {
        for (bank, n) in [
            (Bank::THREAD, 59),
            (Bank::FPU, 3),
            (Bank::UNPACK, 18),
            (Bank::PACK, 5),
        ] {
            assert_eq!((0..512).filter(|&i| bank.event(i).is_some()).count(), n);
        }
        for i in 0..42 {
            assert_eq!(Event::l1(i, false).unwrap().selector(), i % 8);
            assert_eq!(Event::l1(i, true).unwrap().selector(), 256 + i % 8);
        }
        assert!(Event::l1(42, false).is_none());
        assert!(Event::l1(u32::MAX, true).is_none());
        assert!(Event::issued(3).is_none() && Event::stalled(u32::MAX).is_none());
    }
}
/// Layout and bounds checks shared with the device-side `tt` module.
pub mod dataflow {
    include!("../device/replay.rs");
    include!("../device/ranges.rs");
    include!("../device/niu.rs");
    include!("../device/mesh.rs");
    pub mod matrix {
        include!("../device/matrix.rs");
        include!("../device/summa.rs");
    }
    mod mapping {
        include!("../device/blocks.rs");
    }
    include!("../device/bindings.rs");
    #[cfg(test)]
    include!("../device/dataflow.rs");
    #[cfg(test)]
    include!("../device/batch_io.rs");
    #[cfg(test)]
    include!("../device/gddr_stream.rs");
}
pub use dataflow::{LoopStrategy, ReplayPlan, ReplaySpan, matrix};
#[cfg(feature = "x280")]
pub use device::Delegated;
pub use device::{
    AiClock, CompletionMode, Device, FileExtent, FileReport, FileSchedule, GddrCopy, GddrPath,
    HostDma, LaunchPacing, LaunchStats, LinkLoad, Memory, Node, PciState, PeerWindows,
    PreparedGddrCopy, PreparedKernel, Routes, SequenceReport, TILES, Tiles, Topology, Traffic,
};
pub use device::{ClockDecision, ClockLimit, Phase, Sample, Telemetry, Trace, X280Status};
pub use device::{
    CommandGraph, CommandQueue, Completion, Controller, Event, GraphRun, GraphTiming, JobInput,
    Until,
};
pub use device::{Publication, Worker, WorkerImage, WorkerMode};
pub use gemm::resident::{Binding, Kernel, KernelReport};
#[cfg(feature = "x280")]
pub use gemm::resident::{
    RefineCache, RefineReport, X280TensorCache, X280TensorEngine, X280TensorReport,
};

/// Called by the kernel attribute. Each tile gets one input and five outputs.
///
/// # Safety
/// The image must implement the mailbox protocol in macros/src/entry.rs.
#[doc(hidden)]
pub unsafe fn run_kernel(
    card: &mut Device,
    code: &[u8],
    input: &[u32; TILES],
) -> Result<[[u32; 5]; TILES]> {
    unsafe { run_kernel_on(card, Tiles::ALL, code, input) }
}
/// # Safety
/// Same mailbox ABI as run_kernel. Unselected tiles return zeros.
#[doc(hidden)]
pub unsafe fn run_kernel_on(
    card: &mut Device,
    tiles: Tiles,
    code: &[u8],
    input: &[u32; TILES],
) -> Result<[[u32; 5]; TILES]> {
    let mut boxes = vec![[0u32; 16]; TILES];
    for (tile, row) in boxes.iter_mut().enumerate() {
        row[2] = tile as u32;
        row[3] = input[tile];
    }
    unsafe { card.launch_on(tiles, code, 0xb000, &mut boxes, Duration::from_secs(3))? };
    Ok(core::array::from_fn(|i| boxes[i][4..9].try_into().unwrap()))
}

#[kernel]
fn scale(tile: u32, hart: u32, input: u32) -> u32 {
    (tile + input) * (hart + 1)
}

pub fn demo() -> Result<()> {
    let mut card = Device::open()?;
    let values = scale(&mut card, &[1; TILES])?;
    for (i, row) in values.iter().enumerate() {
        if *row != core::array::from_fn(|j| ((i + 1) * (j + 1)) as u32) {
            return Err(Error::other("hart result mismatch"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    // Both ignored tests repeatedly acquire the same exclusive device handle.
    pub(crate) static CARD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use super::*;
    use std::{println, vec::Vec};
    #[test]
    fn invalid_inputs() {
        assert!(matmul(&[f64::NAN], &[1.], 1, 1, 1, Mode::Fast).is_err());
        assert!(matmul(&[0.], &[1.], usize::MAX, 1, 1, Mode::Guarded).is_err());
        assert!(matmul(&[], &[], 1, 1, 1, Mode::Exact).is_err());
    }

    #[test]
    #[ignore = "requires exclusive access to P150a"]
    fn hardware() {
        let _card = CARD.lock().unwrap();
        device::tests::selection();
        demo().unwrap();
        let mut dev = Device::open().unwrap();
        for (m, k, n, mode) in [
            (17, 129, 13, Mode::Guarded),
            (17, 129, 13, Mode::Fast),
            (17, 129, 13, Mode::Accu),
            (17, 129, 13, Mode::Exact),
            (192, 1025, 181, Mode::Exact),
            (2561, 64, 17, Mode::Guarded),
        ] {
            let a: Vec<_> = (0..m * k).map(|x| (x % 23) as f64 - 11.).collect();
            let b: Vec<_> = (0..k * n).map(|x| (x % 19) as f64 - 8.).collect();
            let (out, report) = dev.matmul(&a, &b, m, k, n, mode).unwrap();
            println!("{mode:?} {m}x{k}x{n} {report:?}");
            for (i, value) in out.iter().enumerate() {
                let expected = (0..k)
                    .map(|j| a[i / n * k + j] * b[j * n + i % n])
                    .sum::<f64>();
                assert_eq!(*value, expected, "{mode:?} at {i}");
            }
        }
        gemm::resident::exact_windows(&dev.into_session()).unwrap();

        // Standalone download crosses both wave boundaries, with a
        // partial final block and unused pages in most banks.
        let (m, n) = (1281, 1537);
        let a: Vec<_> = (0..m).map(|i| i as f64 - 600.).collect();
        let b: Vec<_> = (0..n).map(|i| i as f64 - 700.).collect();
        let (out, _) = matmul(&a, &b, m, 1, n, Mode::Guarded).unwrap();
        for (i, &value) in out.iter().enumerate() {
            assert_eq!(value, a[i / n] * b[i % n]);
        }
    }
}

mod tune;
pub use tune::*;

#[cfg(test)]
mod tile_codegen {
    #[crate::tile(
        opt = "s",
        inline_threshold = 60,
        unroll_threshold = 0,
        lto = true,
        relax = true
    )]
    mod tuned_words {
        #[trisc1]
        fn math(_tile: u32, input: u32) -> u32 {
            use tt_bare::tensix::isa::*;
            unsafe {
                tensix_seq!(repeat 2; load_imm(0, 10, 0x3c00), mad(0, 2, 6, 6));
                tt_bare::tensix_seq!(repeat 2; load_macro(3, 0));
            }
            input
        }
    }

    #[crate::tile(opt = "3", lto = false, relax = false)]
    mod system_words {
        #[brisc]
        fn control(_tile: u32, _input: u32) -> u32 {
            tt_bare::fence();
            tt_bare::rdcycle()
        }
        #[trisc2]
        fn vector(_tile: u32, input: u32) -> u32 {
            let a = f32::from_bits(input);
            tt_bare::trisc2::fp::madd(a, a, 1.0).to_bits()
        }
    }

    #[test]
    fn rotated_words_and_system_instructions() {
        let expected: std::vec::Vec<_> = [
            0x710a3c00u32,
            0x84002660,
            0x710a3c00,
            0x84002660,
            0x9332e000,
            0x9332e000,
        ]
        .into_iter()
        .flat_map(|w| w.rotate_left(2).to_le_bytes())
        .collect();
        assert!(
            tuned_words_image()
                .bytes()
                .windows(expected.len())
                .any(|w| w == expected)
        );
        let words: std::vec::Vec<_> = system_words_image()
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&w| u32::from_le_bytes(w))
            .collect();
        assert!(
            words
                .windows(2)
                .any(|w| w[0] == 0x0330000f && w[1] & !0xf80 == 0xc0002073)
        );
    }
}
