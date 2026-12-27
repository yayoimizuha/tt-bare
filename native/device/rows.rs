//! Group consecutive physical writes, even when their host sources
//! have a stride. No temporary matrix, packing thread or resident kernel.
use super::*;

// Called only with full lines in a WC mapping, a verified AVX2 host
// and the complete source and destination ranges checked by store_rows.
// The enclosing window performs the final fence and posted-write drain.
#[target_feature(enable = "avx2")]
unsafe fn stream_rows(dst: *mut u8, src: *const u8, width: usize, pitch: usize, rows: usize) {
    use core::arch::x86_64::{_mm256_loadu_si256, _mm256_stream_si256};
    for i in 0..rows {
        unsafe {
            let src = src.add(i * pitch);
            let dst = dst.add(i * width);
            for j in (0..width).step_by(64) {
                let a = _mm256_loadu_si256(src.add(j).cast());
                let b = _mm256_loadu_si256(src.add(j + 32).cast());
                _mm256_stream_si256(dst.add(j).cast(), a);
                _mm256_stream_si256(dst.add(j + 32).cast(), b);
            }
        }
    }
}

impl Device {
    /// Copy complete rows of a host slice to one consecutive bank region.
    /// Dimensions are in elements. Every PCIe window is drained and its
    /// final word checked before the TLB can be retargeted.
    pub(crate) fn store_rows<T: PlainWord>(
        &mut self,
        bank: usize,
        base: usize,
        src: &[T],
        [rows, width, stride]: [usize; 3],
    ) -> Result<()> {
        self.healthy()?;
        if rows == 0
            || width == 0
            || stride < width
            || width > src.len()
            || !(width * core::mem::size_of::<T>()).is_multiple_of(4)
            || rows - 1 > (src.len() - width) / stride
        {
            return Err(Error::other("invalid host row span"));
        }
        let len = rows * width * core::mem::size_of::<T>();
        let xy = Memory::Gddr(bank).region(base, len)?;
        let begin = Instant::now();
        let width = width * core::mem::size_of::<T>();
        let stride = if rows == 1 {
            width
        } else {
            stride * core::mem::size_of::<T>()
        };
        let src = bytes(src);
        let mut row = 0;
        let mut col = 0;
        let mut pos = 0;
        while pos < len {
            let off = self.wc.select(&self.fd, xy, base + pos)?;
            let n = (len - pos).min(SIZE - off);
            let mut done = 0;
            let mut end = 0;
            if self.avx2 && col == 0 && (off | width).is_multiple_of(64) && n.is_multiple_of(width)
            {
                let count = n / width;
                end = (row + count - 1) * stride + width;
                let from = &src[row * stride..end];
                unsafe {
                    stream_rows(self.wc.map.0.add(off), from.as_ptr(), width, stride, count);
                }
                row += count;
                done = n;
            }
            while done < n {
                let take = (n - done).min(width - col);
                let from = row * stride + col;
                end = from + take;
                // Both ranges are bounded by their enclosing slice/window.
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        src[from..end].as_ptr(),
                        self.wc.map.0.add(off + done),
                        take,
                    );
                }
                col += take;
                if col == width {
                    row += 1;
                    col = 0;
                }
                done += take;
            }
            unsafe {
                _mm_mfence();
                if self.wc.map.word(off + n - 4).read_volatile().to_le_bytes() != src[end - 4..end]
                {
                    return Err(self.transport_failure(Error::other("device row write mismatch")));
                }
            }
            pos += n;
        }
        self.traffic.upload += len;
        self.traffic.upload_time += begin.elapsed();
        Ok(())
    }

    /// Split a flat host array into round-robin pages, first bank zero.
    /// Only the final partial page needs a padding buffer.
    pub(crate) fn store_interleaved<T: PlainWord>(
        &mut self,
        base: usize,
        data: &[T],
        page: usize,
    ) -> Result<()> {
        if page == 0
            || page > usize::MAX / (8 * core::mem::size_of::<T>())
            || !(page * core::mem::size_of::<T>()).is_multiple_of(4)
        {
            return Err(Error::other("invalid interleaved page size"));
        }
        let (whole, tail) = data.split_at(data.len() / page * page);
        let pages = whole.len() / page;
        for bank in 0..8.min(pages) {
            let count = (pages - bank).div_ceil(8);
            self.store_rows(bank, base, &whole[bank * page..], [count, page, 8 * page])?;
        }
        if !tail.is_empty() {
            let n = core::mem::size_of::<T>() * page;
            let mut last = alloc::vec![0u8;n];
            let rest = bytes(tail);
            last[..rest.len()].copy_from_slice(rest);
            self.store(pages % 8, base + pages / 8 * n, &last)?;
        }
        Ok(())
    }
}
