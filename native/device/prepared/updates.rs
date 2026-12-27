//! A short list of changed 64-byte lines between immutable L1 images.
//! The comparison uses every byte. Image tags alone are not identities.
use core::ops::Range;

const START: usize = 0x400;
const MAX_RUNS: usize = 6;

// Cache only the host-side diff between two immutable byte slices.
// No entry asserts L1 residency. The caller must first verify ownership,
// descriptors and unambiguous tags for the complete selection.
struct Patch {
    from: &'static [u8],
    to: &'static [u8],
    update: Updates,
}
#[derive(Default)]
pub(super) struct Cache {
    slots: [Option<Patch>; 4],
    next: usize,
}
impl Cache {
    pub(super) fn plan(
        &mut self,
        stubs: bool,
        sources: &[&'static [u8]],
        code: &'static [u8],
    ) -> Updates {
        if stubs || sources.len() != 1 {
            return Updates::new(stubs, sources, code);
        }
        let from = sources[0];
        for p in self.slots.iter().flatten() {
            if core::ptr::eq(p.from, from) && core::ptr::eq(p.to, code) {
                return p.update.clone();
            }
        }
        let update = Updates::new(false, sources, code);
        self.slots[self.next] = Some(Patch {
            from,
            to: code,
            update: update.clone(),
        });
        self.next = (self.next + 1) % self.slots.len();
        update
    }
}

#[derive(Clone)]
pub(super) struct Updates {
    ranges: [Range<usize>; MAX_RUNS],
    count: usize,
}
impl Updates {
    pub(super) fn full(stubs: bool, end: usize) -> Self {
        let mut ranges = [const { 0..0 }; MAX_RUNS];
        if stubs {
            // Never write to the ARC scratch area at 0x10..0x20.
            ranges[0] = 0..16;
            ranges[1] = 32..end;
        } else {
            ranges[0] = START..end;
        }
        Self {
            ranges,
            count: if stubs { 2 } else { 1 },
        }
    }

    pub(super) fn new(stubs: bool, prior: &[&[u8]], code: &[u8]) -> Self {
        let full = Self::full(stubs, code.len());
        if stubs || prior.is_empty() {
            return full;
        }
        let mut update = Self {
            ranges: [const { 0..0 }; MAX_RUNS],
            count: 0,
        };
        let mut bytes = 0;
        for (index, line) in code[START..].chunks(64).enumerate() {
            let start = START + index * 64;
            let end = start + line.len();
            if end != code.len() && prior.iter().all(|old| old.get(start..end) == Some(line)) {
                continue;
            }
            bytes += line.len();
            if 2 * bytes > code.len() - START {
                return full;
            }
            let n = update.count;
            if n > 0 && update.ranges[n - 1].end == start {
                update.ranges[n - 1].end = end;
            } else if n == MAX_RUNS {
                return full;
            } else {
                update.ranges[n] = start..end;
                update.count += 1;
            }
        }
        update
    }
    pub(super) fn runs(&self) -> &[Range<usize>] {
        &self.ranges[..self.count]
    }
    pub(super) fn bytes(&self) -> usize {
        self.runs().iter().map(|r| r.len()).sum()
    }
}

#[test]
fn reconstruct() {
    static OLD: [u8; 0x1334] = [0x1e; 0x1334];
    for i in START..OLD.len() {
        let mut code = OLD;
        code[i] ^= 1;
        *code.last_mut().unwrap() ^= 4;
        let update = Updates::new(false, &[&OLD], &code);
        assert!(update.bytes() <= 128);
        let mut got = OLD;
        for r in update.runs() {
            got[r.clone()].copy_from_slice(&code[r.clone()]);
        }
        assert_eq!(got, code);
    }
    for step in [1, 36, 64, 128, 193, 768] {
        let mut code = OLD;
        for i in (START..OLD.len()).step_by(step) {
            code[i] ^= 1;
        }
        let mut got = OLD;
        for r in Updates::new(false, &[&OLD], &code).runs() {
            got[r.clone()].copy_from_slice(&code[r.clone()]);
        }
        assert_eq!(got, code);
    }
    // Both the new trailer and any bytes beyond the resident program
    // must be sent, including partial cache lines.
    for len in (0x410..=0x1600).step_by(4) {
        let mut code = [0x1eu8; 0x1600];
        code[len - 4..len].fill(0xf4);
        let mut got = [0u8; 0x1600];
        got[..OLD.len()].copy_from_slice(&OLD);
        for r in Updates::new(false, &[&OLD], &code[..len]).runs() {
            got[r.clone()].copy_from_slice(&code[r.clone()]);
        }
        assert_eq!(got[..len], code[..len]);
    }
    assert_eq!(
        Updates::new(true, &[&OLD], &OLD).runs(),
        &[0..16, 32..OLD.len()]
    );
    assert_eq!(Updates::new(false, &[], &OLD).bytes(), OLD.len() - START);
    let mut a = OLD;
    let mut b = OLD;
    a[0x608] = 3;
    b[0xa84] = 13;
    b[0x710] = 21;
    let patch = Updates::new(false, &[&a, &b], &OLD);
    assert!(patch.bytes() < 4 * 64);
    for dst in [&mut a, &mut b] {
        for r in patch.runs() {
            dst[r.clone()].copy_from_slice(&OLD[r.clone()]);
        }
        assert_eq!(*dst, OLD);
    }
}

#[test]
fn cached_patch_requires_both_slices() {
    static A: [u8; 2048] = [0; 2048];
    static B: [u8; 2048] = {
        let mut b = A;
        b[1200] = 1;
        b
    };
    static C: [u8; 2048] = {
        let mut c = A;
        c[1400] = 1;
        c
    };
    let mut cache = Cache::default();
    for (from, to) in [(&A, &B), (&A, &C), (&C, &B), (&A, &B)] {
        let patch = cache.plan(false, &[from], to);
        assert_eq!(patch.runs(), Updates::new(false, &[from], to).runs());
    }
    assert_eq!(cache.next, 3);
    assert_eq!(cache.plan(true, &[&A], &B).runs(), &[0..16, 32..2048]);
    assert_eq!(
        cache.plan(false, &[&A, &C], &B).runs(),
        Updates::new(false, &[&A, &C], &B).runs()
    );
}
