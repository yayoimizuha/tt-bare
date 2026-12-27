//! Host-only P150a decisions. No initialization, clock or WayEnable writes.
use crate::{Controller, Network, Normalization, Unary, X280Prefetch, X280TensorCache};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Placement {
    #[default]
    Auto,
    Tensix,
    X280,
    /// Consecutive leading rows assigned to Tensix.
    Split(usize),
}

#[derive(Debug, Clone, Copy)]
pub enum Operation {
    Unary(Unary),
    Normalize { axis: usize, op: Normalization },
}

#[derive(Debug, Default, Clone, Copy)]
pub struct X280DispatchPolicy {
    pub placement: Placement,
    pub cache: Option<X280TensorCache>,
    /// Opt in to temporarily programming the policy recommendation.
    /// Default preserves preconfigured hardware. Explicit prefetch implies opt-in.
    pub manage_prefetch: bool,
    /// Override the recommendation for this operation.
    pub prefetch: Option<X280Prefetch>,
    pub network: Option<Network>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Resources {
    pub mask: u16,
    pub cache_ways: [u8; 4],
    pub rvv: bool,
    pub direct: bool,
    pub input_aligned: bool,
    /// Per bank, after allocating the output.
    pub scratch_bytes: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct AutoOffloadDecision {
    pub placement: Placement,
    pub cache: X280TensorCache,
    pub prefetch: X280Prefetch,
    pub network: Network,
    pub reason: &'static str,
    pub cache_reason: &'static str,
    pub network_reason: &'static str,
    pub prefetch_reason: &'static str,
}

impl X280DispatchPolicy {
    /// D02 echo including setup at 10 iterations was 38 vs 53 us, at
    /// 100 it was 160 vs 100 us. D03 counted feedback confirms at 1000.
    /// Supply only harts reserved for graph control (including TLB slot 31).
    pub fn controller(
        mask: u16,
        dependent: bool,
        count: usize,
        requested: Option<Controller>,
    ) -> (Controller, &'static str) {
        if let Some(c) = requested {
            return (c, "explicit controller");
        }
        if !dependent {
            return (Controller::Host, "D02 independent host batch");
        }
        if mask == 0 || count < 100 {
            return (
                Controller::Host,
                "no reserved hart or below D02 measured win",
            );
        }
        (
            Controller::X280(mask.trailing_zeros() as usize),
            "D02/D03 dependent resident loop",
        )
    }
}

/// Repeated end-to-end measurements for the same workload, including
/// detection, synchronization and transfers. Supply only bit-verified paths.
#[derive(Default, Debug, Clone, Copy)]
pub struct H1Measurements {
    pub tensix_ns: u64,
    pub encode_ns: Option<u64>,
    pub exact_ns: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum H1Choice {
    Tensix,
    Encode,
    ExactDots,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offload::Placement::*;
    use H1Choice as H;
    fn full() -> Resources {
        Resources {
            mask: u16::MAX,
            cache_ways: [15; 4],
            rvv: true,
            direct: true,
            input_aligned: true,
            scratch_bytes: 266240,
        }
    }

    #[test]
    fn x07_decisions() {
        let p = X280DispatchPolicy::default();
        let gelu = Operation::Unary(Unary::Gelu);
        let large = [1024; 2];
        let d = p.decide(large, gelu, full()).unwrap();
        assert_eq!(d.placement, Split(128));
        assert_eq!(d.network, Network::Noc1);
        assert_eq!(d.cache, X280TensorCache::Inputs);
        assert_eq!(d.prefetch, X280Prefetch::RECOMMENDED);
        assert_eq!(p.decide([513, 575], gelu, full()).unwrap().placement, X280);
        for r in [
            Resources::default(),
            Resources {
                mask: 0xff,
                ..full()
            },
            Resources {
                rvv: false,
                ..full()
            },
            Resources {
                cache_ways: [1; 4],
                ..full()
            },
            Resources {
                scratch_bytes: 266239,
                ..full()
            },
            Resources {
                direct: false,
                ..full()
            },
        ] {
            assert_eq!(p.decide(large, gelu, r).unwrap().placement, Tensix);
        }
        for shape in [[1, 1024], [256, 512], [8193, 512], [1024, 2049]] {
            assert_eq!(p.decide(shape, gelu, full()).unwrap().placement, Tensix);
        }
        assert!(p.decide([usize::MAX, 2], gelu, full()).is_err());
        assert_eq!(
            p.decide(large, Operation::Unary(Unary::Copy), full())
                .unwrap()
                .placement,
            Tensix
        );
        let norm = Operation::Normalize {
            axis: 0,
            op: Normalization::LayerNorm { eps: 1e-5 },
        };
        assert_eq!(p.decide(large, norm, full()).unwrap().placement, Split(640));
    }

    #[test]
    fn overrides_and_bounds() {
        let mut p = X280DispatchPolicy {
            manage_prefetch: false,
            placement: Split(256),
            network: Some(Network::Noc0),
            prefetch: Some(X280Prefetch::OFF),
            cache: Some(X280TensorCache::InputsAndOutput),
        };
        let get = |p: X280DispatchPolicy, r| p.decide([1024; 2], Operation::Unary(Unary::Exp), r);
        let d = get(p, full()).unwrap();
        assert_eq!(d.placement, Split(256));
        assert_eq!(d.network, Network::Noc0);
        assert_eq!(d.prefetch, X280Prefetch::OFF);
        assert_eq!(d.cache, X280TensorCache::InputsAndOutput);
        let odd = Resources {
            input_aligned: false,
            ..full()
        };
        assert!(get(p, odd).is_err());
        p.cache = None;
        assert_eq!(get(p, odd).unwrap().cache, X280TensorCache::Work);
        for t in [Split(0), Split(129), Split(1024)] {
            p.placement = t;
            assert!(get(p, full()).is_err());
        }
        p.placement = X280;
        assert!(get(p, Resources::default()).is_err());
        assert_eq!(
            get(
                p,
                Resources {
                    scratch_bytes: 0,
                    ..full()
                }
            )
            .unwrap()
            .cache,
            X280TensorCache::Lim
        );
        p.placement = Tensix;
        assert_eq!(get(p, full()).unwrap().placement, Tensix);
    }

    #[test]
    fn control_and_h1() {
        let ctrl = X280DispatchPolicy::controller;
        assert_eq!(ctrl(8, true, 99, None).0, Controller::Host);
        assert_eq!(ctrl(8, true, 100, None).0, Controller::X280(3));
        assert_eq!(ctrl(8, false, 1000, None).0, Controller::Host);
        assert_eq!(ctrl(0, true, 1000, None).0, Controller::Host);
        assert_eq!(
            ctrl(8, true, 1000, Some(Controller::Host)).0,
            Controller::Host
        );
        let h = X280DispatchPolicy::h1;
        for (k, n) in [(1024, 0), (1024, 32), (19456, 1), (32768, 8192)] {
            assert_eq!(h(k, n, false, 1, H1Measurements::default()).0, H::Tensix);
        }
        let m = H1Measurements {
            tensix_ns: 100,
            encode_ns: Some(90),
            exact_ns: Some(80),
        };
        assert_eq!(h(1024, 0, false, 1, m).0, H::Encode);
        assert_eq!(h(1024, 0, true, 1, m).0, H::Tensix);
        assert_eq!(h(1024, 1, true, 1, m).0, H::ExactDots);
        assert_eq!(h(32769, 1, false, 1, m).0, H::Tensix);
        assert_eq!(h(1024, 1, false, 0, m).0, H::Tensix);
    }
}
