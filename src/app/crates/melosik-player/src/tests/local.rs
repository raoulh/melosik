use super::*;
use std::sync::atomic::Ordering::Relaxed;

use melosik_core::LocalSound;
use melosik_hal::OutputFormat;

use crate::decode_sound;
use melosik_testkit::clock::FakeClock;
use std::time::SystemTime;

const HALF: Gain = Gain {
    left: 0x8000,
    right: 0x8000,
};
const MUTE: Gain = Gain { left: 0, right: 0 };
const LEVEL: i32 = 0x4000 << 16;

fn sound(rate: u32, channels: u16, samples: Vec<i32>, gain: Gain, ramp: Duration) -> LocalSound {
    LocalSound {
        rate,
        channels,
        samples: samples.into(),
        gain,
        ramp,
    }
}

fn dc(frames: usize) -> LocalSound {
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
