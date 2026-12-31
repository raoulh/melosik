use super::*;
use std::sync::atomic::Ordering::Relaxed;

use melosik_hal::OutputFormat;

fn count(ev: &[PlayerEvent], want: &PlayerEvent) -> usize {
    ev.iter().filter(|e| *e == want).count()
}

fn is_lost(e: &PlayerEvent) -> bool {
    matches!(e, PlayerEvent::OutputLost(_))
}

fn is_refused(e: &PlayerEvent) -> bool {
    matches!(e, PlayerEvent::OutputRefused(_))
}

#[test]
fn a_stalled_header_never_holds_the_queued_audio() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(raw_le(), true), RAW, false);
    let mut ev = r.until(&PlayerEvent::DecodeComplete);
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Flac, true)
    };
    let mut p = r.stream(head, &FLAC[..64], true).unwrap();
    let mut longest = Duration::ZERO;
    for _ in 0..50 {
        let t = Instant::now();
        r.engine.step();
        longest = longest.max(t.elapsed());
    }
    assert!(
        longest < Duration::from_millis(100),
        "a step took {longest:?}"
    );
    assert_eq!(
        r.out.samples().len(),
        RAW.len() / 2,
        "the first track plays out"
    );
    p.write_all(&FLAC[64..]).unwrap();
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert_eq!(count(&ev, &PlayerEvent::TrackStarted), 2, "{ev:?}");
    assert_eq!(r.out.samples(), [pcm::s16le(RAW), pcm::s16le(RAW)].concat());
}

#[test]
fn the_audio_thread_takes_commands_while_the_stream_stalls() {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let (tx, _events) = sync_channel(64);
    let status = Arc::new(EngineStatus::default());
    let engine = Engine::new(out.clone(), EngineConfig::default(), status.clone(), tx);
    let (cmd_tx, cmd_rx) = sync_channel(4);
    let (done_tx, done) = channel();
    std::thread::spawn(move || {
        engine.run(&cmd_rx);
        let _ = done_tx.send(());
    });
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(&long(2)).unwrap();
    cmd_tx
        .send(EngineCommand::Stream(start(raw_le(), true), c))
        .unwrap();
    let mut deadline = Instant::now() + Duration::from_secs(10);
    while out.samples().len() < 4000 {
        assert!(Instant::now() < deadline, "the queued audio never played");
        std::thread::park_timeout(Duration::from_millis(1));
    }
    // The stream stays open and empty: the engine waits on it. Counted in steps rather than
    // time, so that a loaded machine does not make the test fail.
    // A descheduled test thread counts the engine's idle steps too: a stalled pass is
    // measured again, while a command that waits on the stream fails every pass.
    let mut best = u64::MAX;
    for left in 1..=8 {
        // Another gain each time: an equal one is not written again.
        let gain = Gain { left, right: 1 };
        let handled = out.with(|o| o.volumes.len());
        let before = status.beats.load(Relaxed);
        cmd_tx
            .send(EngineCommand::Player(PlayerCommand::Volume(gain)))
            .unwrap();
        deadline = Instant::now() + Duration::from_secs(10);
        while out.with(|o| o.volumes.len()) <= handled {
            assert!(Instant::now() < deadline, "the command was never handled");
            std::thread::yield_now();
        }
        best = best.min(status.beats.load(Relaxed) - before);
        if best <= 3 {
            break;
        }
    }
    assert!(best <= 3, "handled after {best} steps");
    drop(cmd_tx);
    drop(p);
    done.recv_timeout(Duration::from_secs(10)).unwrap();
}

fn refusal(ev: &[PlayerEvent]) -> &str {
    ev.iter()
        .find_map(|e| match e {
            PlayerEvent::OutputRefused(m) => Some(m.as_str()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn an_output_that_opens_with_another_format_drops_the_track() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.out.with(|o| {
        o.negotiate = Some(OutputFormat {
            rate: 48_000,
            channels: 2,
        });
    });
    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until_match(is_refused);
    assert!(refusal(&ev).contains("in audio.rates"), "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    for _ in 0..20 {
        assert_eq!(r.engine.step(), Step::Idle(Duration::from_millis(500)));
    }
    assert!(r.out.samples().is_empty());
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 1));
    assert_eq!(EngineStatus::get(&r.status.output_fill), 0);
    assert!(r.events.try_iter().all(|e| e != PlayerEvent::PlaybackEnded));
}

#[test]
fn a_format_refused_with_rates_listed_does_not_point_to_them() {
    let cfg = EngineConfig {
        rates: vec![44_100],
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| {
        o.negotiate = Some(OutputFormat {
            rate: 48_000,
            channels: 2,
        });
    });
    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until_match(is_refused);
    assert!(!refusal(&ev).contains("audio.rates"), "{ev:?}");
}

#[test]
fn the_rest_of_a_short_write_is_played_once_the_output_reopens() {
    let mut out = MemoryOutput::new();
    out.max_frames = Some(100);
    let cfg = EngineConfig {
        reopen_ms: 0,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    // Reported once, not for every chunk of the failing device.
    assert_eq!(ev.iter().filter(|e| is_lost(e)).count(), 1, "{ev:?}");
    assert_eq!(count(&ev, &PlayerEvent::OutputBack), 1, "{ev:?}");
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
    assert_eq!(r.out.with(|o| o.opens), (RAW.len() / 4).div_ceil(100));
}

#[test]
fn a_failed_write_reopens_the_output_and_plays_on() {
    let mut out = MemoryOutput::new();
    out.hw_volume = true;
    let cfg = EngineConfig {
        reopen_ms: 0,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, out);
    let half = Gain {
        left: 0x8000,
        right: 0x8000,
    };
    r.cmd(PlayerCommand::Volume(half));
    r.out.with(|o| o.failing_writes = 1);
    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(ev.iter().filter(|e| is_lost(e)).count(), 1);
    assert_eq!(count(&ev, &PlayerEvent::OutputBack), 1);
    assert_eq!(count(&ev, &PlayerEvent::TrackStarted), 1);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 1));
    // A reopened mixer may come back at its default level.
    assert_eq!(r.out.with(|o| o.volumes.clone()), [half; 3]);
}

#[test]
fn a_failing_output_is_reopened_after_a_backoff() {
    let cfg = EngineConfig {
        reopen_ms: 60_000,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| o.failing_writes = 1);
    r.stream(start(raw_le(), true), RAW, false);
    r.until_match(is_lost);
    for _ in 0..10 {
        r.engine.step();
    }
    // Asleep until the backoff ends, bounded by the idle wait.
    for _ in 0..20 {
        assert_eq!(r.engine.step(), Step::Idle(Duration::from_millis(500)));
    }
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (1, 1));
    assert!(r.out.samples().is_empty());
}

#[test]
fn a_dead_output_sleeps_until_its_reopen() {
    let cfg = EngineConfig {
        reopen_ms: 200,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| o.failing_writes = 1);
    r.stream(start(raw_le(), true), RAW, false);
    r.until_match(is_lost);
    // The rest of the stream is decoded first, with the shortest wait.
    let wait = (0..100)
        .map(|_| r.engine.step())
        .find(|s| *s != Step::Idle(Duration::from_millis(1)))
        .unwrap();
    let Step::Idle(wait) = wait else {
        panic!("the output is closed, got {wait:?}")
    };
    assert!(wait > Duration::from_millis(5), "woke after {wait:?}");
    assert!(wait <= Duration::from_millis(200), "slept {wait:?}");
}

#[test]
fn a_new_stream_after_a_flush_opens_without_waiting_for_the_backoff() {
    let cfg = EngineConfig {
        reopen_ms: 60_000,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| o.failing_writes = 1);
    r.stream(start(raw_le(), true), RAW, false);
    r.until_match(is_lost);
    r.cmd(PlayerCommand::Flush);
    let mono = StreamFormat::Pcm(PcmParams {
        channels: Some(1),
        ..PcmParams::default()
    });
    r.stream(start(mono, true), RAW, false);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.with(|o| o.opens), 2);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn a_reopen_with_another_format_drops_the_track() {
    let cfg = EngineConfig {
        reopen_ms: 0,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| o.failing_writes = 1);
    r.stream(start(raw_le(), true), RAW, false);
    let mut ev = r.until_match(is_lost);
    r.out.with(|o| {
        o.negotiate = Some(OutputFormat {
            rate: 48_000,
            channels: 2,
        });
    });
    for _ in 0..200 {
        r.engine.step();
    }
    ev.extend(r.events.try_iter());
    // The device answers again: the two failures are not the same one.
    assert_eq!(ev.iter().filter(|e| is_lost(e)).count(), 1, "{ev:?}");
    assert_eq!(count(&ev, &PlayerEvent::OutputBack), 1, "{ev:?}");
    assert_eq!(ev.iter().filter(|e| is_refused(e)).count(), 1, "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::PlaybackEnded), "{ev:?}");
    assert_eq!(r.out.with(|o| (o.opens, o.closes)), (2, 2));
    assert_eq!(r.engine.step(), Step::Idle(Duration::from_millis(500)));
    assert!(r.out.samples().is_empty());
    assert_eq!(EngineStatus::get(&r.status.output_fill), 0);
}

#[test]
fn xruns_are_counted_and_reported() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.out.with(|o| o.xruns = 2);
    r.stream(start(raw_le(), true), RAW, false);
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(count(&ev, &PlayerEvent::OutputUnderrun), 1, "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::StreamStarved));
    assert_eq!(EngineStatus::get(&r.status.underruns), 2);
    assert_eq!(EngineStatus::get(&r.status.starvations), 0);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn impossible_pcm_layouts_are_refused() {
    for (rate, channels) in [(None, Some(0)), (None, Some(b'z' - b'0')), (Some(0), None)] {
        let fmt = StreamFormat::Pcm(PcmParams {
            bits: Some(16),
            rate,
            channels,
            big_endian: false,
        });
        let mut r = rig(EngineConfig::default(), MemoryOutput::new());
        r.stream(start(fmt, true), RAW, false);
        r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
        assert_eq!(r.out.with(|o| o.opens), 0);
    }
}

#[test]
fn a_starved_output_resumes_once_restart_ms_is_queued() {
    let cfg = EngineConfig {
        restart_ms: 100,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let data = long(2);
    let (mut p, c) = stream_ring(64 * 1024);
    r.engine
        .handle(EngineCommand::Stream(start(raw_le(), true), c));
    p.write_all(&data[..40_000]).unwrap();
    r.until(&PlayerEvent::StreamStarved);
    let before = r.out.samples().len();
    // 100 ms at 44.1 kHz stereo is 8820 samples, 17 640 bytes.
    p.write_all(&data[40_000..50_000]).unwrap();
    for _ in 0..50 {
        r.engine.step();
    }
    assert_eq!(r.out.samples().len(), before, "resumed below restart_ms");
    p.write_all(&data[50_000..70_000]).unwrap();
    for _ in 0..50 {
        r.engine.step();
    }
    assert!(r.out.samples().len() > before, "never resumed");
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&data[..70_000]));
}

#[test]
fn unplayed_track_starts_are_capped() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    for _ in 0..9 {
        r.stream(start(raw_le(), false), &RAW[..400], false);
        r.until(&PlayerEvent::DecodeComplete);
    }
    r.cmd(PlayerCommand::Unpause { at: None });
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(count(&ev, &PlayerEvent::TrackStarted), 8, "{ev:?}");
    assert_eq!(r.out.samples().len(), 9 * 200);
}

#[test]
fn a_header_larger_than_the_ring_is_a_decode_error() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(32);
    p.write_all(&FLAC[..32]).unwrap();
    let s = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Flac, true)
    };
    r.engine.handle(EngineCommand::Stream(s, c));
    let ev = r.until_match(|e| matches!(e, PlayerEvent::DecodeError(_)));
    assert!(!ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert_eq!(r.out.with(|o| o.opens), 0);
    drop(p);
}
