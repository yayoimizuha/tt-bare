// A kernel launched by Session sees an immutable table in its mailbox.
// One range per entry, with the same offset and length in all 8 banks.
pub const MAX_BINDINGS: usize = 8;
pub const BINDINGS_MAGIC: u32 = 0x5454_4201;
#[derive(Debug, Copy, Clone)]
pub struct TensorView {
    words: [u32; 8],
}
impl TensorView {
    pub(crate) const fn from_words(words: [u32; 8]) -> Self {
        Self { words }
    }
    pub const fn shape(self) -> [u32; 2] {
        [self.words[2], self.words[3]]
    }
    pub const fn layout(self) -> u32 {
        self.words[4]
    }
    pub const fn transposed(self) -> bool {
        self.layout() == 1
    }
    pub const fn packed(self) -> bool {
        self.layout() == 4
    }
    pub const fn block_bytes(self) -> u32 {
        if self.packed() { 1024 } else { 128 * 128 * 8 }
    }
    pub const fn readable(self) -> bool {
        self.words[5] & 1 != 0
    }
    pub const fn writable(self) -> bool {
        self.words[5] & 2 != 0
    }
    pub const fn range(self) -> core::ops::Range<u32> {
        self.words[6]..self.words[7]
    }
    pub const fn bytes_per_bank(self) -> u32 {
        self.words[1]
    }
    fn access(self, perm: u32, bank: u32, offset: u32, bytes: u32) -> Result<Dram> {
        let r = self.range();
        if self.words[5] & perm == 0
            || offset < r.start
            || offset >= r.end
            || r.end > self.bytes_per_bank()
            || bytes > r.end - offset
        {
            return Err(InvalidRange);
        }
        Dram::new(
            bank,
            self.words[0].checked_add(offset).ok_or(InvalidRange)?,
            bytes,
        )
    }
    /// Bank-relative, in bytes from the start of this tensor's allocation.
    pub fn source(self, bank: u32, offset: u32, bytes: u32) -> Result<Dram> {
        self.access(1, bank, offset, bytes)
    }
    pub fn destination(self, bank: u32, offset: u32, bytes: u32) -> Result<Dram> {
        self.access(2, bank, offset, bytes)
    }
    fn block(self, perm: u32, r: u32, c: u32) -> Result<Dram> {
        let [m, n] = self.shape();
        if r >= m.div_ceil(128) || c >= n.div_ceil(128) {
            return Err(InvalidRange);
        }
        let (bank, slot) = mapping::location(self.layout(), m, n, r, c);
        let bytes = self.block_bytes();
        self.access(
            perm,
            bank,
            slot.checked_mul(bytes).ok_or(InvalidRange)?,
            bytes,
        )
    }
    /// Row and column are logical 128-element block indices.
    pub fn input_block(self, r: u32, c: u32) -> Result<Dram> {
        self.block(1, r, c)
    }
    pub fn output_block(self, r: u32, c: u32) -> Result<Dram> {
        self.block(2, r, c)
    }
}
/// Read the descriptor copied for this tile by Session::launch_kernel.
///
/// # Safety
/// This tile must have been launched with the session mailbox ABI.
/// No hart may modify this table during execution.
#[cfg(target_arch = "riscv32")]
pub unsafe fn binding(index: usize) -> Result<TensorView> {
    let base = 0xb000 as *const u32;
    let read = |i| unsafe { base.add(i).read_volatile() };
    if read(14) != BINDINGS_MAGIC || index >= MAX_BINDINGS || index >= read(15) as usize {
        return Err(InvalidRange);
    }
    Ok(TensorView::from_words(core::array::from_fn(|j| {
        read(16 + index * 8 + j)
    })))
}
