//! The header of an MP4 stream, read on its way to symphonia.
//!
//! After a seek LMS sends a rebuilt header: the tables start at the asked sample, but the
//! empty boxes of the file are lost while the chunk offsets and the sizes of their parents
//! still count them. They are given back here, just before the audio.

use std::io::{self, Read};
use std::sync::{Arc, Mutex, PoisonError};

use crate::headers::{be32, fill};

/// Bytes of a box looked at, at most. Those read here are far shorter.
const LOOK: usize = 512;
/// Bytes of a table read at once, a multiple of its entries.
const CHUNK: usize = 2048;
/// Boxes one in the other. An audio file needs seven.
const MAX_DEPTH: usize = 16;
const EMPTY: &[u8; 8] = b"\0\0\0\x08free";
/// Empty boxes given back, at most: a longer gap has another cause.
const MAX_LOST: u64 = 16;

/// What the header says of the audio track, for the decoder.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Track {
    pub id: u32,
    /// Its length in the file, from the media header.
    whole: u64,
    /// Its length in this stream, from the table of the times.
    pub length: u64,
    /// Length of the first sample.
    delta: u64,
}

impl Track {
    /// What a seek took off the start. LMS cuts the tables and leaves the media header, while
    /// both agree in a file as it was written.
    pub fn cut(&self) -> u64 {
        let cut = self.whole.saturating_sub(self.length);
        if cut < self.delta.max(1) { 0 } else { cut }
    }
}

/// Where the reader leaves the track once the header is read.
pub(crate) type Found = Arc<Mutex<Option<Track>>>;

pub(crate) fn taken(found: &Found) -> Option<Track> {
    found.lock().unwrap_or_else(PoisonError::into_inner).take()
}

#[derive(Default)]
struct Current {
    track: Track,
    sound: bool,
}

enum State {
    Boxes,
    /// Bytes left of the table of the times.
    Times(u64),
    /// Nothing left to look at: the audio, or a stream that is no such file.
    Through,
}

pub(crate) struct Header<R> {
    src: R,
    state: State,
    out: Vec<u8>,
    at: usize,
    /// Bytes to hand on as they are before the next box.
    pass: u64,
    /// Bytes read or to be handed on so far.
    pos: u64,
    /// Ends of the boxes being read.
    open: Vec<u64>,
    current: Current,
    /// First track of sound, the one symphonia plays.
    sound: Option<Track>,
    /// Lowest first chunk of all the tracks.
    first: Option<u64>,
    found: Found,
}

impl<R: Read> Header<R> {
    pub fn new(src: R) -> (Self, Found) {
        let found = Found::default();
        let header = Self {
            src,
            state: State::Boxes,
            out: Vec::new(),
            at: 0,
            pass: 0,
            pos: 0,
            open: Vec::new(),
            current: Current::default(),
            sound: None,
            first: None,
            found: found.clone(),
        };
        (header, found)
    }

    /// Completes `out` to `len` bytes; `false` at the end of the stream.
    fn take(&mut self, len: usize) -> io::Result<bool> {
        let held = self.out.len();
        fill(&mut self.src, &mut self.out, len)?;
        self.pos += (self.out.len() - held) as u64;
        Ok(self.out.len() >= len)
    }

    fn next(&mut self) -> io::Result<()> {
        // Set back below by what goes on: whatever ends early leaves the stream as it is.
        match std::mem::replace(&mut self.state, State::Through) {
            State::Boxes => self.next_box(),
            State::Times(left) => self.times(left),
            State::Through => Ok(()),
        }
    }

    fn next_box(&mut self) -> io::Result<()> {
        let start = self.pos;
        while self.open.last().is_some_and(|end| *end <= start) {
            self.open.pop();
        }
        if !self.take(8)? {
            return Ok(());
        }
        let mut head = 8;
        let mut len = u64::from(be32(&self.out));
        if len == 1 {
            head = 16;
            if !self.take(head)? {
                return Ok(());
            }
            len = u64::from(be32(&self.out[8..])) << 32 | u64::from(be32(&self.out[12..]));
        }
        let name = [self.out[4], self.out[5], self.out[6], self.out[7]];
        if start == 0 && name != *b"ftyp" {
            return Ok(());
        }
        if name == *b"mdat" {
            self.audio(start);
            return Ok(());
        }
        let (Some(rest), Some(end)) = (len.checked_sub(head as u64), start.checked_add(len)) else {
            return Ok(());
        };
        match &name {
            b"moof" | b"mvex" => return Ok(()),
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"udta" | b"ilst" => {
                if name == *b"trak" {
                    self.end_track();
                }
                return self.descend(end);
            }
            b"meta" if rest >= 4 => {
                if !self.take(head + 4)? {
                    return Ok(());
                }
                // QuickTime writes it without a version: the size of its first box is there.
                if be32(&self.out[head..]) == 0 {
                    return self.descend(end);
                }
            }
            b"stts" if rest >= 8 => {
                if self.take(head + 8)? {
                    self.current.track.length = 0;
                    self.state = State::Times(rest - 8);
                }
                return Ok(());
            }
            b"tkhd" | b"mdhd" | b"hdlr" | b"stco" | b"co64" => {
                let look = usize::try_from(rest).unwrap_or(LOOK).min(LOOK);
                if !self.take(head + look)? {
                    return Ok(());
                }
                self.look(name, head);
            }
            _ => {}
        }
        self.pass(end);
        self.state = State::Boxes;
        Ok(())
    }

    fn pass(&mut self, end: u64) {
        self.pass = end.saturating_sub(self.pos);
        self.pos += self.pass;
    }

    fn descend(&mut self, end: u64) -> io::Result<()> {
        if self.open.len() < MAX_DEPTH {
            self.open.push(end);
            self.state = State::Boxes;
        }
        Ok(())
    }

    /// Reads a short box, whose body is in `out` past `head`. A field it lacks reads as zero.
    fn look(&mut self, name: [u8; 4], head: usize) {
        let body = &self.out[head..];
        let word = |at: usize| u64::from(be32(body.get(at..).unwrap_or_default()));
        let long = |at: usize| word(at) << 32 | word(at + 4);
        // The two dates before the fields read here are on 64 bits from version 1.
        let wide = body.first() == Some(&1);
        let Current { track, sound } = &mut self.current;
        match &name {
            b"tkhd" => track.id = be32(body.get(if wide { 20 } else { 12 }..).unwrap_or_default()),
            b"mdhd" => {
                let (length, unknown) = if wide {
                    (long(24), u64::MAX)
                } else {
                    (word(16), u64::from(u32::MAX))
                };
                track.whole = if length == unknown { 0 } else { length };
            }
            b"hdlr" => *sound |= body.get(8..12) == Some(b"soun"),
            _ if word(4) > 0 => {
                let first = if name == *b"co64" { long(8) } else { word(8) };
                self.first = Some(self.first.map_or(first, |f| f.min(first)));
            }
            _ => {}
        }
    }

    fn times(&mut self, left: u64) -> io::Result<()> {
        let n = usize::try_from(left).unwrap_or(CHUNK).min(CHUNK);
        if !self.take(n)? {
            return Ok(());
        }
        let track = &mut self.current.track;
        for entry in self.out.as_chunks::<8>().0 {
            let delta = u64::from(be32(&entry[4..]));
            if track.length == 0 {
                track.delta = delta;
            }
            let run = u64::from(be32(entry)).saturating_mul(delta);
            track.length = track.length.saturating_add(run);
        }
        self.state = match left - n as u64 {
            0 => State::Boxes,
            left => State::Times(left),
        };
        Ok(())
    }

    fn end_track(&mut self) {
        let Current { track, sound } = std::mem::take(&mut self.current);
        if sound && self.sound.is_none() {
            self.sound = Some(track);
        }
    }

    /// The audio starts with the box at `start`, whose header is in `out`.
    fn audio(&mut self, start: u64) {
        self.end_track();
        let Some(track) = self.sound else {
            return;
        };
        let gap = self.first.map_or(0, |first| first.saturating_sub(self.pos));
        let fills = |end: &u64| {
            end.checked_sub(start)
                .is_some_and(|short| short.is_multiple_of(8) && short <= gap)
        };
        if track.cut() > 0
            && gap.is_multiple_of(8)
            && gap / 8 <= MAX_LOST
            && self.open.iter().all(fills)
        {
            let head = std::mem::take(&mut self.out);
            for _ in 0..gap / 8 {
                self.out.extend_from_slice(EMPTY);
            }
            self.out.extend(head);
        }
        *self.found.lock().unwrap_or_else(PoisonError::into_inner) = Some(track);
    }
}

impl<R: Read> Read for Header<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.at < self.out.len() {
                let n = (&self.out[self.at..]).read(buf)?;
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
            if matches!(self.state, State::Through) || buf.is_empty() {
                return self.src.read(buf);
            }
            self.out.clear();
            self.at = 0;
            self.next()?;
        }
    }
}
