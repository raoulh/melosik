//! The headers of a track file, without what a decoder does not need. symphonia reads the
//! pictures and tags of a file whole, whatever their size: here they are dropped or renamed
//! to what each format skips, and tables or packets too large for the memory bound are refused.

use std::io::{self, Read};

use melosik_core::{PcmParams, StreamFormat};

use crate::mp4::TAGS;
use crate::ogg::crc;

/// Bytes read at once when they are looked at on their way.
const CHUNK: usize = 4096;
/// Largest compressed packet let through. An ALAC packet of 4096 stereo frames stored in 32
/// bits, the largest one in use, is 32 KiB.
const MAX_PACKET: usize = 128 * 1024;
/// Largest block of decoded samples, all channels together. A decoder holds it twice.
const MAX_BLOCK: usize = 64 * 1024;
/// Largest sum of the MP4 tables, which symphonia keeps for the whole track: past the default
/// stream buffer the track does not play either.
const MAX_TABLES: u64 = 2 * 1024 * 1024;
/// Largest RIFF or AIFF chunk that describes the audio.
const MAX_CHUNK: u64 = 4096;

const PAGE_HEADER: usize = 27;
const VORBIS_ID: &[u8] = b"\x01vorbis";
const OPUS_ID: &[u8] = b"OpusHead";
// No vendor, no comment, then the framing bit that Vorbis alone asks for.
const VORBIS_COMMENT: &[u8; 16] = b"\x03vorbis\0\0\0\0\0\0\0\0\x01";
const OPUS_COMMENT: &[u8; 16] = b"OpusTags\0\0\0\0\0\0\0\0";

#[derive(Clone, Copy)]
enum Kind {
    Flac,
    Chunks {
        big_endian: bool,
    },
    Mp4 {
        moov: bool,
        tables: u64,
    },
    /// Entries of a table of sample sizes left to check, in bytes.
    Sizes {
        left: u64,
        tables: u64,
    },
    Ogg {
        /// The stream whose comments come next, and what replaces them.
        comment: Option<(u32, &'static [u8; 16])>,
        /// Bytes of the packet that runs on into the next page.
        open: usize,
    },
    /// Nothing left to look at.
    Audio,
}

/// Reads a track file from its first byte, its reads waiting for bytes.
pub(crate) struct Headers<R> {
    src: R,
    kind: Kind,
    out: Vec<u8>,
    at: usize,
    /// Bytes to hand on as they are before the next header.
    pass: u64,
}

fn refuse(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.into())
}

pub(crate) fn be32(b: &[u8]) -> u32 {
    b.iter().take(4).fold(0, |n, b| n << 8 | u32::from(*b))
}

impl<R: Read> Headers<R> {
    /// The format as [`Decoder::open`](crate::decode::Decoder::open) takes it: whatever is
    /// neither FLAC nor PCM is told by its container there.
    pub fn open(mut src: R) -> io::Result<(StreamFormat, Self)> {
        let mut head = Vec::with_capacity(CHUNK);
        loop {
            fill(&mut src, &mut head, 12)?;
            if head.starts_with(b"ID3") && head.len() >= 10 {
                let size = head[6..10]
                    .iter()
                    .fold(0, |n, b| n << 7 | u64::from(b & 0x7f));
                let footer = if head[5] & 0x10 == 0 { 0 } else { 10 };
                skip(&mut src, &mut head, 10 + size + footer)?;
            } else if head.first() == Some(&0) && head.get(4..8) != Some(b"ftyp") {
                skip(&mut src, &mut head, 1)?;
            } else {
                break;
            }
        }
        let (format, kind, taken) = match head.as_slice() {
            [b'f', b'L', b'a', b'C', ..] => (StreamFormat::Flac, Kind::Flac, 4),
            [b'R', b'I', b'F', b'F', ..] => (
                StreamFormat::Pcm(PcmParams::default()),
                Kind::Chunks { big_endian: false },
                12,
            ),
            [b'F', b'O', b'R', b'M', ..] => (
                StreamFormat::Pcm(PcmParams::default()),
                Kind::Chunks { big_endian: true },
                12,
            ),
            [b'O', b'g', b'g', b'S', ..] => (
                StreamFormat::Mp3,
                Kind::Ogg {
                    comment: None,
                    open: 0,
                },
                0,
            ),
            [_, _, _, _, b'f', b't', b'y', b'p', ..] => (
                StreamFormat::Mp3,
                Kind::Mp4 {
                    moov: false,
                    tables: 0,
                },
                0,
            ),
            [0xff, b, ..] if b & 0xe0 == 0xe0 && *b != 0xff => {
                (StreamFormat::Mp3, Kind::Audio, head.len())
            }
            _ => return Err(refuse("format not known")),
        };
        let mut headers = Self {
            src,
            kind,
            out: head,
            at: 0,
            pass: 0,
        };
        // A header is read whole from `out` first: what was read of the next one waits there.
        if taken < headers.out.len() {
            headers.next(taken)?;
        }
        Ok((format, headers))
    }

    /// Looks at the next header, whose first bytes may already be in `out` past `from`.
    fn next(&mut self, from: usize) -> io::Result<()> {
        match self.kind {
            Kind::Flac => self.flac_block(from),
            Kind::Chunks { big_endian } => self.chunk(from, big_endian),
            Kind::Mp4 { moov, tables } => self.mp4_box(from, moov, tables),
            Kind::Sizes { left, tables } => self.sample_sizes(left, tables),
            Kind::Ogg { comment, open } => self.ogg_page(from, comment, open),
            Kind::Audio => Ok(()),
        }
    }

    /// Completes `out` to `len` bytes past `from`; `false` at the end of the file.
    fn header(&mut self, from: usize, len: usize) -> io::Result<bool> {
        fill(&mut self.src, &mut self.out, from + len)?;
        let whole = self.out.len() >= from + len;
        if !whole {
            self.kind = Kind::Audio;
        }
        Ok(whole)
    }

    /// Hands on the `len` bytes that follow the header, less those `out` already holds.
    fn pass(&mut self, len: u64, held: usize) {
        self.pass = len.saturating_sub(held as u64);
    }

    fn flac_block(&mut self, from: usize) -> io::Result<()> {
        const PADDING: u8 = 1;
        const STREAMINFO: usize = 34;
        if !self.header(from, 4)? {
            return Ok(());
        }
        let len = be32(&[
            0,
            self.out[from + 1],
            self.out[from + 2],
            self.out[from + 3],
        ]);
        let last = self.out[from] & 0x80;
        // The first block is the only one a FLAC decoder needs.
        if from > 0 {
            if self.out[from] & 0x7f != 0
                || len as usize != STREAMINFO
                || !self.header(from + 4, STREAMINFO)?
            {
                return Err(refuse("FLAC header not valid"));
            }
            let info = &self.out[from + 4..];
            let block = usize::from(info[2]) << 8 | usize::from(info[3]);
            let channels = usize::from(info[12] >> 1 & 7) + 1;
            if block * channels > MAX_BLOCK {
                return Err(refuse(format!(
                    "FLAC blocks of {block} samples on {channels} channels"
                )));
            }
        } else {
            self.out[from] = last | PADDING;
        }
        let held = self.out.len() - from - 4;
        self.pass(u64::from(len), held);
        if last != 0 {
            self.kind = Kind::Audio;
        }
        Ok(())
    }

    fn chunk(&mut self, from: usize, big_endian: bool) -> io::Result<()> {
        if !self.header(from, 8)? {
            return Ok(());
        }
        let head = &mut self.out[from..];
        let size = [head[4], head[5], head[6], head[7]];
        let len = u64::from(if big_endian {
            u32::from_be_bytes(size)
        } else {
            u32::from_le_bytes(size)
        });
        match &head[..4] {
            b"data" | b"SSND" => {
                self.kind = Kind::Audio;
                return Ok(());
            }
            b"fmt " | b"fact" | b"COMM" | b"FVER" => {
                if len > MAX_CHUNK {
                    return Err(refuse(format!("audio description of {len} bytes")));
                }
            }
            _ => head[..4].copy_from_slice(b"JUNK"),
        }
        self.pass(len + (len & 1), 0);
        Ok(())
    }

    fn mp4_box(&mut self, from: usize, moov: bool, tables: u64) -> io::Result<()> {
        if !self.header(from, 8)? {
            return Ok(());
        }
        let mut head = 8;
        let mut len = u64::from(be32(&self.out[from..]));
        if len == 1 {
            head = 16;
            if !self.header(from, head)? {
                return Ok(());
            }
            len = u64::from(be32(&self.out[from + 8..])) << 32
                | u64::from(be32(&self.out[from + 12..]));
        }
        let name = &mut self.out[from + 4..from + 8];
        let mut seen = moov;
        let mut kept = 0;
        match &*name {
            b"mdat" if !moov => return Err(refuse("MP4 header after the audio")),
            b"moof" => return Err(refuse("MP4 in fragments")),
            b"mdat" => {
                self.kind = Kind::Audio;
                return Ok(());
            }
            // Their boxes follow and are looked at one by one.
            b"moov" => {
                seen = true;
                len = head as u64;
            }
            b"trak" | b"mdia" | b"minf" | b"stbl" => len = head as u64,
            b"ftyp" | b"mvhd" | b"tkhd" | b"edts" | b"mdhd" | b"hdlr" | b"smhd" | b"stsd"
            | b"stts" | b"ctts" | b"stss" | b"stsc" | b"stsz" | b"stco" | b"co64" => kept = len,
            // What the encoder added to the music is read from the tags further on.
            b"udta" => name.copy_from_slice(TAGS),
            _ => name.copy_from_slice(b"free"),
        }
        let sizes = &*name == b"stsz";
        let tables = tables.saturating_add(kept);
        if tables > MAX_TABLES {
            return Err(refuse("MP4 tables too large"));
        }
        let held = self.out.len() - from;
        if len < head as u64 {
            return Err(refuse("MP4 box not valid"));
        }
        self.kind = Kind::Mp4 { moov: seen, tables };
        if sizes {
            // Version and flags, the size when all samples have the same one, their count.
            if !self.header(from + head, 12)? {
                return Ok(());
            }
            let one = be32(&self.out[from + head + 4..]);
            check_packet(one)?;
            let left = len.saturating_sub(head as u64 + 12);
            self.kind = Kind::Sizes { left, tables };
        } else {
            self.pass(len, held);
        }
        Ok(())
    }

    fn sample_sizes(&mut self, left: u64, tables: u64) -> io::Result<()> {
        let n = usize::try_from(left).unwrap_or(CHUNK).min(CHUNK);
        if n == 0 {
            self.kind = Kind::Mp4 { moov: true, tables };
            return self.next(0);
        }
        self.kind = Kind::Sizes {
            left: left - n as u64,
            tables,
        };
        self.header(0, n)?;
        self.out
            .as_chunks::<4>()
            .0
            .iter()
            .try_for_each(|size| check_packet(be32(size)))
    }

    fn ogg_page(
        &mut self,
        from: usize,
        comment: Option<(u32, &'static [u8; 16])>,
        open: usize,
    ) -> io::Result<()> {
        if !self.header(from, PAGE_HEADER)? {
            return Ok(());
        }
        // Not a page: symphonia looks for the next one, without the bounds checked here.
        if !self.out[from..].starts_with(b"OggS") {
            return Err(refuse("Ogg page not where it should be"));
        }
        let segments = usize::from(self.out[from + 26]);
        if !self.header(from, PAGE_HEADER + segments)? {
            return Ok(());
        }
        let page = &self.out[from..];
        let serial = be32(&page[14..]);
        let first = page[5] & 2 != 0;
        let lacing = &page[PAGE_HEADER..];
        let body: usize = lacing.iter().map(|n| usize::from(*n)).sum();
        if let Some((stream, new)) = comment
            && stream == serial
            && !first
        {
            let ends = lacing.iter().position(|n| *n < 255);
            self.kind = Kind::Ogg {
                comment: ends.is_none().then_some((stream, new)),
                open: open_packet(0, &lacing[ends.map_or(segments, |i| i + 1)..])?,
            };
            return self.replace_comment(from, new, ends);
        }
        let open = open_packet(open, lacing)?;
        let start = from + PAGE_HEADER + segments;
        let mut comment = comment;
        if first && self.header(start, body.min(8))? {
            let magic = &self.out[start..];
            if magic.starts_with(VORBIS_ID) {
                comment = Some((serial, VORBIS_COMMENT));
            } else if magic.starts_with(OPUS_ID) {
                comment = Some((serial, OPUS_COMMENT));
            }
        }
        let held = self.out.len() - start;
        self.pass(body as u64, held);
        self.kind = Kind::Ogg { comment, open };
        Ok(())
    }

    /// Rewrites the page at `from`, whose first packet is a comment that ends on the segment
    /// `ends` or runs on past the page. A page that only held a part of it stays, empty: the
    /// sequence numbers show no gap.
    fn replace_comment(
        &mut self,
        from: usize,
        new: &[u8; 16],
        ends: Option<usize>,
    ) -> io::Result<()> {
        let lacing = self.out.split_off(from + PAGE_HEADER);
        let kept = ends.map_or(lacing.len(), |i| i + 1);
        let sum = |n: &[u8]| n.iter().map(|n| usize::from(*n)).sum::<usize>();
        skip(&mut self.src, &mut Vec::new(), sum(&lacing[..kept]) as u64)?;
        let page = &mut self.out;
        // It no longer goes on from the page before.
        page[from + 5] &= !1;
        page[from + 22..from + 26].fill(0);
        page[from + 26] = 0;
        if ends.is_some() {
            let rest = &lacing[kept..];
            // One segment replaces at least one, so the count still holds in a byte.
            page[from + 26] = u8::try_from(rest.len() + 1).unwrap_or(u8::MAX);
            page.push(16);
            page.extend_from_slice(rest);
            page.extend_from_slice(new);
            let len = page.len() + sum(rest);
            fill(&mut self.src, page, len)?;
        }
        let sum = crc(0, &self.out[from..]);
        self.out[from + 22..from + 26].copy_from_slice(&sum.to_le_bytes());
        Ok(())
    }
}

/// Bytes of the packet still open after the segments `lacing`, `open` of them before.
fn open_packet(mut open: usize, lacing: &[u8]) -> io::Result<usize> {
    for n in lacing {
        open += usize::from(*n);
        if open > MAX_PACKET {
            return Err(refuse("Ogg packet too large"));
        }
        if *n < 255 {
            open = 0;
        }
    }
    Ok(open)
}

fn check_packet(size: u32) -> io::Result<()> {
    if size as usize > MAX_PACKET {
        return Err(refuse(format!("MP4 sample of {size} bytes")));
    }
    Ok(())
}

/// Reads until `buf` holds `len` bytes or the file ends.
pub(crate) fn fill(src: &mut impl Read, buf: &mut Vec<u8>, len: usize) -> io::Result<()> {
    let missing = len.saturating_sub(buf.len());
    src.take(missing as u64).read_to_end(buf).map(|_| ())
}

/// Drops the next `len` bytes, the first of which are in `head`.
fn skip(src: &mut impl Read, head: &mut Vec<u8>, len: u64) -> io::Result<()> {
    let held = usize::try_from(len).unwrap_or(usize::MAX).min(head.len());
    head.drain(..held);
    io::copy(&mut src.take(len - held as u64), &mut io::sink()).map(|_| ())
}

impl<R: Read> Read for Headers<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.at < self.out.len() {
                let n = buf.len().min(self.out.len() - self.at);
                buf[..n].copy_from_slice(&self.out[self.at..self.at + n]);
                self.at += n;
                return Ok(n);
            }
            if self.pass > 0 {
                let most = usize::try_from(self.pass).unwrap_or(usize::MAX);
                let n = buf.len().min(most);
                let n = self.src.read(&mut buf[..n])?;
                self.pass -= n as u64;
                return Ok(n);
            }
            if matches!(self.kind, Kind::Audio) {
                return self.src.read(buf);
            }
            self.out.clear();
            self.at = 0;
            self.next(0)?;
        }
    }
}
