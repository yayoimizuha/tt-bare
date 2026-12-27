//! Byte-preserving host layout conversion during explicit transfers.
// Each vector is shuffled as raw bits, including signed zero and subnormals.
// All four input loads and all four output stores stay inside the two
// slices. Unaligned accesses also handle non-square matrices and row tails.
#[target_feature(enable = "avx2")]
fn transpose_blocks(out: &mut [f64], stride: usize, src: &[f64], pitch: usize, h: usize, w: usize) {
    use core::arch::x86_64::*;
    for i in (0..h / 4 * 4).step_by(4) {
        for j in (0..w / 4 * 4).step_by(4) {
            let s = &src[pitch * j + i..][..3 * pitch + 4];
            let d = &mut out[stride * i + j..][..3 * stride + 4];
            unsafe {
                let a = _mm256_loadu_pd(s.as_ptr());
                let b = _mm256_loadu_pd(s.as_ptr().add(pitch));
                let c = _mm256_loadu_pd(s.as_ptr().add(2 * pitch));
                let e = _mm256_loadu_pd(s.as_ptr().add(3 * pitch));
                let x = _mm256_unpacklo_pd(a, b);
                let y = _mm256_unpackhi_pd(a, b);
                let z = _mm256_unpacklo_pd(c, e);
                let t = _mm256_unpackhi_pd(c, e);
                let dst = d.as_mut_ptr();
                _mm256_storeu_pd(dst, _mm256_permute2f128_pd::<0x20>(x, z));
                _mm256_storeu_pd(dst.add(stride), _mm256_permute2f128_pd::<0x20>(y, t));
                _mm256_storeu_pd(dst.add(2 * stride), _mm256_permute2f128_pd::<0x31>(x, z));
                _mm256_storeu_pd(dst.add(3 * stride), _mm256_permute2f128_pd::<0x31>(y, t));
            }
        }
    }
}

pub(super) fn transpose(
    out: &mut [f64],
    stride: usize,
    src: &[f64],
    pitch: usize,
    h: usize,
    w: usize,
    avx2: bool,
) {
    debug_assert!(pitch >= h && stride >= w);
    let rows = if avx2 {
        unsafe {
            transpose_blocks(out, stride, src, pitch, h, w);
        }
        h / 4 * 4
    } else {
        0
    };
    for i in 0..h {
        for j in (if i < rows { w / 4 * 4 } else { 0 })..w {
            out[stride * i + j] = src[pitch * j + i];
        }
    }
}
