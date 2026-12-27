pub mod fp {
    // tt-bare compiles a shared RV32IM image. Keep FP registers private to each
    // asm block so scalar TRISC2 operations don't call soft-float helpers.
    macro_rules! binary {
        ($name:ident, $ins:literal) => {
            #[inline(always)]
            pub fn $name(x: f32, y: f32) -> f32 {
                unsafe {
                    let bits;
                    core::arch::asm!(
                        ".option push",
                        ".option arch,+f,+zve32f",
                        "fmv.w.x ft0,{x}",
                        "fmv.w.x ft1,{y}",
                        concat!($ins, " ft0,ft0,ft1"),
                        "fmv.x.w {z},ft0",
                        ".option pop",
                        x=in(reg)x.to_bits(),
                        y=in(reg)y.to_bits(),
                        z=lateout(reg)bits,
                        options(nostack,nomem)
                    );
                    f32::from_bits(bits)
                }
            }
        };
    }
    binary!(add, "fadd.s");
    binary!(sub, "fsub.s");
    binary!(mul, "fmul.s");

    #[inline(always)]
    pub fn less(x: f32, y: f32) -> bool {
        unsafe {
            let result: u32;
            core::arch::asm!(
                ".option push",
                ".option arch,+f,+zve32f",
                "fmv.w.x ft0,{x}",
                "fmv.w.x ft1,{y}",
                "flt.s {r},ft0,ft1",
                ".option pop",
                x=in(reg)x.to_bits(),
                y=in(reg)y.to_bits(),
                r=lateout(reg)result,
                options(nostack,nomem)
            );
            result != 0
        }
    }
    #[inline(always)]
    pub fn madd(x: f32, y: f32, z: f32) -> f32 {
        unsafe {
            let bits;
            core::arch::asm!(
                ".option push",
                ".option arch,+f,+zve32f",
                "fmv.w.x ft0,{x}",
                "fmv.w.x ft1,{y}",
                "fmv.w.x ft2,{z}",
                "fmadd.s ft0,ft0,ft1,ft2",
                "fmv.x.w {r},ft0",
                ".option pop",
                x=in(reg)x.to_bits(),
                y=in(reg)y.to_bits(),
                z=in(reg)z.to_bits(),
                r=lateout(reg)bits,
                options(nostack,nomem)
            );
            f32::from_bits(bits)
        }
    }
}
/// Generic 128-bit TRISC2 vector primitives. These blocks own the FP and
/// vector registers under the shared RV32IM ABI. The final linked image
/// is audited separately for every reachable hart.
///
/// # Safety
/// Use only from TRISC2. Raw addresses are byte addresses in local L1
/// unless explicitly targeting Dst. Callers own all output regions and
/// must provide aligned, live, non-overlapping buffers covering the full
/// operation. Slice pairs have equal lengths unless documented otherwise.
/// Fixed-width loops require positive lengths divisible by the block size.
pub mod rvv {
    /// Fill `len` (`<= 16`) 32-bit words starting at 4-byte-aligned `ptr`.
    ///
    /// On Blackhole TRISC2, `vse32.v` into the FP32 `Dst` register window
    /// requires a 16-byte-aligned base address; unaligned bases can leave
    /// leading words unmodified. Leading unaligned words (0..=3) are written
    /// with scalar volatile stores so the vector store always starts on a
    /// 16-byte boundary.
    ///
    /// # Safety
    /// `ptr` must be 4-byte aligned and address `len` writable words, `len <= 16`.
    #[inline(always)]
    pub unsafe fn fill_face(ptr: u32, bits: u32, len: u32) {
        let prefix = (ptr.wrapping_neg() / 4 & 3).min(len);
        unsafe {
            for k in 0..prefix {
                ((ptr + k * 4) as *mut u32).write_volatile(bits);
            }
            let rem = len - prefix;
            if rem != 0 {
                let aligned = ptr + prefix * 4;
                core::arch::asm!(
                    ".option push",".option arch,+zve32x",
                    "vsetvli zero,{len},e32,m4,ta,ma",
                    "vmv.v.x v4,{bits}","vse32.v v4,({ptr})",".option pop",
                    len=in(reg)rem,bits=in(reg)bits,ptr=in(reg)aligned);
            }
        }
    }
    /// # Safety
    /// Caller guarantees valid disjoint RVV buffers for the entire transfer.
    #[inline(always)]
    pub unsafe fn copy_words(src: u32, dst: u32, n: u32) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+zve32x","2:",
                "vsetvli {vl},{n},e32,m8,ta,ma","vle32.v v8,({src})","vse32.v v8,({dst})",
                "sub {n},{n},{vl}","slli {vl},{vl},2","add {src},{src},{vl}",
                "add {dst},{dst},{vl}","bnez {n},2b",".option pop",
                src=inout(reg) src=>_,dst=inout(reg) dst=>_,
                n=inout(reg) n=>_,vl=out(reg) _);
        }
    }
    /// Copy a positive multiple of 128 bytes to y.
    #[inline(always)]
    pub unsafe fn copy_f32(rbase: u32, y: &mut [f32], bytes: u32) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+zve32x",
                "vsetvli t0,zero,e32,m8,ta,ma","2:","vle32.v v8,({a})","vse32.v v8,({b})",
                "addi {a},{a},128","addi {b},{b},128","bne {a},{end},2b",".option pop",
                a=inout(reg)rbase=>_,b=inout(reg)y.as_mut_ptr()=>_,end=in(reg)rbase+bytes,out("t0") _);
        }
    }
    /// Store 16 lanes starting at element i with a byte stride.
    #[inline(always)]
    pub unsafe fn pack_bf16_strided(src: &[f32], out: &mut [u16], i: usize, stride: usize) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f",
                "vsetivli zero,16,e32,m4,ta,ma","vle32.v v4,({src})",
                "vsrl.vi v8,v4,16","vand.vi v8,v8,1","vadd.vx v4,v4,{bias}",
                "vadd.vv v4,v4,v8","vsetivli zero,16,e16,m2,ta,ma",
                "vnsrl.wi v12,v4,16","vsse16.v v12,({dst}),{stride}",".option pop",
                src=in(reg)src.as_ptr(),dst=in(reg)out.as_mut_ptr().add(i),
                stride=in(reg)stride,bias=in(reg)0x7fff);
        }
    }
    /// Round to nearest even before narrowing to BF16.
    #[inline(always)]
    pub unsafe fn pack_bf16_rne(x: &[f32], out: &mut [u16]) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f",
                "2:","vsetvli {vl},{n},e32,m8,ta,ma","vle32.v v8,({x})",
                "vsrl.vi v16,v8,16","vand.vi v16,v16,1","vadd.vx v8,v8,{bias}",
                "vadd.vv v8,v8,v16","vsetvli zero,zero,e16,m4,ta,ma",
                "vnsrl.wi v24,v8,16","vse16.v v24,({out})",
                "sub {n},{n},{vl}","slli {vl},{vl},1","add {out},{out},{vl}",
                "slli {vl},{vl},1","add {x},{x},{vl}","bnez {n},2b",".option pop",
                vl=out(reg)_,bias=in(reg)0x7fff,x=inout(reg)x.as_ptr()=>_,
                out=inout(reg)out.as_mut_ptr()=>_,n=inout(reg)x.len()=>_);
        }
    }
    #[inline(always)]
    pub unsafe fn add_in_place(dst: &mut [f32], src: &[f32]) {
        unsafe {
            core::arch::asm!(
                ".option push",
                ".option arch,+f,+zve32f",
                "2:",
                "vsetvli {vl},{n},e32,m8,ta,ma",
                "vle32.v v8,({x})",
                "vle32.v v16,({y})",
                "vfadd.vv v8,v8,v16",
                "vse32.v v8,({x})",
                "sub {n},{n},{vl}",
                "slli {vl},{vl},2",
                "add {x},{x},{vl}",
                "add {y},{y},{vl}",
                "bnez {n},2b",
                ".option pop",
                vl=out(reg)_,
                x=inout(reg)dst.as_mut_ptr()=>_,
                y=inout(reg)src.as_ptr()=>_,
                n=inout(reg)dst.len()=>_
            );
        }
    }
    /// Accumulate src into dst in 128-byte blocks.
    #[inline(always)]
    pub unsafe fn add_blocks(src: u32, bytes: u32, dst: u32) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f",
                "vsetvli t0, zero, e32, m8, ta, ma",
                "2:","vle32.v v8, ({a})","vle32.v v16, ({b})",
                "vfadd.vv v8, v8, v16","vse32.v v8, ({b})",
                "addi {a},{a},128","addi {b},{b},128","bne {b},{end},2b",".option pop",
                out("t0") _,a=inout(reg)src=>_,b=inout(reg)dst=>_,end=in(reg)(dst+bytes));
        }
    }
    /// Scale n floats in place in blocks of 32.
    #[inline(always)]
    pub unsafe fn scale(a: u32, n: u32, v: f32) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f",
                "fmv.w.x ft0,{v}","vsetvli t0,zero,e32,m8,ta,ma",
                "2:","vle32.v v8,({a})","vfmul.vf v8,v8,ft0","vse32.v v8,({a})",
                "addi {a},{a},128","bne {a},{end},2b",".option pop",
                a=inout(reg)a=>_,end=in(reg)a+n*4,v=in(reg)v.to_bits(),out("t0") _);
        }
    }
    #[inline(always)]
    pub unsafe fn combine(dst: &mut [f32], src: &[f32], a: f32, b: f32) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f","fmv.w.x ft0,{a}","fmv.w.x ft1,{b}",
                "2:","vsetvli {vl},{n},e32,m8,ta,ma","vle32.v v8,({x})","vle32.v v16,({y})",
                "vfmul.vf v16,v16,ft1","vfmacc.vf v16,ft0,v8","vse32.v v16,({x})",
                "sub {n},{n},{vl}","slli {vl},{vl},2","add {x},{x},{vl}","add {y},{y},{vl}",
                "bnez {n},2b",".option pop",a=in(reg)a.to_bits(),b=in(reg)b.to_bits(),
                vl=out(reg)_,n=inout(reg)dst.len()=>_,x=inout(reg)dst.as_mut_ptr()=>_,y=inout(reg)src.as_ptr()=>_);
        }
    }
    #[inline(always)]
    pub unsafe fn sum_sq(x: &[f32]) -> f32 {
        let bits;
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f",
                "vsetvli {vl},zero,e32,m8,tu,ma","vmv.v.i v16,0","vmv.s.x v0,zero",
                "2:","vsetvli {vl},{n},e32,m8,tu,ma","vle32.v v8,({x})",
                "vfmacc.vv v16,v8,v8","sub {n},{n},{vl}","slli {vl},{vl},2",
                "add {x},{x},{vl}","bnez {n},2b",
                "vsetvli {vl},zero,e32,m8,ta,ma","vfredosum.vs v0,v16,v0","vmv.x.s {bits},v0",
                ".option pop",vl=out(reg)_,x=inout(reg)x.as_ptr()=>_,
                n=inout(reg)x.len()=>_,bits=lateout(reg)bits);
        }
        f32::from_bits(bits)
    }
    #[inline(always)]
    pub unsafe fn dot(x: &[f32], y: &[f32]) -> f32 {
        let bits;
        unsafe {
            core::arch::asm!(
                ".option push",
                ".option arch,+f,+zve32f",
                "vsetivli zero,1,e32,m8,ta,ma",
                "vmv.s.x v0,zero",
                "2:",
                "vsetvli {vl},{n},e32,m8,ta,ma",
                "vle32.v v8,({x})",
                "vle32.v v16,({y})",
                "vmv.v.i v24,0",
                "vfmacc.vv v24,v8,v16",
                "vfredosum.vs v0,v24,v0",
                "sub {n},{n},{vl}",
                "slli {vl},{vl},2",
                "add {x},{x},{vl}",
                "add {y},{y},{vl}",
                "bnez {n},2b",
                "vmv.x.s {bits},v0",
                ".option pop",
                vl=out(reg)_,
                x=inout(reg)x.as_ptr()=>_,
                y=inout(reg)y.as_ptr()=>_,
                n=inout(reg)x.len()=>_,
                bits=lateout(reg)bits
            );
        }
        f32::from_bits(bits)
    }
    /// Accumulate in 32 parallel lanes before the ordered reduction.
    #[inline(always)]
    pub unsafe fn dot_32(x: &[f32], y: &[f32]) -> f32 {
        let sum;
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f",
                "vsetvli t0,zero,e32,m8,ta,ma","vmv.v.i v24,0","vmv.s.x v0,zero",
                "2:","vle32.v v8,({x})","vle32.v v16,({y})","vfmacc.vv v24,v8,v16",
                "addi {x},{x},128","addi {y},{y},128","bne {x},{end},2b",
                "vfredosum.vs v0,v24,v0","vmv.x.s {sum},v0",".option pop",
                out("t0") _,x=inout(reg)x.as_ptr()=>_,y=inout(reg)y.as_ptr()=>_,
                end=in(reg)x.as_ptr().add(x.len()),sum=out(reg)sum);
        }
        f32::from_bits(sum)
    }
    /// Rebase 16 bytes by 1 through 7 exponent steps.
    #[inline(always)]
    pub unsafe fn rebase_bfp8(a: &mut [u8], n: u32) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+zve32x",
                "vsetivli zero,16,e8,m1,ta,mu","vle8.v v1,({p})",
                "vand.vx v2,v1,{mask}","vsrl.vx v3,v2,{n}","vand.vi v3,v3,1",
                "vadd.vx v2,v2,{bias}","vadd.vv v2,v2,v3","vsrl.vx v2,v2,{n}",
                "vand.vx v1,v1,{sign}","vmsne.vi v0,v2,0","vor.vv v2,v2,v1,v0.t",
                "vse8.v v2,({p})",".option pop",p=in(reg)a.as_mut_ptr(),n=in(reg)n,
                mask=in(reg)127,sign=in(reg)128,bias=in(reg)(1u32<<(n-1))-1);
        }
    }
    /// Read 16 floats at a byte stride. Write one exponent and 16 payload bytes.
    #[inline(always)]
    pub unsafe fn pack_bfp8_face(
        src: *const f32,
        stride: usize,
        header: *mut u8,
        payload: *mut u8,
    ) {
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+f,+zve32f",
                "vsetivli zero,16,e32,m4,ta,mu","vlse32.v v4,({src}),{stride}",
                "vfabs.v v8,v4","li {e},0x03000000","vmv.s.x v0,{e}",
                "vredmaxu.vs v0,v8,v0","vmv.x.s {e},v0","srli {e},{e},23","sb {e},0({h})",
                "li {t},260","sub {t},{t},{e}","slli {t},{t},23","fmv.w.x ft0,{t}",
                "vfmul.vf v8,v8,ft0","vfcvt.xu.f.v v8,v8","li {t},127","vminu.vx v8,v8,{t}",
                "vsrl.vi v4,v4,31","vsll.vi v4,v4,7","vmsne.vi v0,v8,0","vor.vv v8,v8,v4,v0.t",
                "vsetivli zero,16,e16,m2,ta,ma","vnsrl.wi v4,v8,0",
                "vsetivli zero,16,e8,m1,ta,ma","vnsrl.wi v8,v4,0","vse8.v v8,({p})",".option pop",
                src=in(reg)src,stride=in(reg)stride,h=in(reg)header,p=in(reg)payload,e=out(reg)_,t=out(reg)_);
        }
    }
    /// Rebase eight packed bytes by 1 through 3 exponent steps.
    #[inline(always)]
    pub unsafe fn rebase_bfp4(a: &mut [u8], n: u32) {
        let bias = (1u32 << (n - 1)) - 1;
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+zve32x",
                "vsetivli zero,8,e8,m1,ta,mu","vle8.v v1,({p})","vsrl.vi v2,v1,4",
                ".irp reg,1,2",
                "vand.vi v3,v\\reg,7","vsrl.vx v4,v3,{n}","vand.vi v4,v4,1",
                "vadd.vx v3,v3,{bias}","vadd.vv v3,v3,v4","vsrl.vx v3,v3,{n}",
                "vand.vi v4,v\\reg,8","vmsne.vi v0,v3,0","vor.vv v3,v3,v4,v0.t",
                "vmv.v.v v\\reg,v3",".endr",
                "vsll.vi v2,v2,4","vor.vv v1,v1,v2","vse8.v v1,({p})",".option pop",
                p=in(reg)a.as_mut_ptr(),n=in(reg)n,bias=in(reg)bias);
        }
    }
    /// Pack 16 strided floats with the maximum biased exponent. Stride
    /// counts floats. The even lane occupies the low nibble of each byte.
    /// Safety: src spans 16 lanes, header and payload permit 1 and 8 bytes.
    #[inline(always)]
    pub unsafe fn pack_bfp4_face(
        src: *const f32,
        stride: usize,
        header: *mut u8,
        payload: *mut u8,
    ) {
        // Integer RNE preserves subnormals. Clamp shifts to 25 because
        // every 24-bit significand rounds to zero at that distance.
        unsafe {
            core::arch::asm!(
                ".option push",".option arch,+zve32x",
                "vsetivli zero,16,e32,m4,ta,mu","vlse32.v v4,({src}),{stride}",
                "vsll.vi v8,v4,1","vsrl.vi v8,v8,24",
                "vmv.s.x v0,zero","vredmaxu.vs v0,v8,v0","vmv.x.s {e},v0","sb {e},0({h})",
                "vsll.vi v12,v4,9","vsrl.vi v12,v12,9",
                "vmsne.vi v0,v8,0","vor.vx v12,v12,{hidden},v0.t",
                "vmseq.vi v0,v8,0","vmerge.vim v8,v8,1,v0",
                "addi {e},{e},21","vrsub.vx v8,v8,{e}","vminu.vx v8,v8,{limit}",
                // Bias = 0xffffff >> (25 - shift), plus quotient parity.
                "vrsub.vx v16,v8,{limit}","vmv.v.x v20,{ones}","vsrl.vv v16,v20,v16",
                "vsrl.vv v20,v12,v8","vand.vi v20,v20,1",
                "vadd.vv v12,v12,v16","vadd.vv v12,v12,v20","vsrl.vv v12,v12,v8",
                "vminu.vx v12,v12,{seven}","vsrl.vi v4,v4,31","vsll.vi v4,v4,3",
                "vmsne.vi v0,v12,0","vor.vv v12,v12,v4,v0.t",
                "vsetivli zero,16,e16,m2,ta,ma","vnsrl.wi v4,v12,0",
                "vsetivli zero,16,e8,m1,ta,ma","vnsrl.wi v8,v4,0",
                "vsetivli zero,8,e16,m1,ta,ma","vsrl.vi v4,v8,4","vor.vv v8,v8,v4",
                "vsetivli zero,8,e8,m1,ta,ma","vnsrl.wi v4,v8,0","vse8.v v4,({p})",".option pop",
                src=in(reg)src,stride=in(reg)stride*4,h=in(reg)header,p=in(reg)payload,
                hidden=in(reg)0x800000,limit=in(reg)25,ones=in(reg)0xffffff,seven=in(reg)7,e=out(reg)_
            );
        }
    }
}
