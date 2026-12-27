//! A description of the immediately preceding, verified archive. Only
//! internal code holding the inputs and exclusive scratch may use it.
use super::*;

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Archive {
    keep: [bool; 2],
    planes: u32,
    policy: u32,
}
impl Archive {
    // A rejected diagonal transform leaves the original, unshifted panels.
    // If only one operand matches, a previously accepted transform depends
    // on the *other* input. Never reuse it. New proposals invalidate both
    // sides in the device image before the first scan (see build.rs).
    pub(super) fn from_tile(plan: &Plan, same: [bool; 2], t: &GemmCounters) -> Self {
        let policy = if t.rejected_shift != 0 {
            1
        } else {
            t.scale_policy.max(1)
        };
        if !plan.reuse || plan.side != 0 || !same.contains(&true) || policy > 1 && same != [true; 2]
        {
            return Self::default();
        }
        Self {
            keep: same,
            planes: t.start_planes,
            policy,
        }
    }
    pub(super) fn retained(plan: &Plan, same: [bool; 2], report: &Report) -> Self {
        if report.launches != 1 {
            return Self::default();
        }
        report
            .profile
            .tiles()
            .first()
            .map_or(Self::default(), |tile| Self::from_tile(plan, same, tile))
    }
    pub(super) fn both(self) -> bool {
        self.keep == [true; 2]
    }
    pub(super) fn active(self) -> bool {
        self.keep.contains(&true)
    }
    pub(super) fn configure(self, plan: &Plan, boxes: &mut [[u32; 1024]]) {
        if !self.active() {
            return;
        }
        for b in boxes.iter_mut() {
            let ap = b[51] * 10;
            let bp = b[52] * 12;
            b[123] = b[54] + if self.keep[0] { ap } else { 0 };
            b[124] = ap + if self.keep[1] { 0 } else { bp };
            b[125] = if self.both() { self.policy } else { 0 };
            // Fast starts with 20 planes only if both operands have passed
            // the bound. A prior 21-plane decision is conservative even
            // when the changed side was the only one that needed it.
            if plan.mode == Mode::Fast && self.planes == 21 {
                b[96] = 1;
            }
        }
    }
    pub(super) fn verify(self, boxes: &[[u32; 1024]]) -> Result<[usize; 2]> {
        if !self.active() || (!self.both() && boxes[0][109] > 1) {
            return Ok([0; 2]);
        }
        let mut counts = [0; 2];
        let ap = boxes[0][51] as usize * 10;
        let bp = boxes[0][52] as usize * 12;
        if self.keep[0] {
            counts[0] = ap;
        }
        if self.keep[1] {
            counts[1] = bp;
        }
        let cold = ap + bp - counts[0] - counts[1];
        // Idle encoders must not have scanned or converted data. Every
        // assigned tile must have completed the expected input sequence.
        let sections = boxes[0][2];
        for (id, b) in boxes.iter().enumerate() {
            let panels = cold.saturating_sub(id).div_ceil(TILES) as u32;
            if panels == 0 && (b[61] | b[62] | b[73]) != 0
                || panels != 0 && b[64] < panels * sections * 8
                || b[97] < self.planes
                || self.both() && b[109].max(1) != self.policy
            {
                return Err(Error::other("GEMM archive reuse counters disagree"));
            }
        }
        Ok(counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(mode: Mode, policy: u32, rejected: u32, planes: u32) -> (Plan, GemmProfile) {
        let p = Plan::new(1280, 1024, 1536, mode).unwrap();
        let mut data = p.config(0, 0);
        for b in &mut data {
            b[97] = planes;
            b[109] = policy;
            b[111] = rejected;
        }
        let mut prof = GemmProfile::default();
        prof.collect(1, &p, Duration::ZERO, &data);
        (p, prof)
    }
    #[test]
    fn scaling_depends_on_both_operands() {
        for mode in [Mode::Guarded, Mode::Exact] {
            for policy in [1, 2, 3] {
                for rejected in 0..=u32::from(policy != 1) {
                    let (mut p, prof) = sample(mode, policy, rejected, 21);
                    let t = &prof.tiles()[0];
                    for same in [[true, true], [true, false], [false, true], [false, false]] {
                        let a = Archive::from_tile(&p, same, t);
                        assert_eq!(
                            a.active(),
                            same == [true, true]
                                || same.contains(&true) && (policy == 1 || rejected != 0)
                        );
                        if !a.active() {
                            continue;
                        }
                        let mut data = p.config(0, 0);
                        a.configure(&p, &mut data);
                        for (i, b) in data.iter_mut().enumerate() {
                            assert_eq!(b[123] as usize, i + if same[0] { 10 } else { 0 });
                            assert_eq!(b[124], if same[1] { 10 } else { 22 });
                            b[109] = if a.both() { a.policy } else { 1 };
                            b[97] = 21;
                            if b[123] < b[124] {
                                b[64] = 8;
                                b[61] = 15;
                            }
                        }
                        assert_eq!(
                            a.verify(&data).unwrap(),
                            [usize::from(same[0]) * 10, usize::from(same[1]) * 12]
                        );
                        data[TILES - 1][61] = 1;
                        assert!(a.verify(&data).is_err());
                        if !a.both() {
                            data[0][109] = 3;
                            assert_eq!(a.verify(&data).unwrap(), [0, 0]);
                        }
                    }
                    p.reuse = false;
                    assert!(!Archive::from_tile(&p, [true; 2], t).active());
                }
            }
        }
    }
    #[test]
    fn short_crt_and_disabled_paths() {
        for planes in [20, 21] {
            let (p, prof) = sample(Mode::Fast, 0, 0, planes);
            let a = Archive::from_tile(&p, [false, true], &prof.tiles()[0]);
            let mut data = p.config(0, 0);
            a.configure(&p, &mut data);
            assert!(data.iter().all(|s| s[96] == planes - 20));
        }
        for mode in [Mode::Guarded, Mode::Fast, Mode::Accu, Mode::Exact] {
            let p = Plan::new(3840, 1024, 1536, mode).unwrap();
            let image = p.image_for(true);
            assert_ne!(image, p.image());
            assert!(image.len() <= 0x19000 && image[16..32].iter().all(|&b| b == 0));
            assert!(image.iter().skip(0xb000).take(8192).all(|&b| b == 0));
        }
    }
}
