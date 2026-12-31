use super::*;
use std::sync::atomic::Ordering::Relaxed;

use melosik_core::{Clock, LocalSound};
use melosik_hal::OutputFormat;

use super::boundaries::{Line, about, logged};
use super::sync::{clocked, clocked_with};
use crate::decode_sound;
use melosik_testkit::clock::FakeClock;
use std::time::{Instant, SystemTime};
use tracing::Level;

const HALF: Gain = Gain {
    left: 0x8000,
    right: 0x8000,
};
const MUTE: Gain = Gain { left: 0, right: 0 };
pub(super) const LEVEL: i32 = 0x4000 << 16;

fn sound(rate: u32, channels: u16, samples: Vec<i32>, gain: Gain, ramp: Duration) -> LocalSound {
    LocalSound {
        rate,
        channels,
        samples: samples.into(),
        gain,
        ramp,
    }
}

pub(super) fn dc(frames: usize) -> LocalSound {
    sound(22_050, 1, vec![LEVEL; frames], HALF, Duration::ZERO)
}

fn steps(r: &mut Rig, n: usize) {
    for _ in 0..n {
        r.engine.step();
    }
}

fn last_volume(r: &Rig) -> Gain {
    *r.out.with(|o| o.volumes.clone()).last().unwrap()
}

#[test]
fn alarm_sound_plays_at_its_own_gain_with_the_mixer_at_unity_even_at_zero_volume() {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let mut r = rig(EngineConfig::default(), out);
    r.cmd(PlayerCommand::Volume(MUTE));
    assert_eq!(last_volume(&r), MUTE);
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    steps(&mut r, 3);
    let s = r.out.samples();
    assert!(s.len() >= 3 * 1024);
    assert!(s.iter().all(|&v| v == LEVEL / 2), "first {:?}", &s[..4]);
    assert_eq!(last_volume(&r), Gain::UNITY);
    assert_eq!(
        r.out.with(|o| o.format),
        Some(OutputFormat {
            rate: 22_050,
            channels: 1
        })
    );
    // A volume change during the alarm waits for its end, then reaches the mixer.
    r.cmd(PlayerCommand::Volume(HALF));
    assert_eq!(last_volume(&r), Gain::UNITY);
    r.cmd(PlayerCommand::StopLocal);
    assert_eq!(last_volume(&r), HALF);
    let n = r.out.samples().len();
    steps(&mut r, 3);
    assert_eq!(r.out.samples().len(), n, "nothing plays after the stop");
}

#[test]
fn alarm_sound_plays_at_its_own_gain_with_a_software_volume_at_zero() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::Volume(MUTE));
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    steps(&mut r, 2);
    let s = r.out.samples();
    assert!(!s.is_empty());
    assert!(s.iter().all(|&v| v == LEVEL / 2));
}

#[test]
fn alarm_sound_rises_from_silence_over_its_ramp() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let ramp = sound(
        1000,
        2,
        vec![LEVEL; 200],
        Gain::UNITY,
        Duration::from_secs(1),
    );
    r.cmd(PlayerCommand::PlayLocal(ramp));
    steps(&mut r, 2);
    let left: Vec<i32> = r.out.samples().iter().step_by(2).copied().collect();
    assert!(left.len() >= 2000);
    assert!(
        left[0] > 0 && left[0] < LEVEL / 500,
        "first frame {}",
        left[0]
    );
    assert!(
        left.windows(2).all(|w| w[1] >= w[0]),
        "never louder then quieter"
    );
    assert!(left[500] > LEVEL / 3 && left[500] < LEVEL / 3 * 2);
    assert_eq!(left[1000..2000], vec![LEVEL; 1000][..]);
}

#[test]
fn a_new_alarm_sound_starts_from_the_level_already_reached() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    r.engine.step();
    let quiet = sound(
        22_050,
        1,
        vec![LEVEL; 1000],
        Gain {
            left: 0x4000,
            right: 0x4000,
        },
        Duration::from_secs(1),
    );
    r.cmd(PlayerCommand::PlayLocal(quiet));
    let before = r.out.samples().len();
    r.engine.step();
    let s = r.out.samples();
    assert!(
        s[before] < LEVEL / 2 && s[before] > LEVEL / 4,
        "no jump: {}",
        s[before]
    );
    assert!(s[before..].windows(2).all(|w| w[1] <= w[0]));
}

#[test]
fn alarm_sound_loops_until_stopped() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let short = sound(
        8000,
        1,
        vec![1 << 20, 2 << 20, 3 << 20],
        Gain::UNITY,
        Duration::ZERO,
    );
    r.cmd(PlayerCommand::PlayLocal(short));
    steps(&mut r, 2);
    let s = r.out.samples();
    assert_eq!(s.len(), 2 * 1024);
    let want: Vec<i32> = [1 << 20, 2 << 20, 3 << 20]
        .iter()
        .copied()
        .cycle()
        .take(s.len())
        .collect();
    assert_eq!(s, want);
}

#[test]
fn unusable_alarm_sound_is_ignored() {
    for bad in [
        sound(0, 1, vec![1], HALF, Duration::ZERO),
        sound(8000, 0, vec![1], HALF, Duration::ZERO),
        sound(8000, 1, Vec::new(), HALF, Duration::ZERO),
        sound(8000, 2, vec![1, 2, 3], HALF, Duration::ZERO),
    ] {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        r.cmd(PlayerCommand::PlayLocal(bad));
        steps(&mut r, 2);
        assert!(r.out.samples().is_empty());
        assert_eq!(r.out.with(|o| o.opens), 0);
    }
}

#[test]
fn stop_without_alarm_sound_changes_nothing() {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let mut r = rig(EngineConfig::default(), out);
    r.cmd(PlayerCommand::StopLocal);
    assert!(r.out.with(|o| o.volumes.is_empty()));
    assert_eq!(r.out.with(|o| o.closes), 0);
}

#[test]
fn stream_waits_under_the_alarm_sound_and_resumes_in_its_own_format() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r.stream(start(raw_le(), true), &long(4), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    assert!(r.status.stream_playing.load(Relaxed));
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    let before = r.out.samples().len();
    steps(&mut r, 4);
    assert!(r.out.samples()[before..].iter().all(|&v| v == LEVEL / 2));
    assert_eq!(r.out.with(|o| o.format).unwrap().channels, 1);
    assert!(
        r.status.stream_playing.load(Relaxed),
        "the stream still wants to play"
    );
    r.cmd(PlayerCommand::StopLocal);
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(
        r.out.with(|o| o.format),
        Some(OutputFormat {
            rate: 44_100,
            channels: 2
        })
    );
    assert!(!r.status.stream_playing.load(Relaxed));
}

#[test]
fn a_stop_from_the_server_leaves_the_alarm_sound_playing() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let _p = r.stream(start(raw_le(), true), &long(4), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    let before = r.out.samples().len();
    steps(&mut r, 2);
    r.cmd(PlayerCommand::Stop);
    let stopped = r.out.samples().len();
    steps(&mut r, 4);
    let s = r.out.samples();
    assert!(before < stopped && stopped < s.len());
    assert!(s[before..].iter().all(|&v| v == LEVEL / 2));
}

#[test]
fn stream_starting_under_the_alarm_sound_keeps_the_output() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    r.engine.step();
    r.stream(start(raw_le(), true), RAW, false);
    steps(&mut r, 6);
    assert_eq!(r.out.with(|o| o.opens), 1);
    assert!(r.out.samples().iter().all(|&v| v == LEVEL / 2));
    r.cmd(PlayerCommand::StopLocal);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), 2);
}

#[test]
fn alarm_sound_output_failures_are_retried_and_told_as_a_missing_device() {
    let out = MemoryOutput::new();
    out.with(|o| o.failing_writes = 2);
    let cfg = EngineConfig {
        reopen_ms: 0,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    steps(&mut r, 6);
    assert!(!r.out.samples().is_empty());
    assert!(r.out.with(|o| o.opens) >= 3);
    let ev: Vec<_> = r.events.try_iter().collect();
    assert!(
        matches!(
            ev[..],
            [PlayerEvent::OutputLost(_), PlayerEvent::OutputBack]
        ),
        "{ev:?}"
    );
}

const FORTY_EIGHT: OutputFormat = OutputFormat {
    rate: 48_000,
    channels: 2,
};

/// Steps until the output holds samples; the engine may wait out a reopen delay first.
fn until_heard(r: &mut Rig) {
    for _ in 0..20 {
        r.engine.step();
        if !r.out.samples().is_empty() {
            return;
        }
    }
}

#[test]
fn alarm_sound_at_a_rate_the_output_refuses_becomes_the_built_in_one_at_its_rate() {
    let built_in = sound(
        44_100,
        2,
        crate::beeps(OutputFormat {
            rate: 44_100,
            channels: 2,
        })
        .to_vec(),
        Gain::UNITY,
        Duration::ZERO,
    );
    let file = sound(22_050, 1, vec![LEVEL; 1000], Gain::UNITY, Duration::ZERO);
    for refused in [file, built_in] {
        let mut out = MemoryOutput::new();
        out.rates = vec![48_000];
        let mut r = rig(EngineConfig::default(), out);
        r.cmd(PlayerCommand::PlayLocal(refused));
        until_heard(&mut r);
        assert_eq!(r.out.with(|o| o.format), Some(FORTY_EIGHT));
        let s = r.out.samples();
        let beeps = crate::beeps(FORTY_EIGHT);
        assert_eq!(s[..], beeps[..s.len()], "the built-in beeps, unscaled");
        assert!(s.iter().any(|&v| v != 0));
        assert!(r.events.try_iter().next().is_none(), "no output error");
    }
}

#[test]
fn alarm_sound_in_a_format_the_output_changes_becomes_the_built_in_one_in_that_format() {
    let out = MemoryOutput::new();
    out.with(|o| o.negotiate = Some(FORTY_EIGHT));
    let mut r = rig(EngineConfig::default(), out);
    let file = sound(22_050, 1, vec![LEVEL; 1000], Gain::UNITY, Duration::ZERO);
    r.cmd(PlayerCommand::PlayLocal(file));
    until_heard(&mut r);
    let s = r.out.samples();
    assert!(!s.is_empty());
    assert_eq!(s[..], crate::beeps(FORTY_EIGHT)[..s.len()]);
    assert_eq!(r.out.with(|o| o.opens), 2);
}

#[test]
fn alarm_sound_the_output_refuses_in_every_format_is_not_retried_without_a_delay() {
    let mut out = MemoryOutput::new();
    out.rates = vec![8_000];
    let cfg = EngineConfig {
        reopen_ms: 60_000,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    let step = r.engine.step();
    assert!(matches!(step, Step::Idle(_)));
    steps(&mut r, 20);
    assert!(r.out.samples().is_empty());
    assert_eq!(r.out.with(|o| o.opens), 0);
    assert!(r.events.try_iter().next().is_none());
}

/// A 44.1 kHz stereo tone, as an alarm sound file would decode.
fn tone_44100() -> LocalSound {
    let samples = (0..44_100 / 4)
        .flat_map(|i| {
            let v = (f64::from(i) * std::f64::consts::TAU * 440.0 / 44_100.0).sin();
            let v = (v * f64::from(LEVEL)) as i32;
            [v, v]
        })
        .collect();
    sound(44_100, 2, samples, Gain::UNITY, Duration::ZERO)
}

#[test]
fn alarm_sound_converted_to_a_listed_rate_plays_itself_not_the_beeps() {
    for rate in [48_000, 96_000] {
        let file = tone_44100();
        let to = crate::sound_rate(&[rate], true, file.rate);
        assert_eq!(to, rate);
        let samples: Arc<[i32]> = crate::convert_sound(file.rate, to, 2, &file.samples, usize::MAX)
            .unwrap()
            .into();
        let converted = sound(to, 2, samples.to_vec(), Gain::UNITY, Duration::ZERO);
        let mut out = MemoryOutput::new();
        out.rates = vec![rate];
        let cfg = EngineConfig {
            rates: vec![rate],
            ..EngineConfig::default()
        };
        let mut r = rig(cfg, out);
        r.cmd(PlayerCommand::PlayLocal(converted));
        until_heard(&mut r);
        let s = r.out.samples();
        assert_eq!(r.out.with(|o| o.format.map(|f| f.rate)), Some(rate));
        assert!(!s.is_empty());
        assert_eq!(s[..], samples[..s.len()], "{rate}: the sound itself");
    }
}

#[test]
fn alarm_sound_without_conversion_falls_back_to_beeps_at_a_listed_rate() {
    let mut out = MemoryOutput::new();
    out.rates = vec![96_000];
    let cfg = EngineConfig {
        rates: vec![96_000],
        resample: false,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    let file = tone_44100();
    assert_eq!(crate::sound_rate(&[96_000], false, file.rate), 44_100);
    r.cmd(PlayerCommand::PlayLocal(file));
    until_heard(&mut r);
    let at = OutputFormat {
        rate: 96_000,
        channels: 2,
    };
    assert_eq!(r.out.with(|o| o.format), Some(at));
    let s = r.out.samples();
    assert!(!s.is_empty());
    assert_eq!(s[..], crate::beeps(at)[..s.len()]);
}

fn stereo(rate: u32) -> OutputFormat {
    OutputFormat { rate, channels: 2 }
}

#[test]
fn beeps_after_an_offered_format_is_refused_go_on_from_the_first_listed_rate() {
    // Not 48 kHz: the common formats would find it whatever the walk through the rates.
    for rates in [vec![96_000], vec![44_100, 96_000]] {
        let mut out = MemoryOutput::new();
        out.rates = vec![22_050, 96_000];
        out.with(|o| o.offers.push_back(stereo(44_100)));
        let cfg = EngineConfig {
            rates: rates.clone(),
            ..EngineConfig::default()
        };
        let mut r = rig(cfg, out);
        let file = sound(22_050, 2, vec![LEVEL; 1000], Gain::UNITY, Duration::ZERO);
        r.cmd(PlayerCommand::PlayLocal(file));
        until_heard(&mut r);
        assert_eq!(r.out.with(|o| o.format), Some(stereo(96_000)), "{rates:?}");
        let asked = r.out.with(|o| o.asked.clone());
        let want = [stereo(22_050), stereo(44_100), stereo(96_000)];
        assert_eq!(asked, want, "each format asked once, {rates:?}");
    }
}

#[test]
fn an_output_offering_a_new_format_at_each_open_is_tried_a_bounded_number_of_times() {
    let out = MemoryOutput::new();
    let offers = [11_025, 12_000, 16_000, 24_000, 32_000, 88_200].map(stereo);
    out.with(|o| o.offers.extend(offers));
    let cfg = EngineConfig {
        rates: vec![96_000],
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    r.engine = r
        .engine
        .with_clock(Arc::new(FakeClock::new(SystemTime::UNIX_EPOCH)));
    let file = sound(22_050, 2, vec![LEVEL; 1000], Gain::UNITY, Duration::ZERO);
    r.cmd(PlayerCommand::PlayLocal(file));
    steps(&mut r, 3);
    // The sound, then one try per listed rate and per common format, plus the first offer.
    assert_eq!(r.out.with(|o| o.asked.len()), 5);
    assert!(r.out.samples().is_empty());
}

#[test]
fn alarm_sound_written_in_part_goes_on_from_the_last_frame_written() {
    let mut out = MemoryOutput::new();
    out.max_frames = Some(100);
    let mut r = rig(EngineConfig::default(), out);
    let samples: Vec<i32> = (1..=7).map(|v| v << 20).collect();
    let short = sound(8000, 1, samples.clone(), Gain::UNITY, Duration::ZERO);
    r.cmd(PlayerCommand::PlayLocal(short));
    steps(&mut r, 5);
    let s = r.out.samples();
    assert_eq!(s.len(), 500);
    let want: Vec<i32> = samples.iter().copied().cycle().take(s.len()).collect();
    assert_eq!(s, want);
}

#[test]
fn a_part_left_by_a_failed_write_is_not_played_in_the_format_of_the_reopened_output() {
    let mut out = MemoryOutput::new();
    // An odd rest of a mono sound: half a frame once in stereo.
    out.max_frames = Some(101);
    let cfg = EngineConfig {
        reopen_ms: 0,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    let file = sound(22_050, 1, vec![LEVEL; 1000], Gain::UNITY, Duration::ZERO);
    r.cmd(PlayerCommand::PlayLocal(file));
    steps(&mut r, 1);
    assert_eq!(r.out.samples(), [LEVEL; 101]);
    r.out.with(|o| {
        o.samples.clear();
        o.failing_writes = 1;
        o.negotiate = Some(FORTY_EIGHT);
    });
    steps(&mut r, 5);
    assert_eq!(r.out.with(|o| o.format), Some(FORTY_EIGHT));
    let s = r.out.samples();
    assert_eq!(s.len(), 4 * 2 * 101);
    assert_eq!(s[..], crate::beeps(FORTY_EIGHT)[..s.len()]);
}

#[test]
fn a_stream_at_zero_volume_is_playing_but_not_audible() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let _p = r.stream(start(raw_le(), true), &long(4), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    assert!(r.status.stream_audible.load(Relaxed));
    r.cmd(PlayerCommand::Volume(MUTE));
    r.engine.step();
    assert!(r.status.stream_playing.load(Relaxed));
    assert!(!r.status.stream_audible.load(Relaxed));
    r.cmd(PlayerCommand::Volume(Gain { left: 0, right: 1 }));
    r.engine.step();
    assert!(r.status.stream_audible.load(Relaxed));
    r.cmd(PlayerCommand::Pause);
    r.engine.step();
    assert!(!r.status.stream_audible.load(Relaxed));
}

#[test]
fn stream_playing_is_off_when_idle_paused_or_starved() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.engine.step();
    assert!(!r.status.stream_playing.load(Relaxed));
    let _p = r.stream(start(raw_le(), true), &long(4), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    assert!(r.status.stream_playing.load(Relaxed));
    r.cmd(PlayerCommand::Pause);
    r.engine.step();
    assert!(!r.status.stream_playing.load(Relaxed));
}

/// A stream that ran dry after 40 000 bytes, with the alarm sound started since. 100 ms have to
/// be queued again before it plays: 17 640 bytes.
fn dry_under_the_alarm_sound(data: &[u8]) -> (Rig, StreamProducer) {
    let cfg = EngineConfig {
        restart_ms: 100,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let p = r
        .stream(start(raw_le(), true), &data[..40_000], true)
        .unwrap();
    r.until(&PlayerEvent::StreamStarved);
    assert_eq!(r.out.samples(), pcm::s16le(&data[..40_000]));
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    steps(&mut r, 50);
    assert!(!r.status.stream_audible.load(Relaxed));
    (r, p)
}

/// The alarm sound had the output up to now; the stream has it from here to its end.
fn rest_of_the_stream(r: &mut Rig) -> Vec<i32> {
    assert!(r.out.samples().ends_with(&[LEVEL / 2; 1000]));
    r.out.with(|o| o.samples.clear());
    r.cmd(PlayerCommand::StopLocal);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.status.starvations.load(Relaxed), 1);
    r.out.samples()
}

#[test]
fn a_dry_stream_is_audible_again_under_the_alarm_sound_once_restart_ms_is_queued() {
    let data = long(2);
    let (mut r, mut p) = dry_under_the_alarm_sound(&data);
    p.write_all(&data[40_000..50_000]).unwrap();
    steps(&mut r, 50);
    assert!(!r.status.stream_audible.load(Relaxed), "below restart_ms");
    p.write_all(&data[50_000..70_000]).unwrap();
    steps(&mut r, 50);
    assert!(r.status.stream_audible.load(Relaxed), "the alarm waits on");
    drop(p);
    assert_eq!(
        rest_of_the_stream(&mut r),
        pcm::s16le(&data[40_000..70_000])
    );
}

#[test]
fn the_short_end_of_a_dry_stream_is_audible_under_the_alarm_sound() {
    let data = long(2);
    let (mut r, mut p) = dry_under_the_alarm_sound(&data);
    p.write_all(&data[40_000..50_000]).unwrap();
    steps(&mut r, 50);
    assert!(!r.status.stream_audible.load(Relaxed), "more may come");
    drop(p);
    steps(&mut r, 50);
    assert!(r.status.stream_audible.load(Relaxed), "nothing more comes");
    assert_eq!(
        rest_of_the_stream(&mut r),
        pcm::s16le(&data[40_000..50_000])
    );
}

#[test]
fn a_dry_stream_that_ends_with_nothing_left_stays_silent_under_the_alarm_sound() {
    let (mut r, p) = dry_under_the_alarm_sound(&long(2));
    drop(p);
    steps(&mut r, 50);
    assert!(!r.status.stream_playing.load(Relaxed));
    assert_eq!(rest_of_the_stream(&mut r), [0; 0]);
}

#[test]
fn a_stream_back_under_the_alarm_sound_can_be_paused_and_replaced() {
    let data = long(2);
    let (mut r, mut p) = dry_under_the_alarm_sound(&data);
    p.write_all(&data[40_000..70_000]).unwrap();
    steps(&mut r, 50);
    r.cmd(PlayerCommand::Pause);
    steps(&mut r, 1);
    assert!(!r.status.stream_audible.load(Relaxed), "paused");
    r.cmd(PlayerCommand::Unpause { at: None });
    steps(&mut r, 1);
    assert!(r.status.stream_audible.load(Relaxed), "resumed");
    r.cmd(PlayerCommand::Stop);
    steps(&mut r, 1);
    assert!(!r.status.stream_audible.load(Relaxed), "stopped");
    r.stream(start(raw_le(), true), &data[..10_000], false);
    steps(&mut r, 50);
    assert!(r.status.stream_audible.load(Relaxed), "a new stream");
    assert_eq!(rest_of_the_stream(&mut r), pcm::s16le(&data[..10_000]));
}

#[test]
fn sound_files_decode_whole() {
    for bytes in [WAV, FLAC, AIFF, MP3] {
        let (format, samples) = decode_sound(bytes, bytes.len(), 1 << 20).unwrap();
        assert_eq!(format.rate, 44_100);
        assert_eq!(format.channels, 2);
        assert!(samples.len() > 1000);
    }
    let (_, wav) = decode_sound(WAV, WAV.len(), 1 << 20).unwrap();
    assert_eq!(&wav[..], &pcm::s16le(RAW)[..]);
}

#[test]
fn sound_buffer_is_sized_from_the_header_up_to_the_cap() {
    assert_eq!(crate::sound::room(Some(441), 2, 1 << 20), 882);
    assert_eq!(crate::sound::room(Some(1 << 30), 2, 1000), 1000);
    assert_eq!(crate::sound::room(Some(u64::MAX), 2, 1000), 1000);
    assert_eq!(crate::sound::room(None, 2, 1000), 1000);
}

#[test]
fn sound_file_is_cut_at_whole_frames() {
    let (_, s) = decode_sound(WAV, WAV.len(), 1001).unwrap();
    assert_eq!(s.len(), 1000);
}

#[test]
fn bad_sound_files_are_errors() {
    let text = b"not a sound at all, just text";
    assert!(decode_sound(&b""[..], 0, 100).is_err());
    assert!(decode_sound(&text[..], text.len(), 100).is_err());
    assert!(decode_sound(&WAV[..44], 44, 100).is_err(), "header only");
}

const LOUDER: Gain = Gain {
    left: 0x6000,
    right: 0x6000,
};
const QUIETER: Gain = Gain {
    left: 0x2000,
    right: 0x2000,
};

fn at_gain(g: Gain) -> i32 {
    ((i64::from(LEVEL) * i64::from(g.left)) >> 16) as i32
}

/// The largest step between two samples of the same channel, `ch` of them.
fn largest_step(s: &[i32], ch: usize) -> i32 {
    let steps = s.windows(ch + 1).map(|w| (w[ch] - w[0]).abs());
    steps.max().unwrap()
}

/// The largest step the music makes at 44.1 kHz for the same change of its volume.
fn music_step(from: Gain, to: Gain) -> i32 {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let bytes = 0x4000i16.to_le_bytes().repeat(100_000);
    let _p = r.stream(start(raw_le(), true), &bytes, true);
    r.cmd(PlayerCommand::Volume(from));
    r.until(&PlayerEvent::TrackStarted);
    steps(&mut r, 2);
    r.cmd(PlayerCommand::Volume(to));
    let before = r.out.samples().len();
    steps(&mut r, 4);
    let s = r.out.samples()[before..].to_vec();
    assert_eq!(s.last(), Some(&at_gain(to)));
    largest_step(&s, 2)
}

#[test]
fn an_alarm_sound_turned_while_it_plays_goes_on_without_a_step_the_music_would_not_make() {
    for to in [LOUDER, QUIETER, MUTE] {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        let start = Gain {
            left: 0x4000,
            right: 0x4000,
        };
        r.cmd(PlayerCommand::PlayLocal(sound(
            44_100,
            1,
            vec![LEVEL; 1000],
            start,
            Duration::ZERO,
        )));
        r.engine.step();
        let before = r.out.samples().len();
        assert_eq!(r.out.samples()[before - 1], at_gain(start));
        r.cmd(PlayerCommand::LocalVolume(to));
        r.engine.step();
        let s = r.out.samples()[before - 1..].to_vec();
        assert_ne!(s[1], s[0], "heard from the next sample");
        // 20 ms, as for the music.
        assert_eq!(s[882], at_gain(to));
        assert!(s[882..].iter().all(|&v| v == at_gain(to)));
        // The gain is reached within the time, so its step is rounded up, by one unit at most.
        let unit = LEVEL >> 16;
        assert!(
            largest_step(&s, 1) <= music_step(start, to) + unit,
            "{to:?}"
        );
    }
}

#[test]
fn an_alarm_sound_turned_while_it_plays_does_not_start_again() {
    let samples: Vec<i32> = (1..=4000).map(|i| i << 16).collect();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::PlayLocal(sound(
        44_100,
        1,
        samples.clone(),
        HALF,
        Duration::ZERO,
    )));
    r.engine.step();
    r.cmd(PlayerCommand::LocalVolume(Gain::UNITY));
    r.engine.step();
    r.engine.step();
    let s = r.out.samples();
    assert!(s.len() > 2000 && s.len() <= 4000);
    let end = s.len() - 100;
    assert_eq!(s[end..], samples[end..s.len()]);
}

#[test]
fn an_alarm_sound_turned_during_its_rise_ends_it_at_the_new_volume() {
    let rising = || {
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        r.cmd(PlayerCommand::PlayLocal(sound(
            1000,
            1,
            vec![LEVEL; 1000],
            HALF,
            Duration::from_secs(4),
        )));
        r.engine.step();
        let reached = r.out.samples().len();
        assert_eq!(reached, 1024);
        r
    };
    for (to, over) in [
        // Louder or not than its end, the rise takes the time it had left.
        (Gain::UNITY, 3990..=4000),
        (LOUDER, 3990..=4000),
        // Already louder than that: heard now.
        (
            Gain {
                left: 0x1000,
                right: 0x1000,
            },
            1024..=1024 + 20,
        ),
    ] {
        let mut r = rising();
        r.cmd(PlayerCommand::LocalVolume(to));
        steps(&mut r, 5);
        let s = r.out.samples();
        let end = s.iter().rposition(|&v| v != at_gain(to)).unwrap() + 1;
        assert!(over.contains(&end), "{to:?}: over after {end}");
        let after = &s[1023..];
        let up = after[1] > after[0];
        assert!(
            after
                .windows(2)
                .all(|w| w[0] == w[1] || (w[1] > w[0]) == up)
        );
    }
}

const RISE: Duration = Duration::from_secs(20);
/// How long before its end, as a part of a second, a rise must still be under it.
const EARLY: usize = 100;

/// The same gain on both sides.
fn both(g: u32) -> Gain {
    Gain { left: g, right: g }
}

/// An alarm sound that rises to `to` for 20 s.
fn long_rise(rate: u32, to: Gain) -> Rig {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::PlayLocal(sound(
        rate,
        1,
        vec![LEVEL; 1000],
        to,
        RISE,
    )));
    r
}

fn play_to(r: &mut Rig, frames: usize) {
    while r.out.with(|o| o.samples.len()) < frames {
        r.engine.step();
    }
}

#[test]
fn an_alarm_sound_rises_for_its_whole_length_at_any_volume_and_rate() {
    // The gains of the volumes 10, 50 and 100.
    for g in [369, 3685, 0x1_0000] {
        for rate in [8000, 44_100, 96_000] {
            let mut r = long_rise(rate, both(g));
            let end = rate as usize * 20;
            play_to(&mut r, end + 1);
            let s = r.out.samples();
            let top = at_gain(both(g));
            let reached = s.iter().position(|&v| v == top).unwrap();
            let case = format!("gain {g} at {rate} Hz: reached after {reached} of {end}");
            assert!(s[end - rate as usize / EARLY] < top, "{case}");
            assert!(s[end..].iter().all(|&v| v == top), "{case}");
            assert!(s.windows(2).all(|w| w[1] >= w[0]), "{case}: went back");
            let half = s[end / 2];
            assert!((half - top / 2).abs() <= top / 100, "{case}: {half} midway");
        }
    }
}

#[test]
fn an_alarm_sound_turned_in_the_middle_of_a_long_rise_keeps_its_end() {
    let second = 44_100;
    let mut r = long_rise(44_100, both(3685));
    // Up twice, then down to a volume still above the one reached.
    for (at, to) in [(8, 4914), (9, 6554), (10, 3685)] {
        play_to(&mut r, at * second);
        r.cmd(PlayerCommand::LocalVolume(both(to)));
    }
    play_to(&mut r, 21 * second);
    let s = r.out.samples();
    let (top, end) = (at_gain(both(3685)), 20 * second);
    assert!(s[end - second / EARLY] < top);
    assert!(s[end..].iter().all(|&v| v == top));
    assert!(s.windows(2).all(|w| w[1] >= w[0]), "went back");
    assert!(largest_step(&s, 1) <= LEVEL >> 16, "a step is heard");

    // Down under the volume reached: heard within 20 ms, and the rise is over.
    let mut r = long_rise(44_100, both(3685));
    play_to(&mut r, 10 * second);
    let at = r.out.with(|o| o.samples.len());
    r.cmd(PlayerCommand::LocalVolume(both(1000)));
    play_to(&mut r, 11 * second);
    let s = r.out.samples();
    let low = at_gain(both(1000));
    assert!(s[at - 1] > low);
    assert!(s[at + second / 50..].iter().all(|&v| v == low));
}

/// The device is missing for longer than a rise, then back; `asked` comes meanwhile.
fn away(r: &mut Rig, clock: &FakeClock, asked: Option<PlayerCommand>) {
    let pass = |r: &mut Rig| {
        for _ in 0..60 {
            r.engine.step();
            clock.advance(Duration::from_millis(500));
        }
    };
    let before = r.out.with(|o| {
        o.absent = true;
        o.failing_writes = usize::from(o.format.is_some());
        o.samples.len()
    });
    pass(r);
    assert!(r.status.output_missing.load(Relaxed));
    if let Some(asked) = asked {
        r.cmd(asked);
        pass(r);
    }
    assert_eq!(r.out.with(|o| o.samples.len()), before);
    r.out.with(|o| o.absent = false);
    // Past any wait between two tries.
    clock.advance(Duration::from_secs(60));
}

#[test]
fn an_alarm_sound_whose_device_is_missing_at_its_start_rises_whole_once_it_is_back() {
    let second = 44_100;
    let end = 20 * second;
    for turned in [None, Some(6554), Some(1000)] {
        let (mut r, clock) = clocked(0);
        r.cmd(PlayerCommand::PlayLocal(sound(
            44_100,
            1,
            vec![LEVEL; 1000],
            both(3685),
            RISE,
        )));
        away(
            &mut r,
            &clock,
            turned.map(|g| PlayerCommand::LocalVolume(both(g))),
        );
        play_to(&mut r, 21 * second);
        let s = r.out.samples();
        let top = at_gain(both(turned.unwrap_or(3685)));
        assert!(s[0] <= LEVEL >> 16, "{turned:?}: starts at {}", s[0]);
        assert!(s[end - second / EARLY] < top, "{turned:?}");
        assert!(s[end..].iter().all(|&v| v == top), "{turned:?}");
        assert!(s.windows(2).all(|w| w[1] >= w[0]), "{turned:?}: went back");
        assert!(largest_step(&s, 1) <= LEVEL >> 16, "{turned:?}");
    }
}

#[test]
fn an_alarm_sound_whose_device_goes_during_its_rise_goes_on_from_the_level_reached() {
    let second = 44_100;
    let end = 20 * second;
    // The chunk the device refused is not heard, and the rise is that much further.
    let chunk = EngineConfig::default().chunk_frames;
    let refused = at_gain(both(3685)) / (end / chunk) as i32;
    for turned in [None, Some(6554)] {
        let (mut r, clock) = clocked(0);
        r.cmd(PlayerCommand::PlayLocal(sound(
            44_100,
            1,
            vec![LEVEL; 1000],
            both(3685),
            RISE,
        )));
        play_to(&mut r, 8 * second);
        away(
            &mut r,
            &clock,
            turned.map(|g| PlayerCommand::LocalVolume(both(g))),
        );
        play_to(&mut r, 21 * second);
        let s = r.out.samples();
        let top = at_gain(both(turned.unwrap_or(3685)));
        assert!(s[end - chunk - second / EARLY] < top, "{turned:?}");
        assert!(s[end..].iter().all(|&v| v == top), "{turned:?}");
        assert!(s.windows(2).all(|w| w[1] >= w[0]), "{turned:?}: went back");
        let step = largest_step(&s, 1);
        assert!(step <= refused + (LEVEL >> 15), "{turned:?}: {step}");
    }
}

#[test]
fn a_volume_turned_while_the_device_is_missing_is_that_of_the_alarm_sound_once_back() {
    let second = 44_100;
    for turned in [1000, 6554] {
        let (mut r, clock) = clocked(0);
        r.cmd(PlayerCommand::PlayLocal(sound(
            44_100,
            1,
            vec![LEVEL; 1000],
            both(3685),
            Duration::ZERO,
        )));
        play_to(&mut r, second);
        let at = r.out.with(|o| o.samples.len());
        away(
            &mut r,
            &clock,
            Some(PlayerCommand::LocalVolume(both(turned))),
        );
        play_to(&mut r, 2 * second);
        let s = r.out.samples();
        let (from, to) = (at_gain(both(3685)), at_gain(both(turned)));
        assert!(s[..at].iter().all(|&v| v == from));
        assert!(s[at + second / 50..].iter().all(|&v| v == to), "{turned}");
        // The step is rounded up, by one unit at most.
        let most = music_step(both(3685), both(turned)) + (LEVEL >> 16);
        let step = largest_step(&s, 1);
        assert!(step <= most, "{turned}: {step} for {most}");
    }
}

#[test]
fn the_built_in_sound_played_in_place_of_a_refused_one_rises_for_the_same_time() {
    let peak = |s: &[i32]| s.iter().map(|v| i64::from(*v).abs()).max().unwrap();
    for refused in [8000, 96_000] {
        let mut out = MemoryOutput::new();
        out.rates = vec![44_100];
        let mut r = rig(EngineConfig::default(), out);
        r.cmd(PlayerCommand::PlayLocal(sound(
            refused,
            1,
            vec![LEVEL; 1000],
            Gain::UNITY,
            RISE,
        )));
        let second = 44_100 * 2;
        play_to(&mut r, 21 * second);
        let s = r.out.samples();
        let whole = &s[20 * second..21 * second];
        let half = peak(&s[10 * second..11 * second]) * 100 / peak(whole);
        assert!((50..=53).contains(&half), "from {refused} Hz: {half} %");
        let last = peak(&s[19 * second..20 * second]) * 100 / peak(whole);
        assert!((95..=98).contains(&last), "from {refused} Hz: {last} %");
        let full = crate::beeps(stereo(44_100));
        assert!(*whole == full[..], "from {refused} Hz: not at its end");
    }
}

#[test]
fn a_notch_with_no_alarm_sound_leaves_the_music() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::LocalVolume(MUTE));
    r.stream(start(raw_le(), true), &RAW[..4000], false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[..4000]));
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    let before = r.out.samples().len();
    steps(&mut r, 1);
    assert_eq!(r.out.samples()[before], LEVEL / 2, "nor the next one");
}

fn mixer_rig() -> Rig {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    rig(EngineConfig::default(), out)
}

#[test]
fn of_volumes_in_a_row_only_the_last_is_written_and_the_other_commands_keep_their_place() {
    let r = mixer_rig();
    let (tx, rx) = sync_channel(16);
    let volume = |g| PlayerCommand::Volume(both(g));
    for cmd in [
        volume(1),
        volume(2),
        PlayerCommand::PlayLocal(dc(1000)),
        volume(3),
        volume(4),
        PlayerCommand::StopLocal,
        volume(5),
        volume(6),
    ] {
        tx.send(EngineCommand::Player(cmd)).unwrap();
    }
    drop(tx);
    let out = r.out.clone();
    r.engine.run(&rx);
    assert_eq!(
        out.with(|o| o.volumes.clone()),
        [both(2), Gain::UNITY, both(4), both(6)]
    );
}

#[test]
fn an_equal_volume_is_written_again_only_after_a_failure() {
    let mut r = mixer_rig();
    r.cmd(PlayerCommand::Volume(both(7)));
    r.cmd(PlayerCommand::Volume(both(7)));
    assert_eq!(r.out.with(|o| o.volumes.clone()), [both(7)]);
    r.out.with(|o| o.failing_volumes = 1);
    r.cmd(PlayerCommand::Volume(both(8)));
    r.cmd(PlayerCommand::Volume(both(8)));
    r.cmd(PlayerCommand::Volume(both(8)));
    assert_eq!(
        r.out.with(|o| o.volumes.clone()),
        [both(7), both(8), both(8)]
    );
}

const SECOND: Duration = Duration::from_secs(1);
const SPLIT: Duration = Duration::from_millis(100);

/// Music at volume 7, then an alarm sound whose hardware volume refuses `failing` times.
fn ring_refused(failing: usize) -> (Rig, Arc<FakeClock>) {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let (mut r, clock) = clocked_with(EngineConfig::default(), out);
    r.cmd(PlayerCommand::Volume(both(7)));
    r.out.with(|o| o.failing_volumes = failing);
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    r.engine.step();
    (r, clock)
}

/// Plays for `time`; returns when the hardware volume was asked for, from the call.
fn asked_during(r: &mut Rig, clock: &FakeClock, time: Duration) -> Vec<Duration> {
    let count = |r: &Rig| r.out.with(|o| o.volumes.len());
    let mut asked = Vec::new();
    let mut at = Duration::ZERO;
    while at < time {
        let (volumes, samples) = (count(r), r.out.samples().len());
        r.engine.step();
        assert!(r.out.samples().len() > samples, "silent at {at:?}");
        asked.extend(vec![at; count(r) - volumes]);
        clock.advance(SPLIT);
        at += SPLIT;
    }
    asked
}

fn told(lines: &[Line]) -> Vec<Level> {
    let lines = about(lines, "hardware volume");
    lines.iter().map(|l| l.level).collect()
}

#[test]
fn a_hardware_volume_that_refuses_is_tried_again_while_the_alarm_sound_plays() {
    let (_, lines) = logged(|| {
        // Refused at the start, at the open and once more.
        let (mut r, clock) = ring_refused(3);
        assert_eq!(
            asked_during(&mut r, &clock, 5 * SECOND),
            [SECOND, 2 * SECOND]
        );
        assert_eq!(last_volume(&r), Gain::UNITY);
        assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 0));
        let s = r.out.samples();
        assert!(s.iter().all(|&v| v == LEVEL / 2), "above its own level");
        r.cmd(PlayerCommand::StopLocal);
        assert_eq!(last_volume(&r), both(7));
        assert!(!r.out.with(|o| o.volume_failed), "the music has no mixer");
    });
    assert_eq!(told(&lines), [Level::WARN, Level::INFO]);
}

#[test]
fn a_hardware_volume_that_always_refuses_is_told_once_and_tried_once_a_second() {
    let (_, lines) = logged(|| {
        let (mut r, clock) = ring_refused(usize::MAX);
        let asked = asked_during(&mut r, &clock, 10 * SECOND);
        assert_eq!(asked, (1..10).map(|n| n * SECOND).collect::<Vec<_>>());
        // Another sound over this one.
        r.cmd(PlayerCommand::PlayLocal(dc(500)));
        let asked = asked_during(&mut r, &clock, 2 * SECOND);
        assert_eq!(asked, [SECOND]);
    });
    assert_eq!(told(&lines), [Level::WARN]);
}

/// The time of `clock`, and of the hardware volumes asked of `out`: each takes the next of
/// `took`, then the last one.
struct SlowMixer {
    clock: Arc<FakeClock>,
    out: MemoryOutput,
    took: Vec<Duration>,
}

impl Clock for SlowMixer {
    fn now(&self) -> SystemTime {
        self.clock.now()
    }

    fn monotonic(&self) -> Instant {
        let asked = self.out.with(|o| o.volumes.len());
        let last = self.took.iter().rev().take(1).cycle();
        let took = self.took.iter().chain(last).take(asked);
        self.clock.monotonic() + took.sum::<Duration>()
    }
}

/// An alarm sound alone, whose hardware volume always refuses.
fn ring_refused_in(took: &[Duration]) -> (Rig, Arc<FakeClock>) {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    out.with(|o| o.failing_volumes = usize::MAX);
    let (mut r, clock) = clocked_with(EngineConfig::default(), out);
    r.engine = r.engine.with_clock(Arc::new(SlowMixer {
        clock: clock.clone(),
        out: r.out.clone(),
        took: took.to_vec(),
    }));
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    r.engine.step();
    (r, clock)
}

#[test]
fn a_hardware_volume_slow_to_refuse_does_not_cut_the_alarm_sound_again() {
    let (_, lines) = logged(|| {
        let (mut r, clock) = ring_refused_in(&[10 * SECOND]);
        let start = r.out.with(|o| o.volumes.len());
        assert_eq!(start, 2, "at the start and at the open");
        let asked = asked_during(&mut r, &clock, 60 * SECOND);
        assert!(asked.is_empty(), "{} more tries in a minute", asked.len());
        // The output opened again may have another mixer.
        r.out.with(|o| {
            o.failing_writes = 1;
            o.failing_volumes = 0;
        });
        r.engine.step();
        clock.advance(60 * SECOND);
        asked_during(&mut r, &clock, SECOND);
        assert_eq!(r.out.with(|o| (o.opens, o.volumes.len())), (2, start + 1));
    });
    assert_eq!(told(&lines), [Level::WARN, Level::WARN, Level::INFO]);
    let lines = about(&lines, "hardware volume");
    assert_eq!(lines[0].field("took"), Some("10s"));
    assert!(lines[0].message.contains("not asked again"));
}

#[test]
fn a_hardware_volume_is_asked_again_up_to_its_first_slow_refusal() {
    let fast = Duration::from_millis(200);
    let slow = fast + Duration::from_millis(1);
    let (_, lines) = logged(|| {
        let (mut r, clock) = ring_refused_in(&[fast, fast, fast, slow]);
        let asked = asked_during(&mut r, &clock, 10 * SECOND);
        assert_eq!(asked.len(), 2, "{asked:?}");
    });
    assert_eq!(told(&lines), [Level::WARN, Level::WARN]);
    let lines = about(&lines, "hardware volume");
    assert!(!lines[0].message.contains("not asked again"));
    assert!(lines[1].message.contains("not asked again"));
}

#[test]
fn an_output_without_a_hardware_volume_is_not_asked_again() {
    let (_, lines) = logged(|| {
        let (mut r, clock) = clocked(0);
        r.cmd(PlayerCommand::PlayLocal(dc(1000)));
        r.engine.step();
        assert!(asked_during(&mut r, &clock, 5 * SECOND).is_empty());
    });
    assert!(told(&lines).is_empty());
}

#[test]
fn an_alarm_sound_stopped_while_its_hardware_volume_refuses_leaves_the_music_in_software() {
    let (_, lines) = logged(|| {
        let (mut r, clock) = ring_refused(usize::MAX);
        asked_during(&mut r, &clock, 3 * SECOND);
        r.cmd(PlayerCommand::StopLocal);
        assert_eq!(last_volume(&r), both(7));
        assert!(r.out.with(|o| o.volume_failed));
        let asked = r.out.with(|o| o.volumes.len());
        for _ in 0..50 {
            r.engine.step();
            clock.advance(SPLIT);
        }
        assert_eq!(r.out.with(|o| o.volumes.len()), asked);
    });
    assert_eq!(told(&lines), [Level::WARN]);
}

#[test]
fn a_hardware_volume_given_up_for_the_music_is_tried_again_for_the_alarm_sound() {
    let mut r = mixer_rig();
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    r.engine.step();
    r.cmd(PlayerCommand::StopLocal);
    r.out.with(|o| o.failing_volumes = 1);
    r.cmd(PlayerCommand::Volume(both(7)));
    assert!(r.out.with(|o| o.volume_failed));
    // In the format already open: no open tries the volume again.
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    assert!(!r.out.with(|o| o.volume_failed));
    assert_eq!(last_volume(&r), Gain::UNITY);
}
