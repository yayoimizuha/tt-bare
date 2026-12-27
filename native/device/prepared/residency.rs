//! Worker-local immutable images. The map is only valid while Device
//! reports a successfully retained code or transfer image. A raw launch, an
//! unrelated L1/control write or an error clears that validity marker.
use super::*;

#[derive(Default)]
pub(in crate::device) struct Residency {
    // Disjoint sets. Bound storage by the number of workers, even when
    // callers alternate a large number of different tile selections.
    images: Vec<(u128, &'static [u8])>,
    descriptors: u128,
    pub(super) patches: updates::Cache,
}

fn same(a: &[u8], b: &[u8]) -> bool {
    core::ptr::eq(a, b) || a == b
}
// Bound host work on launches that bring many unrelated kernels back
// together. Larger sets get the normal full image replacement.
const MAX_SOURCES: usize = 4;
pub(super) struct Change {
    pub(super) workers: u128,
    pub(super) stubs: bool,
    prior: [&'static [u8]; MAX_SOURCES],
    sources: usize,
}
impl Change {
    pub(super) fn sources(&self) -> &[&'static [u8]] {
        self.prior.get(..self.sources).unwrap_or_default()
    }
}
impl Residency {
    pub(super) fn clear(&mut self) {
        self.images.clear();
        self.descriptors = 0;
    }
    pub(super) fn remember(&mut self, tiles: Tiles, code: &'static [u8], dma: bool) {
        if dma {
            self.descriptors |= tiles.0;
        } else {
            self.descriptors &= !tiles.0;
        }
        // Masks are disjoint. A subset hit cannot affect another entry.
        if self
            .images
            .iter()
            .any(|&(mask, old)| tiles.0 & !mask == 0 && core::ptr::eq(old, code))
        {
            return;
        }
        let mut pending = tiles.0;
        for (mask, bytes) in &mut self.images {
            if same(bytes, code) {
                *mask |= tiles.0;
                pending = 0;
            } else {
                *mask &= !tiles.0;
            }
        }
        self.images.retain(|(m, _)| *m != 0);
        if pending != 0 {
            self.images.push((pending, code));
        }
        debug_assert!(self.images.len() <= TILES);
    }
    // Never infer image identity from the trailer alone. An ambiguous
    // tag requires a full setup even when the old entry stubs match.
    pub(super) fn change(&self, tiles: Tiles, code: &[u8], dma: bool) -> Option<Change> {
        if dma && self.descriptors & tiles.0 != tiles.0 {
            return None;
        }
        let mut missing = tiles.0;
        let mut workers = 0;
        let mut stubs = false;
        let mut prior: [&'static [u8]; MAX_SOURCES] = [&[]; MAX_SOURCES];
        let mut sources = 0;
        for &(mask, old) in &self.images {
            let active = mask & tiles.0;
            if active == 0 {
                continue;
            }
            missing &= !active;
            if !same(old, code) {
                if tag(old) == tag(code) {
                    return None;
                }
                if let Some(slot) = prior.get_mut(sources) {
                    *slot = old;
                }
                sources += 1;
                workers |= active;
                stubs |= old.get(..0x400) != code.get(..0x400);
            }
        }
        (missing == 0).then_some(Change {
            workers,
            stubs,
            prior,
            sources,
        })
    }
}

#[cfg(test)]
#[test]
fn disjoint_ownership_and_tag_collision() {
    let mut state = Residency::default();
    let a = Tiles::new([1, 4, 5, 8]).unwrap();
    let b = Tiles::new([1, 2, 8]).unwrap();
    let c = Tiles(a.0 | b.0);
    let x = b"aaa0012";
    let y = b"aaa0013";
    state.remember(a, x, true);
    assert!(state.change(b, x, false).is_none());
    state.remember(b, y, false);
    assert!(state.change(c, x, true).is_none());
    assert_eq!(state.change(c, x, false).unwrap().workers, b.0);
    assert_eq!(state.change(c, y, false).unwrap().workers, a.0 & !b.0);
    assert!(state.change(c, b"bbb0012", false).is_none());
    state.remember(c, x, true);
    assert_eq!(state.images.len(), 1);
    assert_eq!(state.change(a, x, true).unwrap().workers, 0);
    state.clear();
    for (i, code) in [b"0010", b"0011", b"0012", b"0013", b"0014"]
        .into_iter()
        .enumerate()
    {
        state.remember(Tiles(1 << i), code, true);
        let change = state.change(Tiles((2 << i) - 1), b"9999", true).unwrap();
        assert_eq!(
            change.sources().len(),
            if i < MAX_SOURCES { i + 1 } else { 0 }
        );
    }
    state.clear();
    assert!(state.change(b, x, false).is_none());
}

#[test]
fn mixed_workers_preserve_disjoint_images_until_invalidation() {
    let mut state = Residency::default();
    let compute = Tiles::new(0..100).unwrap();
    let copy = Tiles::new(100..108).unwrap();
    let host = Tiles::new([119]).unwrap();
    let a = crate::scale_image().bytes();
    let b = RetainedImage::Gddr.kernel().bytes();
    let c = RetainedImage::Host.kernel().bytes();
    let roles = [(compute, a), (copy, b), (host, c)];
    for (tiles, code) in roles {
        assert!(state.change(tiles, code, true).is_none());
        state.remember(tiles, code, true);
    }
    for (tiles, code) in roles.into_iter().cycle().take(12) {
        assert_eq!(state.change(tiles, code, true).unwrap().workers, 0);
        state.remember(tiles, code, true);
    }
    let overlap = Tiles::new(96..108).unwrap();
    assert_eq!(
        state.change(overlap, b, true).unwrap().workers,
        compute.0 & overlap.0
    );
    state.remember(overlap, b, true);
    assert_eq!(
        state.change(compute, a, true).unwrap().workers,
        compute.0 & overlap.0
    );
    assert_eq!(state.change(host, c, true).unwrap().workers, 0);
    state.clear();
    for (tiles, code) in roles {
        assert!(state.change(tiles, code, false).is_none());
    }
}
