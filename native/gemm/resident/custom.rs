//! Synchronous, checked leases for user-supplied kernels.
use super::*;
use crate::{
    TILES,
    dataflow::{BINDINGS_MAGIC, MAX_BINDINGS, TensorView},
};

#[derive(Clone, Copy)]
pub struct Kernel {
    code: &'static [u8],
    pub(crate) ticketed: bool,
    pub(crate) readonly: bool,
}
impl Kernel {
    /// # Safety
    /// The image implements macros/src/entry.rs, including the 5 hart results.
    pub const unsafe fn from_bytes(code: &'static [u8]) -> Self {
        Self {
            code,
            ticketed: false,
            readonly: false,
        }
    }
    /// # Safety
    /// This image supports the versioned completion protocol in ticket.rs,
    /// including its L1 descriptor and NoC 0 epilogue.
    #[doc(hidden)]
    pub const unsafe fn from_generated_bytes(code: &'static [u8]) -> Self {
        Self {
            code,
            ticketed: true,
            readonly: false,
        }
    }
    /// # Safety
    /// As for from_generated_bytes. The image cannot contain writable
    /// static data and the kernel must preserve all boot configuration.
    #[doc(hidden)]
    pub const unsafe fn from_readonly_bytes(code: &'static [u8]) -> Self {
        Self {
            code,
            ticketed: true,
            readonly: true,
        }
    }
    pub const fn bytes(self) -> &'static [u8] {
        self.code
    }
}

#[derive(Debug)]
pub struct KernelReport {
    pub elapsed: Duration,
    /// u32::MAX is reserved for failure. Unselected harts return zeros.
    pub values: [[u32; 5]; TILES],
}

/// A borrow of a tensor, with a byte range repeated in each bank.
/// A write keeps the unique borrow alive through the entire launch.
pub struct Binding<'a> {
    session: &'a Session,
    words: [u32; 8],
    valid: Option<&'a mut bool>,
}
impl<'a> Binding<'a> {
    fn info(t: &Tensor<'_>, mode: u32) -> [u32; 8] {
        let n = t.memory.len as u32;
        [
            t.memory.base as u32,
            n,
            t.shape[0] as u32,
            t.shape[1] as u32,
            t.layout as u32,
            mode,
            0,
            n,
        ]
    }
    pub fn read(t: &'a Tensor<'_>) -> Result<Self> {
        if !t.valid {
            return Err(Error::other("cannot bind an incomplete input"));
        }
        Ok(Self {
            session: t.session,
            words: Self::info(t, 1),
            valid: None,
        })
    }
    /// Overwrite all data, including the padding required by the physical layout.
    pub fn write(t: &'a mut Tensor<'_>) -> Self {
        Self {
            session: t.session,
            words: Self::info(t, 2),
            valid: Some(&mut t.valid),
        }
    }
    /// Read and modify initialized storage. On device failure all of this
    /// tensor is invalidated, even if a small subrange was bound.
    pub fn update(t: &'a mut Tensor<'_>) -> Result<Self> {
        if !t.valid {
            return Err(Error::other("cannot update an incomplete tensor"));
        }
        Ok(Self {
            session: t.session,
            words: Self::info(t, 3),
            valid: Some(&mut t.valid),
        })
    }
    /// Narrow a read or update lease. Only full writes can initialize a tensor.
    pub fn range(mut self, r: Range<usize>) -> Result<Self> {
        if self.words[5] == 2
            || r.start >= r.end
            || (r.start | r.end) & 63 != 0
            || r.start < self.words[6] as usize
            || r.end > self.words[7] as usize
        {
            return Err(Error::other(
                "expected an aligned subrange of a read or update lease",
            ));
        }
        self.words[6] = r.start as u32;
        self.words[7] = r.end as u32;
        Ok(self)
    }
    pub fn view(&self) -> TensorView {
        TensorView::from_words(self.words)
    }
}
// Initialize every physical slot, including the unused GEMM panels.
#[crate::kernel(zba_zbb)]
fn clear_banks(tile: u32, hart: u32, stride: u32) -> u32 {
    if hart != 0 {
        return 0;
    }
    unsafe {
        let view = tt::binding(0).unwrap();
        let bytes = view.block_bytes();
        let slot = tt::Local::new(0x20000, bytes).unwrap();
        core::ptr::write_bytes(slot.offset() as *mut u32, 0, bytes as usize / 4);
        let net = if tile & 1 == 0 {
            tt::Noc::Zero
        } else {
            tt::Noc::One
        };
        tt::transfers(tile, |q| {
            let mut i = tile;
            let mut count = 0;
            while i < 8 * (view.bytes_per_bank() / bytes) {
                let d = view.destination(i % 8, (i / 8) * bytes, bytes).unwrap();
                let e = q.write(net, slot, d).unwrap();
                q.wait(e).unwrap();
                i += stride;
                count += 1;
            }
            count
        })
    }
}

impl<'s> Tensor<'s> {
    /// Return a matching tensor whose physical storage, including unused
    /// GEMM panels, was initialized on the card.
    pub fn zeros_like(&self) -> Result<Self> {
        let mut dst = self.empty_like()?;
        let bytes = if self.layout == Layout::Vector {
            1024
        } else {
            TILE
        };
        let blocks = self.memory.len / bytes * 8;
        let count = blocks.min(TILES);
        let tiles = Tiles::new(0..count)?;
        let report = unsafe {
            self.session.launch_kernel(
                clear_banks_image(),
                tiles,
                &[count as u32; TILES],
                &mut [Binding::write(&mut dst)],
            )?
        };
        if report.values.iter().map(|r| r[0] as usize).sum::<usize>() != blocks {
            return Err(Error::other("incomplete physical zero fill"));
        }
        Ok(dst)
    }

    /// Uninitialized destination for a full custom write.
    pub fn empty_like(&self) -> Result<Self> {
        Ok(Self {
            session: self.session,
            shape: self.shape,
            layout: self.layout,
            memory: self.session.arena.reserve(self.memory.len)?,
            valid: false,
        })
    }
}
impl Session {
    /// Launch a trusted kernel over tensors without exporting the Device.
    ///
    /// # Safety
    /// Kernel code must access only the declared ranges and directions, fully
    /// initialize write leases, preserve layout and padding, synchronize all
    /// local and remote accesses and drain every in-flight operation before
    /// returning. Return u32::MAX on any hart to invalidate all writable leases.
    pub unsafe fn launch_kernel(
        &self,
        image: Kernel,
        tiles: Tiles,
        input: &[u32; TILES],
        bindings: &mut [Binding<'_>],
    ) -> Result<KernelReport> {
        if bindings.is_empty() || bindings.len() > MAX_BINDINGS {
            return Err(Error::other("expected one to eight tensor bindings"));
        }
        for b in bindings.iter() {
            if !core::ptr::eq(b.session, self)
                || (b.words[5] == 3 && b.valid.as_deref() != Some(&true))
            {
                return Err(Error::other(
                    "binding refers to another session or a failed update",
                ));
            }
        }
        const WORDS: usize = 16 + MAX_BINDINGS * 8;
        let mut args = vec![[0u32; WORDS]; TILES];
        for i in tiles.indices() {
            let a = &mut args[i];
            a[2] = i as u32;
            a[3] = input[i];
            a[14] = BINDINGS_MAGIC;
            a[15] = bindings.len() as u32;
            for (j, b) in bindings.iter().enumerate() {
                a[16 + j * 8..24 + j * 8].copy_from_slice(&b.words);
            }
        }
        let mark = |bindings: &mut [Binding<'_>], value| {
            for b in bindings {
                if let Some(p) = b.valid.as_deref_mut() {
                    *p = value;
                }
            }
        };
        mark(bindings, false);
        let elapsed = unsafe {
            self.device.borrow_mut().launch_table(
                tiles,
                image,
                &mut args,
                Duration::from_secs(60),
            )?
        };
        let values: [[u32; 5]; TILES] = core::array::from_fn(|i| args[i][4..9].try_into().unwrap());
        for i in tiles.indices() {
            if let Some(h) = values[i].iter().position(|&x| x == u32::MAX) {
                return Err(Error::other(alloc::format!(
                    "kernel reported failure at tile {i} hart {h}"
                )));
            }
        }
        mark(bindings, true);
        Ok(KernelReport { elapsed, values })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn view_bounds_and_directions() {
        let x = TensorView::from_words([0x4000000, 131072, 129, 257, 3, 1, 0, 131072]);
        assert!(x.input_block(1, 2).is_ok());
        assert!(x.input_block(2, 0).is_err());
        assert!(x.input_block(0, u32::MAX).is_err());
        assert!(x.output_block(0, 0).is_err());
        let y = TensorView::from_words([0x4000000, 1024, 1, 129, 4, 2, 0, 1024]);
        assert_eq!(y.block_bytes(), 1024);
        assert!(y.output_block(0, 1).is_ok());
        assert!(y.input_block(0, 0).is_err());
        let part = TensorView::from_words([0x4000000, 1024, 1, 1, 4, 3, 64, 128]);
        assert!(part.destination(7, 64, 64).is_ok());
        assert!(part.source(8, 64, 64).is_err());
        assert!(part.source(0, 0, 64).is_err());
        assert!(part.destination(0, 64, 128).is_err());
        assert!(part.destination(0, 64, u32::MAX).is_err());
    }
}
