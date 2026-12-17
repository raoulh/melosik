//! Shoutcast metadata interleaved in an HTTP body: after every `icy-metaint` audio bytes comes
//! one length byte L, then 16 * L bytes of metadata (`StreamTitle='...';`), padded with NULs.
//! L = 0 is an empty block, sent when nothing changed.
//!
//! Follows squeezelite stream.c (commit b02a9ac7), which takes the interval from `cont` and
//! sends every non-empty block to the server in META, padding included.

/// Largest metadata block: the length byte counts units of 16 bytes.
pub const MAX_BLOCK: usize = 255 * 16;

/// Splits a body into audio and metadata, across reads that may end anywhere.
#[derive(Debug)]
pub struct Icy {
    metaint: usize,
    state: State,
    block: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Audio { left: usize },
    Length,
    Block { left: usize },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Audio(&'a [u8]),
    Meta(Vec<u8>),
}

impl Icy {
    /// An interval of 0 means a body without metadata: everything is audio.
    pub fn new(metaint: u32) -> Self {
        let metaint = usize::try_from(metaint).unwrap_or(usize::MAX);
        Self {
            metaint,
            state: State::Audio { left: metaint },
            block: Vec::new(),
        }
    }

    /// Takes the next piece off the front of `input`. `None` once `input` is used up; a block
    /// cut by the end of `input` is kept and completed by the next calls.
    pub fn next<'a>(&mut self, input: &mut &'a [u8]) -> Option<Piece<'a>> {
        while !input.is_empty() {
            match self.state {
                State::Audio { .. } if self.metaint == 0 => {
                    return Some(Piece::Audio(std::mem::take(input)));
                }
                State::Audio { left: 0 } => self.state = State::Length,
                State::Audio { left } => {
                    let (audio, rest) = input.split_at(left.min(input.len()));
                    *input = rest;
                    self.state = State::Audio {
                        left: left - audio.len(),
                    };
                    return Some(Piece::Audio(audio));
                }
                State::Length => {
                    let len = usize::from(input[0]) * 16;
                    *input = &input[1..];
                    self.state = State::Block { left: len };
                    self.block = Vec::with_capacity(len);
                }
                State::Block { left: 0 } => {
                    self.state = State::Audio { left: self.metaint };
                    if !self.block.is_empty() {
                        return Some(Piece::Meta(std::mem::take(&mut self.block)));
                    }
                }
                State::Block { left } => {
                    let (part, rest) = input.split_at(left.min(input.len()));
                    *input = rest;
                    self.block.extend_from_slice(part);
                    self.state = State::Block {
                        left: left - part.len(),
                    };
                }
            }
        }
        // A block that ends with the input is complete: report it now rather than with the
        // next read, which may never come.
        if self.state == (State::Block { left: 0 }) {
            self.state = State::Audio { left: self.metaint };
            if !self.block.is_empty() {
                return Some(Piece::Meta(std::mem::take(&mut self.block)));
            }
        }
        None
    }
}

/// The `icy-metaint` value of a response header block, if any and valid. Of several, the last
/// valid one wins, as in LMS, whose `cont` carries the interval it parsed.
pub fn header_metaint(headers: &[u8]) -> Option<u32> {
    let text = String::from_utf8_lossy(headers);
    text.split("\r\n")
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("icy-metaint")
                .then(|| value.trim().parse().ok())?
        })
        .last()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audio and metadata of `body` fed in pieces of `cut` bytes, audio joined.
    fn split(metaint: u32, body: &[u8], cut: usize) -> (Vec<u8>, Vec<Vec<u8>>) {
        let mut icy = Icy::new(metaint);
        let (mut audio, mut meta) = (Vec::new(), Vec::new());
        for chunk in body.chunks(cut) {
            let mut input = chunk;
            while let Some(p) = icy.next(&mut input) {
                match p {
                    Piece::Audio(a) => audio.extend_from_slice(a),
                    Piece::Meta(m) => meta.push(m),
                }
            }
        }
        (audio, meta)
    }

    fn block(text: &str) -> Vec<u8> {
        let mut b = text.as_bytes().to_vec();
        b.resize(text.len().div_ceil(16) * 16, 0);
        b
    }

    /// A body of `n` audio blocks of `metaint` bytes, each followed by `meta(k)`.
    fn body(metaint: usize, n: usize, meta: impl Fn(usize) -> Vec<u8>) -> (Vec<u8>, Vec<u8>) {
        let (mut body, mut audio) = (Vec::new(), Vec::new());
        for k in 0..n {
            let a: Vec<u8> = (0..metaint)
                .map(|i| ((k * metaint + i) % 251) as u8)
                .collect();
            body.extend_from_slice(&a);
            audio.extend_from_slice(&a);
            let m = meta(k);
            body.push(u8::try_from(m.len() / 16).unwrap());
            body.extend_from_slice(&m);
        }
        (body, audio)
    }

    #[test]
    fn audio_and_metadata_are_split_whatever_the_cuts() {
        let titles = ["StreamTitle='One';", "StreamTitle='Two - a longer one';"];
        let (input, audio) = body(100, 6, |k| block(titles[k % 2]));
        for cut in [
            1,
            2,
            3,
            15,
            16,
            17,
            99,
            100,
            101,
            102,
            117,
            500,
            input.len(),
        ] {
            let (a, m) = split(100, &input, cut);
            assert_eq!(a, audio, "cut {cut}");
            let want: Vec<_> = (0..6).map(|k| block(titles[k % 2])).collect();
            assert_eq!(m, want, "cut {cut}");
        }
    }

    #[test]
    fn exactly_metaint_audio_bytes_come_between_two_blocks() {
        let (input, _) = body(7, 3, |_| block("x"));
        let mut icy = Icy::new(7);
        let mut input = &input[..];
        let mut seen = Vec::new();
        while let Some(p) = icy.next(&mut input) {
            seen.push(match p {
                Piece::Audio(a) => a.len(),
                Piece::Meta(_) => 0,
            });
        }
        assert_eq!(seen, [7, 0, 7, 0, 7, 0]);
    }

    #[test]
    fn an_empty_block_yields_nothing() {
        let (input, audio) = body(10, 4, |_| Vec::new());
        let (a, m) = split(10, &input, 3);
        assert_eq!((a, m), (audio, Vec::<Vec<u8>>::new()));
    }

    #[test]
    fn the_largest_block_is_read_whole() {
        let big: Vec<u8> = (0..MAX_BLOCK).map(|i| b'a' + (i % 26) as u8).collect();
        assert_eq!(big.len() / 16, 255);
        let (input, audio) = body(50, 2, |_| big.clone());
        for cut in [1, 64, 4096] {
            let (a, m) = split(50, &input, cut);
            assert_eq!(a, audio);
            assert_eq!(m, [big.clone(), big.clone()]);
        }
    }

    #[test]
    fn a_block_that_ends_with_the_input_is_reported_at_once() {
        let mut icy = Icy::new(2);
        let mut input = &b"ab\x01StreamTitle='';\0"[..];
        assert_eq!(icy.next(&mut input), Some(Piece::Audio(b"ab")));
        assert_eq!(
            icy.next(&mut input),
            Some(Piece::Meta(block("StreamTitle='';")))
        );
        assert_eq!(icy.next(&mut input), None);
    }

    #[test]
    fn a_zero_interval_passes_everything_as_audio() {
        let input: Vec<u8> = (0..=255).collect();
        let (a, m) = split(0, &input, 7);
        assert_eq!((a, m), (input, Vec::<Vec<u8>>::new()));
    }

    #[test]
    fn an_interval_of_one_alternates_with_every_byte() {
        let (a, m) = split(1, b"a\x00b\x00c", 1);
        assert_eq!((a, m), (b"abc".to_vec(), Vec::<Vec<u8>>::new()));
    }

    #[test]
    fn metaint_is_read_from_the_headers() {
        let h = b"HTTP/1.0 200 OK\r\nicy-name: x\r\nIcy-MetaInt:  8192 \r\n\r\n";
        assert_eq!(header_metaint(h), Some(8192));
        assert_eq!(
            header_metaint(b"ICY 200 OK\r\nicy-metaint:16000\r\n\r\n"),
            Some(16000)
        );
    }

    #[test]
    fn a_missing_or_bad_metaint_header_is_none() {
        assert_eq!(header_metaint(b"HTTP/1.0 200 OK\r\n\r\n"), None);
        for bad in ["abc", "-5", "", "99999999999", "8192x"] {
            let h = format!("HTTP/1.0 200 OK\r\nicy-metaint: {bad}\r\n\r\n");
            assert_eq!(header_metaint(h.as_bytes()), None, "{bad}");
        }
        assert_eq!(
            header_metaint(b"HTTP/1.0 200 OK\r\nx-icy-metaint: 5\r\n\r\n"),
            None
        );
    }
}
