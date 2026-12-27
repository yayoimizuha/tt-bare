// Only compiled into the library's KMD-backed host transfer image.
// PCIe translation 4 is ordered and snooping. Never use physical addresses.
use super::tt::{self, Dram, Local, Noc};
const PCI: u32 = 19 | (24 << 6);
const ID: u32 = 13;
fn rd(a: u32) -> u32 {
    unsafe { (a as *const u32).read_volatile() }
}
fn wr(a: u32, v: u32) {
    unsafe { (a as *mut u32).write_volatile(v) }
}
fn fence() {
    unsafe { core::arch::asm!("fence rw,rw", options(nostack)) }
}

pub struct HostPort {
    base: u32,
    me: u32,
    address: u64,
    length: u32,
    packet: u32,
}
impl HostPort {
    pub fn new(tile: u32, noc: Noc, offset: u32, length: u32, packet: u32) -> Self {
        let low = rd(0x10000);
        let high = rd(0x10004);
        let capacity = rd(0x10008);
        assert!(rd(0x1000c) == !low && rd(0x10010) == !high && rd(0x10014) == !capacity);
        let start = (u64::from(high) << 32) | u64::from(low);
        assert!(start >> 58 == 4 && low & 4095 == 0 && capacity != 0 && capacity <= 256 << 20);
        assert!((start + u64::from(capacity) - 1) >> 58 == 4);
        assert!(
            offset < capacity
                && length != 0
                && length <= capacity - offset
                && (offset | length) & 63 == 0
        );
        assert!(packet.is_power_of_two() && (1024..=16384).contains(&packet));
        let base = 0xffb20000 + ((noc as u32) << 16);
        assert!(rd(base + 0x100) & 0x15000 == 0x4000);
        assert!(rd(base + 0x240 + 4 * ID) & 255 == 0);
        assert!(rd(base + 0x240 + 4 * (ID + 1)) & 255 == 0);
        let me = (tile % 12 + if tile % 12 < 7 { 1 } else { 3 }) | ((tile / 12 + 2) << 6);
        Self {
            base,
            me,
            address: start + u64::from(offset),
            length,
            packet,
        }
    }
    pub fn wait(&self, slot: u32) {
        fence();
        while rd(self.base + 0x240 + 4 * (ID + slot)) & 255 != 0 {}
        fence();
    }
    // The caller owns command buffers 0/1, IDs 13 and 14 and the whole host range.
    // At most 128 KiB per call, i.e. at most 129 packets on one 8-bit ID.
    pub fn issue(&self, slot: u32, to_host: bool, off: u32, buf: Local) {
        assert!(slot <= 1);
        let bytes = buf.bytes();
        assert!(
            off < self.length && bytes <= self.length - off && bytes <= 131072 && off & 63 == 0
        );
        let cmd = self.base + if to_host { 0x800 } else { 0 };
        let remote = if to_host { cmd + 12 } else { cmd };
        let local = if to_host { cmd } else { cmd + 12 };
        fence();
        if to_host {
            let _ = rd(buf.offset() + bytes - 4);
            fence();
        }
        wr(remote + 8, PCI);
        wr(local + 8, self.me);
        wr(local + 4, 0);
        wr(cmd + 24, (ID + slot) << 10);
        // Separate request and response, no linked VCs, no relaxed ordering.
        wr(cmd + 28, if to_host { 0x92 } else { 0x90 });
        wr(cmd + 36, 0);
        let mut pos = 0;
        while pos < bytes {
            let addr = self.address + u64::from(off + pos);
            let mut n = (bytes - pos).min(self.packet);
            let low = addr as u32;
            if low != 0 {
                n = n.min(low.wrapping_neg());
            }
            wr(local, buf.offset() + pos);
            wr(remote, low);
            wr(remote + 4, (addr >> 32) as u32);
            wr(cmd + 32, n);
            fence();
            wr(cmd + 64, 1);
            while rd(cmd + 64) != 0 {}
            pos += n;
        }
        fence();
    }
    // PCIe memory writes are posted. After all NIU ACKs, wait for a read
    // of the last cache line on the same ordered route before completion.
    pub fn finish_writes(&self, last: Local) {
        self.wait(0);
        self.wait(1);
        let line = Local::new(0x11000, 64).unwrap();
        self.issue(0, false, self.length - 64, line);
        self.wait(0);
        let mut i = 0;
        while i < 64 {
            assert!(rd(line.offset() + i) == rd(last.offset() + last.bytes() - 64 + i));
            i += 4;
        }
    }
}

// List jobs concatenate disjoint host subranges. The CPU has read back
// the complete list before releasing reset. This tile is the only reader.
fn region(i: u32) -> Dram {
    let at = 0x10040 + 8 * i;
    let a = rd(at);
    Dram::via(a & 7, (a >> 3) & 3, a & !63, rd(at + 4)).unwrap()
}

impl HostPort {
    // Validate every span and the entire host extent before issuing DMA.
    // The same two L1 buffers and PCIe IDs carry across bank boundaries.
    pub unsafe fn copy_list(
        &self,
        tile: u32,
        gddr: Noc,
        upload: bool,
        count: u32,
        size: u32,
        vc1: bool,
    ) {
        assert!((2..=256).contains(&count));
        let mut total = 0;
        let mut chunks = 0;
        for i in 0..count {
            let n = region(i).bytes();
            assert!(n <= self.length - total);
            total += n;
            chunks += n.div_ceil(size);
        }
        assert!(total == self.length);
        unsafe {
            tt::transfers_on(tile, gddr, |q| {
                if vc1 {
                    q.set_gddr_vc(tt::GddrVc::UNICAST_VC1);
                }
                let mut offset = 0;
                let mut issued = 0;
                let mut previous = None;
                let mut pending = None;
                for i in 0..count {
                    let span = region(i);
                    let mut pos = 0;
                    while pos < span.bytes() {
                        let len = (span.bytes() - pos).min(size);
                        let slot = issued & 1;
                        let buf = Local::new(0x20000 + (slot << 17), len).unwrap();
                        let dev = span.slice(pos, len).unwrap();
                        if upload {
                            if let Some(e) = pending.take() {
                                q.wait(e).unwrap();
                            }
                            self.issue(slot, false, offset, buf);
                            if let Some((src, dst)) = previous.replace((buf, dev)) {
                                self.wait(slot ^ 1);
                                pending = Some(q.write(gddr, src, dst).unwrap());
                            }
                        } else {
                            if issued >= 2 {
                                self.wait(slot);
                            }
                            let ready = q.read(gddr, dev, buf).unwrap();
                            q.wait(ready).unwrap();
                            self.issue(slot, true, offset, buf);
                            if offset + len == self.length {
                                self.finish_writes(buf);
                            }
                        }
                        issued += 1;
                        offset += len;
                        pos += len;
                    }
                }
                if let Some((src, dst)) = previous {
                    if let Some(e) = pending {
                        q.wait(e).unwrap();
                    }
                    self.wait((issued - 1) & 1);
                    let last = q.write(gddr, src, dst).unwrap();
                    q.wait(last).unwrap();
                }
                assert_eq!(offset, total);
                assert_eq!(q.counters().waited, chunks);
            })
        }
    }
}
