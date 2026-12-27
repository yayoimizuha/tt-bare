//! Dedicated PCIe inbound windows exported for peer DMA. This only supplies
//! the P150a end. It neither connects an importer nor initiates traffic.
//!
//! On the investigated Linux 7.0.0-48 host, nvme and nvme-core have no
//! DMA-BUF import symbols. NVMe passthrough and io_uring user addresses
//! do not attach a DMA-BUF. CONFIG_PCI_P2PDMA enables a separate page
//! path. tt-kmd 2.13 memory.c exports a page-less BAR via dma_map_resource,
//! requires peer2peer attachment, and supplies no mmap operation. A storage
//! importer must consume mapped DMA addresses, coordinate completion and
//! revocation, and verify routing and IOMMU translation. Both SSDs cross
//! root ports here. A common switch without ACS redirection could simplify
//! routing but would still require that importer and a verified data test.
use super::*;
use crate::dataflow::Dram;
use alloc::vec::Vec;
use rustix::fd::{AsFd, BorrowedFd, FromRawFd};

const PAGE: usize = 4096;

/// One dedicated KMD window per region, in argument order. All descriptors
/// close before the Device can be reused. No shared launch TLB is repointed.
pub struct PeerWindows<'a> {
    files: Vec<File>,
    _borrow: core::marker::PhantomData<&'a mut Device>,
}
impl PeerWindows<'_> {
    pub fn descriptors(&self) -> impl ExactSizeIterator<Item = BorrowedFd<'_>> {
        self.files.iter().map(AsFd::as_fd)
    }
}
fn aperture(region: Dram) -> Result<(usize, usize, usize)> {
    let addr = region.address() as usize;
    let bytes = region.bytes() as usize;
    if !(addr | bytes).is_multiple_of(PAGE) {
        return Err(Error::other("peer window requires 4 KiB alignment"));
    }
    let size = if (addr % SIZE) + bytes <= SIZE {
        SIZE
    } else {
        LARGE
    };
    let page = addr & !(size - 1);
    Ok((size, page, addr - page))
}
fn export(dev: &mut Device, r: Dram) -> Result<File> {
    let (size, page, offset) = aperture(r)?;
    // Never repoint an existing aperture. Only retry an allocation
    // failure, before any export ioctl or DMA-BUF reference exists.
    let alloc = match Window::request(&dev.fd, size)? {
        Some(window) => window,
        None if size == SIZE => {
            dev.release_broadcast_windows()?;
            Window::request(&dev.fd, size)?.ok_or(rustix::io::Errno::NOMEM)?
        }
        None => {
            dev.mailboxes.return_bar4(&dev.fd)?;
            dev.retained = None;
            Window::request(&dev.fd, size)?.ok_or(rustix::io::Errno::NOMEM)?
        }
    };
    let fd = &dev.fd;
    let id = alloc[2] as u32;
    let create = || -> Result<File> {
        let (x, y) = bank_xy(r.bank() as usize);
        let dst = x | ((y + r.port() as usize) << 16);
        // Unicast, translated NoC 0, strict ordering.
        let mut config = [id as u64, page as u64, dst as u64, 1 << 16, 0, 0];
        unsafe {
            ioctl(fd, Updater::<0xfa0d, _>::new(&mut config))?;
        }
        // argsz, flags, tlb_id, fd (out), offset and length.
        let mut args = [
            32,
            u64::from(id) | (u64::from(u32::MAX) << 32),
            offset as u64,
            u64::from(r.bytes()),
        ];
        unsafe {
            ioctl(fd, Updater::<0xfa10, _>::new(&mut args))?;
        }
        let raw = (args[1] >> 32) as i32;
        if raw < 0 {
            return Err(Error::other("missing KMD DMA-BUF descriptor"));
        }
        Ok(unsafe { File::from_raw_fd(raw) })
    };
    let output = create();
    // KMD holds an independent window reference until the dma-buf is
    // released. Drop our configuration capability immediately. This also
    // releases the allocation on configuration or export failure.
    Window::free_id(fd, id)?;
    output
}

impl Device {
    /// Export page-aligned GDDR6 subranges to a *peer-capable* DMA-BUF
    /// importer. An export fd is not a user pointer or an O_DIRECT buffer.
    /// Small regions fitting a single 2 MiB window use BAR0. Larger or
    /// straddling regions need a free 4 GiB window and BAR4. Only the
    /// requested subrange is exported.
    ///
    /// # Safety
    /// Exclusively own these ranges and drain all previous accesses.
    /// Only attach compatible, trusted importers. Keep the card, mappings
    /// and all exports alive until all peer accesses have completed, the
    /// importer has detached and any fd duplicates have been closed.
    /// Never reset or power down either device during peer transactions.
    pub unsafe fn export_gddr(&mut self, spans: &[Dram]) -> Result<PeerWindows<'_>> {
        self.healthy()?;
        if self.running.is_some() || spans.is_empty() {
            return Err(Error::other(
                "peer export requires idle harts and at least one region",
            ));
        }
        let mut ranges = Vec::with_capacity(spans.len());
        for &r in spans {
            aperture(r)?;
            ranges.push((r.bank(), r.address(), r.address() + r.bytes()));
        }
        ranges.sort_unstable();
        if ranges
            .windows(2)
            .any(|w| w[0].0 == w[1].0 && w[0].2 > w[1].1)
        {
            return Err(Error::other("peer windows overlap a physical bank"));
        }
        if !PciState::read()?.memory_enabled() {
            return Err(Error::other("peer export needs a mapped BAR"));
        }
        let files = spans
            .iter()
            .map(|&r| export(self, r))
            .collect::<Result<Vec<_>>>()?;
        Ok(PeerWindows {
            files,
            _borrow: core::marker::PhantomData,
        })
    }
}
#[cfg(test)]
#[test]
fn choose_peer_window() {
    let at = |offset: u32, len| aperture(Dram::new(7, 0x4000000 + offset, len).unwrap());
    assert!(at(64, 4096).is_err());
    assert!(at(4096, 64).is_err());
    assert_eq!(at(0, 2 << 20).unwrap(), (SIZE, 0x4000000, 0));
    assert_eq!(
        at((2 << 20) - 4096, 4096).unwrap(),
        (SIZE, 0x4000000, SIZE - PAGE)
    );
    assert_eq!(
        at((2 << 20) - 4096, 8192).unwrap(),
        (LARGE, 0, 0x4000000 + SIZE - PAGE)
    );
    assert_eq!(at(1 << 28, 32 << 20).unwrap(), (LARGE, 0, 0x14000000));
}

use alloc::string::String;
const PCI: &str = "/sys/bus/pci/devices";

/// Read-only evidence for a standard Linux NVMe path. Even a favorable
/// switch path and BAR sizes cannot prove that an export will succeed.
#[derive(Debug)]
pub struct PeerTopology {
    pub nvme_path: String,
    pub card_path: String,
    pub iommu_groups: [Option<u32>; 2],
    /// Shared non-root bridge ancestry, possibly through nested switches.
    pub shared_switch_path: bool,
    /// Bridge and ACS control word. None means unavailable or absent.
    /// Bits 2 and 3 redirect peer requests and completions upstream.
    pub acs: Vec<(String, Option<u16>)>,
    pub memory_enabled: bool,
    pub bar_bytes: [u64; 6],
    /// Standard NVMe user ABI cannot import the tt-kmd export.
    pub standard_nvme_import: bool,
}
fn pci_link(path: &str) -> Result<String> {
    rustix::fs::readlink(path, Vec::new())?
        .into_string()
        .map_err(|_| Error::other("invalid PCI link"))
}
fn is_bdf(s: &str) -> bool {
    s.len() == 12
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b':',
            10 => b == b'.',
            _ => b.is_ascii_hexdigit(),
        })
}
fn config_word(fd: &File, offset: u64) -> Option<u32> {
    let mut bytes = [0; 4];
    (rustix::io::pread(fd, &mut bytes[..], offset).ok()? == 4).then(|| u32::from_le_bytes(bytes))
}
fn acs_control(bridge: &str) -> Option<u16> {
    let f = open(
        format!("{PCI}/{bridge}/config"),
        OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    let mut offset = 0x100;
    for _ in 0..960 {
        let h = config_word(&f, offset)?;
        if h & 0xffff == 0xd {
            return Some((config_word(&f, offset + 4)? >> 16) as u16);
        }
        offset = ((h >> 20) & 0xffc) as u64;
        if offset < 0x100 {
            return None;
        }
    }
    None
}
fn bars(resources: &str) -> Result<[u64; 6]> {
    let mut sizes = [0; 6];
    let mut lines = resources.lines();
    for size in &mut sizes {
        let mut fields = lines.next().unwrap_or_default().split_whitespace();
        let mut hex = || {
            u64::from_str_radix(
                fields.next().unwrap_or_default().trim_start_matches("0x"),
                16,
            )
            .map_err(|_| Error::other("bad PCI resource"))
        };
        let (start, end, flags) = (hex()?, hex()?, hex()?);
        if start != 0 && flags & 0x200 != 0 {
            *size = end
                .checked_sub(start)
                .and_then(|n| n.checked_add(1))
                .ok_or_else(|| Error::other("bad BAR bounds"))?;
        }
    }
    Ok(sizes)
}
impl PciState {
    /// Inspect domain-qualified NVMe and Blackhole BDFs using sysfs only.
    /// No device node or BAR is opened. No claim about custom importers.
    pub fn nvme_topology(nvme: &str, card: &str) -> Result<PeerTopology> {
        if !is_bdf(nvme) || !is_bdf(card) {
            return Err(Error::other("expected domain:bus:device.function"));
        }
        let endpoint = |id: &str| {
            open(
                format!("{PCI}/{id}/config"),
                OFlags::RDONLY | OFlags::CLOEXEC,
                Mode::empty(),
            )
        };
        let card_fd = endpoint(card)?;
        if config_word(&endpoint(nvme)?, 8).map(|v| v >> 8) != Some(0x010802)
            || config_word(&card_fd, 0) != Some(0xb1401e52)
        {
            return Err(Error::other("expected NVMe and Blackhole endpoints"));
        }
        let command =
            config_word(&card_fd, 4).ok_or_else(|| Error::other("missing PCI command"))?;
        let nvme_path = pci_link(&format!("{PCI}/{nvme}"))?;
        let card_path = pci_link(&format!("{PCI}/{card}"))?;
        let bridges = |path: &str| {
            path.rsplit('/')
                .skip(1)
                .filter(|s| is_bdf(s))
                .map(String::from)
                .collect::<Vec<_>>()
        };
        let mut ports = bridges(&nvme_path);
        let other = bridges(&card_path);
        let shared_switch_path = ports
            .iter()
            .rev()
            .zip(other.iter().rev())
            .take_while(|(a, b)| a == b)
            .count()
            >= 2;
        ports.extend(other);
        ports.sort_unstable();
        ports.dedup();
        let acs = ports
            .into_iter()
            .map(|p| {
                let ctl = acs_control(&p);
                (p, ctl)
            })
            .collect();
        let iommu_groups = [nvme, card].map(|id| {
            pci_link(&format!("{PCI}/{id}/iommu_group"))
                .ok()?
                .rsplit('/')
                .next()?
                .parse()
                .ok()
        });
        let file = open(
            format!("{PCI}/{card}/resource"),
            OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let mut buf = [0; 4096];
        let n = rustix::io::read(file, &mut buf[..])?;
        let bar_bytes =
            bars(core::str::from_utf8(&buf[..n]).map_err(|_| Error::other("invalid resources"))?)?;
        Ok(PeerTopology {
            nvme_path,
            card_path,
            iommu_groups,
            shared_switch_path,
            acs,
            memory_enabled: command & 2 != 0,
            bar_bytes,
            standard_nvme_import: false,
        })
    }
}
#[cfg(test)]
#[test]
fn topology_inputs() {
    assert!(!is_bdf("../../config"));
    assert!(is_bdf("0000:0c:00.0"));
    assert_eq!(
        bars(&format!("0x1000 0x1fff 0x200\n{}", "0 0 0\n".repeat(5))).unwrap(),
        [4096, 0, 0, 0, 0, 0]
    );
    assert!(bars("20 10 200").is_err());
    // Optional read-only integration check on this host.
    if std::env::var_os("TT_BARE_SYSFS_TEST").is_some() {
        for id in ["0000:01:00.0", "0000:05:00.0"] {
            let p = PciState::nvme_topology(id, "0000:0c:00.0").unwrap();
            std::println!("{p:?}");
            assert!(!p.standard_nvme_import);
        }
    }
}
