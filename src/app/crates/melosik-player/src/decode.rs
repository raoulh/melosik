use std::io::{self, ErrorKind, Read};
use std::sync::{Arc, Mutex, PoisonError};

use melosik_core::{PcmParams, StreamFormat};
use melosik_hal::OutputFormat;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;

use crate::source::StreamConsumer;

const RAW_CHUNK_FRAMES: usize = 4096;
const MAX_CHANNELS: u16 = 8;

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
}

impl Read for Shared {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.with(|s| s.read(buf))
    }
}

pub(crate) enum Progress {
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
        skipped: u64,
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
            Box::new(ReadOnlySource::new(src.clone())),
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
        let id = track.id;
        let dec = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| e.to_string())?;
        Ok(Self::Sym {
            src: src.clone(),
            reader,
            dec,
            track: id,
            format,
            skipped: 0,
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
                // The decode gate keeps more bytes buffered than a packet takes; a reader that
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

// Checked before any buffer is sized from them: LMS sends whatever its scanner found.
fn checked(rate: u32, channels: usize) -> Result<OutputFormat, String> {
    match u16::try_from(channels) {
        Ok(channels @ 1..=MAX_CHANNELS) if rate > 0 => Ok(OutputFormat { rate, channels }),
        _ => Err(format!("{channels} channels at {rate} Hz not supported")),
    }
}
