use super::*;

use melosik_core::LocalSound;

pub(super) const HALF: u32 = 0x8000;
pub(super) const DOUBLE: u32 = 0x2_0000;

pub(super) fn with_gain(format: StreamFormat, autostart: bool, replay_gain: u32) -> StreamStart {
    StreamStart {
        replay_gain,
        ..start(format, autostart)
    }
}

pub(super) fn mono() -> StreamFormat {
    StreamFormat::Pcm(PcmParams {
        channels: Some(1),
        ..PcmParams::default()
    })
}

pub(super) fn s16(frames: &[i16]) -> Vec<u8> {
    frames.iter().flat_map(|v| v.to_le_bytes()).collect()
}

pub(super) fn halved(bytes: &[u8]) -> Vec<i32> {
    pcm::s16le(bytes).iter().map(|v| v >> 1).collect()
}

pub(super) fn started(ev: &[PlayerEvent]) -> usize {
    ev.iter()
        .filter(|e| **e == PlayerEvent::TrackStarted)
        .count()
}

#[test]
fn replay_gain_covers_its_own_track_from_its_first_frame_to_its_last() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (a, b, c) = (&RAW[..4000], &RAW[4000..8000], &RAW[8000..12000]);
    r.stream(with_gain(raw_le(), false, 0), a, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(with_gain(raw_le(), false, HALF), b, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(with_gain(raw_le(), false, 0), c, false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 3, "{ev:?}");
    let mut want = pcm::s16le(a);
    want.extend(halved(b));
    want.extend(pcm::s16le(c));
    assert_eq!(
        r.out.samples(),
        want,
        "0 is unity, the gain ends with its track"
    );
}

#[test]
fn replay_gain_is_applied_in_software_even_with_a_hardware_mixer() {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let mut r = rig(EngineConfig::default(), out);
    let quarter = Gain {
        left: 0x4000,
        right: 0x4000,
    };
    r.cmd(PlayerCommand::Volume(quarter));
    r.stream(with_gain(raw_le(), true, HALF), &RAW[..4000], false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), halved(&RAW[..4000]));
    assert_eq!(r.out.with(|o| o.volumes.last().copied()), Some(quarter));
}

#[test]
fn a_boost_clips_at_full_scale_instead_of_wrapping() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let bytes = s16(&[0x7000, -0x7000, 0x0100, -0x0100]);
    r.stream(with_gain(raw_le(), true, DOUBLE), &bytes, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(
        r.out.samples(),
        [i32::MAX, i32::MIN, 0x0200 << 16, -0x0200 << 16]
    );
}

#[test]
fn the_largest_volume_and_replay_gain_saturate_without_overflow() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.cmd(PlayerCommand::Volume(Gain {
        left: u32::MAX,
        right: u32::MAX,
    }));
    let bytes = s16(&[i16::MAX, i16::MIN, 0, 1]);
    r.stream(with_gain(raw_le(), true, u32::MAX), &bytes, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), [i32::MAX, i32::MIN, 0, i32::MAX]);
}

#[test]
fn the_alarm_sound_ignores_the_replay_gain_of_the_stream() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(with_gain(raw_le(), true, HALF), &long(4), false);
    r.until(&PlayerEvent::TrackStarted);
    let level = 0x4000 << 16;
    r.cmd(PlayerCommand::PlayLocal(LocalSound {
        rate: 22_050,
        channels: 1,
        samples: vec![level; 1000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    }));
    let before = r.out.samples().len();
    for _ in 0..3 {
        r.engine.step();
    }
    let s = r.out.samples();
    assert!(s.len() > before);
    assert!(
        s[before..].iter().all(|&v| v == level),
        "{:?}",
        &s[before..][..4]
    );
}

#[test]
fn a_format_change_lets_the_output_play_out_before_reopening() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(mono(), true), &RAW[..4000], false);
    r.out.with(|o| o.delay = 441_000);
    r.cmd(PlayerCommand::Unpause { at: None });
    let mut ev = Vec::new();
    for _ in 0..50 {
        r.engine.step();
        ev.extend(r.events.try_iter());
    }
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 0), "{ev:?}");
    assert_eq!(r.out.samples().len(), 2000);
    assert!(!ev.contains(&PlayerEvent::StreamStarved), "{ev:?}");
    r.out.with(|o| o.delay = 0);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    assert_eq!(r.out.samples().len(), 2000 + 2000);
    assert_eq!(started(&ev), 2, "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::StreamStarved), "{ev:?}");
}

#[test]
fn an_output_whose_delay_never_falls_is_reopened_after_its_length() {
    let cfg = EngineConfig {
        drain_ms: 0,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| o.delay = 1);
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(mono(), true), &RAW[..4000], false);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    assert_eq!(r.out.samples().len(), 2000 + 2000);
}

const CUT_DRAIN_MS: u32 = 1000;

fn alarm_sound(rate: u32) -> PlayerCommand {
    PlayerCommand::PlayLocal(LocalSound {
        rate,
        channels: 1,
        samples: vec![1 << 20; 1000].into(),
        gain: Gain::UNITY,
        ramp: Duration::ZERO,
    })
}

/// Starts a drain towards a mono track holding `heard`, lets `between` cut it and its deadline
/// pass, then checks that the next format change, to `next`, waits for the output again.
/// Margins hold under a loaded host: a few steps stay far below the cut drain's second, and
/// the later drain is given an hour of output delay.
fn a_later_drain_waits_again(heard: &[u8], between: impl FnOnce(&mut Rig), next: StreamFormat) {
    let cfg = EngineConfig {
        drain_ms: CUT_DRAIN_MS,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| o.delay = 1);
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(mono(), true), heard, false);
    r.cmd(PlayerCommand::Unpause { at: None });
    for _ in 0..20 {
        r.engine.step();
    }
    assert_eq!(r.out.with(|o| o.closes), 0);
    between(&mut r);
    std::thread::sleep(Duration::from_millis(u64::from(CUT_DRAIN_MS) + 100));
    if !heard.is_empty() {
        r.until(&PlayerEvent::PlaybackEnded);
    }
    let opens = r.out.with(|o| o.opens);
    r.out.with(|o| o.delay = 3600 * 44_100);
    r.stream(start(next, true), &RAW[..4000], false);
    let mut ev = Vec::new();
    for _ in 0..50 {
        r.engine.step();
        ev.extend(r.events.try_iter());
    }
    assert_eq!(r.out.with(|o| o.opens), opens, "{ev:?}");
    r.out.with(|o| o.delay = 0);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), opens + 1);
}

#[test]
fn a_drain_cut_by_the_alarm_sound_leaves_no_deadline_to_the_next_one() {
    a_later_drain_waits_again(
        &RAW[..4000],
        |r| {
            r.cmd(alarm_sound(22_050));
            for _ in 0..3 {
                r.engine.step();
            }
            r.cmd(PlayerCommand::StopLocal);
        },
        raw_le(),
    );
}

// The output stays open in the format of the sound for the empty track: no stream write
// follows the alarm.
#[test]
fn a_drain_cut_by_an_alarm_sound_in_the_target_format_leaves_no_deadline() {
    a_later_drain_waits_again(
        &[],
        |r| {
            r.cmd(alarm_sound(44_100));
            for _ in 0..3 {
                r.engine.step();
            }
            r.cmd(PlayerCommand::StopLocal);
            for _ in 0..3 {
                r.engine.step();
            }
        },
        raw_le(),
    );
}

#[test]
fn a_drain_cut_by_a_replacing_stream_leaves_no_deadline_to_the_next_one() {
    a_later_drain_waits_again(
        &RAW[..4000],
        |r| {
            r.stream(start(raw_le(), true), &RAW[..4000], false);
        },
        mono(),
    );
}

#[test]
fn tracks_of_one_format_share_the_open_output_without_waiting_for_it() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.out.with(|o| o.delay = 441_000);
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(raw_le(), true), &RAW[4000..8000], false);
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 2, "{ev:?}");
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 0));
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[..8000]));
}

#[test]
fn elapsed_time_restarts_from_zero_at_the_boundary() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), false), &RAW[..8000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(raw_le(), true), &RAW[8000..12000], false);
    r.cmd(PlayerCommand::Unpause { at: None });
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(
        EngineStatus::get(&r.status.elapsed_ms),
        1000 * 1000 / 44_100
    );
}
