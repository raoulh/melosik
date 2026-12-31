use super::*;
use crate::decode::{Decoder, Shared};

/// The waits the engine reports after three failed writes. A wait is the time left to a
/// deadline, so a host stall between the failure and the report shortens it.
fn reopen_waits() -> Vec<Duration> {
    let cfg = EngineConfig {
        reopen_ms: 100,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    r.out.with(|o| o.failing_writes = 3);
    r.stream(start(raw_le(), true), RAW, false);
    let mut waits = Vec::new();
    let mut left = 3;
    let mut after_failure = false;
    for _ in 0..10_000 {
        let step = r.engine.step();
        let now = r.out.with(|o| o.failing_writes);
        if now < left {
            left = now;
            after_failure = true;
        } else if let (true, Step::Idle(d)) = (after_failure, step)
            && d > Duration::from_millis(1)
        {
            waits.push(d);
            after_failure = false;
            // The retry only happens once the wait has really elapsed.
            std::thread::sleep(d);
        }
        if waits.len() == 3 && left == 0 {
            break;
        }
    }
    waits
}

#[test]
fn the_reopen_wait_doubles_after_each_failure() {
    // A stalled pass is measured again; a wait that does not double fails every pass.
    let mut last = String::new();
    for _ in 0..5 {
        let ms: Vec<u128> = reopen_waits().iter().map(Duration::as_millis).collect();
        if ms.len() == 3
            && (ms[0] <= 100 && ms[0] > 50)
            && (ms[1] <= 200 && ms[1] > 100)
            && (ms[2] <= 400 && ms[2] > 200)
        {
            return;
        }
        last = format!("{ms:?}");
    }
    panic!("the waits never doubled: {last}");
}

#[test]
fn playback_resumes_after_a_starvation_when_the_restart_level_exceeds_the_queue() {
    let cfg = EngineConfig {
        output_buffer_bytes: 64 * 1024,
        restart_ms: 60_000,
        ..EngineConfig::default()
    };
    let mut r = rig(cfg, MemoryOutput::new());
    let head = StreamStart {
        threshold: 16,
        ..start(raw_le(), true)
    };
    let mut p = r.stream(head, &RAW[..8000], true).unwrap();
    r.until(&PlayerEvent::StreamStarved);
    let before = r.out.samples().len();
    // About 16000 samples: more than half of the 16384-sample queue, less than all of it.
    p.write_all(&RAW[8000..40_000]).unwrap();
    for _ in 0..300 {
        r.engine.step();
    }
    assert!(
        r.out.samples().len() > before,
        "still waiting for a restart level the queue can never hold"
    );
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(&RAW[..40_000]));
}

/// The fixture with its padding block grown by `extra` bytes, so that the header alone
/// is larger than the stream buffer of a small ring.
fn padded(extra: usize) -> Vec<u8> {
    // The padding block header sits at offset 108 and holds a 24-bit length (checked below).
    let len = 8192 + extra;
    assert_eq!(FLAC[108], 0x81);
    let mut v = FLAC[..109].to_vec();
    v.extend_from_slice(&u32::try_from(len).unwrap().to_be_bytes()[1..]);
    v.extend(std::iter::repeat_n(0, len));
    v.extend_from_slice(&FLAC[112 + 8192..]);
    v
}

#[test]
fn a_header_longer_than_the_probe_step_is_not_parsed_again_for_every_few_bytes() {
    let flac = padded(30_000);
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(256 * 1024);
    p.write_all(&flac[..24_000]).unwrap();
    let head = StreamStart {
        threshold: 16,
        ..start(StreamFormat::Flac, true)
    };
    r.engine.handle(EngineCommand::Stream(head, c));
    r.engine.step();
    let empty = p.slots();
    // Past the fixed step, short of an eighth of what was already parsed (3000).
    p.write_all(&flac[24_000..26_500]).unwrap();
    for _ in 0..100 {
        r.engine.step();
    }
    assert_eq!(p.slots(), empty - 2500, "parsed again too early");
    p.write_all(&flac[26_500..27_500]).unwrap();
    r.engine.step();
    assert_eq!(p.slots(), empty, "not parsed again after an eighth more");
    p.write_all(&flac[27_500..]).unwrap();
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}

#[test]
fn a_stream_buffer_smaller_than_the_packet_bound_still_plays() {
    // Without the maximum frame size the bound falls back to the block size, far above the ring.
    let mut flac = FLAC.to_vec();
    flac[15..18].fill(0);
    let (mut probe, c) = stream_ring(256 * 1024);
    probe.write_all(&flac).unwrap();
    let mut d = Decoder::open(StreamFormat::Flac, &Shared::new(c))
        .unwrap()
        .unwrap();
    let bound = d.packet_bound().unwrap();
    assert!(bound > 32 * 1024, "{bound}");

    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    let (mut p, c) = stream_ring(12 * 1024);
    r.engine
        .handle(EngineCommand::Stream(start(StreamFormat::Flac, true), c));
    let mut sent = 0;
    for _ in 0..20_000 {
        let n = p.slots().min(flac.len() - sent);
        p.write_all(&flac[sent..sent + n]).unwrap();
        sent += n;
        r.engine.step();
        if sent == flac.len() {
            break;
        }
    }
    assert_eq!(sent, flac.len(), "the stream never drained");
    for _ in 0..200 {
        r.engine.step();
    }
    assert!(
        !r.out.samples().is_empty(),
        "nothing played while the stream was still open"
    );
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
}
