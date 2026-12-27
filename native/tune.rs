//! Offline tuning. A search space is an image capability declaration. List
//! only variants the measurement callback actually implements. Normal launches
//! call TuneCache::lookup, which never measures or enumerates combinations.
use crate::{
    DType, Error, Layout, LoopStrategy, Mode, Network, Order, Placement, Result, Schedule, Storage,
    StoragePlan, Tiles,
    matrix::{Fidelity, Format},
};
use alloc::{collections::BTreeMap, format, string::String, vec::Vec};

#[derive(Clone, Debug)]
pub enum Axis<T> {
    Fixed(T),
    Search(Vec<T>),
}
impl<T> Axis<T> {
    fn values(&self) -> &[T] {
        match self {
            Self::Fixed(v) => core::slice::from_ref(v),
            Self::Search(v) => v,
        }
    }
}

// Keep Cartesian decoding and the cache index order in one place.
macro_rules! axes {
    ($($name:ident : $ty:ty = $value:expr),+ $(,)?) => {
        /// Cartesian product of the image variants. Defaults fix every axis.
        #[derive(Clone, Debug)]
        pub struct SearchSpace { $(pub $name: Axis<$ty>),+ }

        impl Default for SearchSpace {
            fn default() -> Self {
                Self { $($name: Axis::Fixed($value)),+ }
            }
        }

        /// A concrete choice. X280 state is limited to a hart subset and
        /// prefetch policy. The callback must restore the prior policy.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct TuneConfig { $(pub $name: $ty),+ }

        impl SearchSpace {
            pub fn combinations(&self) -> Result<usize> {
                let mut n = 1usize;
                $(
                    let size = self.$name.values().len();
                    if size == 0 {
                        return Err(Error::other(concat!("empty search axis ", stringify!($name))));
                    }
                    n = n.checked_mul(size).ok_or_else(|| Error::other("search space overflow"))?;
                )+
                Ok(n)
            }

            /// Raw combination. Use Tuner::check before a manual launch.
            pub fn candidate(&self, index: usize) -> Result<TuneConfig> {
                if index >= self.combinations()? {
                    return Err(Error::other("invalid candidate index"));
                }
                Ok(self.decode(index))
            }

            fn decode(&self, mut index: usize) -> TuneConfig {
                $(
                    let values = self.$name.values();
                    let $name = values[index % values.len()];
                    index /= values.len();
                )+
                debug_assert_eq!(index, 0);
                TuneConfig { $($name),+ }
            }
        }
    }
}
axes! {
    tiles:Tiles=Tiles::ALL,
    block:[u16;2]=[32,32],
    strips:u8=1,
    stages:u8=1,
    placement:Placement=Placement::Interleaved{first:0},
    order:Order=Order::Tile32,
    network:Network=Network::Noc0,
    port:u8=0,
    window:u8=1,
    strategy:LoopStrategy=LoopStrategy::Auto,
    fidelity:Fidelity=Fidelity::LoFi,
    hart_mask:u16=0,
    prefetch:bool=false,
}
impl TuneConfig {
    /// Resident elementwise scheduling subset. Image-specific fields must
    /// be applied separately by the caller.
    pub fn schedule(self) -> Schedule {
        Schedule::auto()
            .tiles(self.tiles)
            .strips_per_block(self.strips as usize)
            .noc(self.network)
    }
    pub fn storage(self) -> Storage {
        Storage::new(self.order).placement(self.placement)
    }
    #[cfg(feature = "x280")]
    pub fn prefetch_setting(self) -> crate::X280Prefetch {
        if self.prefetch {
            crate::X280Prefetch::RECOMMENDED
        } else {
            crate::X280Prefetch::OFF
        }
    }
}

#[derive(Clone, Debug)]
pub struct TuneKey<'a> {
    pub arch: &'a str,
    pub card_id: &'a str,
    pub image_hash: &'a str,
    pub op_kind: &'a str,
    /// Logical storage shape and any further operation dimensions.
    pub shape: &'a [usize],
    pub dtype: DType,
    pub layout: Layout,
    pub mode: Mode,
}

/// Contiguous scratch and bank arenas after all other reservations.
/// For composite kernels reserve additional operands in bank_start or
/// supply a shape-dependent additional footprint in TuneInput.
#[derive(Clone, Copy, Debug)]
pub struct TuneLimits {
    pub l1_start: usize,
    pub l1_end: usize,
    pub bank_start: usize,
    pub bank_end: usize,
    /// Number of simultaneously buffered blocks per stage.
    pub buffers: usize,
    pub active_harts: u16,
    pub matrix: Option<Format>,
    /// Kernel-declared minimum for the selected Mode. None forbids a mode.
    /// In order Guarded, Fast, Accu, Exact. These are image contracts,
    /// not intrinsic properties of a single matrix instruction. For
    /// instance Ozaki can meet Exact via multiple LoFi passes.
    pub minimum: [Option<Fidelity>; 4],
}
impl Default for TuneLimits {
    fn default() -> Self {
        Self {
            l1_start: 0x10000,
            l1_end: 0x180000,
            bank_start: 0x4000000,
            bank_end: 4_000_000_000,
            buffers: 1,
            active_harts: 0,
            matrix: None,
            minimum: [
                Some(Fidelity::HiFi2),
                Some(Fidelity::LoFi),
                Some(Fidelity::HiFi4),
                None,
            ],
        }
    }
}
#[cfg(feature = "x280")]
impl TuneLimits {
    /// Project only the cluster mask of an already booted configuration.
    pub fn with_running_clusters(mut self, boot: &crate::X280Config) -> Self {
        self.active_harts = (0..4)
            .filter(|i| boot.clusters & (1 << i) != 0)
            .fold(0, |mask, i| mask | (15 << (4 * i)));
        self
    }
}
#[derive(Clone, Copy, Debug)]
pub struct TuneInput<'a> {
    pub shape: &'a [usize],
    pub id: u64,
    pub extra_bank_bytes: usize,
    pub extra_l1_bytes: usize,
}
impl<'a> TuneInput<'a> {
    pub fn new(shape: &'a [usize], id: u64) -> Self {
        Self {
            shape,
            id,
            extra_bank_bytes: 0,
            extra_l1_bytes: 0,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Measurement {
    pub ns: u64,
    /// Must check the output against an independent reference for key.mode.
    pub accurate: bool,
}
#[derive(Debug)]
pub struct HeldOutValidation<'a> {
    /// Independent input and maximum acceptable time from a baseline.
    pub cases: &'a [(TuneInput<'a>, u64)],
    pub top_k: usize,
}
#[derive(Debug)]
pub struct Tuner<'a> {
    pub key: TuneKey<'a>,
    pub limits: TuneLimits,
    pub space: SearchSpace,
}
impl Tuner<'_> {
    pub fn check(&self, c: TuneConfig, input: TuneInput<'_>) -> Result<()> {
        let l = self.limits;
        let mode = match self.key.mode {
            Mode::Guarded => 0,
            Mode::Fast => 1,
            Mode::Accu => 2,
            Mode::Exact => 3,
        };
        if l.minimum[mode].is_none_or(|f| c.fidelity.phases() < f.phases())
            || l.matrix.is_some_and(|f| !f.supports(c.fidelity))
        {
            return Err(Error::other(format!(
                "unsupported fidelity {:?} for {:?} / {:?}",
                c.fidelity, self.key.mode, l.matrix
            )));
        }
        if c.hart_mask & !l.active_harts != 0 || (c.prefetch && c.hart_mask == 0) {
            return Err(Error::other(
                "X280 requires active harts for delegation and prefetch",
            ));
        }
        if c.port > 2 || !(1..=8).contains(&c.window) {
            return Err(Error::other("invalid GDDR port or NoC window"));
        }
        if !(1..=3).contains(&c.stages)
            || !c.strips.is_power_of_two()
            || c.block.contains(&0)
            || !c.block[0].is_multiple_of(c.strips as u16)
        {
            return Err(Error::other("invalid block, strip split or buffer stages"));
        }
        if l.l1_start < 0x10000
            || l.l1_end > 0x180000
            || !l.l1_start.is_multiple_of(64)
            || l.buffers == 0
        {
            return Err(Error::other(
                "invalid L1 arena or overlap with image/ARC reservation",
            ));
        }
        let [m, n] = c.block.map(usize::from);
        let pages = match c.order {
            Order::Tile32 => m.div_ceil(32) * n.div_ceil(32),
            _ => (m * n).div_ceil(1024),
        };
        let bytes = pages * self.key.dtype.page_bytes() as usize;
        if bytes
            .checked_mul(l.buffers)
            .and_then(|b| b.checked_mul(c.stages as usize))
            .and_then(|b| b.checked_add(input.extra_l1_bytes))
            .and_then(|b| b.checked_add(l.l1_start))
            .is_none_or(|end| end > l.l1_end)
        {
            return Err(Error::other("L1 capacity exceeded"));
        }
        let shape = match *input.shape {
            [n] => [n, 1],
            [rows, cols, ..] => [rows, cols],
            _ => return Err(Error::other("expected a nonempty shape")),
        };
        if input.shape.contains(&0) {
            return Err(Error::other("empty tensor"));
        }

        let packed = StoragePlan::new(shape, self.key.dtype, c.storage())?.bytes_per_bank();
        let bank = if self.key.dtype == DType::F64 {
            packed.max(self.key.layout.required_per_bank(shape)?)
        } else {
            packed
        };
        if l.bank_start < 0x4000000
            || l.bank_end > 4_000_000_000
            || bank
                .checked_add(input.extra_bank_bytes)
                .and_then(|b| b.checked_add(l.bank_start))
                .is_none_or(|end| end > l.bank_end)
        {
            return Err(Error::other("GDDR bank capacity or reservation violation"));
        }
        Ok(())
    }
    fn cache_key(&self, input: TuneInput<'_>) -> Result<String> {
        if input.shape != self.key.shape {
            return Err(Error::other("training shape differs from key"));
        }
        // Versioned, escaped Debug records contain no raw line separators.
        // Include the entire ordered domain so ordinals cannot change meaning.
        Ok(format!(
            "{self:?} {} {}",
            input.extra_l1_bytes, input.extra_bank_bytes
        ))
    }
    /// Offline only. Errors from the device abort the run. An inaccurate
    /// result disqualifies just that candidate. Rank by training time.
    pub fn tune(
        &self,
        cache: &mut TuneCache,
        train: TuneInput<'_>,
        validation: HeldOutValidation<'_>,
        mut measure: impl FnMut(TuneConfig, TuneInput<'_>) -> Result<Measurement>,
    ) -> Result<TuneConfig> {
        let key = self.cache_key(train)?;
        if validation.top_k == 0
            || validation.cases.is_empty()
            || validation
                .cases
                .iter()
                .any(|(i, t)| *t == 0 || (i.shape == train.shape && i.id == train.id))
        {
            return Err(Error::other(
                "need independent held-out cases, positive baselines and top_k",
            ));
        }
        let mut best = Vec::new();
        let mut last = None;
        let mut measured = false;
        for index in 0..self.space.combinations()? {
            let c = self.space.decode(index);
            if let Err(e) = self.check(c, train).and_then(|_| {
                validation
                    .cases
                    .iter()
                    .try_for_each(|(i, _)| self.check(c, *i))
            }) {
                last = Some(e);
                continue;
            }
            measured = true;
            let m = measure(c, train)?;
            if m.accurate && m.ns > 0 {
                let rank = (m.ns, index);
                let pos = best.partition_point(|x| *x < rank);
                if pos < validation.top_k {
                    best.insert(pos, rank);
                    best.truncate(validation.top_k);
                }
            }
        }
        if !measured {
            return Err(last.unwrap_or_else(|| Error::other("no feasible configuration")));
        }
        'rank: for (_, index) in best {
            let c = self.space.decode(index);
            for &(case, limit) in validation.cases {
                let m = measure(c, case)?;
                if !m.accurate || m.ns == 0 || m.ns > limit {
                    continue 'rank;
                }
            }
            cache.0.insert(key, index);
            return Ok(c);
        }
        Err(Error::other(
            "no accurate candidate passed held-out timing and accuracy checks",
        ))
    }
}

/// Trusted local cache. The checksum detects accidental damage only.
/// Entries are resource-checked against the current request on lookup.
#[derive(Default, Debug)]
pub struct TuneCache(BTreeMap<String, usize>);
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}
impl TuneCache {
    pub fn lookup(&self, t: &Tuner<'_>, input: TuneInput<'_>) -> Result<Option<TuneConfig>> {
        let Some(&i) = self.0.get(&t.cache_key(input)?) else {
            return Ok(None);
        };
        if i >= t.space.combinations()? {
            return Err(Error::other("invalid cache index"));
        }
        let c = t.space.decode(i);
        t.check(c, input)?;
        Ok(Some(c))
    }
    pub fn encode(&self) -> String {
        use core::fmt::Write;
        let mut body = String::new();
        for (k, i) in &self.0 {
            writeln!(body, "{i} {k}").unwrap()
        }
        format!("ttbare1 {}\n{body}", checksum(body.as_bytes()))
    }
    pub fn decode(text: &str) -> Result<Self> {
        let invalid = || Error::other("invalid tune cache");
        let (header, body) = text.split_once('\n').ok_or_else(invalid)?;
        if header != format!("ttbare1 {}", checksum(body.as_bytes())) {
            return Err(invalid());
        }
        let mut cache = Self::default();
        for line in body.lines() {
            let (i, k) = line.split_once(' ').ok_or_else(invalid)?;
            if k.is_empty()
                || cache
                    .0
                    .insert(k.into(), i.parse().map_err(|_| invalid())?)
                    .is_some()
            {
                return Err(invalid());
            }
        }
        Ok(cache)
    }
}

// Public types for gemm/roofline.rs (gemm's existing exports are closed).
#[derive(Clone, Copy, Debug)]
pub enum ComputeEngine {
    Matrix(Format, Fidelity),
    SfpuMad,
    BabyRiscV,
    X280ScalarFma,
    X280RvvF64,
    X280RvvF32,
}
#[derive(Clone, Copy, Debug)]
pub struct HardwareCeilings {
    pub compute_gops: f64,
    pub gddr_gbs: f64,
    pub noc_payload_gbs: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct RooflineModel {
    pub theoretical: HardwareCeilings,
    pub measured: Option<HardwareCeilings>,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct RooflineWork {
    pub useful_flops: u64,
    pub executed_ops: u64,
    pub gddr_bytes: u64,
    /// Payload on the modeled directed link, or aggregate for a matched
    /// aggregate ceiling. Do not add GDDR and NoC bytes together.
    pub noc_bytes: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bottleneck {
    Compute,
    Gddr,
    Noc,
}
#[derive(Clone, Copy, Debug)]
pub struct RooflineBound {
    pub limit: Bottleneck,
    pub ns: f64,
    pub percent: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct RooflineReport {
    pub work: RooflineWork,
    pub theoretical: RooflineBound,
    pub measured: Option<RooflineBound>,
    pub clock_mhz: f64,
    pub watts: f64,
    pub elapsed_ns: f64,
    pub gddr_flops_per_byte: Option<f64>,
    pub noc_flops_per_byte: Option<f64>,
    pub useful_gflops: f64,
    pub executed_gops: f64,
    pub gddr_gbs: f64,
    pub noc_gbs: f64,
    pub gflops_per_w: f64,
    pub gddr_gbs_per_w: f64,
    pub noc_gbs_per_w: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use Axis::*;
    use Fidelity::*;
    use alloc::vec;
    fn tuner() -> Tuner<'static> {
        Tuner {
            key: TuneKey {
                arch: "bh",
                card_id: "card\nA",
                image_hash: "a",
                op_kind: "mock",
                shape: &[32, 32],
                dtype: DType::F16,
                layout: Layout::Tiled,
                mode: Mode::Fast,
            },
            limits: TuneLimits {
                matrix: Some(Format::F16),
                ..Default::default()
            },
            space: SearchSpace::default(),
        }
    }
    fn train() -> TuneInput<'static> {
        TuneInput::new(&[32, 32], 1)
    }
    fn held() -> HeldOutValidation<'static> {
        HeldOutValidation {
            cases: &[
                (
                    TuneInput {
                        shape: &[65, 64],
                        id: 2,
                        extra_bank_bytes: 0,
                        extra_l1_bytes: 0,
                    },
                    100,
                ),
                (
                    TuneInput {
                        shape: &[32, 32],
                        id: 3,
                        extra_bank_bytes: 0,
                        extra_l1_bytes: 0,
                    },
                    90,
                ),
            ],
            top_k: 3,
        }
    }
    #[test]
    fn ranking_rejection_and_reuse() {
        let mut t = tuner();
        t.space.window = Search(vec![1, 2, 3, 4, 5, 9]);
        t.space.network = Fixed(Network::Read1Write0);
        t.space.tiles = Fixed(Tiles::new([4, 6]).unwrap());
        let mut calls = Vec::new();
        let mut cache = TuneCache::default();
        assert_eq!(cache.lookup(&t, train()).unwrap(), None);
        let winner = t
            .tune(&mut cache, train(), held(), |c, i| {
                assert_eq!(c.network, Network::Read1Write0);
                assert_eq!(c.tiles.indices().count(), 2);
                calls.push((c.window, i.id));
                Ok(Measurement {
                    accurate: c.window != 1 && (c.window, i.id) != (3, 3),
                    ns: if (c.window, i.id) == (2, 2) {
                        101
                    } else {
                        u64::from(c.window)
                    },
                })
            })
            .unwrap();
        assert_eq!(
            calls,
            [
                (1, 1),
                (2, 1),
                (3, 1),
                (4, 1),
                (5, 1),
                (2, 2),
                (3, 2),
                (3, 3),
                (4, 2),
                (4, 3)
            ]
        );
        assert_eq!(winner.window, 4);
        let encoded = cache.encode();
        let restored = TuneCache::decode(&encoded).unwrap();
        assert!(TuneCache::decode(encoded.trim_end()).is_err());
        assert_eq!(restored.lookup(&t, train()).unwrap(), Some(winner));
        t.space.window = Fixed(4);
        assert_eq!(restored.lookup(&t, train()).unwrap(), None);
        t.space.window = Search(vec![1, 2, 3, 4, 5, 9]);
        t.key.image_hash = "b";
        assert_eq!(restored.lookup(&t, train()).unwrap(), None);
    }
    #[test]
    fn explicit_conflicts_and_resources() {
        let mut t = tuner();
        let reject = |t: &Tuner<'_>, why: &str| {
            let e = t
                .tune(&mut TuneCache::default(), train(), held(), |_, _| {
                    panic!("infeasible candidate")
                })
                .unwrap_err();
            assert!(format!("{e}").contains(why), "{e}");
        };
        t.key.mode = Mode::Exact;
        reject(&t, "fidelity");
        t.key.mode = Mode::Accu;
        reject(&t, "fidelity");
        t.space.fidelity = Fixed(HiFi4);
        t.limits.matrix = Some(Format::Bfp8);
        reject(&t, "fidelity");
        t.limits.matrix = Some(Format::F16);
        t.limits.l1_start = 16;
        reject(&t, "ARC");
        t.limits.l1_start = 0x10000;
        t.limits.l1_end = 0x11000;
        t.space.stages = Fixed(3);
        reject(&t, "L1");
        t.space.stages = Fixed(2);
        t.limits.bank_end = t.limits.bank_start + 2048;
        t.space.placement = Fixed(Placement::Replicated);
        assert!(t.check(t.space.candidate(0).unwrap(), train()).is_ok());
        reject(&t, "bank capacity");
        t.space.port = Fixed(3);
        reject(&t, "port");
        t.space.port = Fixed(2);
        t.space.hart_mask = Fixed(4);
        reject(&t, "X280");
        t.space.stages = Search(vec![]);
        reject(&t, "stages");
    }
    #[test]
    fn cross_product_and_pruning() {
        let mut t = tuner();
        t.key.mode = Mode::Guarded;
        t.limits.active_harts = 3;
        t.space.hart_mask = Search(vec![0, 1, 8]);
        t.space.prefetch = Search(vec![false, true]);
        t.space.stages = Search(vec![0, 1, 2, 3]);
        t.space.strategy = Search(vec![LoopStrategy::Replay, LoopStrategy::Unroll]);
        t.space.fidelity = Search(vec![LoFi, HiFi2]);
        assert_eq!(t.space.combinations().unwrap(), 96);
        let mut calls = 0;
        let winner = t
            .tune(&mut TuneCache::default(), train(), held(), |c, _| {
                calls += 1;
                assert_eq!(c.fidelity, HiFi2);
                Ok(Measurement {
                    ns: 50
                        - u64::from(c.stages)
                        - u64::from(c.prefetch)
                        - u64::from(c.strategy == LoopStrategy::Replay),
                    accurate: true,
                })
            })
            .unwrap();
        assert_eq!(calls, 18 + 2);
        assert_eq!(
            (
                winner.stages,
                winner.hart_mask,
                winner.prefetch,
                winner.strategy
            ),
            (3, 1, true, LoopStrategy::Replay)
        );
    }
    #[cfg(feature = "x280")]
    #[test]
    fn only_running_clusters_are_projected() {
        let mut boot = crate::X280Config {
            clusters: 0b0101,
            ..Default::default()
        };
        let a = TuneLimits::default().with_running_clusters(&boot);
        boot.cache_ways = [12; 4];
        let b = TuneLimits::default().with_running_clusters(&boot);
        assert_eq!(a.active_harts, 0x0f0f);
        assert_eq!(a.active_harts, b.active_harts);
        let mut c = tuner().space.candidate(0).unwrap();
        assert_eq!(
            c.prefetch_setting().registers(),
            crate::X280Prefetch::OFF.registers()
        );
        c.prefetch = true;
        assert_eq!(
            c.prefetch_setting().registers(),
            crate::X280Prefetch::RECOMMENDED.registers()
        );
    }
    #[test]
    fn failed_validation_never_caches() {
        let t = tuner();
        let mut cache = TuneCache::default();
        let leaked = [(train(), 100)];
        assert!(
            t.tune(
                &mut cache,
                train(),
                HeldOutValidation {
                    cases: &leaked,
                    top_k: 1
                },
                |_, _| panic!()
            )
            .is_err()
        );
        assert!(
            t.tune(&mut cache, train(), held(), |_, _| Err(Error::other(
                "device error"
            )))
            .is_err()
        );
        assert!(
            t.tune(&mut cache, train(), held(), |_, i| Ok(Measurement {
                ns: 1,
                accurate: i.id == 1
            }))
            .is_err()
        );
        assert_eq!(cache.lookup(&t, train()).unwrap(), None);
    }
}
