use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::{
    AmbientView, ConnectionState, NowPlaying, PlayMode, RingSound, Ringing, SettingsView, UiUpdate,
    Waveform, WaveformKey,
};
use slint::platform::{PointerEventButton, WindowEvent};

use super::*;
use crate::render::{advance_clock, offscreen_window, redrawn, render_capture};
use crate::{Lang, NowState, ScreenInfo, WallClock, arm_hide, present, set_screen};

const MS: fn(u64) -> Duration = Duration::from_millis;
const START: Duration = Duration::from_secs(100);
const LENGTH: Duration = Duration::from_secs(200);
/// The seek area of Now Playing at scale 1.
const BAR: (f32, f32, f32) = (112.0, 456.0, 496.0);

const WALL: WallClock = WallClock {
    weekday: 0,
    day: 30,
    month: 11,
    hour: 6,
    minute: 42,
};

fn cover(name: &str) -> CoverRef {
    CoverRef::Artwork(name.into())
}

fn song(title: &str, art: Option<&str>) -> Track {
    Track {
        id: Some(1),
        title: title.into(),
        artist: "Artist".into(),
        album: "Album".into(),
        duration: Some(LENGTH),
        url: Some(format!("file:///{title}.flac")),
        cover: art.map(cover),
    }
}

fn plain(side: u32, gray: u8) -> SharedPixelBuffer<Rgb8Pixel> {
    let mut pixels = SharedPixelBuffer::new(side, side);
    let color = Rgb8Pixel::new(gray, gray, gray);
    pixels.make_mut_slice().fill(color);
    pixels
}

fn pixels(name: &str, gray: u8) -> CoverPixels {
    CoverPixels {
        cover: plain(320, gray),
        card: plain(96, gray),
        backdrop: plain(720, gray),
        of: Some(cover(name)),
    }
}

fn levels(title: &str) -> UiUpdate {
    UiUpdate::Waveform {
        key: WaveformKey {
            url: format!("file:///{title}.flac"),
            duration: LENGTH,
        },
        levels: Waveform::new([255; Waveform::LEVELS]),
    }
}

struct Rig {
    ui: AppWindow,
    model: Model,
}

impl Rig {
    /// `Now Playing` on the track "one", at rest with its cover, white, and the plain bar.
    fn new() -> Self {
        let mut rig = Self::empty();
        rig.play(&song("one", Some("one")), START);
        rig.step(Some(Some(pixels("one", 255))), START);
        rig.step(None, START + MS(400));
        assert_eq!(rig.ui.get_fade(), 1.0);
        assert!(rig.freed());
        rig
    }

    fn empty() -> Self {
        let ui = offscreen_window().unwrap();
        let screen = ScreenInfo {
            width_px: 720,
            height_px: 720,
            diagonal_mm: None,
        };
        set_screen(&ui, screen, None);
        ui.set_page(Page::NowPlaying);
        let mut model = Model::new(Lang::En, "lms");
        model.set_motion(Motion::of(&ui));
        let connected = ConnectionState::Connected {
            version: "9.1.2".into(),
        };
        model.apply(&UiUpdate::Connection(connected), Duration::ZERO);
        Self { ui, model }
    }

    fn update(&mut self, track: Option<Track>, at: Duration) {
        let now = NowPlaying {
            mode: PlayMode::Play,
            volume: 35,
            tracks: 12,
            track,
            ..Default::default()
        };
        self.model.apply(&UiUpdate::NowPlaying(now), at);
    }

    fn play(&mut self, track: &Track, at: Duration) {
        self.update(Some(track.clone()), at);
    }

    fn step(&mut self, arrived: Option<Option<CoverPixels>>, at: Duration) {
        follow(&self.ui, &mut self.model, arrived, at);
        present(&self.ui, &self.model, &WALL, at);
    }

    fn title(&self) -> String {
        self.ui.get_now().title.into()
    }

    fn next(&self, at: Duration) -> Option<Duration> {
        self.model.transition.next(at)
    }

    /// No image of the set before is left on the window.
    fn freed(&self) -> bool {
        [
            self.ui.get_old_cover(),
            self.ui.get_old_clock_cover(),
            self.ui.get_old_backdrop(),
        ]
        .iter()
        .all(|image| *image == Image::default())
            && !self.ui.get_had_cover()
    }

    fn pixel(&self, x: usize, y: usize) -> u8 {
        render_capture(&self.ui, 720, 720).unwrap().pixels[720 * y + x].r
    }
}

fn gray_of(image: &Image) -> Option<u8> {
    image.to_rgb8().map(|pixels| pixels.as_slice()[0].r)
}

/// In the background, clear of everything drawn over it.
const CORNER: (usize, usize) = (715, 715);
const COVER: (usize, usize) = (360, 250);

#[test]
fn the_new_cover_and_background_fade_in_over_the_old_ones() {
    let mut rig = Rig::new();
    let white = rig.pixel(COVER.0, COVER.1);
    assert_eq!(white, 255);
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    assert_eq!(rig.title(), "one", "with its cover");
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(255));
    let at = at + MS(500);
    rig.step(Some(Some(pixels("two", 55))), at);
    // The first frame: the title changes with it.
    assert_eq!(rig.title(), "two");
    assert_eq!(rig.ui.get_fade(), 1.0 / 8.0);
    assert_eq!(gray_of(&rig.ui.get_old_cover()), Some(255));
    assert_eq!(gray_of(&rig.ui.get_old_clock_cover()), Some(255));
    assert_eq!(gray_of(&rig.ui.get_old_backdrop()), Some(255));
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
    // Each point goes the same share of the way from 255 to 55.
    for (after, share) in [(0, 0.125), (150, 0.625), (262, 0.875), (263, 1.0)] {
        rig.step(None, at + MS(after));
        assert_eq!(rig.ui.get_fade(), share, "{after} ms");
        for (x, y) in [CORNER, COVER] {
            let expected = 255.0 - 200.0 * share;
            let shown = f32::from(rig.pixel(x, y));
            assert!(
                (shown - expected).abs() <= 2.0,
                "{after} ms at {x},{y}: {shown} for {expected}"
            );
        }
    }
    assert!(rig.freed());
    assert_eq!(rig.next(at + MS(263)), None);
}

#[test]
fn the_steps_of_a_fade_are_timed_from_the_theme() {
    let mut rig = Rig::new();
    let start = START + MS(1000);
    rig.play(&song("two", Some("two")), start);
    rig.step(Some(Some(pixels("two", 55))), start);
    let mut at = start;
    let mut shown = vec![rig.ui.get_fade()];
    while let Some(next) = rig.next(at) {
        assert!(next > at);
        at = next;
        rig.step(None, at);
        shown.push(rig.ui.get_fade());
    }
    let every: Vec<f32> = (1..=8).map(|step| step as f32 / 8.0).collect();
    assert_eq!(shown, every);
    assert!(at - start <= MS(300));
}

#[test]
fn a_late_frame_skips_steps_and_a_zero_time_is_immediate() {
    let pace = Pace {
        time: MS(300),
        steps: 8,
    };
    let run = Run { start: START, pace };
    assert_eq!(run.step(START), 1);
    assert_eq!(run.step(START + MS(200)), 6);
    assert_eq!(run.step(START + Duration::from_secs(3600)), 8);
    let pace = Pace {
        time: Duration::ZERO,
        steps: 8,
    };
    let run = Run { start: START, pace };
    assert_eq!((run.progress(START), run.next(START)), (1.0, None));
}

#[test]
fn the_clock_card_fades_with_its_title() {
    let mut rig = Rig::new();
    rig.ui.set_page(Page::Clock);
    let text = |rig: &Rig| rig.ui.get_clock().play_text.to_string();
    rig.step(None, START + MS(900));
    let before = text(&rig);
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    assert_eq!(text(&rig), before);
    rig.step(Some(Some(pixels("two", 55))), at + MS(150));
    assert_ne!(text(&rig), before);
    rig.step(None, at + MS(300));
    assert_eq!(rig.ui.get_fade(), 5.0 / 8.0);
    let shown = i32::from(rig.pixel(CORNER.0, CORNER.1));
    assert!((shown - 130).abs() <= 2, "{shown}");
}

#[test]
fn ten_quick_changes_are_one_fade_from_the_newest_set() {
    let mut rig = Rig::new();
    let names: Vec<String> = (0..10).map(|n| format!("skip {n}")).collect();
    let mut at = START + MS(1000);
    let first = at;
    for name in &names {
        rig.play(&song(name, Some(name)), at);
        rig.step(None, at);
        assert_eq!(rig.title(), "one");
        at += MS(100);
    }
    // The cover of a track already skipped.
    rig.step(Some(Some(pixels("skip 8", 80))), at);
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("one", 1.0));
    rig.step(Some(Some(pixels("skip 9", 90))), at);
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("skip 9", 0.125));
    assert_eq!(gray_of(&rig.ui.get_old_cover()), Some(255));
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(90));
    assert!(at < first + COVER_WAIT);
    rig.step(None, at + MS(300));
    assert!(rig.freed());
    assert_eq!(rig.next(at + MS(300)), None);
}

/// The title of a run of skips longer than the wait goes on without a cover.
#[test]
fn a_run_of_skips_does_not_hold_the_title_for_longer_than_the_wait() {
    let mut rig = Rig::new();
    let first = START + MS(1000);
    for n in 0..30 {
        let at = first + MS(100 * n);
        let name = format!("skip {n}");
        rig.play(&song(&name, Some(&name)), at);
        rig.step(None, at);
        if at < first + COVER_WAIT {
            assert_eq!(rig.title(), "one");
        }
    }
    // Held again from its end, never from each skip.
    assert_eq!(rig.title(), "skip 19");
}

#[test]
fn a_change_during_a_fade_ends_it_and_starts_from_the_newest_set() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    rig.step(None, at + MS(100));
    assert!(rig.ui.get_fade() < 1.0);
    rig.play(&song("three", Some("three")), at + MS(120));
    rig.step(None, at + MS(120));
    assert_eq!(rig.ui.get_fade(), 1.0);
    assert!(rig.freed());
    rig.step(Some(Some(pixels("three", 99))), at + MS(200));
    assert_eq!(rig.ui.get_fade(), 0.125);
    assert_eq!(gray_of(&rig.ui.get_old_cover()), Some(55));
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(99));
}

#[test]
fn a_track_without_a_cover_fades_to_the_missing_state_at_once() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("bare", None), at);
    rig.step(None, at);
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("bare", 0.125));
    assert!(rig.ui.get_had_cover());
    assert!(!rig.ui.get_now().has_cover);
    // The art thread says it too.
    rig.step(Some(None), at + MS(50));
    assert_eq!(rig.ui.get_fade(), 0.25);
    rig.step(None, at + MS(300));
    assert!(rig.freed());
    assert_eq!(rig.ui.get_cover(), Image::default());
    // And back: the first cover comes over the missing state.
    let at = at + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    assert_eq!(rig.title(), "bare");
    rig.step(Some(Some(pixels("two", 55))), at + MS(10));
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("two", 0.125));
    assert!(!rig.ui.get_had_cover());
}

#[test]
fn a_late_cover_leaves_the_missing_state_after_the_wait_then_fades_in() {
    let mut rig = Rig::new();
    let start = START + MS(1000);
    rig.play(&song("two", Some("two")), start);
    // A failure before the bound may be that of the cover before.
    rig.step(Some(None), start);
    let bound = start + COVER_WAIT;
    assert_eq!(rig.next(start), Some(bound));
    rig.step(None, bound - MS(1));
    assert_eq!(rig.title(), "one");
    assert!(rig.ui.get_now().has_cover);
    rig.step(None, bound);
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("two", 0.125));
    assert!(!rig.ui.get_now().has_cover);
    rig.step(None, bound + MS(300));
    assert!(rig.freed());
    assert_eq!(rig.next(bound + MS(300)), None, "nothing is waited for");
    rig.step(Some(Some(pixels("two", 55))), bound + MS(900));
    assert_eq!(rig.ui.get_fade(), 0.125);
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
}

#[test]
fn a_cover_lost_when_none_is_waited_for_gives_the_missing_state() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.step(Some(None), at);
    assert!(!rig.ui.get_now().has_cover);
    assert_eq!(rig.ui.get_fade(), 0.125);
    rig.step(None, at + MS(300));
    rig.step(Some(None), at + MS(400));
    assert_eq!(rig.ui.get_fade(), 1.0, "nothing changes the second time");
}

#[test]
fn the_same_cover_on_two_tracks_does_not_fade() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    // The same key: the texts change at once.
    rig.play(&song("two", Some("one")), at);
    rig.step(None, at);
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("two", 1.0));
    // Another key for the same picture, as LMS gives to the tracks of one album.
    let shown = rig.ui.get_cover();
    rig.play(&song("three", Some("three")), at + MS(100));
    rig.step(None, at + MS(100));
    assert_eq!(rig.title(), "two");
    rig.step(Some(Some(pixels("three", 255))), at + MS(200));
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("three", 1.0));
    assert!(rig.freed());
    assert!(rig.ui.get_cover() == shown, "the image is not set again");
    // It is now the cover of the window under its new key.
    rig.play(&song("four", Some("three")), at + MS(300));
    rig.step(None, at + MS(300));
    assert_eq!(rig.title(), "four");
}

#[test]
fn a_radio_changes_its_title_under_a_cover_that_is_waited_for_once() {
    let mut rig = Rig::new();
    let start = START + MS(1000);
    rig.play(&song("jingle", Some("radio")), start);
    rig.play(&song("news", Some("radio")), start + MS(1500));
    rig.step(None, start + MS(1500));
    assert_eq!(rig.title(), "one");
    assert_eq!(rig.next(start + MS(1500)), Some(start + COVER_WAIT));
    rig.step(None, start + COVER_WAIT);
    assert_eq!(rig.title(), "news");
    rig.step(None, start + MS(3000));
    // Given up, its cover does not hold the next title.
    rig.play(&song("song", Some("radio")), start + MS(3000));
    rig.step(None, start + MS(3000));
    assert_eq!(rig.title(), "song");
}

#[test]
fn the_same_track_again_changes_nothing() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    rig.play(&song("two", Some("two")), at + MS(150));
    rig.step(None, at + MS(150));
    assert_eq!(rig.ui.get_fade(), 5.0 / 8.0, "the fade goes on");
}

#[test]
fn a_cover_at_new_sizes_replaces_the_one_shown_in_place() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    let resized = |name: &str, gray| CoverPixels {
        backdrop: plain(480, gray),
        ..pixels(name, gray)
    };
    rig.step(Some(Some(resized("one", 254))), at);
    assert_eq!(rig.ui.get_fade(), 1.0);
    assert_eq!(gray_of(&rig.ui.get_backdrop()), Some(254));
    // Even while it fades in.
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    rig.step(Some(Some(resized("two", 56))), at + MS(150));
    assert_eq!(rig.ui.get_fade(), 5.0 / 8.0);
    assert_eq!(gray_of(&rig.ui.get_old_backdrop()), Some(254));
    assert_eq!(rig.ui.get_backdrop().size().width, 480);
}

#[test]
fn an_empty_queue_drops_the_cover_without_a_fade() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.update(None, at + MS(10));
    rig.step(None, at + MS(10));
    assert_eq!(rig.ui.get_fade(), 1.0);
    assert_eq!(rig.ui.get_cover(), Image::default());
    assert_eq!(rig.ui.get_now().state, NowState::Nothing);
    assert_eq!(rig.next(at + MS(10)), None);
}

#[test]
fn a_change_that_is_not_seen_is_immediate() {
    type Hide = fn(&mut Rig);
    let hides: [(&str, Hide); 4] = [
        ("another page", |rig| rig.ui.set_page(Page::Queue)),
        ("the menu", |rig| rig.ui.set_menu_open(true)),
        ("the night", |rig| {
            let asleep = UiUpdate::Ambient(AmbientView { asleep: true });
            rig.model.apply(&asleep, START);
        }),
        ("the alarm", |rig| {
            let ring = Ringing {
                id: "1".into(),
                sound: RingSound::BuiltIn,
            };
            rig.model.apply(&UiUpdate::AlarmRinging(Some(ring)), START);
        }),
    ];
    for (name, hide) in hides {
        // Hidden before the change.
        let mut rig = Rig::new();
        let at = START + MS(1000);
        hide(&mut rig);
        rig.play(&song("two", Some("two")), at);
        rig.model.apply(&levels("two"), at);
        rig.step(Some(Some(pixels("two", 55))), at);
        assert_eq!((rig.ui.get_fade(), rig.ui.get_wave_rise()), (1.0, 1.0));
        assert!(rig.freed(), "{name}");
        assert_eq!(gray_of(&rig.ui.get_cover()), Some(55), "{name}");
        assert!(rig.ui.get_wave_shown(), "{name}");
        assert_eq!(rig.next(at), None, "{name}: no timer");
        // Hidden during the change.
        let mut rig = Rig::new();
        rig.play(&song("two", Some("two")), at);
        rig.model.apply(&levels("two"), at);
        rig.step(Some(Some(pixels("two", 55))), at);
        assert!(rig.ui.get_fade() < 1.0 && rig.ui.get_wave_rise() < 1.0);
        hide(&mut rig);
        rig.step(None, at + MS(40));
        assert_eq!((rig.ui.get_fade(), rig.ui.get_wave_rise()), (1.0, 1.0));
        assert!(rig.freed(), "{name}");
        assert_eq!(rig.next(at + MS(40)), None, "{name}: no timer");
    }
}

#[test]
fn the_bars_rise_from_the_plain_bar_when_their_levels_come() {
    let mut rig = Rig::new();
    let at = START + MS(3000);
    rig.model.apply(&levels("one"), at);
    rig.step(None, at);
    assert!(rig.ui.get_wave_shown() && !rig.ui.get_wave_was_shown());
    assert_eq!(rig.ui.get_fade(), 1.0, "the cover stays");
    let mut now = at;
    let mut rises = vec![rig.ui.get_wave_rise()];
    // How high a bar stands, far from the knob of the plain bar. The bars are white: over the
    // white cover of the rig they would not show.
    rig.ui.set_backdrop(Image::from_rgb8(plain(720, 0)));
    let column = |rig: &Rig| {
        let capture = render_capture(&rig.ui, 720, 720).unwrap();
        let lit = |y: &usize| capture.pixels[720 * y + 295].r > 3;
        (456..520).filter(lit).count()
    };
    let mut heights = vec![column(&rig)];
    while let Some(next) = rig.next(now) {
        now = next;
        rig.step(None, now);
        rises.push(rig.ui.get_wave_rise());
        heights.push(column(&rig));
    }
    assert_eq!(rises.len(), 16);
    assert!(rises.is_sorted() && rises[0] > 0.0);
    assert_eq!(rises[7], 0.75);
    assert_eq!(rises.last(), Some(&1.0));
    assert!(now - at <= MS(400));
    assert!(heights.is_sorted(), "{heights:?}");
    assert!(heights[0] < 24 && heights[7] > heights[0] + 16 && heights[15] > heights[7]);
    assert!(rig.next(now).is_none());
}

#[test]
fn the_played_part_and_a_seek_are_right_while_the_bars_rise() {
    let mut rig = Rig::new();
    let at = START + LENGTH / 2;
    rig.model.apply(&levels("one"), at);
    rig.step(None, at);
    let half = crate::waveform::played(LENGTH / 2, LENGTH);
    assert_eq!(rig.ui.get_wave_played(), half);
    let sought = Rc::new(RefCell::new(Vec::new()));
    let sink = sought.clone();
    rig.ui.on_seek(move |f| sink.borrow_mut().push(f));
    for after in [0, 200, 380] {
        rig.step(None, at + MS(after));
        assert_eq!(rig.ui.get_wave_played(), half, "{after} ms");
        render_capture(&rig.ui, 720, 720).unwrap();
        let position = slint::LogicalPosition::new(BAR.0 + BAR.2 / 4.0, BAR.1 + 32.0);
        let button = PointerEventButton::Left;
        let window = rig.ui.window();
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        assert_eq!(sought.borrow_mut().drain(..).collect::<Vec<_>>(), [0.25]);
    }
    // The position a seek gives is drawn at the next frame.
    let now = NowPlaying {
        mode: PlayMode::Play,
        elapsed: LENGTH / 4,
        tracks: 12,
        track: Some(song("one", Some("one"))),
        ..Default::default()
    };
    rig.model.apply(&UiUpdate::NowPlaying(now), at + MS(390));
    rig.step(None, at + MS(390));
    let quarter = crate::waveform::played(LENGTH / 4, LENGTH);
    assert_eq!(rig.ui.get_wave_played(), quarter);
}

#[test]
fn levels_already_there_come_with_the_fade_of_the_cover() {
    let mut rig = Rig::new();
    rig.model.apply(&levels("one"), START + MS(500));
    rig.step(None, START + MS(500));
    rig.step(None, START + MS(1000));
    let before = rig.ui.get_wave_heights();
    let at = START + MS(1100);
    rig.play(&song("two", Some("two")), at);
    rig.model.apply(&levels("two"), at);
    rig.step(None, at);
    assert!(rig.ui.get_wave_heights() == before, "with their cover");
    assert_eq!(rig.ui.get_wave_rise(), 1.0);
    let at = at + MS(300);
    rig.step(Some(Some(pixels("two", 55))), at);
    assert!(rig.ui.get_wave_heights() != before);
    assert!(rig.ui.get_wave_was_shown() && rig.ui.get_wave_from() == before);
    // One frame for both, each time.
    let mut now = at;
    while let Some(next) = rig.next(now) {
        now = next;
        rig.step(None, now);
        assert_eq!(
            rig.ui.get_fade() >= 1.0,
            rig.ui.get_wave_rise() >= 1.0,
            "{:?}",
            now - at
        );
    }
    assert!(rig.freed());
    assert_eq!(rig.ui.get_wave_from(), ModelRc::default());
}

#[test]
fn the_bars_go_back_to_the_plain_bar_with_their_track_or_the_setting() {
    let mut rig = Rig::new();
    rig.model.apply(&levels("one"), START + MS(500));
    rig.step(None, START + MS(500));
    rig.step(None, START + MS(1000));
    let off = SettingsView {
        waveform: false,
        ..Default::default()
    };
    let at = START + MS(1100);
    rig.model.apply(&UiUpdate::Settings(off), at);
    rig.step(None, at);
    assert!(!rig.ui.get_wave_shown() && rig.ui.get_wave_was_shown());
    assert!(rig.ui.get_wave_rise() < 1.0);
    rig.step(None, at + MS(400));
    assert!(!rig.ui.get_wave_shown() && !rig.ui.get_wave_was_shown());
    assert_eq!(rig.next(at + MS(400)), None);
}

#[test]
fn an_idle_screen_draws_nothing_and_a_fade_ends() {
    let mut rig = Rig::new();
    render_capture(&rig.ui, 720, 720).unwrap();
    assert!(!redrawn(MS(1000)));
    rig.step(None, START + MS(400));
    assert!(!redrawn(MS(1000)), "the same state again");
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    assert!(redrawn(MS(0)));
    assert!(!redrawn(MS(1000)), "Slint animates nothing by itself");
    rig.step(None, at + MS(300));
    assert!(redrawn(MS(0)));
    rig.step(None, at + MS(300));
    assert!(!redrawn(MS(1000)));
}

/// Driven by the timer alone, as the binary does.
#[test]
fn the_timer_draws_each_step_once_and_stops() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    let timer = slint::Timer::default();
    let ticks = Rc::new(std::cell::Cell::new(0));
    let mut now = at;
    let mut elapsed = 0;
    loop {
        let count = ticks.clone();
        arm_hide(&timer, &rig.model, now, move || count.set(count.get() + 1));
        if !timer.running() {
            break;
        }
        let before = ticks.get();
        while ticks.get() == before {
            advance_clock(MS(1));
            elapsed += 1;
            assert!(elapsed < 1000);
        }
        now = at + MS(elapsed);
        rig.step(None, now);
    }
    assert_eq!(rig.ui.get_fade(), 1.0);
    assert_eq!(ticks.get(), 7, "after the first frame");
}

#[test]
fn a_cover_without_its_key_is_that_of_the_current_track() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    let unnamed = CoverPixels {
        of: None,
        ..pixels("two", 55)
    };
    rig.step(Some(Some(unnamed)), at);
    assert_eq!(rig.title(), "two");
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
}

#[test]
fn without_a_motion_every_change_is_immediate() {
    let mut rig = Rig::empty();
    rig.model = Model::new(Lang::En, "lms");
    rig.play(&song("one", Some("one")), START);
    rig.step(Some(Some(pixels("one", 255))), START);
    rig.play(&song("two", Some("two")), START);
    rig.model.apply(&levels("two"), START);
    rig.step(None, START);
    assert!(rig.ui.get_wave_shown());
    assert_eq!((rig.ui.get_fade(), rig.ui.get_wave_rise()), (1.0, 1.0));
    assert_eq!(rig.next(START), None);
}
