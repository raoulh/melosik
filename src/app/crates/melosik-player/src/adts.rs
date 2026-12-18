/// Bytes of an ADTS header that hold the frame length.
const HEAD: usize = 6;

/// Follows the ADTS frames handed to symphonia, so that the next packet is awaited up to the
/// end of its own frame: a worst-case bound held back the last frames of a file until the
/// server closed the stream, while the output ran dry.
#[derive(Clone, Default)]
pub(crate) struct Frames {
    head: Vec<u8>,
    /// Bytes left in the frame being read, once its length is known.
    body: Option<usize>,
    lost: bool,
}

impl Frames {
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
        let mut f = self.clone();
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
            Some(left) => Some(left),
            None => Some(HEAD - self.head.len()),
        }
    }

    /// Takes bytes up to the end of the frame being read, and says how many.
    fn take(&mut self, data: &[u8]) -> Option<usize> {
        let mut i = 0;
        while i < data.len() && !self.lost {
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
                    let n = (HEAD - self.head.len()).min(data.len() - i);
                    self.head.extend_from_slice(&data[i..i + n]);
                    i += n;
                    if self.head.len() == HEAD {
                        self.frame();
                    }
                }
            }
        }
        None
    }

    fn frame(&mut self) {
        let h = &self.head;
        let header = if h[1] & 0x01 == 0 { 9 } else { 7 };
        let len = usize::from(h[3] & 0x03) << 11 | usize::from(h[4]) << 3 | usize::from(h[5] >> 5);
        // The syncword, and layer 0 as symphonia requires.
        if h[0] != 0xFF || h[1] & 0xF6 != 0xF0 || len < header {
            self.lost = true;
        } else {
            self.body = Some(len - HEAD);
        }
        self.head.clear();
    }
}
