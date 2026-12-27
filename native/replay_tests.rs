use crate::{LoopStrategy::*, ReplayPlan, ReplaySpan};
#[test]
fn replay_bounds() {
    let a = ReplaySpan::new(0, 32).unwrap();
    assert_eq!((a.record(), a.play()), (0x04000203, 0x04000200));
    let last = ReplaySpan::new(31, 1).unwrap();
    assert!(a.overlaps(last));
    assert!(!ReplaySpan::new(0, 31).unwrap().overlaps(last));
    assert_eq!(ReplaySpan::new(0, 0), None);
    assert_eq!(ReplaySpan::new(1, 32), None);
    assert_eq!(ReplaySpan::new(u32::MAX, 32), None);
    for s in [Replay, Unroll, Mop, Auto] {
        for n in [0, 1, 1025, u32::MAX] {
            assert!(ReplayPlan::new(1, n, s).is_none());
        }
        assert!(ReplayPlan::at(5, 31, s, 28).is_none());
    }
}
#[test]
fn replay_expansion_counts() {
    for body in 1..=32 {
        for n in 2..=1024 {
            for strategy in [Replay, Unroll, Mop, Auto] {
                for first in [0, 32 - body] {
                    let Some(plan) = ReplayPlan::at(body, n, strategy, first) else {
                        assert!(strategy == Unroll && n * body > 4096);
                        continue;
                    };
                    if let Some(span) = plan.span() {
                        assert_eq!(span.first(), first);
                        assert_eq!(span.words(), body * plan.copies());
                        let tail = plan.tail().map_or(0, |r| r.words());
                        assert!(tail < span.words());
                        assert_eq!(span.words() * (1 + plan.plays()) + tail, n * body);
                    } else {
                        assert_eq!(plan.issued_words(), n * body);
                    }
                    assert!(plan.issued_words() <= 4096);
                }
            }
        }
    }
}
