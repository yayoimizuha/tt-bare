//! Explicit, asynchronous copies between an X280 cluster's LIM and local GDDR6.
use super::*;
include!("../../../device/dma_range.rs");

#[crate::x280(
    no_jump_tables,
    module = "device/dma_range.rs",
    module = "device/x280_dma.rs"
)]
fn local_dma(arg: u64) -> u64 {
    x280_dma::run(arg)
}

#[crate::x280(no_jump_tables, module = "device/x280_copy.rs")]
fn local_rvv(arg: u64) -> u64 {
    x280_copy::run(arg)
}

/// Byte offsets. Lim offsets are relative to X280::DATA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum X280Address {
    Local(u32),
    Lim(u32),
}
impl X280Address {
    pub fn offset(self) -> u32 {
        match self {
            Self::Local(off) | Self::Lim(off) => off,
        }
    }
    fn physical(self) -> u64 {
        match self {
            Self::Local(v) => 0x30000000 + v as u64,
            Self::Lim(v) => X280::DATA + v as u64,
        }
    }
    fn encode(self) -> Result<(u32, u32)> {
        match self {
            Self::Local(off) => Ok((off, 0)),
            Self::Lim(off) if off < 65536 => Ok((X280::DATA as u32 + off, 1)),
            _ => Err(Error::other("invalid X280 DMA location in LIM")),
        }
    }
    fn decode(v: u32, lim: bool) -> Self {
        if lim {
            Self::Lim(v - X280::DATA as u32)
        } else {
            Self::Local(v)
        }
    }
}

impl X280CopyPlan {
    /// Validate shared bank aliases and resolve the four-cluster staging size
    /// exactly as copy_group does, without accessing a device.
    pub fn plan_group(plans: [Option<Self>; 4]) -> Result<[Option<Self>; 4]> {
        plan_group(plans)
    }

    /// Resolve with an explicit budget of free bytes starting at LIM data
    /// offset 4096. Explicit staging cannot silently shrink or switch engines.
    pub fn with_scratch_budget(self, free: u32) -> Result<(Self, &'static str)> {
        if self.via != X280CopyMethod::Auto {
            if self.scratch().len() > free as usize {
                return Err(Error::other("insufficient LIM staging space"));
            }
            return Ok((self, "explicit transfer"));
        }
        match self.method() {
            X280CopyMethod::Staged(n) if n > free && free >= 32768 => Ok((
                self.using(X280CopyMethod::Staged(32768))?,
                "X08 32 KiB staging fits reserved LIM",
            )),
            X280CopyMethod::Staged(n) if n > free => Ok((
                self.using(X280CopyMethod::Rvv)?,
                "insufficient LIM for X08 staging",
            )),
            X280CopyMethod::Staged(_) => Ok((
                self,
                "X08 long local transfer via LIM; byte RVV for unaligned tails",
            )),
            _ => Ok((self, "X08 direct RVV for LIM endpoints or at most 1 KiB")),
        }
    }

    /// Byte offsets in a single local GDDR bank. Regions must be disjoint.
    /// Select the largest naturally aligned transfer up to 32 bytes.
    pub fn new(src: u32, dst: u32, bytes: u32) -> Result<Self> {
        Self::between(X280Address::Local(src), X280Address::Local(dst), bytes)
    }
    /// DMA may use local GDDR, monitor data bytes 64..65536, or both.
    /// Identical offsets in different memories are not an overlap.
    pub fn between(from: X280Address, to: X280Address, bytes: u32) -> Result<Self> {
        let (src, read) = from.encode()?;
        let (dst, write) = to.encode()?;
        let width = 1 << (src | dst | bytes).trailing_zeros().min(5);
        Self {
            src,
            dst,
            bytes,
            width,
            burst: 16,
            limit: 4080,
            mode: read | (write << 1),
            via: X280CopyMethod::Auto,
            channels: 1,
        }
        .check()
    }
    fn check(self) -> Result<Self> {
        if !self.valid() {
            return Err(Error::other(
                "invalid X280 copy bounds, overlap, method or transfer size",
            ));
        }
        Ok(self)
    }
    /// Choose a specific engine. Explicit DMA settings select DMA.
    pub fn using(mut self, method: X280CopyMethod) -> Result<Self> {
        self.via = method;
        self.check()
    }
    /// Resolve Auto without touching the device.
    pub fn method(self) -> X280CopyMethod {
        use X280CopyMethod::*;
        match self.via {
            Auto if self.mode & 3 == 0 && self.bytes > 1024 => {
                Staged(self.bytes.min(61440).next_multiple_of(64))
            }
            Auto => Rvv,
            v => v,
        }
    }
    /// Range of additional LIM data required by the resolved method.
    pub fn scratch(self) -> core::ops::Range<usize> {
        match self.method() {
            X280CopyMethod::Staged(n) => 4096..4096 + n as usize,
            _ => 0..0,
        }
    }
    /// Use the controller's FIFO threshold for M2M transfers.
    pub fn fifo_threshold(mut self, enabled: bool) -> Self {
        self.via = X280CopyMethod::Dma;
        self.mode = (self.mode & 3) | (u32::from(enabled) << 2);
        self
    }
    pub fn fifo(self) -> bool {
        self.mode & 4 != 0
    }
    /// Use DMA. Width in bytes and number of source/destination items per burst.
    pub fn transfer(mut self, width: u32, burst: u32) -> Result<Self> {
        self.via = X280CopyMethod::Dma;
        self.width = width;
        self.burst = burst;
        self.check()
    }
    /// Start up to two consecutive blocks together. Short copies use
    /// only one channel if the transfer fits its first block.
    pub fn dma_channels(mut self, n: u32) -> Result<Self> {
        self.via = X280CopyMethod::Dma;
        self.channels = n;
        self.check()
    }
    pub fn channels(self) -> u32 {
        self.channels
    }
    /// Upper bound in items per block, 1..=4095.
    pub fn block_items(mut self, limit: u32) -> Result<Self> {
        self.via = X280CopyMethod::Dma;
        self.limit = limit;
        self.check()
    }
    pub fn source(self) -> X280Address {
        X280Address::decode(self.src, self.mode & 1 != 0)
    }
    pub fn destination(self) -> X280Address {
        X280Address::decode(self.dst, self.mode & 2 != 0)
    }
    pub fn bytes(self) -> u32 {
        self.bytes
    }
    pub fn width(self) -> u32 {
        self.width
    }
    pub fn burst(self) -> u32 {
        self.burst
    }
    /// DMA starts or RVV batches, including address-window splits.
    pub fn blocks(mut self) -> u32 {
        match self.method() {
            X280CopyMethod::Rvv => return 1,
            X280CopyMethod::Staged(n) => return self.bytes.div_ceil(n),
            _ => {}
        }
        let mut blocks = 0;
        while self.bytes != 0 {
            let span = self.contiguous();
            blocks += span.div_ceil(self.width * self.limit);
            self.advance(span);
        }
        blocks
    }
}

pub struct X280CopyTicket {
    start: Instant,
    id: X280Ticket,
    plan: X280CopyPlan,
}
#[derive(Debug, Clone, Copy)]
pub struct X280CopyReport {
    pub cluster: usize,
    pub plan: X280CopyPlan,
    /// From submit through wait, including any intervening host work.
    pub elapsed: Duration,
    /// CLINT interval including DMA configuration and restoration, or
    /// the RVV transfers and final ordered readback.
    pub device: Duration,
}

pub(super) fn requires_reset(result: u64) -> bool {
    result >= (1u64 << 63) + 0x100
}

fn plan_group(mut plans: [Option<X280CopyPlan>; 4]) -> Result<[Option<X280CopyPlan>; 4]> {
    if plans.iter().all(Option::is_none) {
        return Err(Error::other("empty copy group"));
    }
    if let (Some(a), Some(b)) = (plans[2], plans[3]) {
        // These two P150a clusters share bank 7. Two read-only uses are fine.
        let overlap = |x: X280Address, y: X280Address| matches!((x,y),(X280Address::Local(i),X280Address::Local(j)) if i<j+b.bytes && j<i+a.bytes);
        if overlap(a.source(), b.destination())
            || overlap(a.destination(), b.source())
            || overlap(a.destination(), b.destination())
        {
            return Err(Error::other(
                "shared GDDR bank 7 has overlapping copy destinations or dependencies",
            ));
        }
    }
    if plans
        .iter()
        .all(|p| p.is_some_and(|p| p.bytes >= 2 * 1024 * 1024))
    {
        for p in plans.iter_mut().flatten() {
            if p.via == X280CopyMethod::Auto && matches!(p.method(), X280CopyMethod::Staged(_)) {
                p.via = X280CopyMethod::Staged(32768);
            }
        }
    }
    Ok(plans)
}
impl X280<'_> {
    /// Submit up to one independent copy per cluster, then collect all.
    /// Array indices are physical cluster indices. Each job observes its
    /// own timeout starting at the beginning of the wait for that ticket.
    ///
    /// # Safety
    /// Follow submit_copy's requirements for all selected clusters. Check
    /// all external aliases before submission. On a timeout, retain every
    /// region. Use pending(), ticket() and finish_copy() on the remaining
    /// copy harts, or reset the card. Do not treat a timeout as cancellation.
    pub unsafe fn copy_group(
        &mut self,
        plans: [Option<X280CopyPlan>; 4],
        timeout: Duration,
    ) -> Result<[Option<X280CopyReport>; 4]> {
        let plans = plan_group(plans)?;
        for (i, p) in plans.iter().enumerate() {
            if p.is_some() {
                self.idle_cluster(i)?;
            }
        }
        let mut pending = core::array::from_fn::<_, 4, _>(|_| None);
        let mut reports = [None; 4];
        for (i, p) in plans.into_iter().enumerate() {
            if let Some(p) = p {
                pending[i] = Some(unsafe { self.submit_copy(i, p)? });
            }
        }
        for (i, ticket) in pending.into_iter().enumerate() {
            if let Some(t) = ticket {
                reports[i] = Some(self.wait_copy(&t, timeout)?);
            }
        }
        Ok(reports)
    }

    /// Submit one copy job to the first hart of a cluster. Other clusters
    /// can run concurrently. Use wait_copy before reusing any of the ranges.
    ///
    /// # Safety
    /// The caller owns the monitor job area, the data header at 0..64,
    /// and p.scratch(). For DMA, own the controller. Outbound DMA mappings must
    /// be in their reset state. The caller must own the indicated ranges
    /// of local GDDR and LIM, including any alias from another cluster.
    /// Flush cached aliases first and retain ownership until completion.
    pub unsafe fn submit_copy(
        &mut self,
        cluster: usize,
        p: X280CopyPlan,
    ) -> Result<X280CopyTicket> {
        let start = Instant::now();
        self.idle_cluster(cluster)?;
        let job = if p.method() == X280CopyMethod::Dma {
            let mut header = [0u8; 32];
            for (word, v) in header.as_chunks_mut::<4>().0.iter_mut().zip([
                p.src, p.dst, p.bytes, p.width, p.burst, p.limit, p.mode, p.channels,
            ]) {
                *word = v.to_le_bytes();
            }
            self.write_data(cluster, 0, &header)?;
            local_dma()
        } else {
            let mut header = [0u8; 32];
            for (word, v) in header.as_chunks_mut::<8>().0.iter_mut().zip([
                p.source().physical(),
                p.destination().physical(),
                p.bytes as u64,
                p.scratch().len() as u64,
            ]) {
                *word = v.to_le_bytes();
            }
            self.write_data(cluster, 0, &header)?;
            local_rvv()
        };
        let id = unsafe { self.submit(cluster * 4, job, Self::DATA)? };
        Ok(X280CopyTicket { start, id, plan: p })
    }
    /// A timeout keeps the ticket live. On a controller error after a
    /// start, quarantine the card until reset.
    pub fn wait_copy(
        &mut self,
        ticket: &X280CopyTicket,
        timeout: Duration,
    ) -> Result<X280CopyReport> {
        let device = self.finish_copy(ticket.id, timeout)?;
        Ok(X280CopyReport {
            cluster: ticket.id.hart / 4,
            plan: ticket.plan,
            elapsed: ticket.start.elapsed(),
            device,
        })
    }

    /// Collect one outstanding copy after copy_group returned early or
    /// after reattaching. Use only for known copy jobs. The caller must
    /// retain every buffer until all its writers and readers have finished.
    /// Returns device time only, since the original host timer may be lost.
    pub fn finish_copy(&mut self, id: X280Ticket, timeout: Duration) -> Result<Duration> {
        let result = self.wait_inner(id, timeout, true)?;
        if result >> 63 != 0 {
            let code = result & !(1 << 63);
            return Err(Error::other(format!(
                "X280 copy rejected before transfer ({code})"
            )));
        }
        Ok(Duration::from_nanos(result.saturating_mul(20)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouping_and_dma_override() {
        use X280CopyMethod::{Auto, Dma, Rvv, Staged};
        let a = X280CopyPlan::new(0x10000000, 0x20000000, 1 << 22).unwrap();
        let b = X280CopyPlan::new(0x10000000, 0x30000000, 1 << 22).unwrap();
        let c = X280CopyPlan::new(0x20000000, 0x30000000, 1 << 22).unwrap();
        assert!(plan_group([None; 4]).is_err());
        assert!(plan_group([Some(a); 4]).is_err());
        assert!(plan_group([None, None, Some(a), Some(c)]).is_err());
        assert!(plan_group([None, None, Some(c), Some(a)]).is_err());
        let v = plan_group([
            Some(a.using(Rvv).unwrap()),
            Some(b.dma_channels(2).unwrap()),
            Some(a),
            Some(b),
        ])
        .unwrap();
        assert_eq!(
            v.map(|p| p.unwrap().method()),
            [Rvv, Dma, Staged(32768), Staged(32768)]
        );
        assert_eq!(a.method(), Staged(61440));
        assert_eq!(a.scratch(), 4096..65536);
        assert_eq!(a.using(Dma).unwrap().using(Auto).unwrap(), a);
        assert!(a.dma_channels(0).is_err() && a.dma_channels(3).is_err());
        assert!(a.using(Staged(61448)).is_err());
        assert!(a.using(Staged(65)).is_err());
        let odd = X280CopyPlan::new(0x10000011, 0x20000012, 2049).unwrap();
        assert_eq!(odd.method(), Staged(2112));
        assert!(
            X280CopyPlan::between(X280Address::Local(0x10000000), X280Address::Lim(64), 4096)
                .unwrap()
                .using(Staged(512))
                .is_err()
        );
    }
    #[test]
    fn local_dma_bounds_and_window_splits() {
        let base = 64 * 1024 * 1024;
        assert!(X280CopyPlan::new(base - 1, base * 3, 4).is_err());
        assert!(X280CopyPlan::new(base, base * 3, 0).is_err());
        assert!(X280CopyPlan::new(base, base + 511, 512).is_err());
        assert!(X280CopyPlan::new(base, 3_999_999_999, 2).is_err());
        assert!(X280CopyPlan::new(base, u32::MAX, 1).is_err());
        let a = X280CopyPlan::new(0x0fff_ffe0, 0x2fff_ffc0, 128).unwrap();
        assert_eq!(a.using(X280CopyMethod::Dma).unwrap().blocks(), 3);
        assert_eq!(a.method(), X280CopyMethod::Rvv);
        assert_eq!(a.block_items(1).unwrap().blocks(), 4);
        assert_eq!(
            a.transfer(1, 1).unwrap().block_items(1).unwrap().blocks(),
            128
        );
        assert!(a.transfer(2, 2).is_err());
        assert!(a.transfer(64, 8).is_err());
        assert!(a.block_items(4096).is_err());
        assert!(a.block_items(0).is_err());
        use X280Address::{Lim, Local};
        for offset in [0, 63, 65536, u32::MAX] {
            assert!(X280CopyPlan::between(Local(base), Lim(offset), 1).is_err());
        }
        assert!(X280CopyPlan::between(Lim(64), Lim(128), 65).is_err());
        assert!(X280CopyPlan::between(Local(base), Lim(65535), 2).is_err());
        let job = X280CopyPlan::between(Lim(64), Local(0x08010040), 65536 - 64).unwrap();
        assert_eq!(job.source(), Lim(64));
        assert_eq!(job.destination(), Local(0x08010040));
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    #[test]
    fn scratch_and_quarantine() {
        let p = |n| X280CopyPlan::new(0x10000000, 0x20000000, n).unwrap();
        assert_eq!(p(1024).method(), X280CopyMethod::Rvv);
        assert_eq!(
            p(1025).with_scratch_budget(1087).unwrap().0.method(),
            X280CopyMethod::Rvv
        );
        assert_eq!(
            p(1025).with_scratch_budget(1088).unwrap().0.method(),
            X280CopyMethod::Staged(1088)
        );
        assert!(
            p(1025)
                .using(X280CopyMethod::Staged(1088))
                .unwrap()
                .with_scratch_budget(1087)
                .is_err()
        );
        assert_eq!(
            p(1025)
                .using(X280CopyMethod::Dma)
                .unwrap()
                .with_scratch_budget(0)
                .unwrap()
                .0
                .method(),
            X280CopyMethod::Dma
        );
        assert_eq!(
            p(1 << 22).with_scratch_budget(32768).unwrap().0.method(),
            X280CopyMethod::Staged(32768)
        );
        assert!(!requires_reset((1 << 63) | 0xff));
        assert!(requires_reset((1 << 63) | 0x100));
        assert!(requires_reset(u64::MAX));
    }
}
