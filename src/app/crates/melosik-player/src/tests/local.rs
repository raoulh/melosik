use super::*;
use std::sync::atomic::Ordering::Relaxed;

use melosik_core::LocalSound;
use melosik_hal::OutputFormat;

use crate::decode_sound;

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
fn alarm_sound_output_failures_are_retried_without_an_output_error() {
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
    assert!(r.events.try_iter().next().is_none());
}

#[test]
fn alarm_sound_in_a_refused_format_is_retried_without_an_output_error() {
    let mut out = MemoryOutput::new();
    out.rates = vec![48_000];
    let cfg = EngineConfig {
        reopen_ms: 0,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    r.cmd(PlayerCommand::PlayLocal(dc(1000)));
    let step = r.engine.step();
    assert!(matches!(step, Step::Idle(_)));
    steps(&mut r, 3);
    assert!(r.out.samples().is_empty());
    assert!(r.events.try_iter().next().is_none());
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
        let (format, samples) = decode_sound(bytes, usize::MAX).unwrap();
        assert_eq!(format.rate, 44_100);
        assert_eq!(format.channels, 2);
        assert!(samples.len() > 1000);
    }
    let (_, wav) = decode_sound(WAV, usize::MAX).unwrap();
    assert_eq!(&wav[..], &pcm::s16le(RAW)[..]);
}

#[test]
fn sound_file_is_cut_at_whole_frames() {
    let (_, s) = decode_sound(WAV, 1001).unwrap();
    assert_eq!(s.len(), 1000);
}

#[test]
fn bad_sound_files_are_errors() {
    assert!(decode_sound(b"", 100).is_err());
    assert!(decode_sound(b"not a sound at all, just text", 100).is_err());
    assert!(decode_sound(&WAV[..44], 100).is_err(), "header only");
}
