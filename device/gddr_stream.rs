// L1 ping-pong for long contiguous GDDR6 ranges. Both transaction IDs
// and the two buffers stay under the scope's exclusive ownership.
impl Transfers<'_> {
    /// Read a contiguous bank range, in order. Call consume once for
    /// each completed chunk. Its offset is in bytes from the start of src.
    /// The other buffer can be filling concurrently.
    pub fn read_stream(
        &mut self,
        noc: Noc,
        src: Dram,
        buffers: [Local; 2],
        consume: impl for<'a> FnMut(u32, Access<'a>),
    ) -> Result<()> {
        self.stream::<false>(noc, src, buffers, consume)
    }

    /// Fill an L1 chunk before sending it to dst. Reusing initialized
    /// data is allowed. The previous chunk can still be in flight on the
    /// other buffer. Wait for every write acknowledgement before returning.
    pub fn write_stream(
        &mut self,
        noc: Noc,
        buffers: [Local; 2],
        dst: Dram,
        produce: impl for<'a> FnMut(u32, Access<'a>),
    ) -> Result<()> {
        self.stream::<true>(noc, dst, buffers, produce)
    }

    fn stream<const WRITE: bool>(
        &mut self,
        noc: Noc,
        remote: Dram,
        buffers: [Local; 2],
        mut visit: impl for<'a> FnMut(u32, Access<'a>),
    ) -> Result<()> {
        self.owns(noc)?;
        let size = buffers[0].bytes;
        if size != buffers[1].bytes || size > MAX_PACKETS * 16384 {
            return Err(InvalidRange);
        }
        if buffers[0].on(self.me).intersects(buffers[1].on(self.me))
            || self.slots.iter().any(Option::is_some)
        {
            return Err(Busy);
        }
        // No fallible validation or reservation remains after this point.
        hardware::check(noc, 0)?;
        hardware::check(noc, 1)?;
        let bytes = remote.bytes();
        let count = bytes.div_ceil(size);
        let chunk = |slot: usize, offset: u32| Local {
            offset: buffers[slot].offset,
            bytes: size.min(bytes - offset),
        };
        let mut wait = 0u32;
        for j in 0..count + 2 {
            let id = (j & 1) as usize;
            if j >= 2 {
                wait = wait.wrapping_add(hardware::wait(noc, id));
                if !WRITE {
                    let off = (j - 2) * size;
                    visit(
                        off,
                        Access {
                            region: chunk(id, off),
                            borrow: core::marker::PhantomData,
                        },
                    );
                }
            }
            if j < count {
                let off = j * size;
                let local = chunk(id, off);
                if WRITE {
                    visit(
                        off,
                        Access {
                            region: local,
                            borrow: core::marker::PhantomData,
                        },
                    );
                }
                let far = Span {
                    xy: remote.0.xy,
                    start: remote.address() + off,
                    bytes: local.bytes,
                };
                let near = local.on(self.me);
                let (source, destination) = if WRITE { (near, far) } else { (far, near) };
                let t = Transfer {
                    source,
                    destination,
                    noc,
                    serial: 0,
                };
                hardware::send(t, id, WRITE, self.gddr_vc, 0);
            }
        }
        let c = &mut self.counters;
        let direction = if WRITE { &mut c.writes } else { &mut c.reads };
        *direction = direction.wrapping_add(count);
        c.waited = c.waited.wrapping_add(count);
        c.wait_cycles = c.wait_cycles.wrapping_add(wait);
        Ok(())
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn ordered_streams() {
    use Noc::*;
    let pair = [0x20000, 0x40000].map(|a| Local::new(a, 65536).unwrap());
    let small = Dram::via(7, 2, DRAM_START, 64).unwrap();
    unsafe {
        transfers_on(0, One, |q| {
            assert_eq!(q.niu_counts(Zero), Err(Busy));
            assert_eq!(q.read_stream(Zero, small, pair, |_, _| panic!()), Err(Busy));
            assert_eq!(
                q.write_stream(One, [pair[0]; 2], small, |_, _| panic!()),
                Err(Busy)
            );
            assert_eq!(
                q.read_stream(
                    One,
                    small,
                    [pair[0], pair[1].slice(0, 64).unwrap()],
                    |_, _| panic!()
                ),
                Err(InvalidRange)
            );
            let large = [0x20000, 0x60000].map(|a| Local::new(a, 131136).unwrap());
            assert_eq!(
                q.read_stream(One, small, large, |_, _| panic!()),
                Err(InvalidRange)
            );
            let e = q.read(One, small, pair[0].slice(0, 64).unwrap()).unwrap();
            assert_eq!(q.write_stream(One, pair, small, |_, _| panic!()), Err(Busy));
            q.wait(e).unwrap();
        });
    }
    for len in [
        64, 65536, 65600, 131072, 196544, 196608, 196672, 1048576, 1052672,
    ] {
        let span = Dram::new(3, DRAM_END - len, len).unwrap();
        for output in [false, true] {
            unsafe {
                transfers(4, |q| {
                    let mut total = 0;
                    let mut chunks = 0;
                    let visit = |off: u32, view: Access<'_>| {
                        assert_eq!(off, total);
                        assert_eq!(view.region.offset, pair[chunks as usize & 1].offset);
                        assert_eq!(view.bytes(), 65536.min(len - off));
                        total += view.bytes();
                        chunks += 1;
                    };
                    if output {
                        q.write_stream(One, pair, span, visit)
                    } else {
                        q.read_stream(Zero, span, pair, visit)
                    }
                    .unwrap();
                    assert_eq!(total, len);
                    let stats = q.counters();
                    assert_eq!(stats.reads + stats.writes, chunks);
                    assert_eq!(stats.waited, chunks);
                    assert_eq!(stats.wait_cycles, chunks);
                    q.local(pair[0]).unwrap();
                });
            }
        }
    }
}

impl Transfers<'_> {
    /// Copy between two disjoint GDDR6 ranges through an L1 buffer.
    /// Each bufferful runs in two phases, paying the DRAM bus turnaround
    /// only once per direction. Every read response and write ACK drains
    /// before reusing the buffer. Counts refer to bufferfuls.
    /// On a shared NoC allow one unacknowledged write per issuer.
    pub fn copy_gddr(
        &mut self,
        read: Noc,
        src: Dram,
        write: Noc,
        dst: Dram,
        buffer: Local,
    ) -> Result<()> {
        let writes = if read == write { 1 } else { MAX_PACKETS };
        self.copy_gddr_windowed(read, src, write, dst, buffer, [MAX_PACKETS, writes])
    }

    /// Like copy_gddr with separate limits on outstanding 16 KiB packets
    /// [read, write] in 1..=8. The limits apply per issuer, not per bank.
    /// A short window can reduce throughput and does not guarantee progress
    /// for arbitrary mixed traffic. Prefer separate NoCs when possible.
    #[inline(always)]
    pub fn copy_gddr_windowed(
        &mut self,
        read: Noc,
        src: Dram,
        write: Noc,
        dst: Dram,
        buffer: Local,
        [reads, writes]: [u32; 2],
    ) -> Result<()> {
        if !(1..=MAX_PACKETS).contains(&reads) || !(1..=MAX_PACKETS).contains(&writes) {
            return Err(InvalidRange);
        }
        self.owns(read)?;
        self.owns(write)?;
        if src.bytes() != dst.bytes() {
            return Err(InvalidRange);
        }
        if src.0.intersects(dst.0) || self.slots.iter().any(Option::is_some) {
            return Err(Busy);
        }
        hardware::check(read, 0)?;
        if write != read {
            hardware::check(write, 0)?;
        }
        let mut off = 0;
        let mut wait = 0u32;
        let mut rounds = 0u32;
        while off < src.bytes() {
            let bytes = (src.bytes() - off).min(buffer.bytes);
            let span = |v: Dram| Span {
                xy: v.0.xy,
                start: v.address() + off,
                bytes,
            };
            let local = Span {
                xy: self.me,
                start: buffer.offset,
                bytes,
            };
            let get = Transfer {
                source: span(src),
                destination: local,
                noc: read,
                serial: 0,
            };
            let put = Transfer {
                source: local,
                destination: span(dst),
                noc: write,
                serial: 0,
            };
            wait = wait.wrapping_add(hardware::paced(get, 0, false, self.gddr_vc, reads));
            wait = wait.wrapping_add(hardware::wait(read, 0));
            wait = wait.wrapping_add(hardware::paced(put, 0, true, self.gddr_vc, writes));
            wait = wait.wrapping_add(hardware::wait(write, 0));
            off += bytes;
            rounds += 1;
        }
        let c = &mut self.counters;
        c.reads = c.reads.wrapping_add(rounds);
        c.writes = c.writes.wrapping_add(rounds);
        c.waited = c.waited.wrapping_add(2 * rounds);
        c.wait_cycles = c.wait_cycles.wrapping_add(wait);
        Ok(())
    }
}
#[cfg(all(test, not(target_arch = "riscv32")))]
#[test]
fn copy_gddr_aliases_and_completion() {
    use Noc::*;
    let buf = Local::new(0x20000, 1048576).unwrap();
    let n = buf.bytes() * 2 + 64;
    let src = Dram::via(0, 0, DRAM_START, n).unwrap();
    let peer = Dram::via(1, 0, DRAM_START, n).unwrap();
    let alias = Dram::via(0, 2, DRAM_START + n - 64, n).unwrap();
    let next = Dram::via(0, 2, DRAM_START + n, n).unwrap();
    let short = Dram::new(0, DRAM_START, 64).unwrap();
    unsafe {
        transfers(0, |q| {
            for limits in [[0, 1], [1, 0], [9, 1], [8, 9]] {
                assert_eq!(
                    q.copy_gddr_windowed(Zero, src, One, next, buf, limits),
                    Err(InvalidRange)
                );
            }
            assert_eq!(q.copy_gddr(Zero, src, One, alias, buf), Err(Busy));
            assert_eq!(q.copy_gddr(One, alias, One, src, buf), Err(Busy));
            assert_eq!(q.copy_gddr(One, src, Zero, short, buf), Err(InvalidRange));
            q.copy_gddr(Zero, src, One, peer, buf).unwrap();
            q.copy_gddr(Zero, src, One, next, buf).unwrap();
            let c = q.counters();
            assert_eq!(
                (c.reads, c.writes, c.waited, c.wait_cycles),
                (6, 6, 12, 12 + 8 * (64 - MAX_PACKETS))
            );
            q.copy_gddr_windowed(Zero, src, One, next, buf, [4, 1])
                .unwrap();
            assert_eq!(
                q.counters().wait_cycles - c.wait_cycles,
                6 + 2 * (64 - 4 + 64 - 1)
            );
            let _e = q.read(Zero, short, buf.slice(0, 64).unwrap()).unwrap();
            assert_eq!(q.copy_gddr(Zero, src, One, next, buf), Err(Busy));
        });
        transfers_on(3, One, |q| {
            assert_eq!(q.copy_gddr(One, src, Zero, peer, buf), Err(Busy));
            q.copy_gddr(One, src, One, next, buf).unwrap();
            assert_eq!(
                q.counters().wait_cycles,
                6 + 2 * (64 - MAX_PACKETS + 64 - 1)
            );
        });
    }
}
