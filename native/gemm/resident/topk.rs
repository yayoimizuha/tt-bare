//! Additional resident kernels share the view descriptors and the split-NoC
//! dispatcher. Specialize each operation to fit below the 0xb000 mailbox
//! without changing the reference images assembled by build.rs.
use super::*;
#[allow(dead_code)]
mod ops {
    include!("../../../device/topk.rs");
}
use ops::*;

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_top(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::TOP }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_mean(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::MEAN }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_var(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::VAR }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_rms(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::RMS }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_rotate(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::ROTATE }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_silu(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::SILU }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_gate(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::GATE }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_clamp(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::CLAMP }>(tile, hart, jobs)
}

#[crate::kernel(zba_zbb, module = "device/topk.rs")]
fn resident_recip(tile: u32, hart: u32, jobs: u32) -> u32 {
    topk::run::<{ topk::RECIP }>(tile, hart, jobs)
}

impl<'s> View<'_, 's> {
    fn resident_op(
        self,
        op: u32,
        axis: usize,
        k: usize,
        inputs: &[View<'_, 's>],
        bounds: [f64; 2],
    ) -> Result<(Tensor<'s>, Option<Tensor<'s>>)> {
        let session = self.tensor.session;
        let [m, n] = self.shape();
        let shape = match op {
            TOP => [m, k],
            VAR | MEAN => match axis {
                0 => [1, n],
                1 => [m, 1],
                _ => [1, 1],
            },
            _ => [m, n],
        };
        let jobs = match op {
            VAR | MEAN => shape[0].max(shape[1]).div_ceil(128),
            TOP | RMS => m.div_ceil(128),
            _ => m.div_ceil(128) * n.div_ceil(128),
        };
        let mut p = [0u32; 53];
        p[23..31].copy_from_slice(&self.descriptor(session)?);
        let target = if op == ROTATE { [m, n / 2] } else { [m, n] };
        for (slot, input) in p[31..47].as_chunks_mut::<8>().0.iter_mut().zip(inputs) {
            slot.copy_from_slice(&input.broadcast_to(target)?.descriptor(session)?);
        }
        p[47] = axis as u32;
        for (slot, x) in p[48..52].as_chunks_mut::<2>().0.iter_mut().zip(bounds) {
            slot.copy_from_slice(&[x.to_bits() as u32, (x.to_bits() >> 32) as u32]);
        }
        let mut result = session.fresh(shape)?;
        let mut indices = if op == TOP {
            Some(session.fresh(shape)?)
        } else {
            None
        };
        if let Some(t) = &indices {
            p[52] = t.memory.base as u32;
        }
        p[18..23].copy_from_slice(&[k as u32, m as u32, n as u32, result.memory.base as u32, op]);
        let d = view::Distribution::select(
            Schedule::auto().tiles(Tiles::ALL).noc(Network::Read0Write1),
            jobs,
        )?;
        let timeout = Duration::from_secs(30 + (m * n / d.workers / 1000) as u64);
        d.run(
            session,
            match op {
                TOP => resident_top_image(),
                MEAN => resident_mean_image(),
                VAR => resident_var_image(),
                RMS => resident_rms_image(),
                ROTATE => resident_rotate_image(),
                SILU => resident_silu_image(),
                GATE => resident_gate_image(),
                CLAMP => resident_clamp_image(),
                RECIP => resident_recip_image(),
                _ => unreachable!(),
            },
            p,
            jobs,
            timeout,
        )?;
        result.valid = true;
        if let Some(t) = &mut indices {
            t.valid = true;
        }
        Ok((result, indices))
    }
}
macro_rules! resident_methods {
    () => {
        /// Descending values and zero-based FP64 column indices, both [rows,k].
        /// Ties (including signed zeros) prefer the smaller logical column.
        pub fn topk(&self, k: usize) -> Result<(Tensor<'s>, Tensor<'s>)> {
            if !(1..=8).contains(&k) || k > self.shape()[1] {
                return Err(Error::other("expected 1 <= k <= min(columns,8)"));
            }
            let (v, i) = self.view().resident_op(TOP, 1, k, &[], [0.; 2])?;
            Ok((v, i.unwrap()))
        }
        pub fn mean(&self) -> Result<Tensor<'s>> {
            self.view()
                .resident_op(MEAN, 2, 0, &[], [0.; 2])
                .map(|r| r.0)
        }
        pub fn mean_dim(&self, axis: usize) -> Result<Tensor<'s>> {
            if axis > 1 {
                return Err(invalid());
            }
            self.view()
                .resident_op(MEAN, axis, 0, &[], [0.; 2])
                .map(|r| r.0)
        }
        /// Population variance, with a separate centered second moment pass.
        pub fn variance(&self) -> Result<Tensor<'s>> {
            self.view()
                .resident_op(VAR, 2, 0, &[], [0.; 2])
                .map(|r| r.0)
        }
        pub fn variance_dim(&self, axis: usize) -> Result<Tensor<'s>> {
            if axis > 1 {
                return Err(invalid());
            }
            self.view()
                .resident_op(VAR, axis, 0, &[], [0.; 2])
                .map(|r| r.0)
        }
        pub fn silu(&self) -> Result<Tensor<'s>> {
            self.view()
                .resident_op(SILU, 1, 0, &[], [0.; 2])
                .map(|r| r.0)
        }
        /// Reject nonfinite inputs, either signed zero and reciprocal overflow.
        pub fn recip(&self) -> Result<Tensor<'s>> {
            self.view()
                .resident_op(RECIP, 1, 0, &[], [0.; 2])
                .map(|r| r.0)
        }
        pub fn clamp(&self, min: f64, max: f64) -> Result<Tensor<'s>> {
            if !min.is_finite() || !max.is_finite() || min > max {
                return Err(invalid());
            }
            self.view()
                .resident_op(CLAMP, 1, 0, &[], [min, max])
                .map(|r| r.0)
        }
        /// self is the gate. The up projection broadcasts to its shape.
        pub fn swiglu<'a>(&self, up: impl Into<View<'a, 's>>) -> Result<Tensor<'s>>
        where
            's: 'a,
        {
            self.view()
                .resident_op(GATE, 1, 0, &[up.into()], [0.; 2])
                .map(|r| r.0)
        }
        /// Last-axis RMSNorm of self + residual, without an intermediate tensor.
        pub fn fused_residual_rms_norm<'a>(
            &self,
            residual: impl Into<View<'a, 's>>,
            eps: f64,
        ) -> Result<Tensor<'s>>
        where
            's: 'a,
        {
            Normalization::RmsNorm { eps }.parameters()?;
            self.view()
                .resident_op(RMS, 1, 0, &[residual.into()], [eps, 0.])
                .map(|r| r.0)
        }
        /// Rotate adjacent feature pairs. Resident cosine and sine tables
        /// broadcast to [rows, columns/2].
        pub fn rope<'a>(
            &self,
            cos: impl Into<View<'a, 's>>,
            sin: impl Into<View<'a, 's>>,
        ) -> Result<Tensor<'s>>
        where
            's: 'a,
        {
            if !self.shape()[1].is_multiple_of(2) {
                return Err(invalid());
            }
            self.view()
                .resident_op(ROTATE, 1, 0, &[cos.into(), sin.into()], [0.; 2])
                .map(|r| r.0)
        }
    };
}
impl<'s> Tensor<'s> {
    resident_methods!();
}
impl<'s> View<'_, 's> {
    resident_methods!();
}
