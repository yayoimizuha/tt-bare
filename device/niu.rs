/// GDDR6 virtual channel policy. This does not change NoC selection,
/// ACKs, L1 writes, broadcasts, or the NIU's configuration registers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GddrVc(u32);
impl GddrVc {
    /// Use bank mod 4 except for explicit windows of one or two packets,
    /// where the NIU can select a different VC for each packet.
    pub const AUTO: Self = Self(0);
    pub const DYNAMIC: Self = Self(1);
    pub const BANK: Self = Self(2);

    /// Fixed VC 1 on both GDDR6 read and write requests. Other policies
    /// leave reads dynamic. This does not assign response channels.
    pub const UNICAST_VC1: Self = Self(7);

    #[cfg(any(target_arch = "riscv32", test))]
    fn read_control(self, xy: u32) -> u32 {
        if self == Self::UNICAST_VC1 && xy & 63 >= 17 {
            0x2090
        } else {
            0x10
        }
    }

    /// Fix only writes to channel 0..=3. Reads stay dynamic.
    pub const fn fixed(vc: u32) -> Result<Self> {
        if vc > 3 {
            return Err(InvalidRange);
        }
        Ok(Self(3 + vc))
    }
    #[cfg(any(target_arch = "riscv32", test))]
    fn control(self, xy: u32, limit: u32) -> u32 {
        if xy & 63 < 17 || self == Self::DYNAMIC || self == Self::AUTO && matches!(limit, 1 | 2) {
            return 0x12;
        }
        let vc = if self == Self::UNICAST_VC1 {
            1
        } else if self.0 >= 3 {
            self.0 - 3
        } else {
            ((xy >> 6) - 12) / 3
        };
        // Nonposted unicast write with NOC_CMD_RESP_MARKED and VC_STATIC.
        0x92 | (vc << 13)
    }
}

/// NIU master totals for reads and nonposted writes, including other
/// initiators on the same NIU. Take both snapshots while idle to compare
/// request and completion counts. One write data flit carries 64 bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NiuCounts {
    pub reads: u32,
    pub read_responses: u32,
    pub writes: u32,
    pub write_acks: u32,
    pub write_flits: u32,
}
impl NiuCounts {
    /// Each field wraps independently. Bound the interval to fewer than
    /// 2^32 increments per field. The NIU lacks a safe read-flit counter.
    pub fn since(self, earlier: Self) -> Self {
        Self {
            reads: self.reads.wrapping_sub(earlier.reads),
            read_responses: self.read_responses.wrapping_sub(earlier.read_responses),
            writes: self.writes.wrapping_sub(earlier.writes),
            write_acks: self.write_acks.wrapping_sub(earlier.write_acks),
            write_flits: self.write_flits.wrapping_sub(earlier.write_flits),
        }
    }
}

#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn niu_control_and_counts() {
    assert_eq!(GddrVc::fixed(4), Err(InvalidRange));
    for bank in 0..8 {
        for port in 0..3 {
            let xy = Dram::via(bank, port, DRAM_START, 64).unwrap().0.xy;
            assert_eq!(GddrVc::AUTO.control(xy, 0), 0x92 | ((bank & 3) << 13));
            assert_eq!(GddrVc::AUTO.control(xy, 2), 0x12);
            assert_eq!(GddrVc::BANK.control(xy, 2), 0x92 | ((bank & 3) << 13));
            assert_eq!(GddrVc::DYNAMIC.control(xy, 0), 0x12);
            assert_eq!(GddrVc::UNICAST_VC1.control(xy, 0), 0x2092);
            assert_eq!(GddrVc::UNICAST_VC1.read_control(xy), 0x2090);
            assert_eq!(GddrVc::UNICAST_VC1.read_control(coord(119)), 0x10);
            assert_eq!(GddrVc::AUTO.read_control(xy), 0x10);
            for vc in 0..4 {
                let policy = GddrVc::fixed(vc).unwrap();
                assert_eq!(policy.control(xy, 2), 0x92 | (vc << 13));
                assert_eq!(policy.control(coord(119), 0), 0x12);
            }
        }
    }
    let a = NiuCounts {
        reads: u32::MAX,
        write_flits: u32::MAX - 2,
        ..NiuCounts::default()
    };
    let b = NiuCounts {
        reads: 1,
        write_flits: 4,
        ..NiuCounts::default()
    };
    assert_eq!(
        b.since(a),
        NiuCounts {
            reads: 2,
            write_flits: 7,
            ..NiuCounts::default()
        }
    );
}
