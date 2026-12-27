// Resident streams have a single transfer owner. Delegate to the original
// block transport, which waits for all ACKs before returning. On a shared
// NoC, limit each write call to one packet without shortening read bursts.
#[derive(Clone, Copy)]
struct Link {
    me: u32,
    noc: u32,
}
impl Link {
    fn copy(self, write: bool, local: u32, remote: u32, addr: u32, bytes: u32) {
        let link = super::Link {
            me: self.me,
            noc: self.noc,
        };
        if write && self.noc < 2 && remote & 63 >= 17 {
            let mut off = 0;
            while off < bytes {
                let len = (bytes - off).min(16384);
                link.copy(true, local + off, remote, addr + off, len);
                off += len;
            }
        } else {
            link.copy(write, local, remote, addr, bytes);
        }
    }
}
