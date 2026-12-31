//! AAC with spectral band replication (HE-AAC), and its parametric stereo (HE-AAC v2).
//! symphonia decodes the rest: it leaves this data out, half of the band with it, or refuses
//! the header that tells of it.

use std::collections::VecDeque;

use ruaac::{AacDecoder, AudioSpecificConfig, SbrSignal};
use symphonia::core::audio::layouts::CHANNEL_LAYOUT_STEREO;
use symphonia::core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioMut, AudioSpec, GenericAudioBufferRef,
};
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::errors::{Error, Result};
use symphonia::core::packet::{Packet, PacketRef};
use symphonia::default::codecs::AacDecoder as Core;

/// Samples of an AAC packet, per channel, before the band is doubled.
pub(crate) const CORE_FRAME: u64 = 1024;
/// Channels of HE-AAC once decoded: one of the core gives two.
pub(crate) const CHANNELS: usize = 2;
/// A clean stream stays well under it, even clipped by its encoder, while the filters of a
/// decoder that took a damaged unit can stay far above for good.
const PEAK: f32 = 2.0;
const DAMAGED: &str = "damaged he-aac unit";
/// Units refused in a row that end the track, about nine seconds of it: each costs a decoder.
const REFUSED_MAX: usize = 200;
/// Object type of a header that tells the parametric stereo.
const AOT_PS: u8 = 29;

static INFO: CodecInfo = CodecInfo {
    short_name: "he-aac",
    long_name: "High-Efficiency Advanced Audio Coding",
    profiles: &[],
};

/// The header of a mono or stereo AAC track, `None` for what only symphonia is asked about.
pub(crate) fn header(params: &AudioCodecParameters) -> Option<AudioSpecificConfig> {
    let channels = params.channels.as_ref()?.count();
    if params.codec != CODEC_ID_AAC || channels > CHANNELS {
        return None;
    }
    match &params.extra_data {
        Some(data) => AudioSpecificConfig::parse(data),
        // `lc` rules the doubled band out, its bytes say nothing about it.
        None => AudioSpecificConfig::lc(params.sample_rate?, u8::try_from(channels).ok()?)
            .and_then(|config| AudioSpecificConfig::parse(&config.to_bytes())),
    }
    .ok()
}

/// The header says neither that the band is doubled nor that it is not.
pub(crate) fn untold(config: &AudioSpecificConfig) -> bool {
    config.sbr() == SbrSignal::NotSignalled
}

/// Completes a header with what the first units of its track hold.
pub(crate) fn look(config: AudioSpecificConfig, units: &VecDeque<Packet>) -> AudioSpecificConfig {
    let units = units.iter().map(|p| &*p.data);
    config.detect_sbr(units).unwrap_or(config)
}

/// The header to decode an HE-AAC track with, `None` for AAC-LC.
pub(crate) fn he(config: &AudioSpecificConfig) -> Option<AudioSpecificConfig> {
    if !matches!(config.sbr(), SbrSignal::Present { .. }) {
        return None;
    }
    if config.channels() == CHANNELS {
        return Some(config.clone());
    }
    // The parametric stereo of a mono core may come later than its first units, and the
    // output keeps the channels it is opened with.
    let mut bytes = config.to_bytes();
    let first = bytes.first_mut()?;
    *first = *first & 0b111 | AOT_PS << 3;
    AudioSpecificConfig::parse(&bytes).ok()
}

/// Makes `params` tell what the decoder gives rather than what the core holds.
pub(crate) fn describe(params: &mut AudioCodecParameters, config: &AudioSpecificConfig) {
    params
        .with_sample_rate(config.output_sample_rate())
        .with_channels(CHANNEL_LAYOUT_STEREO)
        .with_extra_data(config.to_bytes().into_boxed_slice());
}

fn open(config: &AudioSpecificConfig) -> Result<AacDecoder> {
    AacDecoder::new(config).map_err(|_| Error::Unsupported("he-aac header"))
}

pub(crate) struct HeAac {
    config: AudioSpecificConfig,
    dec: AacDecoder,
    /// The decoder is replaced before the next unit, not at once: a track that ends or a
    /// reader that waits then costs none.
    wrong: bool,
    /// Units refused in a row.
    refused: usize,
    params: AudioCodecParameters,
    /// One channel after the other, as the decoder writes them.
    planar: Vec<f32>,
    buf: AudioBuffer<f32>,
}

impl HeAac {
    fn new(config: AudioSpecificConfig) -> Result<Self> {
        let mut params = AudioCodecParameters::new();
        params.for_codec(CODEC_ID_AAC);
        describe(&mut params, &config);
        let spec = AudioSpec::new(config.output_sample_rate(), CHANNEL_LAYOUT_STEREO);
        Ok(Self {
            dec: open(&config)?,
            wrong: false,
            refused: 0,
            params,
            planar: vec![0.0; CHANNELS * config.frame_length()],
            buf: AudioBuffer::new(spec, config.frame_length()),
            config,
        })
    }
}

impl AudioDecoder for HeAac {
    fn reset(&mut self) {
        self.buf.clear();
        self.wrong = true;
        self.refused = 0;
    }

    fn codec_info(&self) -> &CodecInfo {
        &INFO
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        self.buf.clear();
        if self.wrong {
            // The decoder's own reset keeps the levels a damaged unit left wrong.
            self.dec = open(&self.config)?;
            self.wrong = false;
        }
        let frames = self.config.frame_length();
        let whole = self
            .dec
            .decode(packet.data, &mut self.planar)
            .is_ok_and(|info| info.samples == frames && info.channels == CHANNELS);
        // The comparison is false for what is not a number.
        if !whole || !self.planar.iter().all(|s| s.abs() <= PEAK) {
            self.wrong = true;
            self.refused += 1;
            if self.refused >= REFUSED_MAX {
                return Err(Error::LimitError("damaged he-aac units in a row"));
            }
            return Err(Error::DecodeError(DAMAGED));
        }
        self.refused = 0;
        self.buf.render_uninit(Some(frames));
        let planes = self.buf.iter_planes_mut();
        for (plane, decoded) in planes.zip(self.planar.chunks_exact(frames)) {
            for (to, from) in plane.iter_mut().zip(decoded) {
                *to = from.clamp(-1.0, 1.0);
            }
        }
        Ok(self.last_decoded())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.buf.as_generic_audio_buffer_ref()
    }
}

impl RegisterableAudioDecoder for HeAac {
    fn try_registry_new(
        params: &AudioCodecParameters,
        opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        match header(params).as_ref().and_then(he) {
            Some(config) => Ok(Box::new(Self::new(config)?)),
            None => Core::try_registry_new(params, opts),
        }
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        Core::supported_codecs()
    }
}
