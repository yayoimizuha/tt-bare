//! Functional cross-check through the Blackhole PCIe model. The only input
//! from tt-bare is the exact CONFIGURE_TLB request and the rectangle list.
//! See tools/check-ttsim. No host driver, silicon or simulator clock timing.
use super::*;

#[link(name = "ttsim")]
unsafe extern "C" {
    fn libttsim_init();
    fn libttsim_exit();
    fn libttsim_pci_config_rd32(bdf: u32, offset: u32) -> u32;
    fn libttsim_pci_config_wr32(bdf: u32, offset: u32, value: u32);
    fn libttsim_pci_mem_rd_bytes(pa: u64, data: *mut u8, len: u32);
    fn libttsim_pci_mem_wr_bytes(pa: u64, data: *const u8, len: u32);
}

struct Sim(u64);
impl Sim {
    fn open() -> Self {
        unsafe {
            libttsim_init();
            assert_eq!(libttsim_pci_config_rd32(0, 0), 0xb140_1e52);
            let lo = libttsim_pci_config_rd32(0, 0x10) & !15;
            let hi = libttsim_pci_config_rd32(0, 0x14);
            libttsim_pci_config_wr32(0, 4, 2);
            Self(u64::from(lo) | (u64::from(hi) << 32))
        }
    }
    fn put(&self, addr: usize, data: &[u8]) {
        unsafe {
            libttsim_pci_mem_wr_bytes(
                self.0 + addr as u64,
                data.as_ptr(),
                data.len().try_into().unwrap(),
            )
        }
    }
    fn write(&self, addr: usize, value: u32) {
        self.put(addr, &value.to_le_bytes());
    }
    fn read(&self, addr: usize) -> u32 {
        let mut bytes = [0; 4];
        unsafe { libttsim_pci_mem_rd_bytes(self.0 + addr as u64, bytes.as_mut_ptr(), 4) }
        u32::from_le_bytes(bytes)
    }

    // Independent translation of the tt-kmd 2.13.0 ioctl fields into the
    // hardware's 96-bit BAR0 entry, restricted to our default mode.
    fn set(&self, [id, addr, xy, flags, r0, r1]: [u64; 6]) -> usize {
        let i = id as usize;
        assert!(i < 201 && addr & (SIZE as u64 - 1) == 0);
        assert!(matches!(flags, 0 | 256) && (r0 | r1) == 0);
        let mut bits = u128::from(addr >> 21) | (u128::from(flags >> 8) << 69);
        for n in 0..4 {
            let v = (xy >> (16 * n)) & 0xffff;
            assert!(v < 64);
            bits |= u128::from(v) << (43 + 6 * n);
        }
        for n in 0..3 {
            self.write(0x1fc0_0000 + 12 * i + 4 * n, (bits >> (32 * n)) as u32);
        }
        if i < 32 {
            self.write(0x1fc0_09d8 + 4 * i, 0);
        }
        i * SIZE
    }
    // Construct expected worker addresses independently of tile()/Mesh.
    fn unicast(&self, i: usize, addr: usize) -> usize {
        let x = [1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 13, 14][i % 12];
        let y = 2 + i / 12;
        self.set([
            i as u64,
            (addr & !(SIZE - 1)) as u64,
            (x | (y << 16)) as u64,
            0,
            0,
            0,
        ])
    }
}
impl Drop for Sim {
    fn drop(&mut self) {
        unsafe { libttsim_exit() }
    }
}

#[test]
fn blackhole() {
    use super::destinations::{LOC, check_all};
    // libttsim requires exactly one initialization per process.
    let sim = Sim::open();
    for i in 0..TILES {
        sim.write(sim.unicast(i, 0) + LOC, 0);
    }
    check_all(|seq, rects, expected| {
        for &m in rects {
            let slot = 120 + seq % 81;
            sim.write(sim.set(config(slot.into(), m, 0)) + LOC, seq);
        }
        for (i, &word) in expected.iter().enumerate() {
            assert_eq!(
                sim.read(i * SIZE + LOC),
                word,
                "case {seq}, worker {i}, {rects:?}"
            );
        }
    });
}
