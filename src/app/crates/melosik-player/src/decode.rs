use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read};
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use melosik_core::{PcmParams, StreamFormat};
use melosik_hal::OutputFormat;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_AAC, CODEC_ID_ALAC, CODEC_ID_FLAC, CODEC_ID_MP1, CODEC_ID_MP2, CODEC_ID_MP3,
    CODEC_ID_OPUS,
};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::well_known::FORMAT_ID_ADTS;
use symphonia::core::formats::{FormatOptions, FormatReader, Track, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::packet::Packet;
use symphonia::core::units::TimeBase;

use crate::aac::{self, CORE_FRAME};
use crate::adts::Frames;
use crate::contained::{Contained, contain};
use crate::flac::{self, Scan};
use crate::mp4;
use crate::ogg::Pages;
use crate::source::StreamConsumer;

const RAW_CHUNK_FRAMES: usize = 4096;
const MAX_CHANNELS: u16 = 8;
/// Largest read symphonia makes from the ring at once.
const READ_CAP: usize = 2048;
/// Packet size assumed for a codec whose parameters do not bound it.
const UNKNOWN_PACKET: usize = 64 * 1024;
/// Units of an AAC track read by the opening, to find what its header does not tell. The data
/// looked for is in every unit: more than one is for a stream joined on a damaged one.
const LOOK_UNITS: usize = 4;
/// Reads for these units, at most: some give a packet of another track or a false syncword.
const LOOK_READS: usize = 32;

/// A stream consumer that the engine and the decoder both hold: the engine rewinds it when
/// the stream could not be recognised yet, symphonia reads it through its own buffer.
#[derive(Clone)]
pub(crate) struct Shared(Arc<Mutex<StreamConsumer>>);

impl Shared {
    pub fn new(src: StreamConsumer) -> Self {
        Self(Arc::new(Mutex::new(src)))
    }

    fn with<T>(&self, f: impl FnOnce(&mut StreamConsumer) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Bytes a new attempt to recognise the stream reads again.
    pub fn kept(&self) -> usize {
        self.with(|s| s.kept())
    }
}

impl Read for Shared {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.with(|s| s.read(buf))
    }
}

// symphonia refills its own buffer up to 32 KiB at a time. Bytes it holds are out of the ring
// the engine paces decoding on, so a low-bitrate stream would sit there for seconds.
struct Capped(Shared, Option<Arc<Mutex<Walk>>>);

/// Follows the packets handed to symphonia, where their size in the stream can be read.
pub(crate) enum Walk {
    Pages(Box<Pages>),
    Frames(Frames),
}

impl Walk {
    fn feed(&mut self, data: &[u8]) {
        match self {
            Self::Pages(p) => p.feed(data),
            Self::Frames(f) => f.feed(data),
        }
    }

    fn needed(&self, ahead: [&[u8]; 3]) -> Option<usize> {
        match self {
            Self::Pages(p) => p.needed(ahead),
            Self::Frames(f) => f.needed(ahead),
        }
    }

    fn room(&self) -> Option<usize> {
        match self {
            Self::Pages(p) => Some(p.room()),
            Self::Frames(f) => f.room(),
        }
    }

    fn took(&mut self) {
        if let Self::Pages(p) = self {
            p.took();
        }
    }

    fn limit(&mut self, bytes: usize) {
        if let Self::Pages(p) = self {
            p.limit(bytes);
        }
    }
}

impl Read for Capped {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let room = self.1.as_ref().and_then(|w| lock(w).room());
        let n = buf.len().min(READ_CAP).min(room.unwrap_or(READ_CAP));
        let n = self.0.read(&mut buf[..n])?;
        if let Some(walk) = &self.1 {
            lock(walk).feed(&buf[..n]);
        }
        Ok(n)
    }
}

fn lock(walk: &Mutex<Walk>) -> std::sync::MutexGuard<'_, Walk> {
    walk.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Bytes the stream lacks, read before it.
struct Prefixed {
    head: Vec<u8>,
    at: usize,
    rest: Capped,
}

impl Read for Prefixed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = &self.head[self.at..];
        if left.is_empty() {
            return self.rest.read(buf);
        }
        let n = left.len().min(buf.len());
        buf[..n].copy_from_slice(&left[..n]);
        self.at += n;
        Ok(n)
    }
}

/// The header of a FLAC stream that LMS sent from a frame after a seek, empty when the stream
/// has its own or is no bare FLAC. libFLAC, under squeezelite, reads such a stream the same way.
fn flac_head(src: &Shared) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut chunk = [0; READ_CAP];
    let mut from = 0;
    loop {
        let n = src.clone().read(&mut chunk).map_err(|e| e.to_string())?;
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() < 4 && n > 0 {
            continue;
        }
        if [&b"fLaC"[..], b"ID3", b"OggS"]
            .iter()
            .any(|m| buf.starts_with(m))
        {
            src.with(StreamConsumer::rewind);
            return Ok(Vec::new());
        }
        match flac::find(&buf, from)? {
            Scan::At(_, frame) => {
                // symphonia skips what precedes the frame on its own.
                src.with(StreamConsumer::rewind);
                return Ok(flac::stream_info(&frame));
            }
            Scan::More(next) => from = next,
        }
        if n == 0 {
            return Err("no FLAC frame header in the stream".into());
        }
        if buf.len() >= flac::SCAN {
            return Err(format!(
                "no FLAC frame header in the first {} KiB",
                flac::SCAN / 1024
            ));
        }
    }
}

pub(crate) enum Progress {
    /// Possibly none, when a corrupt packet was skipped.
    Samples,
    /// The ring is empty and the stream still open.
    Wait,
    End,
}

/// A decoder and its container reader. A panic in them ends the track as a decode error.
pub(crate) struct Decoder {
    format: OutputFormat,
    frames: Option<u64>,
    pub(crate) chain: Contained<Chain>,
}

pub(crate) enum Chain {
    Sym {
        src: Shared,
        reader: Box<dyn FormatReader>,
        dec: Box<dyn AudioDecoder>,
        track: u32,
        format: OutputFormat,
        bound: usize,
        /// Set for Ogg and AAC, whose packets are bounded by their pages or ADTS frames.
        walk: Option<Arc<Mutex<Walk>>>,
        /// The ADTS reader fails on a false syncword and scans on at the next call.
        adts: bool,
        skipped: u64,
        frames: Option<u64>,
        /// Frames still to drop at the start of an Opus chain; `None` for a decoder that trims
        /// its own output.
        pre_skip: Option<u64>,
        /// Samples of an MP4 track still to read. Their times do not tell the last one: a file
        /// may give it a length of zero.
        left: Option<u64>,
        /// What an AAC track of an MP4 holds besides its priming and padding, when it tells.
        music: Option<Range<u64>>,
        /// Packets read by the opening, still to decode.
        ahead: VecDeque<Packet>,
        /// Frames of the output in one unit of the times of the packets.
        scale: u64,
    },
    Raw {
        src: Shared,
        bytes: usize,
        big_endian: bool,
        format: OutputFormat,
        carry: Vec<u8>,
        buf: Vec<u8>,
    },
}

impl Decoder {
    /// `Ok(None)`: the ring ran dry before the stream was recognised. Every byte read is kept,
    /// so the next call starts over from the first one.
    pub fn open(format: StreamFormat, src: &Shared) -> Result<Option<Self>, String> {
        Self::open_with(format, src, |src| Chain::probe(format, src))
    }

    pub(crate) fn open_with(
        format: StreamFormat,
        src: &Shared,
        probe: impl FnOnce(&Shared) -> Result<Chain, String>,
    ) -> Result<Option<Self>, String> {
        let limit = src.with(|s| {
            s.rewind();
            s.keep(true);
            s.view().capacity()
        });
        // Contained at once: a decoder given up below is dropped too, and may panic there.
        let opened = contain(&format!("{} decoder", family(format)), || {
            probe(src).map(|chain| Self {
                format: chain.format(),
                frames: chain.frames(),
                chain: Contained::new(format!("{} decoder", chain.codec()), chain),
            })
        });
        // Final even on a dry ring: opened again at each step, it would panic at each step.
        let opened = opened?;
        let whole = src.with(|s| {
            if !s.take_blocked() {
                s.keep(false);
                return Ok(true);
            }
            if s.kept() >= limit {
                return Err("stream header larger than the stream buffer");
            }
            s.rewind();
            Ok(false)
        })?;
        if whole { opened.map(Some) } else { Ok(None) }
    }

    pub fn format(&self) -> OutputFormat {
        self.format
    }

    /// Frames the header announces, when it does.
    pub fn frames(&self) -> Option<u64> {
        self.frames
    }

    /// Stream bytes that always hold the next packet whole.
    pub fn packet_bound(&mut self) -> Result<usize, String> {
        self.chain.run(|chain| Ok(chain.packet_bound()))
    }

    /// Replaces `out` with the next decoded samples.
    pub fn decode(&mut self, out: &mut Vec<i32>) -> Result<Progress, String> {
        out.clear();
        self.chain.run(|chain| chain.decode(out))
    }
}

fn family(format: StreamFormat) -> &'static str {
    match format {
        StreamFormat::Flac => "flac",
        StreamFormat::Mp3 => "mp3",
        StreamFormat::Aac => "aac",
        StreamFormat::Alac => "alac",
        StreamFormat::Vorbis => "vorbis",
        StreamFormat::Opus => "opus",
        StreamFormat::Pcm(_) => "pcm",
    }
}

impl Chain {
    pub(crate) fn probe(format: StreamFormat, src: &Shared) -> Result<Self, String> {
        if let StreamFormat::Pcm(p) = format {
            let mut head = [0; 4];
            let mut got = 0;
            while got < head.len() {
                match src
                    .clone()
                    .read(&mut head[got..])
                    .map_err(|e| e.to_string())?
                {
                    0 => break,
                    n => got += n,
                }
            }
            if !matches!(&head[..got], b"RIFF" | b"FORM") {
                src.with(StreamConsumer::rewind);
                return Self::raw(p, src.clone());
            }
        }
        src.with(StreamConsumer::rewind);
        let head = if format == StreamFormat::Flac {
            flac_head(src)?
        } else {
            Vec::new()
        };
        // An AAC stream in MP4 is no ADTS: its walk gets lost and the bound holds.
        let walk = match format {
            StreamFormat::Vorbis | StreamFormat::Opus => Some(Walk::Pages(Box::default())),
            StreamFormat::Aac => Some(Walk::Frames(Frames::default())),
            _ => None,
        }
        .map(|w| Arc::new(Mutex::new(w)));
        src.with(StreamConsumer::settle);
        let (source, found) = mp4::Header::new(Prefixed {
            head,
            at: 0,
            rest: Capped(src.clone(), walk.clone()),
        });
        let mss = MediaSourceStream::new(
            Box::new(ReadOnlySource::new(source)),
            MediaSourceStreamOptions::default(),
        );
        // Every container is told by its first bytes: an extension hint changes nothing.
        let mut reader = symphonia::default::get_probe()
            .probe(
                &Hint::new(),
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| e.to_string())?;
        let (track, params, mut format) = audio_track(reader.as_ref())?;
        let mut bound = packet_bound(params, usize::from(format.channels), format.rate);
        // The MP4 reader also reads the samples of the other tracks, whatever their size; the
        // whole file is on the server, so a large bound costs no delay.
        if reader.format_info().short_name == "isomp4" {
            bound = bound.max(UNKNOWN_PACKET);
        }
        if let Some(walk) = &walk {
            lock(walk).limit(bound);
        }
        let id = track.id;
        let pre_skip = pre_skip(track, params);
        let (times, length) = (track.time_base, track.num_frames);
        let mut params = params.clone();
        let adts = reader.format_info().format == FORMAT_ID_ADTS;
        let told = mp4::taken(&found).filter(|t| t.id == id);
        let left = told.map(|t| t.samples);
        let mut ahead = VecDeque::new();
        let (mut frame, mut scale) = (CORE_FRAME, 1);
        if let Some(mut config) = aac::header(&params) {
            if aac::untold(&config) {
                ahead = first_units(reader.as_mut(), id, left, adts)?;
                config = aac::look(config, &ahead);
            }
            if let Some(he) = aac::he(&config) {
                aac::describe(&mut params, &he);
                format = checked(he.output_sample_rate(), aac::CHANNELS)?;
                frame = he.frame_length() as u64;
                if times == TimeBase::try_from_recip(he.sample_rate()) {
                    scale = frame / CORE_FRAME;
                }
            }
        }
        let music = told
            .filter(|_| params.codec == CODEC_ID_AAC)
            .and_then(|t| t.music(frame, scale));
        let length = length.map(|n| n.saturating_mul(scale));
        let frames = music.as_ref().map(|m| m.end - m.start).or(length);
        let dec = new_decoder(&params)?;
        // Tells a stream sent as is from one transcoded by the server.
        tracing::info!(
            container = reader.format_info().short_name,
            codec = dec.codec_info().short_name,
            rate = format.rate,
            channels = format.channels,
            "decoding"
        );
        Ok(Self::Sym {
            src: src.clone(),
            reader,
            dec,
            track: id,
            format,
            bound,
            walk,
            adts,
            skipped: 0,
            frames,
            pre_skip,
            left,
            music,
            ahead,
            scale,
        })
    }

    // Codes as squeezelite pcm.c reads them: size '0'..'3' is 1..4 bytes, rate indexes its
    // table, endianness '0' is big.
    fn raw(p: PcmParams, src: Shared) -> Result<Self, String> {
        let bits = p.bits.unwrap_or(16);
        if !matches!(bits, 16 | 24 | 32) {
            return Err(format!("{bits}-bit PCM not supported"));
        }
        let format = checked(
            p.rate.unwrap_or(44_100),
            usize::from(p.channels.unwrap_or(2)),
        )?;
        Ok(Self::Raw {
            src,
            bytes: usize::from(bits / 8),
            big_endian: p.big_endian,
            format,
            carry: Vec::new(),
            buf: Vec::new(),
        })
    }

    fn codec(&self) -> &'static str {
        match self {
            Self::Sym { dec, .. } => dec.codec_info().short_name,
            Self::Raw { .. } => "raw pcm",
        }
    }

    fn format(&self) -> OutputFormat {
        match self {
            Self::Sym { format, .. } | Self::Raw { format, .. } => *format,
        }
    }

    fn frames(&self) -> Option<u64> {
        match self {
            Self::Sym { frames, .. } => *frames,
            Self::Raw { .. } => None,
        }
    }

    fn packet_bound(&self) -> usize {
        #[cfg(test)]
        crate::tests::faulty::trip_bound(self.format().rate);
        match self {
            Self::Sym { ahead, .. } if !ahead.is_empty() => 0,
            Self::Sym {
                src,
                bound,
                walk: Some(walk),
                ..
            } => src
                .with(|s| {
                    s.peek(|ahead| {
                        lock(walk)
                            .needed(ahead)
                            .map(|n| n.saturating_sub(ahead[0].len()))
                    })
                })
                .unwrap_or(*bound),
            Self::Sym { bound, .. } => *bound,
            Self::Raw { bytes, format, .. } => bytes * usize::from(format.channels),
        }
    }

    fn decode(&mut self, out: &mut Vec<i32>) -> Result<Progress, String> {
        match self {
            Self::Sym {
                src,
                reader,
                dec,
                track,
                format,
                skipped,
                walk,
                adts,
                pre_skip,
                left,
                music,
                ahead,
                scale,
                ..
            } => loop {
                if *left == Some(0) {
                    return drain(src);
                }
                let next = match ahead.pop_front() {
                    Some(packet) => Ok(Some(packet)),
                    None => reader.next_packet(),
                };
                // The engine waits for a packet bound of bytes before decoding; a reader that
                // still runs dry is left mid-packet and cannot resume.
                if src.with(StreamConsumer::take_blocked) {
                    return Err("stream ran dry inside a packet".into());
                }
                let packet = match next {
                    Ok(Some(p)) => p,
                    Ok(None) => return Ok(Progress::End),
                    Err(SymError::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => {
                        return Ok(Progress::End);
                    }
                    // An Ogg radio starts a new chain, with its own headers, at each title.
                    Err(SymError::ResetRequired) => {
                        (*dec, *track, *pre_skip) = restart(reader.as_ref(), *format)?;
                        continue;
                    }
                    // The ADTS reader takes a false syncword for a frame header and fails on
                    // it, past the bytes it read: the next call scans on from there.
                    Err(SymError::DecodeError(e) | SymError::Unsupported(e)) if *adts => {
                        return Ok(skip(skipped, e));
                    }
                    Err(e) => return Err(e.to_string()),
                };
                if packet.track_id != *track {
                    continue;
                }
                if let Some(walk) = walk {
                    lock(walk).took();
                }
                let at = u64::try_from(packet.pts.get()).unwrap_or(0);
                let at = at.saturating_mul(*scale);
                *left = left.map(|n| n.saturating_sub(1));
                // One corrupt packet costs its few milliseconds, not the track. An Opus
                // track ends on it, as squeezelite does.
                let fatal = dec.codec_params().codec == CODEC_ID_OPUS;
                match dec.decode(&packet) {
                    Ok(buf) => {
                        buf.copy_to_vec_interleaved(out);
                        if let Some(music) = music {
                            clip(out, usize::from(format.channels), at, music);
                        }
                        if let Some(left) = pre_skip {
                            trim(
                                out,
                                usize::from(format.channels),
                                left,
                                packet.trim_end.get(),
                            );
                        }
                        return Ok(Progress::Samples);
                    }
                    Err(SymError::DecodeError(e)) if !fatal => {
                        return Ok(skip(skipped, e));
                    }
                    Err(e) => return Err(e.to_string()),
                }
            },
            Self::Raw {
                src,
                bytes,
                big_endian,
                format,
                carry,
                buf,
            } => {
                let frame = *bytes * usize::from(format.channels);
                buf.resize(RAW_CHUNK_FRAMES * frame, 0);
                let n = match src.with(|s| s.read(buf)) {
                    Ok(0) => return Ok(Progress::End),
                    Ok(n) => n,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(Progress::Wait),
                    Err(e) => return Err(e.to_string()),
                };
                carry.extend_from_slice(&buf[..n]);
                let whole = carry.len() / frame * frame;
                out.extend(carry[..whole].chunks_exact(*bytes).map(|s| {
                    let mut v = [0u8; 4];
                    for (i, b) in s.iter().enumerate() {
                        let byte = if *big_endian { s[s.len() - 1 - i] } else { *b };
                        v[4 - *bytes + i] = byte;
                    }
                    i32::from_le_bytes(v)
                }));
                carry.drain(..whole);
                Ok(Progress::Samples)
            }
        }
    }
}

// symphonia looks for the end of the audio, which is not where the header says after a seek.
fn drain(src: &mut Shared) -> Result<Progress, String> {
    let mut rest = [0; READ_CAP];
    loop {
        match src.read(&mut rest) {
            Ok(0) => return Ok(Progress::End),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(Progress::Wait),
            Err(e) => return Err(e.to_string()),
        }
    }
}

// No samples, but the next packet must wait for its bound like any other: a burst of corrupt
// ones would otherwise run the ring dry.
fn skip(skipped: &mut u64, e: &str) -> Progress {
    *skipped += 1;
    if *skipped % 100 == 1 {
        tracing::warn!("skipped packet ({skipped} so far): {e}");
    }
    Progress::Samples
}

// symphonia's Opus decoder ignores both the stream's pre-skip and the end trim the Ogg reader
// sets on the last packet from its granule position.
fn pre_skip(track: &Track, params: &AudioCodecParameters) -> Option<u64> {
    (params.codec == CODEC_ID_OPUS).then(|| u64::from(track.delay.unwrap_or(0)))
}

fn trim(out: &mut Vec<i32>, channels: usize, pre_skip: &mut u64, end: u64) {
    let frames = out.len() / channels.max(1);
    let kept = frames.saturating_sub(usize::try_from(end).unwrap_or(usize::MAX));
    out.truncate(kept * channels);
    let front = usize::try_from(*pre_skip).unwrap_or(usize::MAX).min(kept);
    out.drain(..front * channels);
    *pre_skip -= front as u64;
}

/// Leaves of `out`, decoded from the time `at`, what is inside `music`.
fn clip(out: &mut Vec<i32>, channels: usize, at: u64, music: &Range<u64>) {
    let frames = out.len() / channels.max(1);
    let within = |t: u64| usize::try_from(t.saturating_sub(at)).map_or(frames, |n| n.min(frames));
    out.truncate(within(music.end) * channels);
    out.drain(..within(music.start).min(within(music.end)) * channels);
}

// Sizes are the worst case the codec allows, plus room for the next frame header that some
// readers look at before returning a packet.
pub(crate) fn packet_bound(p: &AudioCodecParameters, channels: usize, rate: u32) -> usize {
    const SLACK: usize = 1024;
    let rate = usize::try_from(rate).unwrap_or(usize::MAX).max(1);
    let max_frames = p
        .max_frames_per_packet
        .and_then(|n| usize::try_from(n).ok());
    let bytes = if p.codec == CODEC_ID_MP1 || p.codec == CODEC_ID_MP2 || p.codec == CODEC_ID_MP3 {
        // Layer II at its top bitrate has the largest frame: 384 kbps for MPEG-1 (32 kHz and
        // up), 160 kbps for MPEG-2 and 2.5.
        let top = if rate >= 32_000 { 384_000 } else { 160_000 };
        144 * top / rate + 1
    } else if p.codec == CODEC_ID_FLAC {
        // STREAMINFO: maximum frame size in bytes 7..10, 0 when the encoder did not know it.
        let max = p
            .extra_data
            .as_deref()
            .and_then(|d| d.get(7..10))
            .map_or(0, |b| {
                usize::from(b[0]) << 16 | usize::from(b[1]) << 8 | usize::from(b[2])
            });
        if max > 0 {
            max
        } else {
            max_frames.map_or(UNKNOWN_PACKET, |n| n * channels * 4)
        }
    } else if p.codec == CODEC_ID_AAC {
        // 6144 bits per channel in a raw data block, plus an ADTS header with its CRC.
        768 * channels + 9
    } else if p.codec == CODEC_ID_OPUS {
        // RFC 6716, 3.2.5: at most 48 frames of 1275 bytes, a TOC byte, a frame count byte and
        // up to two length bytes per frame; one more length for each self-delimited stream of a
        // multistream packet, of which there are never more than channels (RFC 7845, 5.1.1).
        // Padding is unbounded: the page walk holds for it.
        channels * (48 * 1275 + 2 + 47 * 2 + 2)
    } else if p.codec == CODEC_ID_ALAC {
        p.extra_data
            .as_deref()
            .and_then(alac_frame)
            .unwrap_or(UNKNOWN_PACKET)
    } else if let Some(n) = max_frames {
        let sample = if p.bits_per_sample.is_some_and(|b| b > 32) {
            8
        } else {
            4
        };
        n * channels * sample
    } else {
        UNKNOWN_PACKET
    };
    bytes.saturating_add(SLACK)
}

// The magic cookie as symphonia reads it: optional 'frma' and 'alac' atom headers, then the
// frame length, bit depth, channels and the largest frame the encoder wrote.
fn alac_frame(cookie: &[u8]) -> Option<usize> {
    let mut c = cookie;
    for atom in [b"frma", b"alac"] {
        if c.get(4..8) == Some(atom) {
            c = c.get(12..)?;
        }
    }
    let be = |at: usize| {
        c.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let frame = usize::try_from(be(0)?).ok()?;
    let depth = usize::from(*c.get(5)?).div_ceil(8);
    let channels = usize::from(*c.get(9)?);
    let largest = usize::try_from(be(12)?).ok()?;
    // An escaped frame stores its samples verbatim, the worst case when the cookie has no size.
    let verbatim = frame
        .checked_mul(channels)?
        .checked_mul(depth)?
        .checked_add(64)?;
    Some(verbatim.max(largest))
}

// A ring found dry here is an error too: the opening starts over once it has filled up.
fn first_units(
    reader: &mut dyn FormatReader,
    track: u32,
    left: Option<u64>,
    adts: bool,
) -> Result<VecDeque<Packet>, String> {
    let most = left
        .and_then(|n| usize::try_from(n).ok())
        .map_or(LOOK_UNITS, |n| n.min(LOOK_UNITS));
    let mut units = VecDeque::with_capacity(most);
    for _ in 0..LOOK_READS {
        if units.len() == most {
            break;
        }
        match reader.next_packet() {
            Ok(Some(p)) if p.track_id == track => units.push_back(p),
            Ok(Some(_)) => {}
            Ok(None) => break,
            Err(SymError::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(SymError::DecodeError(_) | SymError::Unsupported(_)) if adts => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(units)
}

// Checked before any buffer is sized from them: LMS sends whatever its scanner found.
fn audio_track(
    reader: &dyn FormatReader,
) -> Result<(&Track, &AudioCodecParameters, OutputFormat), String> {
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or("no audio track")?;
    let Some(CodecParameters::Audio(params)) = &track.codec_params else {
        return Err("no audio track".into());
    };
    // The table of an MP4 file has no room for 96 kHz, and may hold any rate for AAC.
    let told = aac::header(params).map(|c| c.sample_rate());
    let (Some(rate), Some(ch)) = (told.or(params.sample_rate), params.channels.as_ref()) else {
        return Err("sample rate or channels unknown".into());
    };
    Ok((track, params, checked(rate, ch.count())?))
}

pub(crate) static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<aac::HeAac>(Tier::Preferred);
    #[cfg(feature = "opus")]
    codecs.register_audio_decoder::<symphonia_opus::OpusDecoder>();
    #[cfg(test)]
    codecs.register_audio_decoder::<crate::tests::faulty::Faulty>();
    codecs
});

fn new_decoder(params: &AudioCodecParameters) -> Result<Box<dyn AudioDecoder>, String> {
    CODECS
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| e.to_string())
}

/// A new chain's decoder, its track and its pre-skip.
type Next = (Box<dyn AudioDecoder>, u32, Option<u64>);

// The output is opened for the first chain: a chain in another format ends the track.
fn restart(reader: &dyn FormatReader, format: OutputFormat) -> Result<Next, String> {
    let (track, params, next) = audio_track(reader)?;
    if next != format {
        return Err(format!(
            "stream changed to {} Hz, {} channels",
            next.rate, next.channels
        ));
    }
    Ok((new_decoder(params)?, track.id, pre_skip(track, params)))
}

fn checked(rate: u32, channels: usize) -> Result<OutputFormat, String> {
    match u16::try_from(channels) {
        Ok(channels @ 1..=MAX_CHANNELS) if rate > 0 => Ok(OutputFormat { rate, channels }),
        _ => Err(format!("{channels} channels at {rate} Hz not supported")),
    }
}
