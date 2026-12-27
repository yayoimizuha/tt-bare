//! X280 RVV fast paths. Keep the same FP64 products, sums and range
//! reduction as math.rs, with separate rounding (no FMA). With VLEN=512
//! and LMUL=4 the last chunk can have any length in 1..=32. Masked
//! stores leave exceptional lanes untouched for scalar evaluation.
use super::{math, pointwise_ops::Unary};

macro_rules! vector {
    ($($arg:tt)*) => {
        unsafe { core::arch::asm!(
            $($arg)*
            out("v0") _,out("v1") _,out("v2") _,out("v3") _,
            out("v4") _,out("v5") _,out("v6") _,out("v7") _,
            out("v8") _,out("v9") _,out("v10") _,out("v11") _,
            out("v12") _,out("v13") _,out("v14") _,out("v15") _,
            out("v16") _,out("v17") _,out("v18") _,out("v19") _,
            out("v20") _,out("v21") _,out("v22") _,out("v23") _,
            out("v24") _,out("v25") _,out("v26") _,out("v27") _,
            out("v28") _,out("v29") _,out("v30") _,out("v31") _,
            options(nostack)
        ) }
    };
}

// v20 contains the variable, v24 holds the polynomial. The first
// coefficient is the leading term. All vector registers are LMUL=4.
macro_rules! horner {
    () => {
        "fld {c},0({coef})
         vfmv.v.f v24,{c}
         3:
         fld {c},8({coef})
         addi {coef},{coef},8
         vfmul.vv v24,v24,v20
         vfadd.vf v24,v24,{c}
         addi {k},{k},-1
         bnez {k},3b"
    };
}

// Inputs v4 = argument and v24 = its low part. v28 is preserved.
// Outputs v24 = exp(r) and v12 = 2^k (normal for both callers).
macro_rules! exp_scaled {
    () => {
        concat!(
            "vfmv.v.f v8,{half}
         vfsgnj.vv v8,v8,v4
         vfmul.vf v12,v4,{log2e}
         vfadd.vv v12,v12,v8
         vfcvt.rtz.x.f.v v12,v12
         vfcvt.f.x.v v8,v12
         vfmul.vf v16,v8,{high}
         vfsub.vv v20,v4,v16
         vfmul.vf v16,v8,{low}
         vfsub.vv v24,v24,v16
         vfadd.vv v20,v20,v24
         vadd.vx v12,v12,{bias}
         vsll.vx v12,v12,{shift}
         li {k},15
         ",
            horner!()
        )
    };
}
fn exp(buf: &mut [f64], offset: f64) -> u32 {
    let fail: u64;
    vector!(
        "vsetvli zero,{n},e64,m4,ta,mu",
        "vle64.v v4,({ptr})",
        "vfsub.vf v4,v4,{offset}",
        "vfabs.v v8,v4",
        "vmsgtu.vx v0,v8,{limit}",
        "vmv.x.s {fail},v0",
        "vmerge.vim v4,v4,0,v0",
        "vmv.v.i v24,0",
        exp_scaled!(),
        "vfmul.vv v4,v24,v12",
        "vmv.s.x v0,{fail}",
        "vmnot.m v0,v0",
        "vse64.v v4,({ptr}),v0.t",
        ptr=in(reg)buf.as_mut_ptr(),n=in(reg)buf.len(),
        fail=out(reg)fail, offset=in(freg)offset, limit=in(reg)700f64.to_bits(),
        half=in(freg)0.5f64, log2e=in(freg)core::f64::consts::LOG2_E,
        high=in(freg)math::HIGH, low=in(freg)math::LOW,
        coef=inout(reg)math::EXP_POLY.as_ptr()=>_,c=out(freg)_,k=out(reg)_,
        bias=in(reg)1023, shift=in(reg)52,
    );
    fail as u32
}

fn log(buf: &mut [f64]) -> u32 {
    let fail: u64;
    vector!(
        "vsetvli zero,{n},e64,m4,ta,mu",
        "vle64.v v4,({ptr})",
        "vsub.vx v8,v4,{tiny}",
        "vmsgtu.vx v0,v8,{range}",
        "vmv.x.s {fail},v0",
        "vmerge.vim v4,v4,0,v0",
        // Cut y at sqrt(2), preserving the lanes below the cut.
        "vsrl.vx v8,v4,{shift}",
        "vsub.vx v8,v8,{bias}",
        "vand.vx v12,v4,{frac}",
        "vor.vx v12,v12,{unit}",
        "vmsgtu.vx v0,v12,{bound}",
        "vadd.vi v8,v8,1,v0.t",
        "vsub.vx v12,v12,{tiny},v0.t",
        "vfcvt.f.x.v v8,v8",
        "vfsub.vf v4,v12,{one}",
        "vfadd.vf v12,v4,{two}",
        "vfdiv.vv v16,v4,v12",
        "vfmul.vv v20,v16,v16",
        "li {k},11",
        horner!(),
        // Compute ((d-2)-t)/d, then the tail, then add the head.
        "vfsub.vf v28,v12,{two}",
        "vfsub.vv v28,v28,v4",
        "vfdiv.vv v28,v28,v12",
        "vfmul.vv v24,v20,v24",
        "vfadd.vv v24,v24,v28",
        "vfadd.vv v16,v16,v16",
        "vfmul.vv v24,v24,v16",
        "vfmul.vf v12,v8,{low}",
        "vfmul.vf v8,v8,{high}",
        "vfadd.vv v24,v12,v24",
        "vfadd.vv v24,v16,v24",
        "vfadd.vv v4,v8,v24",
        "vmv.s.x v0,{fail}",
        "vmnot.m v0,v0",
        "vse64.v v4,({ptr}),v0.t",
        ptr=in(reg)buf.as_mut_ptr(),n=in(reg)buf.len(),fail=out(reg)fail,
        tiny=in(reg)f64::MIN_POSITIVE.to_bits(),
        range=in(reg)f64::MAX.to_bits()-f64::MIN_POSITIVE.to_bits(),
        shift=in(reg)52,bias=in(reg)1023,frac=in(reg)(1u64<<52)-1,unit=in(reg)1f64.to_bits(),
        bound=in(reg)core::f64::consts::SQRT_2.to_bits(),
        one=in(freg)1f64,two=in(freg)2f64,
        high=in(freg)math::HIGH,low=in(freg)math::LOW,
        coef=inout(reg)math::LOG_POLY.as_ptr()=>_,c=out(freg)_,k=out(reg)_,
    );
    fail as u32
}

// One VLEN-wide row per coefficient, in descending order. Whole-register
// loads make all eight entries available even in a one-element tail.
static TABLE: [[f64; 8]; 32] = {
    let a = math::mills_coefficients();
    let mut out = [[0.; 8]; 32];
    let mut i = 0;
    while i < 8 {
        let mut j = 0;
        while j < 32 {
            out[j][i] = a[i][31 - j];
            j += 1;
        }
        i += 1;
    }
    out
};
fn gelu(buf: &mut [f64]) -> u32 {
    let fail: u64;
    vector!(
        "vsetvli zero,{n},e64,m4,ta,mu",
        "vle64.v v4,({ptr})",
        "vfabs.v v4,v4",
        "vsub.vx v8,v4,{tiny}",
        // At either signed zero the tail also vanishes exactly.
        "vmseq.vi v0,v4,0",
        "vmerge.vim v8,v8,0,v0",
        "vmsgtu.vx v0,v8,{range}",
        "vmv.x.s {fail},v0",
        "vmerge.vim v4,v4,0,v0",
        "vfcvt.rtz.x.f.v v8,v4",
        "vadd.vi v12,v8,1",
        "vfcvt.f.x.v v12,v12",
        "vfsub.vv v12,v12,v4",
        "vl1re64.v v16,({table})",
        "vrgather.vv v24,v16,v8",
        "li {k},31",
        "4:",
        "addi {table},{table},64",
        "vl1re64.v v16,({table})",
        "vfmul.vv v24,v24,v12",
        "vrgather.vv v20,v16,v8",
        "vfadd.vv v24,v24,v20",
        "addi {k},{k},-1",
        "bnez {k},4b",
        "vfmul.vv v28,v4,v24",
        "vfmul.vf v28,v28,{scale}",
        // Dekker split of z, followed by the error of z*z.
        "vfmul.vv v8,v4,v4",
        "vfmul.vf v12,v4,{split}",
        "vfsub.vv v16,v12,v4",
        "vfsub.vv v16,v12,v16",
        "vfsub.vv v20,v4,v16",
        "vfmul.vv v24,v16,v16",
        "vfsub.vv v24,v24,v8",
        "vfmul.vv v16,v16,v20",
        "vfadd.vv v16,v16,v16",
        "vfadd.vv v24,v24,v16",
        "vfmul.vv v20,v20,v20",
        "vfadd.vv v24,v24,v20",
        "vfmul.vf v24,v24,{negative}",
        "vfmul.vf v4,v8,{negative}",
        exp_scaled!(),
        "vfmul.vv v24,v24,v28",
        "vfmul.vv v24,v24,v12",
        "vle64.v v4,({ptr})",
        // A negative sign bit selects -tail, including negative zero.
        "vmslt.vx v0,v4,zero",
        "vfsub.vv v4,v4,v24",
        "vfneg.v v4,v24,v0.t",
        "vmv.s.x v0,{fail}",
        "vmnot.m v0,v0",
        "vse64.v v4,({ptr}),v0.t",
        ptr=in(reg)buf.as_mut_ptr(),n=in(reg)buf.len(),fail=out(reg)fail,
        table=inout(reg)TABLE.as_ptr()=>_,
        tiny=in(reg)1e-17f64.to_bits(),range=in(reg)8f64.to_bits()-1-1e-17f64.to_bits(),
        split=in(freg)134217729f64,scale=in(freg)0.3989422804014327f64,
        negative=in(freg)-0.5f64, half=in(freg)0.5f64,
        log2e=in(freg)core::f64::consts::LOG2_E,
        high=in(freg)math::HIGH, low=in(freg)math::LOW,
        coef=inout(reg)math::EXP_POLY.as_ptr()=>_,c=out(freg)_,k=out(reg)_,
        bias=in(reg)1023, shift=in(reg)52,
    );
    fail as u32
}

fn sqrt(buf: &mut [f64]) -> u32 {
    let fail: u64;
    vector!(
        "vsetvli zero,{n},e64,m4,ta,mu",
        "vle64.v v4,({ptr})",
        "vfabs.v v8,v4",
        "vmsgtu.vx v0,v8,{max}",
        "vmflt.vf v1,v4,{zero}",
        "vmor.mm v0,v0,v1",
        "vmv.x.s {fail},v0",
        "vmerge.vim v4,v4,0,v0",
        "vfsqrt.v v4,v4",
        "vmv.s.x v0,{fail}",
        "vmnot.m v0,v0",
        "vse64.v v4,({ptr}),v0.t",
        ptr=in(reg)buf.as_mut_ptr(),n=in(reg)buf.len(),fail=out(reg)fail,
        max=in(reg)f64::MAX.to_bits(),zero=in(freg)0f64,
    );
    fail as u32
}

pub(super) fn apply(op: u32, buf: &mut [f64], offset: f64) -> u32 {
    let bits = match op {
        k if k == Unary::Exp as u32 => exp(buf, offset),
        k if k == Unary::Log as u32 => log(buf),
        k if k == Unary::Gelu as u32 => gelu(buf),
        k if k == Unary::Sqrt as u32 => sqrt(buf),
        _ => u32::MAX,
    };
    // A mask operation is tail agnostic even with tu. Ignore those bits.
    bits & ((1u64 << buf.len()) - 1) as u32
}
