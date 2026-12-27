//! Reuse is scoped to a mutable borrow of the plan. An address or a
//! shape alone is not an identity. The immutable input borrows keep their
//! leases alive, and the mutable plan borrow protects its temporary buffers.
use super::*;

struct State<'p, 's> {
    prepared: &'p mut Prepared<'s>,
    same: [bool; 2],
    ready: bool,
    archive: Archive,
}
/// Both operands held unchanged across repeated calls.
pub struct FixedMatmul<'p, 's> {
    state: State<'p, 's>,
    left: &'p Tensor<'p>,
    right: &'p Tensor<'p>,
}
/// A fixed left or right operand with a new partner on each call.
pub struct FixedOperand<'p, 's> {
    state: State<'p, 's>,
    fixed: &'p Tensor<'p>,
}

impl<'s> Prepared<'s> {
    /// Bind both inputs. The first run performs all required conversions
    /// and encoding. The plan is exclusively borrowed until the last run.
    pub fn bind<'p>(&'p mut self, a: &'p Tensor<'_>, b: &'p Tensor<'_>) -> FixedMatmul<'p, 's> {
        FixedMatmul {
            state: State::new(self, [true, true]),
            left: a,
            right: b,
        }
    }
    /// Bind A, then pass B to run_into().
    pub fn bind_left<'p>(&'p mut self, a: &'p Tensor<'_>) -> FixedOperand<'p, 's> {
        FixedOperand {
            state: State::new(self, [true, false]),
            fixed: a,
        }
    }
    /// Bind B, then pass A to run_into().
    pub fn bind_right<'p>(&'p mut self, b: &'p Tensor<'_>) -> FixedOperand<'p, 's> {
        FixedOperand {
            state: State::new(self, [false, true]),
            fixed: b,
        }
    }
}
impl<'p, 's> State<'p, 's> {
    fn new(prepared: &'p mut Prepared<'s>, same: [bool; 2]) -> Self {
        Self {
            prepared,
            same,
            ready: false,
            archive: Archive::default(),
        }
    }
    fn run(&mut self, a: &Tensor<'_>, b: &Tensor<'_>, out: &mut Tensor<'_>) -> Result<Report> {
        // Invalidate before validation or dispatch, including early returns.
        let reuse = if self.ready { self.same } else { [false; 2] };
        self.ready = false;
        let archive = core::mem::take(&mut self.archive);
        let report = self.prepared.run_batch_item(a, b, out, reuse, archive)?;
        self.ready = true;
        self.archive = Archive::retained(&self.prepared.buffers.plan, self.same, &report);
        Ok(report)
    }
}
impl FixedMatmul<'_, '_> {
    pub fn run_into(&mut self, out: &mut Tensor<'_>) -> Result<Report> {
        self.state.run(self.left, self.right, out)
    }
}
impl FixedOperand<'_, '_> {
    pub fn run_into(&mut self, other: &Tensor<'_>, out: &mut Tensor<'_>) -> Result<Report> {
        if self.state.same[0] {
            self.state.run(self.fixed, other, out)
        } else {
            self.state.run(other, self.fixed, out)
        }
    }
}
