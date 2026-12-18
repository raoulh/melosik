const HEADER: usize = 27;
const MAX_HEADER: usize = HEADER + 255;

/// The codec a walk follows: the first bytes of its stream and the header packets it starts
/// with, which symphonia's reader goes through without returning them.
#[derive(Clone, Copy)]
pub(crate) struct Codec {
    magic: &'static [u8],
    headers: usize,
}

pub(crate) const VORBIS: Codec = Codec {
    magic: b"\x01vorbis",
    headers: 3,
};
/// OpusHead then OpusTags (RFC 7845, section 3).
pub(crate) const OPUS: Codec = Codec {
    magic: b"OpusHead",
    headers: 2,
};

/// Follows the Ogg pages handed to symphonia. Its reader takes a whole page per read and a
/// packet may span pages, so the next packet is whole once the page that ends it is: a bound in
/// bytes would be either a full worst-case page (64 KiB, seconds of a low-bitrate radio) or
/// too short for a packet that spans pages.
///
/// Packets are counted as symphonia's reader queues them, or the walk would await a packet it
/// never returns: only those of the stream in the followed codec, none of zero length, and not
/// the tail of a packet whose start it never saw.
#[derive(Clone)]
pub(crate) struct Pages {
    codec: Codec,
    head: [u8; MAX_HEADER],
    len: usize,
    /// Body bytes left in the page being read, once its header is whole.
    body: Option<usize>,
    /// Serial of the page being read, and whether it starts a stream.
    serial: u32,
    bos: bool,
    /// First body bytes of a page that starts a stream, which tell its codec.
    magic: [u8; 8],
    magic_len: usize,
    /// Packets that end on the page being read, and whether one runs on past it.
    ends: usize,
    open_after: bool,
    /// The stream decoded, and whether one of its packets runs on past its last page.
    followed: Option<u32>,
    open: bool,
    /// Header packet ends the reader goes through before it returns a packet.
    owed: usize,
    /// Packets whole in the pages fed and not yet returned by the reader.
    ready: usize,
    /// Bytes that are not a page were met: the walk looks for the next one.
    searching: bool,
}

impl Pages {
    pub fn new(codec: Codec) -> Self {
        Self {
            codec,
            head: [0; MAX_HEADER],
            len: 0,
            body: None,
            serial: 0,
            bos: false,
            magic: [0; 8],
            magic_len: 0,
            ends: 0,
            open_after: false,
            followed: None,
            open: false,
            owed: 0,
            ready: 0,
            searching: false,
        }
    }

    pub fn feed(&mut self, mut data: &[u8]) {
        // The reader starts a page only once it has returned every packet of the pages before:
        // a packet counted and never returned does not hold the walk back past it.
        if self.body.is_none() && self.len == 0 && !data.is_empty() {
            self.ready = 0;
        }
        while let Some(n) = self.take(data) {
            data = &data[n..];
        }
    }

    /// Bytes after those already fed that hold the next packet whole, out of `ahead`: one past
    /// them when they do not. `None` while the walk looks for a page among bytes that are not.
    pub fn needed(&self, ahead: [&[u8]; 3]) -> Option<usize> {
        if self.searching {
            return None;
        }
        // The last page of a file often ends several packets: the reader holds them while the
        // server may keep the stream open.
        if self.ready > 0 {
            return Some(0);
        }
        let mut p = self.clone();
        let mut at = 0;
        for part in ahead {
            if let Some(n) = p.take(part) {
                return Some(at + n);
            }
            if p.searching {
                return None;
            }
            at += part.len();
        }
        Some(at + 1)
    }

    /// Bytes the reader may be handed now. Ending each read on a page end keeps no whole page
    /// in symphonia's buffer behind the walk.
    pub fn room(&self) -> usize {
        match self.body {
            Some(left) => left,
            None => self.need() - self.len,
        }
    }

    /// The reader returned a packet of the followed stream.
    pub fn took(&mut self) {
        self.ready = self.ready.saturating_sub(1);
    }

    fn need(&self) -> usize {
        if self.len < HEADER {
            HEADER
        } else {
            HEADER + usize::from(self.head[26])
        }
    }

    /// Takes bytes up to the end of a page that leaves a packet ready, and says how many.
    fn take(&mut self, data: &[u8]) -> Option<usize> {
        let mut i = 0;
        while i < data.len() {
            match self.body {
                Some(left) => {
                    let n = left.min(data.len() - i);
                    if self.bos {
                        let m = (self.codec.magic.len() - self.magic_len).min(n);
                        self.magic[self.magic_len..self.magic_len + m]
                            .copy_from_slice(&data[i..i + m]);
                        self.magic_len += m;
                    }
                    i += n;
                    self.body = Some(left - n);
                }
                None => {
                    let n = (self.need() - self.len).min(data.len() - i);
                    self.head[self.len..self.len + n].copy_from_slice(&data[i..i + n]);
                    self.len += n;
                    i += n;
                    if self.len == HEADER && !self.head.starts_with(b"OggS\0") {
                        self.resync();
                    } else if self.len == self.need() {
                        self.page();
                    }
                }
            }
            if self.body == Some(0) {
                self.body = None;
                if self.end() {
                    return Some(i);
                }
            }
        }
        None
    }

    /// Drops the bytes before the next capture pattern, as the reader does: the logical
    /// stream's state is left as the last page set it.
    fn resync(&mut self) {
        self.searching = true;
        let from = self.head[1..HEADER]
            .windows(4)
            .position(|w| w == b"OggS")
            .map_or(HEADER - 3, |p| p + 1);
        self.head.copy_within(from..HEADER, 0);
        self.len = HEADER - from;
    }

    fn page(&mut self) {
        let h = &self.head[..self.len];
        let continued = h[5] & 0x01 != 0;
        self.bos = h[5] & 0x02 != 0;
        self.serial = u32::from_le_bytes([h[14], h[15], h[16], h[17]]);
        // A lacing value under 255 ends a packet; 255 runs on into the next segment. The reader
        // drops the first packet of a continued page when it holds no start for it, and keeps
        // no packet of zero length.
        let mut open = self.open && continued;
        let mut orphan = continued && !self.open;
        let mut ends = 0;
        for &l in &h[HEADER..] {
            if l < 255 {
                if orphan {
                    orphan = false;
                } else if l > 0 || open {
                    ends += 1;
                }
                open = false;
            } else if !orphan {
                open = true;
            }
        }
        self.ends = ends;
        self.open_after = open;
        self.body = Some(h[HEADER..].iter().map(|&l| usize::from(l)).sum());
        self.magic_len = 0;
        self.len = 0;
        self.searching = false;
    }

    /// A page was read through: says whether a packet is ready.
    fn end(&mut self) -> bool {
        if self.bos {
            // Another codec multiplexed in, Skeleton for one: the reader returns none of it.
            if self.magic[..self.magic_len] != *self.codec.magic {
                return false;
            }
            // A new chain: the reader starts over with its header packets.
            self.followed = Some(self.serial);
            self.owed = self.codec.headers;
            self.ready = 0;
        } else if self.followed != Some(self.serial) {
            return false;
        }
        self.open = self.open_after;
        let headers = self.owed.min(self.ends);
        self.owed -= headers;
        self.ready += self.ends - headers;
        self.ready > 0
    }
}
