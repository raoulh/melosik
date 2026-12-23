use symphonia::core::checksum::Crc32;
use symphonia::core::io::Monitor;

const HEADER: usize = 27;
const MAX_HEADER: usize = HEADER + 255;
const MAX_PAGE: usize = MAX_HEADER + 255 * 255;
/// Bytes walked between two checks of the limit.
const STRIDE: usize = 4096;

/// A codec the walk follows: the first bytes of its stream and the header packets it starts
/// with, which symphonia's reader goes through without returning them.
struct Codec {
    magic: &'static [u8],
    headers: usize,
}

// The stream is told by its content: LMS may announce an Ogg Opus radio as Vorbis.
const CODECS: [Codec; 2] = [
    Codec {
        magic: b"\x01vorbis",
        headers: 3,
    },
    // OpusHead then OpusTags (RFC 7845, section 3).
    Codec {
        magic: b"OpusHead",
        headers: 2,
    },
];

const MAGIC: usize = longest_magic();

const fn longest_magic() -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < CODECS.len() {
        if CODECS[i].magic.len() > n {
            n = CODECS[i].magic.len();
        }
        i += 1;
    }
    n
}

pub(crate) fn crc(state: u32, bytes: &[u8]) -> u32 {
    let mut c = Crc32::new(state);
    c.process_buf_bytes(bytes);
    c.crc()
}

/// Follows the Ogg pages handed to symphonia. Its reader takes a whole page per read and a
/// packet may span pages, so the next packet is whole once the page that ends it is: a bound in
/// bytes would be either a full worst-case page (64 KiB, seconds of a low-bitrate radio) or
/// too short for a packet that spans pages.
///
/// Packets are counted as symphonia's reader queues them, or the walk would await a packet it
/// never returns: only those of the first stream of a chain in a known codec, none of zero
/// length, none of a page whose CRC fails, and not the tail of a packet whose start it never
/// saw or whose page before was dropped.
///
/// The reader looks for the next capture pattern inside a page whose CRC fails; the walk takes
/// the length that page declares. A corrupt segment table can thus make it skip real pages and
/// wait for more bytes than needed; fewer only for a valid page nested in another's body. When
/// the skipped bytes held the first page of a chain, the walk gives no bound until it finds its
/// stream or a new chain again.
#[derive(Clone)]
pub(crate) struct Pages {
    head: [u8; MAX_HEADER],
    len: usize,
    /// Body bytes left in the page being read, once its header is whole.
    body: Option<usize>,
    /// Serial and sequence number of the page being read, and whether it starts a stream.
    serial: u32,
    seq: u32,
    bos: bool,
    /// CRC the page header gives, and the one of the bytes read so far.
    expected: u32,
    crc: u32,
    /// First body bytes of a page that starts a stream, which tell its codec.
    magic: [u8; MAGIC],
    magic_len: usize,
    /// Packets that end on the page being read, and whether one runs on past it.
    ends: usize,
    open_after: bool,
    /// The stream decoded, the sequence number of its last page, and whether one of its
    /// packets runs on past that page.
    followed: Option<u32>,
    last_seq: u32,
    open: bool,
    /// The stream of the chain whose first pages are being read is already picked.
    picked: bool,
    /// Header packet ends the reader goes through before it returns a packet.
    owed: usize,
    /// Packets whole in the pages fed and not yet returned by the reader.
    ready: usize,
    /// Bytes that are not a page were met: the walk looks for the next one.
    searching: bool,
    /// A page was dropped for its CRC since the last one of the followed stream.
    lost: bool,
    /// Pages of another stream came past a dropped page, which may have held the start of
    /// their chain: the walk no longer knows what the reader returns.
    astray: bool,
    /// Bytes ahead past which a walk among pages of another stream stops: rewalking the whole
    /// ring for every packet would cost more than the codec's worst case the engine then falls
    /// back on. A walk past dropped pages only stops beyond two whole pages, at least: the
    /// packet end it finds may lie past a codec bound smaller than one page.
    limit: usize,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            head: [0; MAX_HEADER],
            len: 0,
            body: None,
            serial: 0,
            seq: 0,
            bos: false,
            expected: 0,
            crc: 0,
            magic: [0; MAGIC],
            magic_len: 0,
            ends: 0,
            open_after: false,
            followed: None,
            last_seq: 0,
            open: false,
            picked: false,
            owed: 0,
            ready: 0,
            searching: false,
            lost: false,
            astray: false,
            limit: usize::MAX,
        }
    }
}

impl Pages {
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
    /// them when they do not. `None` while the walk looks for a page among bytes that are not,
    /// or has lost track of its stream.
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
            for chunk in part.chunks(STRIDE) {
                if let Some(n) = p.take(chunk) {
                    return Some(at + n);
                }
                at += chunk.len();
                let cap = if p.astray {
                    self.limit
                } else {
                    self.limit.max(2 * MAX_PAGE)
                };
                if (p.lost || p.astray) && at > cap {
                    return None;
                }
            }
            if p.searching {
                return None;
            }
        }
        (!p.astray).then_some(at + 1)
    }

    pub fn limit(&mut self, bytes: usize) {
        self.limit = bytes;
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
                        let m = (MAGIC - self.magic_len).min(n);
                        self.magic[self.magic_len..self.magic_len + m]
                            .copy_from_slice(&data[i..i + m]);
                        self.magic_len += m;
                    }
                    self.crc = crc(self.crc, &data[i..i + n]);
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
                // The reader drops a page whose CRC fails as if it had never come.
                if self.crc != self.expected {
                    self.lost = true;
                } else if self.end() {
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
        self.seq = u32::from_le_bytes([h[18], h[19], h[20], h[21]]);
        self.expected = u32::from_le_bytes([h[22], h[23], h[24], h[25]]);
        self.crc = crc(crc(crc(0, &h[..22]), &[0; 4]), &h[26..]);
        // The reader forgets a packet in progress across a gap in the sequence, which a page
        // it dropped for its CRC leaves.
        let held = self.open
            && !self.bos
            && self
                .seq
                .checked_sub(self.last_seq)
                .is_some_and(|gap| gap <= 1);
        // A lacing value under 255 ends a packet; 255 runs on into the next segment. The reader
        // drops the first packet of a continued page when it holds no start for it, and keeps
        // no packet of zero length.
        let mut open = held && continued;
        let mut orphan = continued && !held;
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
            // Another codec multiplexed in, Skeleton for one, or a second stream of the chain:
            // the reader returns none of it.
            let magic = &self.magic[..self.magic_len];
            let Some(codec) = CODECS.iter().find(|c| magic.starts_with(c.magic)) else {
                return false;
            };
            if self.picked {
                return false;
            }
            // A new chain: the reader starts over with its header packets.
            self.picked = true;
            self.followed = Some(self.serial);
            self.lost = false;
            self.astray = false;
            self.owed = codec.headers;
            self.ready = 0;
        } else {
            self.picked = false;
            if self.followed != Some(self.serial) {
                self.astray = self.lost;
                return false;
            }
            // A chain that reuses its serial starts its sequence over: its first page may be the
            // one dropped, and its other header packets would be counted as audio.
            if self.lost && self.seq <= self.last_seq {
                self.astray = true;
                return false;
            }
            self.lost = false;
            self.astray = false;
        }
        self.last_seq = self.seq;
        self.open = self.open_after;
        let headers = self.owed.min(self.ends);
        self.owed -= headers;
        self.ready += self.ends - headers;
        self.ready > 0
    }
}
