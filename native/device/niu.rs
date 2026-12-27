//! Normalize only the reproducible P150a boot residue on worker 0, NoC 0.
use super::*;
use crate::dataflow::Noc;

const BASE: usize = 0xffb2_0000;
const BOOT_ACK_EXCESS: u32 = 11_328;
const BOOT_PENDING: u32 = 0u32.wrapping_sub(BOOT_ACK_EXCESS) & 255;

fn boot_residue(
    [
        reads,
        sent,
        replies,
        writes,
        issued,
        acks,
        pending,
        outgoing,
    ]: [u32; 8],
) -> bool {
    reads == sent
        && sent == replies
        && writes == issued
        && acks.wrapping_sub(writes) == BOOT_ACK_EXCESS
        && pending == BOOT_PENDING
        && outgoing == 0
}

impl Device {
    // Called under the device lock after checking the entire grid is in reset.
    // Unknown states remain visible for diagnosis. start_on rejects busy IDs.
    pub(super) fn normalize_boot_id(&mut self) -> Result<()> {
        let worker = tile(0);
        if self.x280_busy || self.read(worker, BASE + 0x240)? != BOOT_PENDING {
            return Ok(());
        }
        let before = self.niu_snapshot(0, Noc::Zero, 0)?;
        if !boot_residue(before) || self.read(worker, BASE + 0x100)? & (1 << 16) != 0 {
            return Ok(());
        }
        for lane in 0..4 {
            if self.read(worker, BASE + lane * 0x800 + 0x40)? != 0 {
                return Ok(());
            }
        }
        for id in 1..16 {
            if self.read(worker, BASE + 0x240 + id * 4)? != 0
                || self.read(worker, BASE + 0x280 + id * 4)? != 0
            {
                return Ok(());
            }
        }
        if self.niu_snapshot(0, Noc::Zero, 0)? != before {
            return Ok(());
        }
        // Write-only bit mask. Never clear another ID or change the NIU configuration.
        self.write(worker, BASE + 0x60, 1)?;
        let mut expected = before;
        expected[6] = 0;
        if self.niu_snapshot(0, Noc::Zero, 0)? != expected {
            return Err(Error::other("worker 0 NoC 0 ID 0 normalization failed"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn only_known_boot_residue() {
    let boot = [1, 1, 1, 772, 772, 12100, 192, 0];
    assert!(boot_residue(boot));
    for i in 0..8 {
        let mut changed = boot;
        changed[i] += 1;
        assert!(!boot_residue(changed));
    }
    assert!(!boot_residue([0; 8]));
    assert!(boot_residue([0, 0, 0, u32::MAX, u32::MAX, 11327, 192, 0]));
}
