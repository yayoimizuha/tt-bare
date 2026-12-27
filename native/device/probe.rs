//! One-shot route and descriptor checks for generated programs. Both run
//! by unicast on a selected worker, stop in reset and leave no resident code.
use super::*;
const SETUP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/setup_probe.bin"));
const IN: usize = 0xc000;
const PARAM: usize = 0xfc00;
const OUT: usize = 0xde00;
const ENDS: usize = 0xb080;
const _: () = {
    assert!(ENDS + (TILES - 1) * 32 <= completion::command::DESCRIPTOR);
    assert!(IN + TILES * 64 <= OUT && OUT + TILES * 64 <= PARAM && PARAM + 64 <= LAUNCH_BYTES);
};

impl Device {
    pub(super) fn run_probe(
        &mut self,
        leader: usize,
        program: &[u8],
        request: u32,
        expect: u32,
    ) -> Result<()> {
        let one = Tiles::new([leader])?;
        let mut input = [[0u32; 16]; TILES];
        input[leader][2] = leader as u32;
        input[leader][3] = request;
        input[leader][14] = !request;
        input[leader][15] = !(leader as u32);
        // Include actual probe traffic in the counters. Time is charged to
        // the outer setup, not to the execution interval of the user kernel.
        // Keep the current group mappings alive, but never use them here.
        let stats = self.stats;
        let interval = self.interval;
        let sessions = core::mem::take(&mut self.sequences);
        let broadcast = core::mem::take(&mut self.broadcast);
        let prior = self.traffic.code;
        debug_assert!(!self.dma_completion());
        // Single tile and legacy entry. The caller owns the entire
        // launch area and will replace the temporary image before use.
        let result =
            unsafe { self.launch_on(one, program, 0xb000, &mut input, Duration::from_secs(3)) };
        self.stats = stats;
        self.interval = interval;
        self.sequences = sessions;
        self.broadcast = broadcast;
        self.traffic.probes += 1;
        self.traffic.probe_code += self.traffic.code - prior;
        result?;
        let reply = input[leader];
        if reply[..4] != [1, 1, leader as u32, request]
            || reply[4..9] != [expect, 0, 0, 0, 0]
            || reply[9..14] != [1; 5]
            || reply[14..] != [!request, !(leader as u32)]
        {
            return Err(self.transport_failure(Error::other("invalid setup probe result")));
        }
        Ok(())
    }

    // Used after staged unicast or multicast. Drain the write streams and
    // confirm both end words on the leader or on each individual worker.
    pub(super) fn check_program_ends(&mut self, i: usize, code: &[u8]) -> Result<()> {
        let xy = tile(i);
        for end in [16, code.len()] {
            let (m, off) = self.bulk(xy, end - 4, 4)?;
            let word = unsafe { m.word(off).read_volatile() };
            if word.to_le_bytes() != code[end - 4..end] {
                return Err(self
                    .transport_failure(Error::other(format!("tile {i} program write mismatch"))));
            }
        }
        Ok(())
    }
    fn check_setup(&mut self, expected: &[[u32; 16]], got: &[[u32; 8]], code: &[u8]) -> Result<()> {
        for j in 0..expected.len() {
            if !reply_matches(&expected[j], &got[j], code) {
                let i = expected[j][4];
                return Err(self.transport_failure(Error::other(format!(
                    "tile {i} launch verification failed"
                ))));
            }
        }
        Ok(())
    }

    pub(super) fn probe_setup(&mut self, tiles: Tiles, code: &[u8]) -> Result<bool> {
        let count = tiles.0.count_ones() as usize - 1;
        let leader = 127 - tiles.0.leading_zeros() as usize;
        if count + 1 < 8
            || SETUP.len() > code.len()
            || !self.broadcast.scan
            || self.broadcast.origins & (1 << leader) == 0
            || self.poll_delay != Duration::ZERO
        {
            return Ok(false);
        }
        // Read back before launching the probe. It checks the two
        // program words on *every* peer, regardless of PCIe grouping.
        let begin = Instant::now();
        self.check_program_ends(leader, code)?;
        self.stats.code += begin.elapsed();
        let start = Instant::now();
        let mut expected = [[0u32; 16]; TILES];
        for (row, i) in tiles.indices().take(count).enumerate() {
            expected[row] = self.completion_descriptor(i);
        }
        let expected = &expected[..count];
        let mut got = [[0u32; 8]; TILES];
        let got = &mut got[..count];
        let xy = tile(leader);
        // The helper reconstructs the list in L1. Before releasing it,
        // verify all inputs over PCIe. After it stops, check each peer's
        // address, identity, complements, padding result and code ends.
        let request = ((count as u32) << 16) | code.len() as u32;
        let param = parameters(self.completion_descriptor(0), tiles, leader, request);
        self.put(xy, PARAM, bytes(&param))?;
        self.traffic.arguments += 64;
        let mut check = [0u32; 16];
        self.burst(xy, PARAM, &mut check)?;
        if check != param {
            return Err(self.transport_failure(Error::other("setup recipient list mismatch")));
        }
        self.run_probe(leader, SETUP, request, request)?;
        self.burst(xy, IN, got.as_flattened_mut())?;
        self.traffic.status += count * 32;
        self.check_setup(expected, got, code)?;
        self.install_descriptor(leader)?;
        self.stats.completion += start.elapsed();
        // Only the prefix on this worker changed. Keep ARC scratch intact.
        let restore = Instant::now();
        self.put(xy, 0, &code[..16])?;
        self.put(xy, 32, &code[32..SETUP.len()])?;
        self.traffic.code += SETUP.len() - 16;
        self.traffic.probe_code += SETUP.len() - 16;
        self.stats.code += restore.elapsed();
        Ok(true)
    }
}

fn parameters(mut base: [u32; 16], tiles: Tiles, leader: usize, request: u32) -> [u32; 16] {
    let mask = tiles.0 & !(1u128 << leader);
    for i in 0..4 {
        base[4 + i] = (mask >> (i * 32)) as u32;
        base[8 + i] = !base[4 + i];
    }
    base[12..].copy_from_slice(&[request, !request, leader as u32, !(leader as u32)]);
    base
}

fn reply_matches(expected: &[u32; 16], row: &[u32; 8], code: &[u8]) -> bool {
    expected[..6] == row[..6]
        && row[6].to_le_bytes() == code[12..16]
        && row[7].to_le_bytes() == code[code.len() - 4..]
}

#[cfg(test)]
include!("../../device/setup_reply.rs");

#[test]
fn every_reply_word() {
    for n in [68usize, 72, 76, 80] {
        let mut data = [0u8; 80];
        data[12..16].copy_from_slice(&42u32.to_le_bytes());
        data[n - 4..n].copy_from_slice(&123u32.to_le_bytes());
        let code = &data[..n];
        let mut expected = [0; 16];
        expected[..6].copy_from_slice(&[512, 0x10000000, !512, !0x10000000, 7, !7]);
        assert!(reply_matches(&expected, &reply(expected, 42, 123), code));
        for i in 0..16 {
            let mut broken = expected;
            broken[i] ^= 0x80000000;
            assert!(!reply_matches(&expected, &reply(broken, 42, 123), code));
        }
        for i in 0..8 {
            let mut broken = reply(expected, 42, 123);
            broken[i] ^= 1;
            assert!(!reply_matches(&expected, &broken, code));
        }
    }
}

#[cfg(test)]
fn reject_bad_mask() -> Result<()> {
    use alloc::string::ToString;
    let leader = 119;
    let peer = 0;
    let selected = Tiles::new([peer, leader])?;
    let sentinel = [0x31ae16u32; 16];
    // A bad complement in the *last* mask word and a mismatched count
    // must both fail before the first remote L1 write. No DMA is issued
    // by this probe. The addresses in the test are valid KMD addresses.
    for count in [1u32, 2] {
        let mut d = Device::open()?;
        d.verify_idle(selected)?;
        d.set_completion_mode(CompletionMode::Dma)?;
        assert!(d.select_completion(selected, true, false)?);
        let request = (count << 16) | SETUP.len() as u32;
        let mut param = parameters(d.completion_descriptor(0), selected, leader, request);
        if count == 1 {
            param[11] ^= 1;
        }
        d.put(
            tile(peer),
            completion::command::DESCRIPTOR,
            bytes(&sentinel),
        )?;
        d.put(tile(leader), PARAM, bytes(&param))?;
        let err = d.run_probe(leader, SETUP, request, request).unwrap_err();
        assert!(err.to_string().contains("status 0x2"), "{err}");
        assert!(d.healthy().is_err());
        drop(d);
        let mut reopened = Device::open_uncleaned()?;
        reopened.verify_idle(selected)?;
        let mut got = [0u32; 16];
        reopened.burst(tile(peer), completion::command::DESCRIPTOR, &mut got)?;
        assert_eq!(got, sentinel);
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn hardware() -> Result<()> {
    use alloc::string::ToString;
    reject_bad_mask()?;
    let code = crate::scale_image().bytes();
    let dense = Tiles::new((0..TILES).filter(|&i| i != 37))?;
    let fragmented = Tiles::new((0..81).map(|i| (43 * i + 31) % TILES).filter(|&i| i != 37))?;
    let isolated = Tiles::new((0..TILES).filter(|&i| i != 37 && (i / 12 + i % 12) % 2 == 0))?;
    for (tiles, fault) in [
        (dense, 12usize),
        (dense, code.len() - 4),
        (dense, usize::MAX),
        (fragmented, 12),
        (fragmented, code.len() - 4),
        (isolated, 12),
        (isolated, code.len() - 4),
    ] {
        let mut d = Device::open()?;
        d.set_completion_mode(CompletionMode::Dma)?;
        let canary = [0xa5u8; 64];
        // Guard the entry, input, descriptor and all probe scratch on an
        // unselected tile, including the high end of the last result row.
        let holes = [0x200, 0xb000, ENDS, 0xbfc0, IN, OUT, 0xfbc0, PARAM];
        for addr in holes {
            d.put(tile(37), addr, &canary)?;
        }
        let (_, report) = d.measure_tensix(|d| {
            let out = crate::scale_on(d, tiles, &[7; TILES])?;
            for (i, v) in out.into_iter().enumerate() {
                let expected = if tiles.0 & (1 << i) == 0 {
                    [0; 5]
                } else {
                    core::array::from_fn(|j| (i as u32 + 7) * (j + 1) as u32)
                };
                assert_eq!(v, expected);
            }
            Ok(())
        })?;
        assert_eq!(report.traffic.probes, 2);
        assert!(report.traffic.probe_code > SETUP.len());
        assert_eq!((report.launches, report.preparations), (1, 1));
        assert!(report.host >= report.phases.setup + report.active);
        let peer = if tiles == isolated {
            assert_eq!(d.launch_broadcast(), None);
            assert!(tiles.indices().all(|i| d.mailboxes.get(i).is_some()));
            0
        } else {
            assert_eq!(d.launch_broadcast(), Some(tiles));
            if tiles == fragmented {
                assert!(d.launch_bulk_rectangles() > 12);
            }
            (tiles.0 & !d.broadcast.tails()).trailing_zeros() as usize
        };
        assert!(peer < tiles.0.ilog2() as usize);
        d.verify_idle(Tiles::ALL)?;
        for addr in holes {
            let mut out = [0u8; 64];
            d.burst(tile(37), addr, &mut out)?;
            assert_eq!(out, canary);
        }
        let mut got = alloc::vec![0u8;code.len()];
        for i in tiles.indices() {
            d.burst(tile(i), 0, &mut got[..16])?;
            d.burst(tile(i), 32, &mut got[32..])?;
            assert_eq!(got, code);
            let mut desc = [0u32; 16];
            d.burst(tile(i), completion::command::DESCRIPTOR, &mut desc)?;
            assert_eq!(desc, d.completion_descriptor(i));
        }
        d.completions.disarm();
        if fault != usize::MAX {
            // Corrupt a word on a peer which can only be checked by the
            // gather. The peer stays in reset. Never run the bad program.
            let v = u32::from_le_bytes(code[fault..fault + 4].try_into().unwrap()) ^ 1;
            d.put(tile(peer), fault, &v.to_le_bytes())?;
            let err = d.probe_setup(tiles, code).unwrap_err();
            assert!(
                err.to_string()
                    .contains(&format!("tile {peer} launch verification failed"))
            );
        } else {
            // Only perturb the comparison copy. No modified host address
            // is ever installed on the card.
            let want = d.completion_descriptor(peer);
            let mut actual = want;
            actual[15] ^= 1;
            let head = u32::from_le_bytes(code[12..16].try_into().unwrap());
            let tail = u32::from_le_bytes(code.last_chunk().copied().unwrap());
            let bad = reply(actual, head, tail);
            assert!(d.check_setup(&[want], &[bad], code).is_err());
        }
        assert!(d.healthy().is_err());
        assert!(crate::scale_on(&mut d, tiles, &[0; TILES]).is_err());
    }
    Ok(())
}
