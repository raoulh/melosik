//! A decoder that panics on demand, in place of the A-law one no other test uses.

use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::well_known::CODEC_ID_PCM_ALAW;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::errors::{Error, Result};
use symphonia::core::packet::PacketRef;
use symphonia::default::codecs::PcmDecoder;

/// A stream at this rate panics as its decoder is made.
pub const AT_OPEN: u32 = 1001;
/// The decoder of a stream at this rate panics as it is dropped, even unused.
pub const UNUSED: u32 = 1002;
/// The size of the next packet of a stream at this rate cannot be asked without a panic.
pub const IN_BOUND: u32 = 1003;
/// The packet holding this byte panics.
pub const IN_DECODE: u8 = 0x01;
/// Once this byte is decoded, the decoder panics as it is dropped.
pub const IN_DROP: u8 = 0x02;
/// The packet holding this byte is an error that ends the track.
pub const REFUSED: u8 = 0x03;

const TONE: u8 = 0x25;
/// What `TONE` decodes to.
pub const LEVEL: i32 = -16_896 << 16;
/// Frames of a packet of the WAV reader.
pub const PACKET: usize = 1152;

pub struct Faulty {
    pcm: Box<dyn AudioDecoder>,
    armed: bool,
}

impl AudioDecoder for Faulty {
    fn reset(&mut self) {
        self.pcm.reset();
    }

    fn codec_info(&self) -> &CodecInfo {
        self.pcm.codec_info()
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        self.pcm.codec_params()
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        assert!(!packet.data.contains(&IN_DECODE), "faulty packet");
        self.armed |= packet.data.contains(&IN_DROP);
        if packet.data.contains(&REFUSED) {
            return Err(Error::Unsupported("refused packet"));
        }
        self.pcm.decode_ref(packet)
    }

    fn finalize(&mut self) -> FinalizeResult {
        self.pcm.finalize()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.pcm.last_decoded()
    }
}

impl Drop for Faulty {
    fn drop(&mut self) {
        assert!(!self.armed, "faulty drop");
    }
}

impl RegisterableAudioDecoder for Faulty {
    fn try_registry_new(
        params: &AudioCodecParameters,
        opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        assert_ne!(params.sample_rate, Some(AT_OPEN), "faulty header");
        Ok(Box::new(Self {
            pcm: PcmDecoder::try_registry_new(params, opts)?,
            armed: params.sample_rate == Some(UNUSED),
        }))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        let all = PcmDecoder::supported_codecs();
        let i = all.iter().position(|c| c.id == CODEC_ID_PCM_ALAW).unwrap();
        &all[i..=i]
    }
}

/// A mono WAV of `frames` frames at `LEVEL`, but for the `fault` byte at the given frame.
pub fn alaw(rate: u32, frames: usize, fault: Option<(usize, u8)>) -> Vec<u8> {
    let mut data = vec![TONE; frames];
    if let Some((at, byte)) = fault {
        data[at] = byte;
    }
    let mut fmt = Vec::new();
    for v in [6u16, 1] {
        fmt.extend(v.to_le_bytes());
    }
    fmt.extend(rate.to_le_bytes());
    fmt.extend(rate.to_le_bytes());
    for v in [1u16, 8, 0] {
        fmt.extend(v.to_le_bytes());
    }
    let mut wav = b"RIFF".to_vec();
    wav.extend((4 + 8 + fmt.len() as u32 + 8 + frames as u32).to_le_bytes());
    wav.extend(b"WAVE");
    for (id, body) in [(b"fmt ", &fmt), (b"data", &data)] {
        wav.extend(id);
        wav.extend((body.len() as u32).to_le_bytes());
        wav.extend(body);
    }
    wav
}

pub fn trip_bound(rate: u32) {
    assert_ne!(rate, IN_BOUND, "faulty bound");
}

/// A run of this sample makes the rate conversion panic.
pub const IN_CONVERSION: i16 = 0x1357;

pub fn trip(input: &[f32]) {
    let bad = (i32::from(IN_CONVERSION) << 16) as f32;
    let hit = input
        .windows(8)
        .any(|w| w.iter().all(|&v| v.to_bits() == bad.to_bits()));
    assert!(!hit, "faulty conversion");
}

/// A run of this sample makes the equalizer panic.
pub const IN_EQUALIZER: i16 = 0x2468;

pub fn trip_equalizer(input: &[i32]) {
    let bad = i32::from(IN_EQUALIZER) << 16;
    let hit = input.windows(8).any(|w| w.iter().all(|&v| v == bad));
    assert!(!hit, "faulty equalizer");
}
