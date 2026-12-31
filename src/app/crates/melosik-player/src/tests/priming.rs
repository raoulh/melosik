//! What an AAC encoder adds around the music, left out from what an MP4 says of it. The
//! fixture holds whole periods of its sines: played twice, it is one sine cut in two files.

use super::boundaries::{pcm_at, started_at};
use super::codecs::{AAC_M4A, ALAC};
use super::gapless::{started, with_gain};
use super::mp4::M4a;
use super::resampling::at_rates;
use super::*;

const FRAMES: usize = 11_025;
const AAC_FRAME: usize = 1024;
/// The fixture: 12 packets, its music after the first one.
const DECODED: usize = 12 * AAC_FRAME;
const PADDING: usize = DECODED - AAC_FRAME - FRAMES;

fn tag(start: usize, end: usize, count: usize) -> Option<String> {
    Some(format!(
        " 00000000 {start:08X} {end:08X} {count:016X} 00000000 00000000"
    ))
}

fn tagged() -> M4a<'static> {
    M4a {
        tag: tag(AAC_FRAME, PADDING, FRAMES),
        ..M4a::of(AAC_M4A)
    }
}

fn listed() -> M4a<'static> {
    M4a {
        edit: Some(AAC_FRAME),
        last: AAC_FRAME - PADDING,
        ..M4a::of(AAC_M4A)
    }
}

/// Half scale, the level of the sine.
const HALF: u32 = 1 << 30;

/// `out` is the sine from its frame `from` on, over and over: no silence, no jump.
#[track_caller]
fn assert_is_the_sine(what: &str, out: &[i32], from: usize) {
    let sine = pcm::s16le(RAW);
    for (i, s) in out.iter().enumerate() {
        let at = (2 * from + i) % sine.len();
        // The encoder overshoots there: the sine starts at once.
        if (256..AAC_FRAME).contains(&(at / 2)) {
            continue;
        }
        let off = s.abs_diff(sine[at]);
        assert!(
            off < HALF / 12,
            "{what}: {} away at frame {}",
            f64::from(off) / f64::from(HALF),
            i / 2
        );
    }
    assert_goes_on(what, out);
}

/// A sound at half scale all along, which never moves faster than its sines.
#[track_caller]
fn assert_goes_on(what: &str, out: &[i32]) {
    // The period of the lower sine is 100 frames at 44.1 kHz, 109 at 48.
    for (i, window) in out.as_chunks::<{ 2 * 110 }>().0.iter().enumerate() {
        let peak = window.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > HALF / 10 * 9, "{what}: {peak} at {}", 110 * i);
    }
    // 660 Hz moves by 9.4 % of its peak in a frame, and the codec is off by up to 3 % on each
    // side of the junction.
    let step = out.iter().zip(&out[2..]).map(|(a, b)| a.abs_diff(*b));
    let (at, step) = step.enumerate().max_by_key(|(_, step)| *step).unwrap();
    assert!(step < HALF / 7, "{what}: a jump of {step} at {}", at / 2);
}

pub(super) fn played(what: &str, bytes: &[u8]) -> Vec<i32> {
    let (out, ev) = play_whole(StreamFormat::Aac, bytes);
    assert_eq!(
        ev,
        [
            PlayerEvent::TrackStarted,
            PlayerEvent::DecodeComplete,
            PlayerEvent::PlaybackEnded
        ],
        "{what}"
    );
    out
}

/// Both tracks are ready before the first one is heard.
pub(super) fn queued(
    cfg: EngineConfig,
    out: MemoryOutput,
    second: StreamStart,
    files: [&[u8]; 2],
) -> Rig {
    let mut r = rig(cfg, out);
    r.stream(start(StreamFormat::Aac, false), files[0], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.stream(second, files[1], false);
    r.until(&PlayerEvent::DecodeComplete);
    r.cmd(PlayerCommand::Unpause { at: None });
    r
}

#[test]
fn only_the_music_of_an_aac_file_is_played() {
    let first = M4a {
        tag_first: true,
        ..tagged()
    };
    let both = M4a {
        edit: Some(500),
        ..tagged()
    };
    for (what, bytes) in [
        ("file of ffmpeg", AAC_M4A.to_vec()),
        ("edit list", listed().whole()),
        ("iTunSMPB", tagged().whole()),
        ("iTunSMPB before the track", first.whole()),
        ("iTunSMPB over an edit list", both.whole()),
    ] {
        let out = played(what, &bytes);
        assert_eq!(out.len(), 2 * FRAMES, "{what}");
        assert_is_the_sine(what, &out, 0);
    }
}

#[test]
fn an_aac_file_that_says_nothing_or_nonsense_is_played_whole() {
    let bare = M4a::of(AAC_M4A);
    let most = 4 * AAC_FRAME;
    let mut tags = vec![
        ("nothing", None),
        ("start of more than a few frames", tag(most + 1, 0, 1024)),
        ("end of more than a few frames", tag(0, most + 1, 1024)),
        ("longer than the file", tag(AAC_FRAME, PADDING, FRAMES + 1)),
        ("no music", tag(AAC_FRAME, PADDING, 0)),
        ("no number", Some(" 00000000 zz 000000EF 2B11".into())),
        ("cut short", Some(" 00000000 00000400".into())),
        ("empty", Some(String::new())),
    ];
    let huge = format!(" 0 400 EF {:X}", u64::MAX);
    tags.push(("overflow", Some(huge)));
    for (what, tag) in tags {
        let file = M4a {
            tag: tag.clone(),
            ..bare.clone()
        };
        let out = played(what, &file.whole());
        assert_eq!(out.len(), 2 * DECODED, "{what}");
        assert_is_the_sine(what, &out[2 * AAC_FRAME..][..2 * FRAMES], 0);

        let out = played(what, &M4a { tag, ..listed() }.whole());
        assert_eq!(out.len(), 2 * FRAMES, "{what}, with an edit list");
    }
    for edit in [most + 1, DECODED] {
        let file = M4a {
            edit: Some(edit),
            ..bare.clone()
        };
        assert_eq!(played("edit list", &file.whole()).len(), 2 * DECODED);
    }
    let file = M4a {
        edit: None,
        ..listed()
    };
    let out = played("no start", &file.whole());
    assert_eq!(out.len(), 2 * (DECODED - PADDING));
}

#[test]
fn after_a_seek_the_padding_is_dropped_and_no_more_than_the_priming() {
    for (what, file) in [("iTunSMPB", tagged()), ("edit list", listed())] {
        let out = played(what, &file.sought(4));
        let from = 3 * AAC_FRAME;
        assert_eq!(out.len(), 2 * (FRAMES - from), "{what}");
        // The first packet lacks the half of the one before.
        assert_is_the_sine(what, &out[2 * AAC_FRAME..], from + AAC_FRAME);
        assert_eq!(played(what, &file.sought(1)).len(), 2 * FRAMES, "{what}");
    }
    let long = 2 * AAC_FRAME + 64;
    let file = M4a {
        tag: tag(long, PADDING, DECODED - long - PADDING),
        ..tagged()
    };
    let out = played("long priming", &file.sought(1));
    assert_eq!(out.len(), 2 * (DECODED - long - PADDING));
    assert_is_the_sine("long priming", &out, long - AAC_FRAME);
}

#[test]
fn a_sine_cut_in_two_aac_files_is_heard_whole() {
    let (listed, tagged) = (listed().whole(), tagged().whole());
    for files in [[AAC_M4A, AAC_M4A], [&listed, &tagged], [&tagged, &tagged]] {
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
        assert_is_the_sine("two files", &out, 0);
        assert_eq!(r.status.elapsed_ms() as usize, FRAMES * 1000 / 44_100);
    }
}

#[test]
fn two_aac_files_crossfade_over_their_music_only() {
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
        [AAC_M4A, AAC_M4A],
    );
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 2, "{ev:?}");
    let out = r.out.samples();
    // Both hold the same sine and overlap whole: in step, it stays as it is.
    assert_eq!(out.len(), 2 * FRAMES);
    assert_is_the_sine("crossfade", &out, 0);
}

#[test]
fn two_aac_files_converted_to_another_rate_leave_no_hole() {
    let (cfg, out) = at_rates(&[48_000]);
    let mut r = queued(
        cfg,
        out,
        start(StreamFormat::Aac, false),
        [AAC_M4A, AAC_M4A],
    );
    let ev = r.until(&PlayerEvent::PlaybackEnded);
    assert_eq!(started(&ev), 2, "{ev:?}");
    let out = r.out.samples();
    let frames = FRAMES * 48_000 / 44_100;
    assert!((out.len() / 2).abs_diff(2 * frames) <= 2, "{}", out.len());
    assert_goes_on("converted", &out);
}

#[test]
fn alac_loses_nothing_whatever_its_file_says() {
    let last = FRAMES - 2 * 4096;
    let file = M4a {
        edit: Some(AAC_FRAME),
        tag: tag(AAC_FRAME, PADDING, FRAMES - AAC_FRAME - PADDING),
        last,
        ..M4a::of(ALAC)
    };
    let (out, _) = play_whole(StreamFormat::Alac, &file.whole());
    assert_eq!(out, pcm::s16le(RAW));
}

/// The ALAC fixture whose table gives its samples these lengths.
#[track_caller]
fn assert_alac_is_whole(delta: usize, last: usize) {
    let file = M4a {
        delta,
        last,
        ..M4a::of(ALAC)
    };
    let (out, _) = play_whole(StreamFormat::Alac, &file.whole());
    assert_eq!(out.len(), 2 * FRAMES);
    assert_eq!(out, pcm::s16le(RAW));
}

#[test]
fn a_last_sample_said_to_last_nothing_is_played() {
    assert_alac_is_whole(4096, 0);
}

#[test]
fn samples_all_said_to_last_nothing_are_played() {
    assert_alac_is_whole(0, 0);
}

#[test]
fn a_table_of_times_that_disagrees_with_the_samples_ends_the_track_first() {
    let file = M4a::of(ALAC).whole();
    // Counts of the two entries, in the place of 2 and 1.
    let at = file.windows(4).position(|w| w == b"stts").unwrap() + 15;
    for (counts, frames) in [([1, 1], 2 * 4096), ([2, 0], 2 * 4096), ([5, 1], FRAMES)] {
        let mut file = file.clone();
        (file[at], file[at + 8]) = (counts[0], counts[1]);
        let (out, _) = play_whole(StreamFormat::Alac, &file);
        assert_eq!(out, pcm::s16le(RAW)[..2 * frames], "{counts:?}");
    }
}

#[test]
fn a_track_follows_the_end_of_a_sought_one_without_a_gap() {
    let from = 3 * AAC_FRAME;
    for (what, file) in [("iTunSMPB", tagged()), ("edit list", listed())] {
        let mut r = queued(
            EngineConfig::default(),
            MemoryOutput::new(),
            start(StreamFormat::Aac, false),
            [&file.sought(4), &file.whole()],
        );
        assert_eq!(started_at(&mut r, 2)[1], 2 * (FRAMES - from), "{what}");
        r.until(&PlayerEvent::PlaybackEnded);
        let out = r.out.samples();
        assert_eq!(out.len(), 2 * (2 * FRAMES - from), "{what}");
        // The first packet lacks the half of the one before.
        assert_is_the_sine(what, &out[2 * AAC_FRAME..], from + AAC_FRAME);
    }
}

/// The music of the fixture behind what the encoder of another service puts before its own: two
/// packets that are heard by nobody, and a part of the third.
fn long_priming() -> M4a<'static> {
    M4a {
        edit: Some(2112),
        ..M4a::of(AAC_M4A)
    }
}

#[test]
fn packets_left_out_after_a_format_change_do_not_starve_the_output() {
    let bytes = long_priming().whole();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(pcm_at(48_000, 2), true), &long(1), false);
    let mut ev = r.until(&PlayerEvent::DecodeComplete);
    r.stream(start(StreamFormat::Aac, true), &bytes, false);
    ev.extend(r.until(&PlayerEvent::PlaybackEnded));
    let asked: Vec<_> = r.out.with(|o| o.asked.iter().map(|f| f.rate).collect());
    assert_eq!(asked, [48_000, 44_100]);
    assert!(!ev.contains(&PlayerEvent::StreamStarved), "{ev:?}");
    assert_eq!(r.status.starvations.load(Relaxed), 0);
    let music = play_whole(StreamFormat::Aac, &bytes).0;
    assert_eq!(music.len(), 2 * (DECODED - 2112));
    assert_eq!(r.out.samples(), [pcm::s16le(RAW), music].concat());
}

#[test]
fn a_stream_dry_among_the_packets_left_out_starves_the_output_once() {
    let mut file = long_priming();
    file.edit = Some(4 * AAC_FRAME);
    // The engine decodes a packet of an MP4 with 64 KiB of the stream behind it. The bytes
    // before the audio put the end of a block it reads after the third packet or the fourth.
    file.samples = file.samples.repeat(20);
    file.before = 1000;
    let bytes = file.whole();
    let head = file.head(0).len();
    let two = file.samples[..2].concat().len();
    let cut = head + file.before + file.samples[..201].concat().len();
    let mut r = rig(EngineConfig::default(), MemoryOutput::new());
    r.stream(start(pcm_at(48_000, 2), true), &long(1), false);
    r.until(&PlayerEvent::DecodeComplete);
    let mut p = r
        .stream(start(StreamFormat::Aac, true), &bytes[..cut], true)
        .unwrap();
    let from = p.slots();
    let mut ev = r.until(&PlayerEvent::StreamStarved);
    let taken = p.slots() - from;
    assert!(
        taken > head + file.before + two + READ,
        "one step in {taken} bytes"
    );
    for _ in 0..50 {
        r.engine.step();
    }
    ev.extend(r.events.try_iter());
    let starved = ev.iter().filter(|e| **e == PlayerEvent::StreamStarved);
    assert_eq!(starved.count(), 1, "{ev:?}");
    assert_eq!(r.status.starvations.load(Relaxed), 1);
    assert_eq!(r.out.samples(), pcm::s16le(RAW));
    p.write_all(&bytes[cut..]).unwrap();
    drop(p);
    r.until(&PlayerEvent::PlaybackEnded);
    let music = play_whole(StreamFormat::Aac, &bytes).0;
    assert_eq!(r.out.samples(), [pcm::s16le(RAW), music].concat());
}
