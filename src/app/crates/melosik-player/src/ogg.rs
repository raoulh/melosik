const HEADER: usize = 27;
/// Packets a Vorbis stream starts with, all read by symphonia on the first page of a stream.
const VORBIS_HEADERS: usize = 3;

/// Follows the Ogg pages handed to symphonia. Its reader takes a whole page per read and a
/// packet may span pages, so the next packet is whole once the page that ends it is: a bound in
/// bytes would be either a full worst-case page (64 KiB, seconds of a low-bitrate radio) or
/// too short for a packet that spans pages.
#[derive(Clone, Default)]
pub(crate) struct Pages {
    head: Vec<u8>,
    /// Body bytes left in the page being read, once its header is whole.
    body: Option<usize>,
    /// Packets that end on the page being read.
    ends: usize,
    /// Header packet ends the reader goes through before it returns a packet.
    owed: usize,
    /// Packets whole in the pages fed and not yet returned by the reader.
    ready: usize,
    lost: bool,
}

impl Pages {
    pub fn feed(&mut self, mut data: &[u8]) {
        while let Some(n) = self.take(data) {
            data = &data[n..];
        }
    }

    /// Bytes after those already fed that hold the next packet whole, out of `ahead`: one past
    /// them when they do not. `None` when the stream is not a sequence of Ogg pages.
    pub fn needed(&self, ahead: [&[u8]; 3]) -> Option<usize> {
        if self.lost {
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
            if p.lost {
                return None;
            }
            at += part.len();
        }
        Some(at + 1)
    }

    /// Bytes the reader may be handed now. Ending each read on a page end keeps no whole page
    /// in symphonia's buffer behind the walk.
    pub fn room(&self) -> Option<usize> {
        if self.lost {
            return None;
        }
        Some(match self.body {
            Some(left) => left,
            None => self.need() - self.head.len(),
        })
    }

    /// The reader returned a packet.
    pub fn took(&mut self) {
        self.ready = self.ready.saturating_sub(1);
    }

    fn need(&self) -> usize {
        match self.head.get(26) {
            Some(&segments) => HEADER + usize::from(segments),
            None => HEADER,
        }
    }

    /// Takes bytes up to the end of a page that leaves a packet ready, and says how many.
    fn take(&mut self, data: &[u8]) -> Option<usize> {
        let mut i = 0;
        while i < data.len() && !self.lost {
            match self.body {
                Some(left) => {
                    let n = left.min(data.len() - i);
                    i += n;
                    self.body = Some(left - n);
                }
                None => {
                    let need = self.need();
                    let n = (need - self.head.len()).min(data.len() - i);
                    self.head.extend_from_slice(&data[i..i + n]);
                    i += n;
                    if self.head.len() < HEADER || self.head.len() < need {
                        continue;
                    }
                    if !self.head.starts_with(b"OggS") {
                        self.lost = true;
                        break;
                    }
                    if self.head.len() == HEADER && self.head[26] > 0 {
                        continue;
                    }
                    self.page();
                }
            }
            if self.body == Some(0) {
                self.body = None;
                let headers = self.owed.min(self.ends);
                self.owed -= headers;
                self.ready += self.ends - headers;
                if self.ready > 0 {
                    return Some(i);
                }
            }
        }
        None
    }

    fn page(&mut self) {
        let lacing = &self.head[HEADER..];
        // A lacing value under 255 ends a packet; 255 runs on into the next segment.
        self.ends = lacing.iter().filter(|&&l| l < 255).count();
        self.body = Some(lacing.iter().map(|&l| usize::from(l)).sum());
        // First page of a stream: the reader takes the header packets before any audio.
        if self.head[5] & 0x02 != 0 {
            self.owed += VORBIS_HEADERS;
        }
        self.head.clear();
    }
}
