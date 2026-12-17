use super::*;

/// One MP3 frame of `sine.mp3` is 1152 stereo frames.
pub(super) const FRAME: usize = 1152 * 2;

/// The audio frames of `sine.mp3`, after its Info frame: they loop into an endless stream.
pub(super) fn frames() -> &'static [u8] {
    assert_eq!(MP3[626..628], [0xff, 0xfb]);
    &MP3[626..]
}

fn failed(ev: &[PlayerEvent]) -> bool {
    ev.iter()
        .any(|e| matches!(e, PlayerEvent::DecodeError(_) | PlayerEvent::OutputError(_)))
}

pub(super) fn radio(r: &mut Rig) -> StreamProducer {
    let (p, c) = stream_ring(64 * 1024);
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Mp3, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    p
}

pub(super) fn feed(r: &mut Rig, p: &mut StreamProducer, bytes: &[u8], ev: &mut Vec<PlayerEvent>) {
    p.write_all(bytes).unwrap();
    for _ in 0..40 {
        r.engine.step();
    }
    ev.extend(r.events.try_iter());
}

#[test]
fn an_endless_stream_never_completes() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let mut p = radio(&mut r);
    let mut ev = Vec::new();
    // 40 loops of 11 frames are 11.5 s of sound; 35 of them are 10 s.
    for _ in 0..40 {
        feed(&mut r, &mut p, frames(), &mut ev);
    }
    assert!(ev.contains(&PlayerEvent::TrackStarted), "{ev:?}");
    assert!(!ev.contains(&PlayerEvent::DecodeComplete), "{ev:?}");
    assert!(!failed(&ev), "{ev:?}");
    let played = r.out.samples().len();
    assert!(played >= 35 * 11 * FRAME, "{played} samples");
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert!(ev.contains(&PlayerEvent::DecodeComplete), "{ev:?}");
}

#[test]
fn a_lost_byte_costs_a_few_frames_not_the_stream() {
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let mut p = radio(&mut r);
    let mut ev = Vec::new();
    let mut torn = frames().to_vec();
    torn.remove(3000);
    for loop_ in 0..10 {
        let bytes = if loop_ == 4 { &torn[..] } else { frames() };
        feed(&mut r, &mut p, bytes, &mut ev);
    }
    drop(p);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    assert!(!failed(&ev), "{ev:?}");
    let played = r.out.samples().len();
    assert!(played < 10 * 11 * FRAME, "no frame was lost");
    assert!(played >= (10 * 11 - 3) * FRAME, "{played} samples");
}
