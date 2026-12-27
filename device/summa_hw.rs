use super::{Peer, Semaphore, Transfers};
impl Summa {
    fn slot(&self, i: u32) -> Local {
        self.ctrl.slice(i * 64, 64).unwrap()
    }
    fn sem(&self, i: u32) -> Semaphore {
        unsafe { Semaphore::new(self.slot(i)).unwrap() }
    }
    fn operand(&self, side: usize, k: u32) -> Local {
        let region = if side == 0 {
            self.tile.a.0
        } else {
            self.tile.b.0
        };
        region
            .slice((k % self.schedule.stages) * self.bytes(), self.bytes())
            .unwrap()
    }
    // Dedicated mailboxes have one writer each. Full 64-byte writes never
    // share a flit with another producer, and a later counter subsumes an
    // earlier one. Do not issue NoC atomics concurrently with panel traffic.
    fn publish(&self, q: &mut Transfers<'_>, n: Noc, to: u32, slot: u32, value: u32) {
        self.sem(slot).swap(value);
        let local = self.slot(slot);
        let e = q.write(n, local, Peer::new(to, local).unwrap()).unwrap();
        q.wait(e).unwrap();
    }
    fn grid_barrier(&self, q: &mut Transfers<'_>, tile: u32, epoch: u32) {
        let rank = self.grid.rank(tile).unwrap();
        let n = self.schedule.row_noc;
        let p = self.grid.size();
        let mut round = 0;
        while 1 << round < p {
            let next = self.grid.at((rank + (1 << round)) % p).unwrap();
            // A separate source slot is needed: each participant is
            // simultaneously a receiver in this round.
            self.sem(51).swap(epoch);
            let idx = 44 + round;
            let dest = Peer::new(next, self.slot(idx)).unwrap();
            let e = q.write(n, self.slot(51), dest).unwrap();
            q.wait(e).unwrap();
            self.sem(idx).wait(epoch);
            round += 1;
        }
    }
    // Every BRISC participates in the same sequence of barriers. A wave
    // may begin only after the preceding wave has drained all result stores.
    fn advance(&self, tile: u32, from: u32, until: u32) {
        if from != until {
            unsafe {
                super::transfers_on(tile, self.schedule.row_noc, |q| {
                    for w in from..until {
                        self.grid_barrier(q, tile, 2 + w);
                    }
                })
            }
        }
    }
    fn feed(&self, q: &mut Transfers<'_>, tile: u32, side: usize) {
        let (group, index) = self.line(tile, side).unwrap();
        let rank = group.rank(tile).unwrap();
        let size = group.size();
        let n = self.schedule.noc(side);
        let my = side as u32;
        let parent = self
            .schedule
            .parent(side, size, rank)
            .map(|r| group.at(r).unwrap());
        let mut children = [0u32; 12];
        let mut count = 0;
        for r in 0..size {
            if self.schedule.parent(side, size, r) == Some(rank) {
                children[count] = r;
                count += 1;
            }
        }
        let credits = 20 + 12 * my;
        let depth = self.schedule.stages;
        let (mut dma, mut send) = (0, 0);
        for k in 0..self.step_count {
            let block = self.operand(side, k);
            if k >= depth {
                let done = k - depth + 1;
                self.sem(2).wait(done);
                // The previous iteration waited for every downstream
                // write to finish. Both readers of this slot are now done.
                if let Some(to) = parent {
                    self.publish(q, n, to, credits + rank, done)
                }
                for &r in &children[..count] {
                    self.sem(credits + r).wait(done)
                }
            }
            let t = cycles();
            if parent.is_none() {
                let e = q
                    .read(n, self.panel(side, index, k).unwrap(), block)
                    .unwrap();
                q.wait(e).unwrap();
                dma += cycles().wrapping_sub(t);
            } else {
                self.sem(8 + my).wait(k + 1);
            }
            let start = cycles();
            self.sem(4 + my).swap(k + 1);
            for &r in &children[..count] {
                let _ = q
                    .write(n, block, Peer::new(group.at(r).unwrap(), block).unwrap())
                    .unwrap();
            }
            q.barrier();
            for &r in &children[..count] {
                let notify = Peer::new(group.at(r).unwrap(), self.slot(8 + my)).unwrap();
                let _ = q.write(n, self.slot(4 + my), notify).unwrap();
            }
            q.barrier();
            send += cycles().wrapping_sub(start);
        }
        self.sem(16 + my).swap(dma);
        self.sem(18 + my).swap(send);
    }
    /// Pipelined 2-D SUMMA. All five harts call this once on every selected
    /// worker. The BRISC duration ends after the packed output reaches GDDR6.
    /// # Safety
    /// The caller must verify Device::topology, reserve the full grid,
    /// both NIUs, Tensix backend and all L1 and GDDR6 ranges, zero every
    /// control region before dispatch, and upload every panel as described
    /// by panel(). Use the identical descriptor on all harts.
    pub unsafe fn run(self, tile: u32, hart: u32) -> u32 {
        match hart {
            0 => self.run_on::<0>(tile),
            1 => self.run_on::<1>(tile),
            2 => self.run_on::<2>(tile),
            3 => self.run_on::<3>(tile),
            4 => self.run_on::<4>(tile),
            _ => panic!(),
        }
    }
    #[inline(never)]
    fn run_on<const H: u32>(self, tile: u32) -> u32 {
        let hart = H;
        assert!(self.grid.rank(tile).is_ok());
        let gate = Barrier::new(self.sem(0), self.sem(1), 5).unwrap();
        let mut unpack = (hart == 2).then(|| Unpack::prepare(self.tile));
        let mut multiply = (hart == 3).then(|| Multiply::prepare(self.tile));
        gate.wait();
        let mut pack = (hart == 4).then(|| Pack::prepare(self.tile));
        if hart == 0 {
            let n = self.schedule.noc(0);
            unsafe { super::transfers_on(tile, n, |q| self.grid_barrier(q, tile, 1)) }
        }
        gate.wait();
        let global_start = cycles();
        let wave = self.wave(tile).unwrap();
        let waves = self.waves();
        if waves > 1 {
            if hart == 0 {
                self.advance(tile, 0, wave);
            }
            gate.wait();
        }
        let start = cycles();
        if let Some(u) = &mut unpack {
            for k in 0..self.step_count {
                self.sem(4).wait(k + 1);
                self.sem(5).wait(k + 1);
                if self.schedule.stages != 1 {
                    cfg(76, self.operand(1, k).offset() / 16 - 1);
                    cfg(124, self.operand(0, k).offset() / 16 - 1);
                    fence();
                }
                u.send(self.tile.depth);
                issue::<0xa2400006>(); // Both unpackers have left this L1 slot.
                sync();
                self.sem(2).swap(k + 1);
            }
        } else if let Some(m) = &mut multiply {
            let d = m.acquire(0);
            let mut acc = d.multiply(self.tile.depth, self.tile.fidelity.phases(), true);
            for _ in 1..self.step_count {
                acc = EmptyHalf(0).accumulate(
                    self.tile.depth,
                    self.tile.fidelity.phases(),
                    true,
                    false,
                );
            }
            m.commit(acc);
            sync();
        } else if let Some(p) = &mut pack {
            let dst = p.wait(0);
            p.release(dst.pack());
            sync();
            self.sem(3).swap(1);
        } else {
            let n = self.schedule.noc(hart as usize);
            unsafe {
                super::transfers_on(tile, n, |q| {
                    self.feed(q, tile, hart as usize);
                    if hart == 0 {
                        self.sem(3).wait(1);
                        let c = self.tile.c.0.slice(0, Tile::OUTPUT_BYTES).unwrap();
                        let e = q.write(n, c, self.result(tile).unwrap()).unwrap();
                        q.wait(e).unwrap();
                    }
                })
            }
        }
        let elapsed = cycles().wrapping_sub(if hart == 0 { global_start } else { start });
        gate.wait();
        if hart == 0 {
            self.advance(tile, wave, waves - 1);
        }
        elapsed
    }
}
