/// Bytes of an ADTS header without its CRC.
const HEAD: usize = 7;
/// Bytes of an ID3v2 header.
const TAG: usize = 10;

/// Follows the ADTS frames handed to symphonia, so that the next packet is awaited up to the
/// end of its own frame: a worst-case bound held back the last frames of a file until the
/// server closed the stream, while the output ran dry.
#[derive(Clone, Copy, Default)]
pub(crate) struct Frames {
    head: [u8; TAG],
    len: usize,
    /// Bytes left in the frame being read, once its length is known.
    body: Option<usize>,
    /// Bytes left in a leading ID3 tag.
    tag: usize,
    /// A frame was read. The probe skips a tag that leads the stream whole; further on the
    /// reader scans a tag byte by byte for a syncword, which the walk cannot follow.
    framed: bool,
    lost: bool,
}

impl Frames {
    /// The stream is ADTS: an AAC stream in MP4 never gets this far.
    pub fn framed(&self) -> bool {
        self.framed
    }

    pub fn feed(&mut self, mut data: &[u8]) {
        while let Some(n) = self.take(data) {
            data = &data[n..];
        }
    }

    /// Bytes after those already fed that end the frame being read, or the next one when none
    /// is begun, out of `ahead`: one past them when they do not. `None` when the stream is not
    /// a sequence of ADTS frames.
    pub fn needed(&self, ahead: [&[u8]; 3]) -> Option<usize> {
        if self.lost {
            return None;
        }
        let mut f = *self;
        let mut at = 0;
        for part in ahead {
            if let Some(n) = f.take(part) {
                return Some(at + n);
            }
            if f.lost {
                return None;
            }
            at += part.len();
        }
        Some(at + 1)
    }

    /// Bytes the reader may be handed now. Ending each read on a frame end keeps no whole frame
    /// in symphonia's buffer behind the walk, where the next packet could not be seen.
    pub fn room(&self) -> Option<usize> {
        match self.body {
            _ if self.lost => None,
            _ if self.tag > 0 => Some(self.tag),
            Some(left) => Some(left),
            None => Some(self.need() - self.len),
        }
    }

    fn need(&self) -> usize {
        match self.len {
            _ if self.framed => HEAD,
            n if n < 3 => 3,
            _ if self.head.starts_with(b"ID3") => TAG,
            _ => HEAD,
        }
    }

    /// Takes bytes up to the end of the frame being read, and says how many.
    fn take(&mut self, data: &[u8]) -> Option<usize> {
        let mut i = 0;
        while i < data.len() && !self.lost {
            if self.tag > 0 {
                let n = self.tag.min(data.len() - i);
                i += n;
                self.tag -= n;
                continue;
            }
            match self.body {
                Some(left) => {
                    let n = left.min(data.len() - i);
                    i += n;
                    if n == left {
                        self.body = None;
                        return Some(i);
                    }
                    self.body = Some(left - n);
                }
                None => {
                    let n = (self.need() - self.len).min(data.len() - i);
                    self.head[self.len..self.len + n].copy_from_slice(&data[i..i + n]);
                    self.len += n;
                    i += n;
                    if self.len == TAG {
                        self.skip_tag();
                    } else if self.len == HEAD && self.need() == HEAD {
                        self.frame();
                    }
                }
            }
        }
        None
    }

    fn skip_tag(&mut self) {
        let h = &self.head;
        let size = h[6..TAG]
            .iter()
            .fold(0, |s, &b| s << 7 | usize::from(b & 0x7F));
        let footer = if h[5] & 0x10 != 0 { TAG } else { 0 };
        self.tag = size + footer;
        self.len = 0;
    }

    fn frame(&mut self) {
        let h = &self.head;
        let header = if h[1] & 0x01 == 0 { 9 } else { 7 };
        let len = usize::from(h[3] & 0x03) << 11 | usize::from(h[4]) << 3 | usize::from(h[5] >> 5);
        // The syncword, layer 0, a sample rate in the table and one raw data block, as
        // symphonia requires.
        if h[0] != 0xFF
            || h[1] & 0xF6 != 0xF0
            || (h[2] >> 2) & 0x0F > 12
            || h[6] & 0x03 != 0
            || len < header
        {
            self.lost = true;
        } else {
            self.body = Some(len - HEAD);
            self.framed = true;
        }
        self.len = 0;
    }
}
