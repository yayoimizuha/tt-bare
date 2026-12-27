// Shared by x86-64 and RV64. Master 0 uses offsets in local GDDR.
// Master 1 addresses the cluster LIM. Protect the first data cache line.
// Each of the sixteen DMA translations covers one 256 MiB region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum X280CopyMethod {
    Auto,
    Dma,
    Rvv,
    /// RVV using this many bytes from LIM data offset 4096.
    Staged(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X280CopyPlan {
    pub(crate) src: u32,
    pub(crate) dst: u32,
    pub(crate) bytes: u32,
    pub(crate) width: u32,
    pub(crate) burst: u32,
    pub(crate) limit: u32,
    pub(crate) mode: u32,
    pub(crate) channels: u32,
    pub(crate) via: X280CopyMethod,
}
impl X280CopyPlan {
    pub(crate) fn valid(self) -> bool {
        let Self {
            src,
            dst,
            bytes,
            width,
            burst,
            limit,
            mode,
            channels,
            via,
        } = self;
        let range = |v: u32, lim: bool| {
            let (lo, hi) = if lim {
                (0x08010040, 0x08020000)
            } else {
                (64 * 1024 * 1024, 4_000_000_000)
            };
            v >= lo && v < hi && bytes <= hi - v
        };
        let from_lim = mode & 1 != 0;
        let to_lim = mode & 2 != 0;
        let supported = match via {
            X280CopyMethod::Auto | X280CopyMethod::Dma | X280CopyMethod::Rvv => true,
            X280CopyMethod::Staged(len) => {
                mode & 3 == 0 && (64..=61440).contains(&len) && len & 7 == 0
            }
        };
        supported
            && (1..=2).contains(&channels)
            && mode < 8
            && bytes != 0
            && range(src, from_lim)
            && range(dst, to_lim)
            && (from_lim != to_lim || src.abs_diff(dst) >= bytes)
            && matches!(width, 1 | 2 | 4 | 8 | 16 | 32)
            && (src | dst | bytes) & (width - 1) == 0
            && matches!(burst, 1 | 4 | 8 | 16 | 32 | 64 | 128 | 256)
            && (1..=4095).contains(&limit)
    }
    pub(crate) fn contiguous(self) -> u32 {
        const WINDOW: u32 = 1 << 28;
        let left = |addr: u32| WINDOW - (addr & (WINDOW - 1));
        self.bytes.min(left(self.src)).min(left(self.dst))
    }
    pub(crate) fn advance(&mut self, n: u32) {
        self.src += n;
        self.dst += n;
        self.bytes -= n;
    }
}
