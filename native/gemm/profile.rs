//! Raw counters already written by the GEMM harts. Except for the two
//! opt-in TRISC1 fields these require no additional device instructions.
use super::*;
use alloc::string::String;
use core::fmt::Write;

macro_rules! counters {
    ($($name:ident=$idx:literal),+ $(,)?) => {
        /// One record per active Tensix tile per launch. Cycle counters are
        /// inclusive, overlap across harts and wrap modulo 2^32.
        #[derive(Clone,Copy,Debug)]
        pub struct GemmCounters {
            pub launch:usize,
            pub tile:usize,
            pub matrix_profile:bool,
            pub may_wrap:bool,
            $(pub $name:u32,)+
        }
        impl GemmCounters {
            pub const HEADER:&'static str=concat!("launch,tile,matrix_profile,may_wrap", $(",",stringify!($name)),+);
            fn read(launch:usize,tile:usize,matrix_profile:bool,may_wrap:bool,s:&[u32;1024])->Self{
                Self{launch,tile,matrix_profile,may_wrap,$($name:s[$idx],)+}
            }
            pub fn write_csv(&self,out:&mut impl Write)->core::fmt::Result{
                write!(out,"{},{},{},{}",self.launch,self.tile,self.matrix_profile as u8,self.may_wrap as u8)?;
                $(write!(out,",{}",self.$name)?;)+
                writeln!(out)
            }
        }
    }
}

counters!(
    encode = 55,
    encode_local = 59,
    load_input = 60,
    norm_scan = 61,
    quantize = 62,
    store_input = 63,
    vector_encode = 73,
    raw_wait = 74,
    vector_wait = 75,
    prefetch = 76,
    scale_policy = 109,
    rejected_shift = 111,
    repeat_norm = 114,
    stream_a = 24,
    fetch_a = 25,
    barrier_a = 26,
    fan_a = 27,
    credit_a = 28,
    stream_b = 29,
    fetch_b = 30,
    barrier_b = 31,
    fan_b = 32,
    credit_b = 33,
    unpack = 34,
    unpack_wait = 35,
    matrix = 117,
    matrix_wait = 118,
    collect = 36,
    pack = 37,
    reduce = 49,
    reconstruct = 46,
    round_wait = 47,
    last_write = 48,
    round0 = 42,
    round1 = 43,
    round2 = 44,
    round3 = 45,
    repair = 95,
    found = 93,
    corrected = 103,
    repair_waves = 94,
    flushes = 104,
    start_planes = 97,
    extra_plane = 99,
    peak_bound = 115
);

#[derive(Default)]
pub struct GemmProfile(Vec<GemmCounters>);
impl core::fmt::Debug for GemmProfile {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} tile records", self.0.len())
    }
}
impl GemmProfile {
    /// Empty for the small, direct Exact implementation.
    pub fn tiles(&self) -> &[GemmCounters] {
        &self.0
    }
    pub fn csv(&self) -> String {
        let mut out = String::from(GemmCounters::HEADER);
        out.push('\n');
        for sample in self.tiles() {
            sample.write_csv(&mut out).unwrap();
        }
        out
    }
    pub(super) fn collect(&mut self, launch: usize, p: &Plan, dt: Duration, boxes: &[[u32; 1024]]) {
        if p.side > 0 {
            return;
        }
        // 3 s is conservative at the P150a maximum 1350 MHz.
        let may_wrap = dt >= Duration::from_secs(3);
        self.0.extend(
            boxes
                .iter()
                .enumerate()
                .map(|(tile, s)| GemmCounters::read(launch, tile, p.matrix_profile, may_wrap, s)),
        );
    }
}
