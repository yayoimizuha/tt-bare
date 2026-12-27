// Collective operations for a fixed rectangle. A distinct, monotonically
// increasing counter for each barrier round prevents a fast producer from
// erasing a not-yet-observed event in the previous epoch.
pub struct Group {
    mesh: Mesh,
    rank: u32,
    ctrl: Local,
    epoch: u32,
    token: u32,
}
impl Group {
    /// # Safety
    /// Reserve GROUP_BYTES zeroed control memory at the same address on
    /// every participating tile. Only one hart on each tile may participate.
    /// Call the same operations in the same order. All participants must
    /// own matching local ranges, meet the requirements of transfers and
    /// (if selected) multicast, and agree on the NoC and method per call.
    pub unsafe fn new(tile: u32, mesh: Mesh, control: Local) -> Result<Self> {
        if control.bytes != GROUP_BYTES {
            return Err(InvalidRange);
        }
        Ok(Self {
            mesh,
            rank: mesh.rank(tile)?,
            ctrl: control,
            epoch: 0,
            token: 0,
        })
    }
    pub fn rank(&self) -> u32 {
        self.rank
    }
    pub fn mesh(&self) -> Mesh {
        self.mesh
    }
    fn slot(&self, i: u32) -> Local {
        Local {
            offset: self.ctrl.offset + i * 64,
            bytes: 64,
        }
    }
    fn check(&self, q: &Transfers<'_>, b: Local) -> Result<()> {
        if q.me != coord(self.mesh.at(self.rank)?) || b.on(q.me).intersects(self.ctrl.on(q.me)) {
            return Err(InvalidRange);
        }
        Ok(())
    }
    fn signal(&self, q: &mut Transfers<'_>, n: Noc, rank: u32, slot: u32) -> Result<()> {
        q.notify(
            n,
            Peer::new(self.mesh.at(rank)?, self.slot(slot))?,
            self.slot(7),
        )?;
        Ok(())
    }
    fn wait(&self, slot: u32, token: u32) {
        unsafe { Semaphore::new(self.slot(slot)).unwrap().wait(token) }
    }
    /// Drain this producer, then synchronize the group in ceil(log2 p) rounds.
    pub fn barrier(&mut self, q: &mut Transfers<'_>, n: Noc) -> Result<()> {
        q.barrier();
        self.epoch = self.epoch.wrapping_add(1);
        let mut r = 0;
        while 1 << r < self.mesh.size() {
            let peer = self.mesh.forward(self.rank, n, 1 << r);
            self.signal(q, n, peer, r)?;
            self.wait(r, self.epoch);
            r += 1;
        }
        Ok(())
    }
    fn next(&self, n: Noc) -> u32 {
        self.mesh.forward(self.rank, n, 1)
    }
    fn rotate(&mut self, q: &mut Transfers<'_>, n: Noc, src: Local, dst: Local) -> Result<()> {
        let next = self.next(n);
        let e = q.write(n, src, Peer::new(self.mesh.at(next)?, dst)?)?;
        q.wait(e)?;
        self.signal(q, n, next, 8)?;
        self.token = self.token.wrapping_add(1);
        self.wait(8, self.token);
        Ok(())
    }
    fn fanout(&self, q: &mut Transfers<'_>, n: Noc, block: Local) -> Result<()> {
        for i in 1..self.mesh.size() {
            let peer = self.mesh.forward(self.rank, n, i);
            let _ = q.write(n, block, Peer::new(self.mesh.at(peer)?, block)?)?;
            if i % 12 == 0 {
                q.barrier()
            }
        }
        q.barrier();
        Ok(())
    }
    /// In-place. The root index is local to the rectangle. All members
    /// have received their block when this returns.
    pub fn broadcast(
        &mut self,
        q: &mut Transfers<'_>,
        n: Noc,
        root: u32,
        block: Local,
        method: Broadcast,
    ) -> Result<()> {
        self.check(q, block)?;
        if root >= self.mesh.size() || block.bytes > 16384 * MAX_PACKETS {
            return Err(InvalidRange);
        }
        q.barrier();
        if self.mesh.size() == 1 {
            return Ok(());
        }
        match method {
            Broadcast::Multicast(axis) if self.rank == root => unsafe {
                q.multicast(n, block, self.mesh, block, false, axis)?;
            },
            Broadcast::Unicast if self.rank == root => self.fanout(q, n, block)?,
            Broadcast::Ring => {
                let next = self.next(n);
                self.token = self.token.wrapping_add(1);
                if self.rank != root {
                    self.wait(8, self.token)
                }
                if next != root {
                    let e = q.write(n, block, Peer::new(self.mesh.at(next)?, block)?)?;
                    q.wait(e)?;
                }
                self.signal(q, n, next, 8)?;
                if self.rank == root {
                    self.wait(8, self.token)
                }
            }
            _ => {}
        }
        self.barrier(q, n)
    }
    /// On entry rank i owns shard i. On return all shards are present.
    pub fn all_gather(
        &mut self,
        q: &mut Transfers<'_>,
        n: Noc,
        block: Local,
        method: Gather,
    ) -> Result<()> {
        self.check(q, block)?;
        let mine = self.mesh.shard(block, self.rank)?;
        if mine.bytes > 16384 * MAX_PACKETS {
            return Err(InvalidRange);
        }
        q.barrier();
        let p = self.mesh.size();
        match method {
            Gather::Ring => {
                for i in 0..p - 1 {
                    let b = self
                        .mesh
                        .shard(block, self.mesh.forward(self.rank, n, p - i))?;
                    self.rotate(q, n, b, b)?;
                }
            }
            Gather::Pairwise => self.fanout(q, n, mine)?,
            Gather::Multicast(axis) => {
                for root in 0..p {
                    self.broadcast(
                        q,
                        n,
                        root,
                        self.mesh.shard(block, root)?,
                        Broadcast::Multicast(axis),
                    )?;
                }
                return Ok(());
            }
        }
        self.barrier(q, n)
    }
    /// Reduce distinct u32 shards around the ring. Each receive uses a
    /// different inbox offset, so a faster neighbour cannot overwrite it.
    /// Only shard rank() is defined on return.
    pub fn reduce_scatter(
        &mut self,
        q: &mut Transfers<'_>,
        n: Noc,
        block: Local,
        inbox: Local,
        op: impl Reducer,
    ) -> Result<()> {
        self.check(q, block)?;
        self.check(q, inbox)?;
        let p = self.mesh.size();
        if block.bytes != inbox.bytes
            || block.on(q.me).intersects(inbox.on(q.me))
            || self.mesh.shard(block, 0)?.bytes > 16384 * MAX_PACKETS
        {
            return Err(InvalidRange);
        }
        q.barrier();
        for i in 1..p {
            let out = self.mesh.forward(self.rank, n, p - i);
            let incoming = self.mesh.forward(self.rank, n, p - i - 1);
            self.rotate(
                q,
                n,
                self.mesh.shard(block, out)?,
                self.mesh.shard(inbox, out)?,
            )?;
            let dst = self.mesh.shard(block, incoming)?;
            let src = self.mesh.shard(inbox, incoming)?;
            // All writes to this shard have acknowledged. No other shard
            // aliases it and no later peer writes this one in this phase.
            unsafe {
                let count = (dst.bytes / 4) as usize;
                op.reduce(
                    core::slice::from_raw_parts_mut(dst.offset as *mut u32, count),
                    core::slice::from_raw_parts(src.offset as *const u32, count),
                );
            }
        }
        self.barrier(q, n)
    }
    pub fn all_reduce(
        &mut self,
        q: &mut Transfers<'_>,
        n: Noc,
        block: Local,
        inbox: Local,
        op: impl Reducer,
        method: Gather,
    ) -> Result<()> {
        self.reduce_scatter(q, n, block, inbox, op)?;
        self.all_gather(q, n, block, method)
    }
}

pub trait Reducer {
    fn reduce(&self, dst: &mut [u32], src: &[u32]);
}
impl Reducer for Combine {
    fn reduce(&self, dst: &mut [u32], src: &[u32]) {
        assert_eq!(dst.len(), src.len());
        macro_rules! apply {
            ($op:expr) => {
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d = $op.apply(*d, s)
                }
            };
        }
        // Keep enum dispatch outside the scalar loop.
        match self {
            Self::WrappingAdd => apply!(Self::WrappingAdd),
            Self::Min => apply!(Self::Min),
            Self::Max => apply!(Self::Max),
            Self::Xor => apply!(Self::Xor),
            Self::And => apply!(Self::And),
            Self::Or => apply!(Self::Or),
        }
    }
}
pub struct VectorCombine(Combine);
impl Combine {
    /// TRISC2 only. The linked instruction check rejects reachable calls
    /// on other harts. Clobbers the vector status and v8..v23.
    pub fn vector(self) -> VectorCombine {
        VectorCombine(self)
    }
}
impl Reducer for VectorCombine {
    fn reduce(&self, dst: &mut [u32], src: &[u32]) {
        assert_eq!(dst.len(), src.len());
        macro_rules! execute{($op:literal)=>{
            unsafe{
                core::arch::asm!(
                    ".option push",".option arch,+zve32x",".option norvc",
                    "2:","vsetvli {vl},{n},e32,m8,ta,ma",
                    "vle32.v v8,({d})","vle32.v v16,({s})",
                    concat!($op,".vv v8,v8,v16"),
                    "vse32.v v8,({d})","sub {n},{n},{vl}","slli {vl},{vl},2",
                    "add {d},{d},{vl}","add {s},{s},{vl}","bnez {n},2b",
                    ".option pop",
                    d=inout(reg)dst.as_mut_ptr()=>_,
                    s=inout(reg)src.as_ptr()=>_,
                    n=inout(reg)dst.len()=>_,
                    vl=out(reg)_,options(nostack));
            }
        }}
        match self.0 {
            Combine::WrappingAdd => execute!("vadd"),
            Combine::Min => execute!("vminu"),
            Combine::Max => execute!("vmaxu"),
            Combine::And => execute!("vand"),
            Combine::Or => execute!("vor"),
            Combine::Xor => execute!("vxor"),
        }
    }
}
