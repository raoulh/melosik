use super::*;

/// One DC sample at gain 1.0, as the engine writes it (16-bit source widened to 32 bits).
const FULL: i64 = 0x4000 << 16;

fn dc() -> Vec<u8> {
    std::iter::repeat_n([0x00, 0x40], 2 * 22_050)
        .flatten()
        .collect()
}

fn gain(g: u32) -> Gain {
    Gain { left: g, right: g }
}

fn scaled(g: u32) -> i32 {
    i32::try_from((FULL * i64::from(g)) >> 16).unwrap()
}

fn left(samples: &[i32]) -> Vec<i32> {
    samples.iter().step_by(2).copied().collect()
}

/// Plays a DC stream; `first` is set before playback, `then` once the first chunk is out.
fn dc_run(cfg: EngineConfig, first: Gain, then: Gain) -> Vec<i32> {
    let mut r = rig(cfg, MemoryOutput::new());
    r.cmd(PlayerCommand::Volume(first));
    let p = r.stream(start(raw_le(), true), &dc(), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Volume(then));
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    r.out.samples()
}

fn starts(events: &[PlayerEvent]) -> usize {
    events
        .iter()
        .filter(|e| **e == PlayerEvent::TrackStarted)
        .count()
}

#[test]
fn inv_volume_decreasing_ramp_is_monotone_and_lands_on_the_target() {
    let s = dc_run(EngineConfig::default(), Gain::UNITY, gain(0x4000));
    let l = left(&s);
    let first_change = l.iter().position(|&v| i64::from(v) != FULL).unwrap();
    let ramp = &l[first_change..];
    assert!(ramp.windows(2).all(|w| w[1] <= w[0]), "not monotone");
    let biggest = ramp.windows(2).map(|w| w[0] - w[1]).max().unwrap();
    assert!(
        i64::from(biggest) <= FULL * 3 / 4 / 800,
        "jump of {biggest}"
    );
    assert!(biggest > 0);
    assert_eq!(*l.last().unwrap(), scaled(0x4000));
    assert_eq!(*s.last().unwrap(), scaled(0x4000));
}

#[test]
fn inv_volume_change_smaller_than_the_ramp_length_still_arrives() {
    let down = dc_run(EngineConfig::default(), Gain::UNITY, gain(0xFF9C));
    assert_eq!(*down.last().unwrap(), scaled(0xFF9C));
    assert!(left(&down).windows(2).all(|w| w[1] <= w[0]));
    // A 100 unit change moves one unit (0x4000 here) per frame, not all at once.
    let ramp: Vec<i32> = left(&down)
        .into_iter()
        .filter(|&v| v < FULL as i32 && v > scaled(0xFF9C))
        .collect();
    assert!(ramp.len() >= 90, "ramp of {} frames", ramp.len());
    assert!(ramp.windows(2).all(|w| w[0] - w[1] <= 0x4000));
    let up = dc_run(EngineConfig::default(), gain(0xFF9C), Gain::UNITY);
    assert_eq!(up[0], scaled(0xFF9C));
    assert_eq!(*up.last().unwrap(), FULL as i32);
    assert!(left(&up).windows(2).all(|w| w[1] >= w[0]));
}

#[test]
fn inv_volume_retargeted_mid_ramp_continues_from_the_current_gain() {
    let cfg = EngineConfig {
        chunk_frames: 64,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let p = r.stream(start(raw_le(), true), &dc(), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Volume(gain(0)));
    for _ in 0..5 {
        r.engine.step();
    }
    r.cmd(PlayerCommand::Volume(Gain::UNITY));
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let l = left(&r.out.samples());
    // The first ramp moves 65536/882 = 74 gain units per frame; no step may exceed it.
    let biggest = l.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap();
    assert!(i64::from(biggest) <= 75 * 0x4000, "jump of {biggest}");
    let lowest = i64::from(*l.iter().min().unwrap());
    assert!(lowest > FULL / 2 && lowest < FULL, "lowest {lowest}");
    assert_eq!(i64::from(*l.last().unwrap()), FULL);
}

#[test]
fn inv_volume_set_while_paused_applies_at_once_on_resume() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r.stream(start(raw_le(), true), &dc(), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    let held = r.out.samples().len();
    r.cmd(PlayerCommand::Volume(gain(0x8000)));
    for _ in 0..5 {
        r.engine.step();
    }
    assert_eq!(r.out.samples().len(), held);
    r.cmd(PlayerCommand::Unpause { at: None });
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let after = &r.out.samples()[held..];
    assert!(!after.is_empty());
    assert!(after.iter().all(|&v| i64::from(v) == FULL / 2));
}

#[test]
fn inv_hardware_mixer_leaves_the_samples_untouched_through_a_volume_change() {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let mut r = rig(EngineConfig::default(), out);
    let p = r.stream(start(raw_le(), true), &dc(), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Volume(gain(0x2000)));
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert!(r.out.samples().iter().all(|&v| i64::from(v) == FULL));
}

#[test]
fn inv_flush_during_starvation_resets_the_starvation_state() {
    let cfg = EngineConfig {
        output_buffer_bytes: 64 * 1024,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let (mut p, c) = stream_ring(1024);
    r.engine
        .handle(EngineCommand::Stream(start(raw_le(), true), c));
    p.write_all(&RAW[..1024]).unwrap();
    r.until(&PlayerEvent::StreamStarved);
    r.cmd(PlayerCommand::Flush);
    assert!(p.is_abandoned());
    let played = r.out.samples().len();

    let (mut p2, c2) = stream_ring(1024);
    r.engine
        .handle(EngineCommand::Stream(start(raw_le(), true), c2));
    p2.write_all(&RAW[2048..3072]).unwrap();
    let ev = r.until(&PlayerEvent::StreamStarved);
    let starved = ev
        .iter()
        .filter(|e| **e == PlayerEvent::StreamStarved)
        .count();
    assert_eq!(starved, 1);
    assert_eq!(EngineStatus::get(&r.status.starvations), 2);
    assert_eq!(
        r.out.samples()[played..],
        pcm::s16le(&RAW[2048..3072])[..],
        "only the new stream is played"
    );
}

#[test]
fn inv_flush_drops_the_boundaries_of_the_queued_streams() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), false), &RAW[..4000], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(raw_le(), false), &RAW[4000..8000], false);
    r.cmd(PlayerCommand::Flush);
    r.stream(start(raw_le(), true), &RAW[8000..12_000], false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(starts(&ev), 1, "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[8000..12_000]));
}

#[test]
fn inv_stop_after_pause_then_a_new_stream_plays_from_scratch() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let p = r.stream(start(raw_le(), true), &long(4), true).unwrap();
    r.until(&PlayerEvent::TrackStarted);
    r.cmd(PlayerCommand::Pause);
    r.cmd(PlayerCommand::Stop);
    r.engine.step();
    assert!(p.is_abandoned());
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 1));
    let played = r.out.samples().len();

    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(starts(&ev), 1, "{ev:?}");
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    assert_eq!(r.out.samples()[played..], pcm::s16le(RAW)[..]);
}

#[test]
fn inv_output_queue_stays_bounded_across_repeated_flushes() {
    let cfg = EngineConfig {
        output_buffer_bytes: 40_000,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    for _ in 0..4 {
        let p = r.stream(start(raw_le(), false), &long(4), true).unwrap();
        for _ in 0..40 {
            r.engine.step();
            assert!(EngineStatus::get(&r.status.output_fill) <= 40_000);
        }
        assert!(EngineStatus::get(&r.status.output_fill) > 30_000);
        r.cmd(PlayerCommand::Flush);
        r.engine.step();
        assert!(p.is_abandoned());
        assert_eq!(EngineStatus::get(&r.status.output_fill), 0);
        assert_eq!(EngineStatus::get(&r.status.stream_fill), 0);
    }
}

#[test]
fn inv_an_underfilled_ring_is_never_read_by_the_audio_thread() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    // The metadata, then less than the largest frame the STREAMINFO announces (3050 bytes).
    let audio = 8304;
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(&FLAC[..audio + 2000]).unwrap();
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Flac, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    for _ in 0..20 {
        r.engine.step();
    }
    let free = p.slots();
    for _ in 0..200 {
        r.engine.step();
    }
    assert_eq!(p.slots(), free, "the ring was read below a packet");
    assert!(r.out.samples().is_empty());
    let ev: Vec<_> = r.events.try_iter().collect();
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(EngineStatus::get(&r.status.output_fill), 0);
    // Fed a few bytes at a time, the decoder never stops inside a frame.
    for piece in FLAC[audio + 2000..].chunks(97) {
        p.write_all(piece).unwrap();
        for _ in 0..3 {
            r.engine.step();
        }
    }
    drop(p);
    let mut ev: Vec<_> = r.events.try_iter().collect();
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert!(
        ev.iter().all(|e| !matches!(e, PlayerEvent::DecodeError(_))),
        "{ev:?}"
    );
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn inv_a_second_starvation_after_a_recovery_is_reported_again() {
    let cfg = EngineConfig {
        output_buffer_bytes: 64 * 1024,
        restart_ms: 10,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let (mut p, c) = stream_ring(16 * 1024);
    r.engine
        .handle(EngineCommand::Stream(start(raw_le(), true), c));
    p.write_all(&RAW[..9000]).unwrap();
    r.until(&PlayerEvent::StreamStarved);
    assert_eq!(EngineStatus::get(&r.status.starvations), 1);

    p.write_all(&RAW[9000..18_000]).unwrap();
    let ev = r.until(&PlayerEvent::StreamStarved);
    let starved = ev
        .iter()
        .filter(|e| **e == PlayerEvent::StreamStarved)
        .count();
    assert_eq!(starved, 1, "{ev:?}");
    assert_eq!(EngineStatus::get(&r.status.starvations), 2);
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[..18_000]));
}
