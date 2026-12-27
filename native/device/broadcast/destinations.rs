//! The same masks and expected words for the hardware and simulator.
//! Each read checks the latest writer, including tiles that did not participate.
use super::*;

pub(super) const LOC: usize = 0xa000;
pub(super) fn check_all(mut submit: impl FnMut(u32, &[Mesh], &[u32; TILES])) {
    let mut expected = [0; TILES];
    let mut seq = 0u32;
    let mut check = |tiles: Tiles, rects: &[Mesh]| {
        seq += 1;
        for i in tiles.indices() {
            expected[i] = seq;
        }
        submit(seq, rects, &expected);
    };
    for y in 0..10 {
        for x in 0..12 {
            for h in 1..=10 - y {
                for w in 1..=12 - x {
                    let tiles = Tiles::new((y..y + h).flat_map(|r| (12 * r + x)..(12 * r + x + w)))
                        .unwrap();
                    if h * w == 1 {
                        assert!(cover(tiles).is_none());
                        check(tiles, &[Mesh::new((12 * y + x) as u32, 1, 1).unwrap()]);
                        continue;
                    }
                    let (rects, n) = cover(tiles).unwrap();
                    assert_eq!(n, 1);
                    check(tiles, &rects[..n]);
                }
            }
        }
    }
    for i in 0..TILES {
        for j in 0..=i {
            let tiles = Tiles(Tiles::ALL.0 & !(1 << i) & !(1 << j));
            let (rects, n) = cover(tiles).unwrap();
            check(tiles, &rects[..n]);
        }
    }
    assert_eq!(seq, 4290 + 7260);
    std::println!(
        "checked {seq} masks, {} worker readbacks",
        seq as usize * TILES
    );
}

#[test]
#[ignore = "overwrites 0xa000..0xa004 in every idle worker L1 on P150a"]
fn hardware() -> Result<()> {
    let _card = crate::tests::CARD.lock().unwrap();
    let mut d = Device::open()?;
    d.verify_idle(Tiles::ALL)?;
    d.reserve_launch_windows(Tiles::ALL)?;
    for i in 0..TILES {
        d.put(tile(i), LOC, &0u32.to_le_bytes())?;
    }
    check_all(|seq, rects, expected| {
        for &mesh in rects {
            unsafe {
                d.write_l1_multicast(mesh, LOC, &seq.to_le_bytes()).unwrap();
            }
        }
        for (i, &word) in expected.iter().enumerate() {
            let got = unsafe { d.mailbox_word(i, LOC).unwrap().read_volatile() };
            assert_eq!(got, word, "case {seq}, worker {i}, {rects:?}");
        }
    });
    d.verify_idle(Tiles::ALL)
}
