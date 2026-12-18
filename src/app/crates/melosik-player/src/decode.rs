use std::io::{self, ErrorKind, Read};
use std::sync::{Arc, Mutex, PoisonError};

use melosik_core::{PcmParams, StreamFormat};
use melosik_hal::OutputFormat;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_FLAC, CODEC_ID_MP1, CODEC_ID_MP2, CODEC_ID_MP3,
};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;

use crate::source::StreamConsumer;

const RAW_CHUNK_FRAMES: usize = 4096;
const MAX_CHANNELS: u16 = 8;
/// Largest read symphonia makes from the ring at once.
const READ_CAP: usize = 2048;
/// Packet size assumed for a codec whose parameters do not bound it.
const UNKNOWN_PACKET: usize = 64 * 1024;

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
struct Capped(Shared);

impl Read for Capped {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(READ_CAP);
        self.0.read(&mut buf[..n])
    }
}

pub(crate) enum Progress {
    /// Possibly none, when a corrupt packet was skipped.
    Samples,
    /// The ring is empty and the stream still open.
    Wait,
    End,
}

pub(crate) enum Decoder {
    Sym {
        src: Shared,
        reader: Box<dyn FormatReader>,
        dec: Box<dyn AudioDecoder>,
        track: u32,
        format: OutputFormat,
        bound: usize,
        skipped: u64,
        frames: Option<u64>,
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
        let limit = src.with(|s| {
            s.rewind();
            s.keep(true);
            s.view().capacity()
        });
        let opened = Self::probe(format, src);
        src.with(|s| {
            if s.take_blocked() {
                if s.kept() >= limit {
                    return Err("stream header larger than the stream buffer".into());
                }
                s.rewind();
                return Ok(None);
            }
            s.keep(false);
            opened.map(Some)
        })
    }

    fn probe(format: StreamFormat, src: &Shared) -> Result<Self, String> {
        let ext = match format {
            StreamFormat::Flac => "flac",
            StreamFormat::Mp3 => "mp3",
            StreamFormat::Aac => "aac",
            StreamFormat::Alac => "m4a",
            StreamFormat::Vorbis => "ogg",
            StreamFormat::Pcm(p) => {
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
                match &head[..got] {
                    b"RIFF" => "wav",
                    b"FORM" => "aiff",
                    _ => {
                        src.with(StreamConsumer::rewind);
                        return Self::raw(p, src.clone());
                    }
                }
            }
        };
        src.with(StreamConsumer::rewind);
        let mss = MediaSourceStream::new(
            Box::new(ReadOnlySource::new(Capped(src.clone()))),
            MediaSourceStreamOptions::default(),
        );
        let mut hint = Hint::new();
        hint.with_extension(ext);
        let reader = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| e.to_string())?;
        let track = reader
            .default_track(TrackType::Audio)
            .ok_or("no audio track")?;
        let Some(CodecParameters::Audio(params)) = &track.codec_params else {
            return Err("no audio track".into());
        };
        let (Some(rate), Some(ch)) = (params.sample_rate, params.channels.as_ref()) else {
            return Err("sample rate or channels unknown".into());
        };
        let format = checked(rate, ch.count())?;
        let bound = packet_bound(params, usize::from(format.channels), rate);
        let id = track.id;
        let frames = track.num_frames;
        let dec = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| e.to_string())?;
        // Tells a stream sent as is from one transcoded by the server.
        tracing::info!(
            container = reader.format_info().short_name,
            codec = dec.codec_info().short_name,
            rate,
            "decoding"
        );
        Ok(Self::Sym {
            src: src.clone(),
            reader,
            dec,
            track: id,
            format,
            bound,
            skipped: 0,
            frames,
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

    pub fn format(&self) -> OutputFormat {
        match self {
            Self::Sym { format, .. } | Self::Raw { format, .. } => *format,
        }
    }

    /// Frames the header announces, when it does.
    pub fn frames(&self) -> Option<u64> {
        match self {
            Self::Sym { frames, .. } => *frames,
            Self::Raw { .. } => None,
        }
    }

    /// Stream bytes that always hold the next packet whole.
    pub fn packet_bound(&self) -> usize {
        match self {
            Self::Sym { bound, .. } => *bound,
            Self::Raw { bytes, format, .. } => bytes * usize::from(format.channels),
        }
    }

    /// Replaces `out` with the next decoded samples.
    pub fn decode(&mut self, out: &mut Vec<i32>) -> Result<Progress, String> {
        out.clear();
        match self {
            Self::Sym {
                src,
                reader,
                dec,
                track,
                skipped,
                ..
            } => loop {
                let next = reader.next_packet();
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
                    Err(e) => return Err(e.to_string()),
                };
                if packet.track_id != *track {
                    continue;
                }
                match dec.decode(&packet) {
                    Ok(buf) => {
                        buf.copy_to_vec_interleaved(out);
                        return Ok(Progress::Samples);
                    }
                    // One corrupt packet costs its few milliseconds, not the track.
                    Err(SymError::DecodeError(e)) => {
                        *skipped += 1;
                        if *skipped % 100 == 1 {
                            tracing::warn!("skipped packet ({skipped} so far): {e}");
                        }
                        // No samples, but the next packet must wait for its bound like any
                        // other: a burst of corrupt ones would otherwise run the ring dry.
                        return Ok(Progress::Samples);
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

// Checked before any buffer is sized from them: LMS sends whatever its scanner found.
fn checked(rate: u32, channels: usize) -> Result<OutputFormat, String> {
    match u16::try_from(channels) {
        Ok(channels @ 1..=MAX_CHANNELS) if rate > 0 => Ok(OutputFormat { rate, channels }),
        _ => Err(format!("{channels} channels at {rate} Hz not supported")),
    }
}
