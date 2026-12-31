//! AAC whose upper half of the band, and whose stereo in v2, are told apart from the core. The
//! fixtures hold the two sines in the core, under 11 kHz, and noise 42 dB below full scale in
//! what is told apart: heard above 11 kHz, it can come from nothing else.

use std::f64::consts::PI;

use melosik_hal::OutputFormat;
use ruaac::AudioSpecificConfig;
use symphonia::core::audio::layouts::CHANNEL_LAYOUT_5P1;
use symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::RegisterableAudioDecoder;
use symphonia::core::errors::Error;
use symphonia::core::packet::PacketRef;
use symphonia::core::units::{Duration as Ticks, Timestamp};

use super::boundaries::{about, logged, started_at};
use super::codecs::{AAC_ADTS, assert_sine, opened};
use super::gapless::{started, with_gain};
use super::local::{LEVEL, dc};
use super::mp4::M4a;
use super::priming::{played, queued};
use super::resampling::at_rates;
use super::*;
use crate::aac;
use crate::decode::{CODECS, Decoder, Progress, Shared};

const CORE: &[u8] = include_bytes!("../../tests/fixtures/sine-core.aac");
const V1: &[u8] = include_bytes!("../../tests/fixtures/sine-he.aac");
/// Its first unit only has the header of the band.
const V1_ONCE: &[u8] = include_bytes!("../../tests/fixtures/sine-he-once.aac");
const V2: &[u8] = include_bytes!("../../tests/fixtures/sine-he2.aac");
const V1_M4A: &[u8] = include_bytes!("../../tests/fixtures/sine-he.m4a");
const V2_M4A: &[u8] = include_bytes!("../../tests/fixtures/sine-he2.m4a");
const V1_CORE_CLOCK: &[u8] = include_bytes!("../../tests/fixtures/sine-he-core.m4a");
const V2_CORE_CLOCK: &[u8] = include_bytes!("../../tests/fixtures/sine-he2-core.m4a");

const FRAMES: usize = 11_025;
/// Frames of a unit once the band is doubled.
const UNIT: usize = 2048;
const UNITS: usize = 7;
/// What comes out before the music: the delay of the encoder, then the one of the filters.
const PRIMING: usize = UNIT + 962;
/// The media header of a file whose clock is the one of the core has no odd length.
const EVEN: usize = FRAMES - 1;

const AT_44_100: OutputFormat = OutputFormat {
    rate: 44_100,
    channels: 2,
};

fn at(rate: u32) -> OutputFormat {
    OutputFormat { rate, channels: 2 }
}

fn decoded(bytes: &[u8]) -> (OutputFormat, Vec<i32>) {
    let (mut p, c) = stream_ring(bytes.len() + 1);
    p.write_all(bytes).unwrap();
    drop(p);
    let mut d = Decoder::open(StreamFormat::Aac, &Shared::new(c))
        .unwrap()
        .unwrap();
    let mut all = Vec::new();
    loop {
        let mut out = Vec::new();
        match d.decode(&mut out).unwrap() {
            Progress::Samples => all.extend(out),
            Progress::End => return (d.format(), all),
            Progress::Wait => panic!("the whole stream is there"),
        }
    }
}

/// Level of `of`, in decibels under full scale.
fn level(of: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = of.fold((0.0, 0.0), |(sum, n), s| (sum + s * s, n + 1.0));
    10.0 * (sum / f64::max(n, 1.0) + 1e-12).log10()
}

fn channel(out: &[i32], channel: usize) -> impl Iterator<Item = f64> + '_ {
    let full = 2f64.powi(31);
    out.iter()
        .skip(channel)
        .step_by(2)
        .map(move |s| f64::from(*s) / full)
}

/// Level of each channel above 12 kHz, for a sound at 44.1 kHz.
fn treble(out: &[i32]) -> [f64; 2] {
    const HALF: usize = 63;
    let cut = 12_000.0 / 44_100.0;
    let low: Vec<f64> = (0..=2 * HALF)
        .map(|i| {
            let x = i as f64 - HALF as f64;
            let turn = PI * i as f64 / HALF as f64;
            let window = 0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos();
            let sinc = if i == HALF {
                2.0 * cut
            } else {
                (2.0 * PI * cut * x).sin() / (PI * x)
            };
            window * sinc
        })
        .collect();
    [0, 1].map(|ch| {
        let samples: Vec<f64> = channel(out, ch).collect();
        level(samples.windows(low.len()).map(|w| {
            let under: f64 = w.iter().zip(&low).map(|(s, k)| s * k).sum();
            w[HALF] - under
        }))
    })
}

#[track_caller]
fn assert_near(what: &str, got: [f64; 2], want: [f64; 2]) {
    let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1.5);
    assert!(near, "{what}: {got:?} dB, not {want:?}");
}

/// The sound of the fixture `out` is the music of.
#[track_caller]
fn assert_music(what: &str, out: &[i32], v2: bool) {
    let inside = &out[2 * UNIT..out.len() - 2 * UNIT];
    let whole = [0, 1].map(|ch| level(channel(inside, ch)));
    if v2 {
        // One sine for both channels, which only the parametric stereo sets 10 dB apart.
        assert_near(what, whole, [-6.4, -16.4]);
        assert_near(what, treble(inside), [-39.5, -49.5]);
    } else {
        assert_sine(what, out, 44_100);
        assert_near(what, treble(inside), [-42.1, -42.1]);
    }
}

#[test]
fn a_stream_that_cannot_tell_its_band_is_heard_whole() {
    for (what, bytes, v2) in [("v1", V1, false), ("v2", V2, true)] {
        assert_eq!(opened(StreamFormat::Aac, bytes), Ok(AT_44_100), "{what}");
        let out = played(what, bytes);
        assert_eq!(out.len(), 2 * UNITS * UNIT, "{what}");
        let music = 2 * PRIMING..2 * (PRIMING + FRAMES);
        assert_music(what, &out[music], v2);
    }
}

#[test]
fn a_file_is_heard_whole_and_without_what_the_encoder_added() {
    for (what, bytes, v2, frames) in [
        ("v1", V1_M4A, false, FRAMES),
        ("v2", V2_M4A, true, FRAMES),
        ("v1 at the clock of the core", V1_CORE_CLOCK, false, EVEN),
        ("v2 at the clock of the core", V2_CORE_CLOCK, true, EVEN),
    ] {
        assert_eq!(opened(StreamFormat::Aac, bytes), Ok(AT_44_100), "{what}");
        let out = played(what, bytes);
        assert_eq!(out.len(), 2 * frames, "{what}");
        assert_music(what, &out, v2);
        let (_, stream) = decoded(if v2 { V2 } else { V1 });
        assert_eq!(out, stream[2 * PRIMING..2 * (PRIMING + frames)], "{what}");
    }
}

/// The two bytes of the decoder's header that tell the object, in the place of `was`.
fn with_header(file: &[u8], was: &[u8], is: &[u8]) -> Vec<u8> {
    let at = file.windows(was.len()).position(|w| w == was).unwrap();
    let mut file = file.to_vec();
    file[at..at + is.len()].copy_from_slice(is);
    file
}

const V1_HEADER: [u8; 4] = [0x2b, 0x92, 0x08, 0];
const V2_HEADER: [u8; 4] = [0xeb, 0x8a, 0x08, 0];

#[test]
fn a_file_whose_header_tells_less_than_its_units_is_heard_whole() {
    let quiet = with_header(V1_M4A, &V1_HEADER, &[0x13, 0x90, 0, 0]);
    let file = M4a {
        // The first packet read is not one of the sound.
        other: 40,
        ..M4a::of(&quiet)
    };
    let out = played("AAC-LC said", &file.whole());
    assert_eq!(out.len(), 2 * UNITS * UNIT);
    assert_eq!(out, decoded(V1).1);

    let mono = with_header(V2_M4A, &V2_HEADER, &[0x2b]);
    assert_eq!(
        played("v1 of a mono core said", &mono),
        played("v2", V2_M4A)
    );
}

#[test]
fn a_header_the_decoder_does_not_know_is_refused() {
    let short_units = with_header(V1_M4A, &V1_HEADER, &[0x2b, 0x92, 0x0a]);
    let refused = opened(StreamFormat::Aac, &short_units);
    assert_eq!(
        refused,
        Err("unsupported feature: aac: aac too complex".into())
    );
}

/// The units of an ADTS stream, headers included.
fn units(adts: &[u8]) -> Vec<&[u8]> {
    let mut rest = adts;
    let mut units = Vec::new();
    while let [_, _, _, a, b, c, ..] = rest {
        let size = usize::from(a & 3) << 11 | usize::from(*b) << 3 | usize::from(*c) >> 5;
        let (unit, after) = rest.split_at(size);
        units.push(unit);
        rest = after;
    }
    units
}

#[test]
fn a_radio_joined_in_the_middle_of_a_unit_is_heard_whole() {
    let radio = V1.repeat(3);
    let whole = decoded(&radio).1;
    let first = units(V1)[0].len();
    for cut in [1, first / 2, first - 1] {
        let (format, out) = decoded(&radio[cut..]);
        assert_eq!(format, AT_44_100, "{cut}");
        assert_eq!(out.len(), 2 * UNIT * (3 * UNITS - 1), "{cut}");
        let (late, joined) = (&whole[2 * UNIT * UNITS..], &out[2 * UNIT * (UNITS - 1)..]);
        assert_close("joined", joined, late);
    }
}

/// The noise is drawn anew by a new decoder: only the sines are the same.
#[track_caller]
fn assert_close(what: &str, got: &[i32], want: &[i32]) {
    assert_eq!(got.len(), want.len(), "{what}");
    let apart = got.iter().zip(want).map(|(a, b)| a.abs_diff(*b)).max();
    let most = 1u32 << 31;
    assert!(apart.unwrap() < most / 20, "{what}: {apart:?}");
    assert_near(what, treble(got), treble(want));
}

#[test]
fn an_empty_ring_while_the_first_units_are_read_only_delays_the_opening() {
    let (mut p, c) = stream_ring(64 * 1024);
    let src = Shared::new(c);
    let mut sent = 0;
    for unit in units(V1) {
        assert!(Decoder::open(StreamFormat::Aac, &src).unwrap().is_none());
        p.write_all(unit).unwrap();
        sent += 1;
        if let Some(d) = Decoder::open(StreamFormat::Aac, &src).unwrap() {
            assert_eq!(d.format(), AT_44_100);
            break;
        }
    }
    assert_eq!(sent, 4);
}

#[test]
fn a_track_shorter_than_the_look_at_its_first_units_is_heard() {
    let short: Vec<u8> = units(V1)[..2].concat();
    assert_eq!(
        decoded(&short),
        (AT_44_100, decoded(V1).1[..4 * UNIT].into())
    );
    let file = M4a {
        samples: M4a::of(V1_M4A).samples[..2].to_vec(),
        ..M4a::of(V1_M4A)
    };
    assert_eq!(decoded(&file.whole()).1.len(), 4 * UNIT);
}

#[test]
fn false_headers_among_the_first_units_do_not_hide_the_band() {
    // A frame header with a rate that does not exist.
    let mut dirty = vec![0xff, 0xf1, 0x7c, 0, 0, 0, 0, 0, 0];
    dirty.extend(V1);
    assert_eq!(opened(StreamFormat::Aac, &dirty), Ok(AT_44_100));
    // The probe wants two good units in a row: earlier, it would skip the false header itself.
    let (first, rest) = V1.split_at(units(V1)[..2].concat().len());
    let between = [first, &dirty[..9], rest].concat();
    assert_eq!(opened(StreamFormat::Aac, &between), Ok(AT_44_100));
}

#[test]
fn units_without_the_band_keep_the_format_of_the_track() {
    let (format, out) = decoded(&[V1.repeat(2), CORE.repeat(2)].concat());
    assert_eq!(format, AT_44_100);
    assert_eq!(out.len(), 2 * 4 * UNITS * UNIT);
    let (with, without) = out.split_at(out.len() / 2);
    let last = |half: &[i32]| treble(&half[2 * (UNITS * UNIT + PRIMING + UNIT)..]);
    assert_near("with", last(with), [-42.1, -42.1]);
    assert!(
        last(without).iter().all(|db| *db < -60.0),
        "{:?}",
        last(without)
    );

    // The reverse: a track opened without the band goes on without it.
    let (format, out) = decoded(&[CORE, V1].concat());
    assert_eq!(format, at(22_050));
    assert_eq!(out.len(), 2 * 2 * UNITS * UNIT / 2);
}

fn told(adts: &[u8]) -> AudioCodecParameters {
    let mut params = AudioCodecParameters::new();
    let units: Vec<&[u8]> = units(adts).iter().map(|u| &u[7..]).collect();
    let core = AudioSpecificConfig::from_adts(1, 7, adts[2] << 2 & 4 | adts[3] >> 6).unwrap();
    let config = core.detect_sbr(units).unwrap();
    params.for_codec(CODEC_ID_AAC);
    aac::describe(&mut params, &aac::he(&config).unwrap());
    params
}

fn decode(dec: &mut dyn AudioDecoder, unit: &[u8]) -> Result<Vec<f32>, Error> {
    let packet = PacketRef::new(0, Timestamp::ZERO, Ticks::ZERO, unit);
    let mut out = Vec::new();
    dec.decode_ref(&packet)?.copy_to_vec_interleaved(&mut out);
    Ok(out)
}

#[test]
fn aac_without_the_band_is_left_to_symphonia() {
    let mut params = AudioCodecParameters::new();
    params.for_codec(CODEC_ID_AAC);
    params.with_extra_data(
        AudioSpecificConfig::lc(44_100, 2)
            .unwrap()
            .to_bytes()
            .into(),
    );
    let opts = AudioDecoderOptions::default();
    let mut theirs =
        symphonia::default::codecs::AacDecoder::try_registry_new(&params, &opts).unwrap();
    let mut want = Vec::new();
    for unit in units(AAC_ADTS) {
        let packet = PacketRef::new(0, Timestamp::ZERO, Ticks::ZERO, &unit[7..]);
        let mut out: Vec<i32> = Vec::new();
        theirs
            .decode_ref(&packet)
            .unwrap()
            .copy_to_vec_interleaved(&mut out);
        want.extend(out);
    }
    assert_eq!(decoded(AAC_ADTS), (AT_44_100, want));
}

#[test]
fn a_track_of_six_channels_is_left_to_symphonia() {
    let mut params = told(V1);
    assert!(aac::header(&params).is_some());
    params.with_channels(CHANNEL_LAYOUT_5P1);
    assert!(aac::header(&params).is_none());
}

#[test]
fn the_decoder_tells_what_it_gives() {
    let opts = AudioDecoderOptions::default();
    let mut dec = CODECS.make_audio_decoder(&told(V1), &opts).unwrap();
    assert_eq!(dec.codec_info().short_name, "he-aac");
    assert_eq!(dec.codec_params().sample_rate, Some(44_100));
    let out = decode(dec.as_mut(), &units(V1)[0][7..]).unwrap();
    assert_eq!(out.len(), 2 * UNIT);
    assert_eq!(dec.last_decoded().frames(), UNIT);
    dec.reset();
    assert_eq!(dec.last_decoded().frames(), 0);
    assert!(dec.finalize().verify_ok.is_none());
}

#[test]
fn a_seek_drops_no_more_than_the_priming() {
    for (what, bytes, clock) in [("output", V1_M4A, 1), ("core", V1_CORE_CLOCK, 2)] {
        let frames = if clock == 1 { FRAMES } else { EVEN };
        let file = M4a {
            edit: Some(PRIMING / clock),
            last: (PRIMING + frames - (UNITS - 1) * UNIT) / clock,
            ..M4a::of(bytes)
        };
        assert_eq!(played(what, &file.whole()).len(), 2 * frames, "{what}");
        let whole = decoded(V1).1;
        let out = played(what, &file.sought(3));
        let from = 3 * UNIT;
        assert_eq!(out.len(), 2 * (PRIMING + frames - from), "{what}");
        // The first unit lacks the half of the one before.
        let (got, want) = (&out[4 * UNIT..], &whole[2 * (from + 2 * UNIT)..]);
        assert_close(what, got, &want[..got.len()]);
    }
}

#[test]
fn files_of_both_kinds_follow_one_another_without_a_hole() {
    for files in [[V1_M4A, V1_M4A], [V1_M4A, super::codecs::AAC_M4A]] {
        let mut r = queued(
            EngineConfig::default(),
            MemoryOutput::new(),
            start(StreamFormat::Aac, false),
            files,
        );
        assert_eq!(started_at(&mut r, 2)[1], 2 * FRAMES);
        r.until(&PlayerEvent::PlaybackEnded);
        let out = r.out.samples();
        assert_eq!(out.len(), 2 * 2 * FRAMES);
        assert_eq!(out[..2 * FRAMES], played("first", files[0]));
        assert_eq!(out[2 * FRAMES..], played("second", files[1]));
        assert_eq!(r.status.elapsed_ms() as usize, FRAMES * 1000 / 44_100);
    }
}

#[test]
fn a_file_crossfades_and_is_converted_at_the_rate_heard() {
    let fade = StreamStart {
        transition: Transition::Crossfade,
        transition_secs: 1,
        threshold: 0,
        ..with_gain(StreamFormat::Aac, false, 0)
    };
    let mut r = queued(
        EngineConfig::default(),
        MemoryOutput::new(),
        fade,
        [V1_M4A, V1_M4A],
    );
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 2, "{ev:?}");
    assert_eq!(r.out.samples().len(), 2 * FRAMES);

    let (cfg, out) = at_rates(&[48_000]);
    let mut r = rig(cfg, out);
    r.stream(start(StreamFormat::Aac, true), V1_M4A, false);
    r.until(&PlayerEvent::PlaybackEnded);
    let out = r.out.samples();
    assert!((out.len() / 2).abs_diff(FRAMES * 48_000 / 44_100) <= 1);
    assert_sine("converted", &out, 48_000);
}

/// xorshift64.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn hurt(&mut self, unit: &[u8]) -> Vec<u8> {
        let mut unit = unit.to_vec();
        if self.below(4) == 0 {
            unit.truncate(self.below(unit.len()));
        } else {
            for _ in 0..=self.below(6) {
                let bit = self.below(8 * unit.len());
                unit[bit / 8] ^= 1 << (bit % 8);
            }
        }
        unit
    }
}

/// The most two sounds are apart.
fn apart(got: &[f32], want: &[f32]) -> f32 {
    assert_eq!(got.len(), want.len());
    let pairs = got.iter().zip(want);
    pairs.fold(0.0, |most, (a, b)| most.max((a - b).abs()))
}

#[test]
fn damaged_units_are_never_loud_and_do_not_last() {
    let opts = AudioDecoderOptions::default();
    for (what, adts) in [("v1", V1), ("v2", V2), ("v1, one header", V1_ONCE)] {
        let units: Vec<&[u8]> = units(adts).iter().map(|u| &u[7..]).collect();
        let params = told(adts);
        let mut dice = Dice(0x5eed_0223_7777_1111);
        let mut refused = 0;
        for case in 0..40 {
            let mut dec = CODECS.make_audio_decoder(&params, &opts).unwrap();
            let mut clean = CODECS.make_audio_decoder(&params, &opts).unwrap();
            for i in 0..4 * UNITS {
                let unit = units[i % UNITS];
                let hurt = (2..10).contains(&i);
                let sent = if hurt { dice.hurt(unit) } else { unit.to_vec() };
                let want = decode(clean.as_mut(), unit).unwrap();
                match decode(dec.as_mut(), &sent) {
                    Ok(got) => {
                        assert!(
                            got.iter().all(|s| s.abs() <= 1.0),
                            "{what}, {case}: unit {i}"
                        );
                        let last = i >= 3 * UNITS;
                        assert!(
                            !last || apart(&got, &want) < 0.05,
                            "{what}, {case}: unit {i}"
                        );
                    }
                    Err(Error::DecodeError(_)) if i < 3 * UNITS => refused += 1,
                    Err(e) => panic!("{what}, {case}: unit {i}: {e}"),
                }
            }
        }
        assert!(refused > 40, "{what}: {refused} units refused");
    }
}

#[test]
fn a_decoder_that_one_bit_leaves_wrong_is_replaced() {
    let units: Vec<&[u8]> = units(V1_ONCE).iter().map(|u| &u[7..]).collect();
    // Tells that the header describes its bands: other ones are taken without it, and every
    // unit up to the next header is read with them.
    const DESCRIBED: usize = 2626;
    let mut hurt = units[0].to_vec();
    hurt[DESCRIBED / 8] ^= 0x80 >> (DESCRIBED % 8);
    let sent = [&[&hurt[..]], &units[1..], &units[..], &units[..]].concat();

    // What the decoder itself keeps of it.
    let params = told(V1_ONCE);
    let config = AudioSpecificConfig::parse(params.extra_data.as_ref().unwrap()).unwrap();
    let mut raw = ruaac::AacDecoder::new(&config).unwrap();
    let mut out = vec![0.0; 2 * UNIT];
    raw.decode(sent[0], &mut out).unwrap();
    for unit in &sent[1..UNITS] {
        raw.reset();
        raw.decode(unit, &mut out).unwrap();
        assert!(out.iter().any(|s| s.abs() > 2.0));
    }

    let opts = AudioDecoderOptions::default();
    let mut dec = CODECS.make_audio_decoder(&params, &opts).unwrap();
    let mut clean = CODECS.make_audio_decoder(&params, &opts).unwrap();
    for (i, unit) in sent.iter().enumerate() {
        let want = decode(clean.as_mut(), units[i % UNITS]).unwrap();
        match decode(dec.as_mut(), unit) {
            // What the units before the replacement left is out two units later.
            Ok(got) if i > 3 => assert!(apart(&got, &want) < 0.05, "unit {i}"),
            Ok(got) => assert!(got.iter().all(|s| s.abs() <= 1.0), "unit {i}"),
            Err(e) => assert!(
                i == 1 && matches!(e, Error::DecodeError(_)),
                "unit {i}: {e}"
            ),
        }
    }
}

#[test]
fn a_damaged_radio_goes_on() {
    let mut radio = V1_ONCE.repeat(40);
    let clean = radio.len() - 3 * V1_ONCE.len();
    let mut dice = Dice(0x5eed_0223_7777_1111);
    for _ in 0..200 {
        let at = dice.below(clean - V1_ONCE.len()) + V1_ONCE.len();
        radio[at] ^= 1 << dice.below(8);
    }
    let (format, out) = decoded(&radio);
    assert_eq!(format, AT_44_100);
    let end = 2 * 2 * UNITS * UNIT;
    let whole = decoded(&V1_ONCE.repeat(3)).1;
    assert!(out.len() > 2 * 20 * UNITS * UNIT, "{}", out.len());
    assert_close(
        "after",
        &out[out.len() - end..],
        &whole[whole.len() - end..],
    );
}

/// Bytes of a unit `noise` gives, as large as a unit can be at this rate.
const NOISE: usize = 1536;
/// One less than the run that ends a track.
const RUN: usize = 199;

/// A unit that starts with a low-frequency channel, which stereo does not have, under the header
/// of a unit of `V1`.
fn noise() -> Vec<u8> {
    let mut unit = vec![0x60; NOISE];
    unit[..7].copy_from_slice(&V1[..7]);
    unit[3] = unit[3] & !3 | (NOISE >> 11) as u8;
    unit[4] = (NOISE >> 3) as u8;
    unit[5] = unit[5] & 0x1f | (NOISE << 5) as u8;
    unit
}

/// Two runs of damaged units with one good unit after each.
fn runs() -> Vec<u8> {
    [&noise().repeat(RUN), units(V1)[0]].concat().repeat(2)
}

#[test]
fn only_a_long_run_of_damaged_units_ends_the_track() {
    let opts = AudioDecoderOptions::default();
    let mut dec = CODECS.make_audio_decoder(&told(V1), &opts).unwrap();
    let (good, bad) = (&units(V1)[0][7..], &noise()[7..]);
    let run = |dec: &mut dyn AudioDecoder| {
        for i in 0..RUN {
            let refused = decode(dec, bad);
            assert!(
                matches!(refused, Err(Error::DecodeError(_))),
                "unit {i}: {refused:?}"
            );
        }
    };
    run(dec.as_mut());
    assert!(decode(dec.as_mut(), good).is_ok());
    run(dec.as_mut());
    dec.reset();
    run(dec.as_mut());
    let last = decode(dec.as_mut(), bad);
    assert!(matches!(last, Err(Error::LimitError(_))), "{last:?}");
}

#[test]
fn a_buffered_burst_of_damaged_units_does_not_stop_the_music() {
    // Enough music before the burst to play during it.
    let lead = V1.repeat(29);
    let burst = runs();
    let bytes = [&lead, &burst, &V1.repeat(3)[..]].concat();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(start(StreamFormat::Aac, true), &bytes, true)
        .unwrap();
    let end = p.slots() + lead.len() + burst.len();
    let mut ev = r.until(&PlayerEvent::TrackStarted);
    r.feed(&p, end - burst.len() - READ, usize::MAX);
    let steps = r.feed(&p, end + READ, 3 * NOISE + READ);
    assert!(steps >= RUN, "{steps} steps for two runs");
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert!(
        !ev.iter().any(|e| matches!(e, PlayerEvent::DecodeError(_))),
        "{ev:?}"
    );
    assert_eq!(r.status.underruns.load(Relaxed), 0);
    assert_eq!(r.status.starvations.load(Relaxed), 0);
    assert_eq!(r.out.samples(), decoded(&bytes).1);
}

#[test]
fn a_buffered_burst_of_damaged_units_does_not_stop_the_alarm_sound() {
    let burst = runs();
    let bytes = [V1, &burst, V1].concat();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    let p = r
        .stream(start(StreamFormat::Aac, true), &bytes, true)
        .unwrap();
    let end = p.slots() + V1.len() + burst.len();
    let steps = r.feed(&p, end, 3 * NOISE + READ);
    assert!(steps >= RUN, "{steps} steps for two runs");
    let alarm = r.out.samples();
    assert!(alarm.iter().all(|&v| v == LEVEL / 2));
    r.cmd(PlayerCommand::StopLocal);
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples()[alarm.len()..], decoded(&bytes).1);
}

#[test]
fn the_thread_waits_between_the_steps_that_play_over_damaged_units() {
    let good = units(V1);
    let burst: Vec<u8> = (0..60)
        .flat_map(|i| [good[i % good.len()], &noise(), &noise()].concat())
        .collect();
    let bytes = [&burst, V1].concat();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(start(StreamFormat::Aac, true), &bytes, true)
        .unwrap();
    let end = p.slots() + burst.len();
    let mut steps = 0;
    while p.slots() < end {
        let written = r.out.samples().len();
        let step = r.engine.step();
        assert_eq!(step, Step::Idle(Duration::from_millis(1)), "step {steps}");
        assert!(r.out.samples().len() > written, "step {steps}");
        steps += 1;
    }
    assert!((59..=61).contains(&steps), "{steps} steps");
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.status.starvations.load(Relaxed), 0);
    assert_eq!(r.out.samples(), decoded(&bytes).1);
}

#[test]
fn a_track_damaged_to_its_end_stops_with_an_error() {
    let bytes = [V1, &noise().repeat(1000)].concat();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(start(StreamFormat::Aac, true), &bytes, true)
        .unwrap();
    let from = p.slots() + V1.len();
    let mut errors = Vec::new();
    for _ in 0..2000 {
        let before = p.slots();
        let known = errors.len();
        let written = r.out.samples().len();
        let step = r.engine.step();
        errors.extend(
            r.events
                .try_iter()
                .filter(|e| matches!(e, PlayerEvent::DecodeError(_))),
        );
        // Of the steps that write nothing, only the one that ends the track asks for the next
        // one as soon.
        let at_once = step == Step::Idle(Duration::from_millis(1));
        let wrote = r.out.samples().len() > written;
        assert!(!at_once || wrote || errors.len() > known, "at {before}");
    }
    let want = "limit reached: damaged he-aac units in a row";
    assert_eq!(errors, [PlayerEvent::DecodeError(want.into())]);
    let taken = p.slots() - from;
    let units = (RUN + 1) * NOISE;
    assert!((units..=units + READ).contains(&taken), "{taken} bytes");
    assert_eq!(r.out.samples(), decoded(V1).1);
}

/// The alarm falls back on its own sound once the stream is no longer heard. Damaged units keep
/// the stream coming, so no starvation tells that nothing is heard.
#[test]
fn a_damaged_stream_is_not_audible_once_the_queue_is_empty() {
    let bytes = [V1, &noise().repeat(RUN)].concat();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let mut p = r
        .stream(start(StreamFormat::Aac, true), &bytes, true)
        .unwrap();
    let music = decoded(V1).1;
    r.until(&PlayerEvent::TrackStarted);
    assert!(r.status.stream_audible.load(Relaxed));
    let mut silent = 0;
    loop {
        r.engine.step();
        if r.status.starvations.load(Relaxed) > 0 {
            break;
        }
        let queued = r.status.output_fill.load(Relaxed) > 0;
        let audible = r.status.stream_audible.load(Relaxed);
        assert_eq!(audible, queued, "after {silent} silent steps");
        silent += usize::from(!queued);
        assert!(silent < 1000, "the end of the stream is never seen");
    }
    assert!(silent > 50, "{silent} silent steps before the starvation");
    assert_eq!(r.out.samples(), music);
    assert!(!r.status.stream_audible.load(Relaxed));
    p.write_all(&V1.repeat(10)).unwrap();
    r.engine.step();
    while r.out.samples().len() == music.len() {
        assert!(!r.status.stream_audible.load(Relaxed));
        r.engine.step();
    }
    assert!(r.status.stream_audible.load(Relaxed));
}

/// Steps while the queue grows: none writes, and each one waits.
#[track_caller]
fn fill(r: &mut Rig, p: &StreamProducer) {
    let written = r.out.samples().len();
    let whole = EngineConfig::default().output_buffer_bytes / 100 * 95;
    for n in 0..1000 {
        let free = p.slots();
        let step = r.engine.step();
        assert!(
            matches!(step, Step::Idle(d) if !d.is_zero()),
            "{step:?} at step {n}"
        );
        assert_eq!(r.out.samples().len(), written);
        let filled = EngineStatus::get(&r.status.output_fill) as usize;
        if p.slots() == free && filled > whole {
            assert!(n > 50, "filled in {n} steps");
            return;
        }
    }
    panic!("the queue never filled");
}

#[test]
fn the_thread_waits_between_the_steps_that_only_fill_the_queue() {
    let bytes = V1.repeat(100);
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(start(StreamFormat::Aac, false), &bytes, true)
        .unwrap();
    fill(&mut r, &p);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(Duration::from_secs(9)));
    r.engine.step();
    r.cmd(PlayerCommand::Pause);
    fill(&mut r, &p);
}

#[test]
fn the_thread_waits_between_the_steps_of_a_skip_longer_than_the_queue() {
    let bytes = V1.repeat(100);
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r
        .stream(start(StreamFormat::Aac, false), &bytes, true)
        .unwrap();
    fill(&mut r, &p);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.cmd(PlayerCommand::Skip(Duration::from_secs(20)));
    let mut steps = 0;
    while r.out.samples().is_empty() {
        let step = r.engine.step();
        let waits = matches!(step, Step::Idle(d) if !d.is_zero());
        assert!(waits || !r.out.samples().is_empty(), "{step:?}");
        steps += 1;
        assert!(steps < 1000, "the skip never ends");
    }
    assert!(steps > 50, "skipped in {steps} steps");
    let got = r.out.samples();
    let from = 20 * 44_100 * 2;
    assert_eq!(got, decoded(&bytes).1[from..from + got.len()]);
}

#[test]
fn the_time_a_decoder_takes_to_open_is_logged() {
    let (_, lines) = logged(|| play_whole(StreamFormat::Aac, V1));
    let opened = about(&lines, "decoder opened");
    let ms = opened.iter().map(|l| l.field("ms").unwrap().parse::<u64>());
    assert_eq!(ms.filter(Result::is_ok).count(), 1);
}
