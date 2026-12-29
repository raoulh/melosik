use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::{
    AmbientView, Busy, CommandSink, ConnectionState, NowPlaying, PlayMode, RingSound, Ringing,
    SettingsView, UiCommand, UiUpdate, Waveform, WaveformKey,
};
use slint::platform::{PointerEventButton, WindowEvent};

use super::*;
use crate::render::{advance_clock, offscreen_window, redrawn, render_capture};
use crate::{
    Lang, Navigator, NowState, ScreenInfo, WallClock, arm_hide, present, set_screen, wire_commands,
    wire_navigation,
};

mod redraw;

const MS: fn(u64) -> Duration = Duration::from_millis;
const START: Duration = Duration::from_secs(100);
const LENGTH: Duration = Duration::from_secs(200);
/// The seek area of Now Playing at scale 1.
const BAR: (f32, f32, f32) = (112.0, 456.0, 496.0);

const WALL: WallClock = WallClock {
    weekday: 0,
    day: 30,
    month: 11,
    year: 2026,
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
        tile: plain(160, gray),
        backdrop: plain(720, gray),
        blend: None,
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

fn night() -> UiUpdate {
    UiUpdate::Ambient(AmbientView::NightClock)
}

fn alarm() -> UiUpdate {
    UiUpdate::AlarmRinging(Some(Ringing {
        id: "1".into(),
        sound: RingSound::BuiltIn,
    }))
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
        // The pages slide over the width of the window: without a size, nothing ever slides.
        ui.window().set_size(slint::PhysicalSize::new(720, 720));
        wire_navigation(&ui, Navigator::at(Page::NowPlaying, false));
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
            volume: Some(35),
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

    /// Slides to `page` and rests there, a fade before that over.
    fn rest_on(&mut self, page: Page, at: Duration) {
        self.ui.invoke_choose(page);
        self.step(None, at);
        self.slid();
        self.step(None, at);
    }

    /// Lets the slide end, on the clock of Slint.
    fn slid(&self) {
        while self.ui.get_sliding() {
            advance_clock(MS(10));
        }
    }

    fn title(&self) -> String {
        self.ui.get_track().title.into()
    }

    fn next(&self, at: Duration) -> Option<Duration> {
        self.model.transition.next(at)
    }

    /// No image of the set before is left on the window.
    fn freed(&self) -> bool {
        [self.ui.get_old_cover(), self.ui.get_old_clock_cover()]
            .iter()
            .all(|image| *image == Image::default())
            && self.model.transition.backdrops.is_none()
            && !self.ui.get_had_cover()
    }

    /// The cover `name` as the art thread sends it, mixed from the background shown.
    fn mixed(&self, name: &str, gray: u8) -> CoverPixels {
        pixels(name, gray).over(self.ui.get_backdrop().to_rgb8())
    }

    fn pixel(&self, x: usize, y: usize) -> u8 {
        render_capture(&self.ui, 720, 720).unwrap().pixels[720 * y + x].r
    }
}

fn gray_of(image: &Image) -> Option<u8> {
    image.to_rgb8().map(|pixels| pixels.as_slice()[0].r)
}

/// The background the page shows, `None` for its plain color.
fn background(ui: &AppWindow) -> Option<(u8, u8, u8)> {
    let shown = ui.get_backdrop().to_rgb8().map(|pixels| {
        let first = pixels.as_slice()[0];
        (first.r, first.g, first.b)
    });
    assert_eq!(shown.is_some(), ui.get_has_backdrop());
    shown
}

/// Half way between a white background and the color of the page.
const WHITE_TO_PAGE: (u8, u8, u8) = (141, 137, 138);
/// Half way between the color of the page and a background of gray 55.
const PAGE_TO_55: (u8, u8, u8) = (41, 37, 38);

/// In the background, clear of everything drawn over it.
const CORNER: (usize, usize) = (715, 715);
const COVER: (usize, usize) = (174, 254);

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
    let two = rig.mixed("two", 55);
    rig.step(Some(Some(two)), at);
    // The first frame: the title changes with it.
    assert_eq!(rig.title(), "two");
    assert_eq!(rig.ui.get_fade(), 1.0 / 8.0);
    assert_eq!(gray_of(&rig.ui.get_old_cover()), Some(255));
    assert_eq!(gray_of(&rig.ui.get_old_clock_cover()), Some(255));
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
    // The way from 255 to 55: by eighths for the cover, by halves for the background.
    for (after, share, background) in [
        (0, 0.125, 0.5),
        (75, 0.375, 0.5),
        (150, 0.625, 1.0),
        (262, 0.875, 1.0),
        (263, 1.0, 1.0),
    ] {
        rig.step(None, at + MS(after));
        assert_eq!(rig.ui.get_fade(), share, "{after} ms");
        for ((x, y), share) in [(CORNER, background), (COVER, share)] {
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
    rig.rest_on(Page::Clock, START + MS(900));
    let text = |rig: &Rig| rig.ui.get_play().text.to_string();
    let before = text(&rig);
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    assert_eq!(text(&rig), before);
    let two = rig.mixed("two", 55);
    rig.step(Some(Some(two)), at + MS(150));
    assert_ne!(text(&rig), before);
    rig.step(None, at + MS(300));
    assert_eq!(rig.ui.get_fade(), 5.0 / 8.0);
    let shown = i32::from(rig.pixel(CORNER.0, CORNER.1));
    assert!((shown - 55).abs() <= 2, "{shown}");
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

/// A track of the same album under its own cover id, then one of another album.
#[test]
fn the_same_picture_keeps_the_background_the_next_one_is_mixed_from() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    let shown = rig.ui.get_backdrop();
    let same = rig.mixed("same", 255);
    rig.play(&song("same", Some("same")), at);
    rig.step(Some(Some(same.clone())), at);
    assert_eq!((rig.ui.get_fade(), rig.ui.get_backdrop()), (1.0, shown));
    let at = at + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55).over(Some(same.backdrop)))), at);
    assert_eq!(gray_of(&rig.ui.get_backdrop()), Some(155));
}

/// It is redrawn once for the change of track, not left between two tracks.
#[test]
fn a_change_during_a_fade_ends_the_background_too() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    let two = rig.mixed("two", 55);
    rig.step(Some(Some(two)), at);
    assert_eq!(gray_of(&rig.ui.get_backdrop()), Some(155));
    rig.play(&song("three", Some("three")), at + MS(50));
    rig.step(None, at + MS(50));
    assert_eq!(gray_of(&rig.ui.get_backdrop()), Some(55));
    assert!(rig.freed());
    let three = rig.mixed("three", 85);
    rig.step(Some(Some(three)), at + MS(100));
    assert_eq!(gray_of(&rig.ui.get_backdrop()), Some(70));
}

#[test]
fn a_track_without_a_cover_fades_to_the_missing_state_at_once() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("bare", None), at);
    rig.step(None, at);
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("bare", 0.125));
    assert!(rig.ui.get_had_cover());
    assert!(!rig.ui.get_has_cover());
    assert_eq!(background(&rig.ui), Some(WHITE_TO_PAGE));
    assert_eq!(rig.pixel(CORNER.0, CORNER.1), WHITE_TO_PAGE.0);
    // The art thread says it too.
    rig.step(Some(None), at + MS(50));
    assert_eq!(rig.ui.get_fade(), 0.25);
    assert_eq!(background(&rig.ui), Some(WHITE_TO_PAGE));
    rig.step(None, at + MS(160));
    assert!(rig.ui.get_fade() < 1.0);
    assert_eq!(background(&rig.ui), None);
    assert_eq!(rig.pixel(CORNER.0, CORNER.1), 0x1a);
    rig.step(None, at + MS(300));
    assert!(rig.freed());
    assert_eq!(rig.ui.get_cover(), Image::default());
    // And back: the first cover comes over the missing state.
    let at = at + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    assert_eq!(rig.title(), "bare");
    let two = rig.mixed("two", 55);
    rig.step(Some(Some(two)), at + MS(10));
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("two", 0.125));
    assert!(!rig.ui.get_had_cover());
    assert_eq!(background(&rig.ui), Some(PAGE_TO_55));
}

#[test]
fn a_fade_to_no_cover_cut_short_ends_on_the_color_of_the_page() {
    type Cut = fn(&mut Rig);
    let cuts: [(&str, Cut); 4] = [
        ("a page", |rig| rig.ui.invoke_open(Page::Queue)),
        ("the menu", |rig| rig.ui.invoke_open_menu()),
        ("the night", |rig| {
            rig.model.apply(&night(), START);
        }),
        ("the alarm", |rig| {
            rig.model.apply(&alarm(), START);
        }),
    ];
    let at = START + MS(1000);
    for (name, cut) in cuts {
        let mut rig = Rig::new();
        rig.play(&song("bare", None), at);
        rig.step(None, at);
        assert_eq!(background(&rig.ui), Some(WHITE_TO_PAGE), "{name}");
        cut(&mut rig);
        rig.step(None, at + MS(40));
        assert_eq!(rig.ui.get_fade(), 1.0, "{name}");
        assert_eq!(background(&rig.ui), None, "{name}");
        assert!(rig.freed(), "{name}");
    }
}

#[test]
fn a_cover_during_the_fade_to_none_comes_from_the_color_of_the_page() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("bare", None), at);
    rig.step(None, at);
    // The art thread has no background any more, and the window still shows one.
    rig.play(&song("two", Some("two")), at + MS(40));
    rig.step(Some(Some(pixels("two", 55).over(None))), at + MS(40));
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("two", 0.125));
    assert_eq!(background(&rig.ui), Some(PAGE_TO_55));
    rig.step(None, at + MS(400));
    assert_eq!(background(&rig.ui), Some((55, 55, 55)));
    assert!(rig.freed());
}

#[test]
fn a_cover_mixed_from_the_one_before_none_is_not_faded_from_it() {
    let mut rig = Rig::new();
    let late = rig.mixed("two", 55);
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    let bound = at + COVER_WAIT;
    rig.step(None, bound);
    assert_eq!(background(&rig.ui), Some(WHITE_TO_PAGE));
    rig.step(Some(Some(late)), bound + MS(40));
    assert_eq!(background(&rig.ui), Some((55, 55, 55)));
    rig.step(None, bound + MS(400));
    assert_eq!(background(&rig.ui), Some((55, 55, 55)));
    assert!(rig.freed());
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
    assert!(rig.ui.get_has_cover());
    rig.step(None, bound);
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("two", 0.125));
    assert!(!rig.ui.get_has_cover());
    assert_eq!(background(&rig.ui), Some(WHITE_TO_PAGE));
    rig.step(None, bound + MS(300));
    assert_eq!(background(&rig.ui), None);
    assert!(rig.freed());
    assert_eq!(rig.next(bound + MS(300)), None, "nothing is waited for");
    rig.step(Some(Some(pixels("two", 55))), bound + MS(900));
    assert_eq!(rig.ui.get_fade(), 0.125);
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
}

#[test]
fn a_cover_lost_when_none_is_waited_for_gives_the_missing_state_after_the_wait() {
    let mut rig = Rig::new();
    let lost = START + MS(1000);
    rig.step(Some(None), lost);
    assert!(rig.ui.get_has_cover(), "it may be on its way again");
    let at = lost + COVER_WAIT;
    assert_eq!(rig.next(lost), Some(at));
    rig.step(None, at);
    assert!(!rig.ui.get_has_cover());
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
        ("another page", |rig| {
            rig.ui.invoke_open(Page::Queue);
            rig.slid();
        }),
        ("the menu", |rig| rig.ui.invoke_open_menu()),
        ("the night", |rig| {
            rig.model.apply(&night(), START);
        }),
        ("the alarm", |rig| {
            rig.model.apply(&alarm(), START);
        }),
    ];
    for (name, hide) in hides {
        // Hidden before the change.
        let mut rig = Rig::new();
        let at = START + MS(1000);
        hide(&mut rig);
        rig.play(&song("two", Some("two")), at);
        rig.model.apply(&levels("two"), at);
        let two = rig.mixed("two", 55);
        rig.step(Some(Some(two)), at);
        assert_eq!((rig.ui.get_fade(), rig.ui.get_wave_rise()), (1.0, 1.0));
        assert!(rig.freed(), "{name}");
        assert_eq!(gray_of(&rig.ui.get_cover()), Some(55), "{name}");
        assert_eq!(background(&rig.ui), Some((55, 55, 55)), "{name}");
        assert!(rig.ui.get_wave_shown(), "{name}");
        assert_eq!(rig.next(at), None, "{name}: no timer");
        // Hidden during the change.
        let mut rig = Rig::new();
        rig.play(&song("two", Some("two")), at);
        rig.model.apply(&levels("two"), at);
        let two = rig.mixed("two", 55);
        rig.step(Some(Some(two)), at);
        assert!(rig.ui.get_fade() < 1.0 && rig.ui.get_wave_rise() < 1.0);
        assert_eq!(background(&rig.ui), Some((155, 155, 155)), "{name}");
        hide(&mut rig);
        rig.step(None, at + MS(40));
        assert_eq!((rig.ui.get_fade(), rig.ui.get_wave_rise()), (1.0, 1.0));
        assert!(rig.freed(), "{name}");
        assert_eq!(background(&rig.ui), Some((55, 55, 55)), "{name}");
        assert_eq!(rig.next(at + MS(40)), None, "{name}: no timer");
    }
}

const BETWEEN: [(Page, Page); 2] = [
    (Page::NowPlaying, Page::Clock),
    (Page::Clock, Page::NowPlaying),
];

#[test]
fn a_page_that_changes_ends_the_fade_at_once() {
    for (from, to) in BETWEEN {
        // While the page slides, and once it has slid between two looks.
        for slid in [false, true] {
            let mut rig = Rig::new();
            rig.rest_on(from, START + MS(500));
            let at = START + MS(1000);
            rig.play(&song("two", Some("two")), at);
            rig.step(Some(Some(pixels("two", 55))), at);
            assert_eq!(rig.ui.get_fade(), 0.125);
            rig.ui.invoke_slide(to);
            assert!(rig.ui.get_sliding());
            if slid {
                rig.slid();
            }
            rig.step(None, at + MS(40));
            assert_eq!(rig.ui.get_fade(), 1.0, "to {to:?}, slid: {slid}");
            assert!(rig.freed());
            assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
            assert_eq!(rig.next(at + MS(40)), None);
            // It does not start again, and the next change fades on the new page.
            rig.slid();
            rig.step(None, at + MS(80));
            assert_eq!(rig.ui.get_fade(), 1.0);
            let at = at + MS(500);
            rig.play(&song("three", Some("three")), at);
            rig.step(Some(Some(pixels("three", 99))), at);
            assert_eq!(rig.ui.get_fade(), 0.125, "on {to:?}");
        }
    }
}

#[test]
fn a_page_that_changes_ends_the_rise_at_once() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.model.apply(&levels("one"), at);
    rig.step(None, at);
    assert!(rig.ui.get_wave_rise() < 1.0);
    // To the Clock and back before the next look: the page is the same, but it slides.
    rig.ui.invoke_slide(Page::Clock);
    assert!(rig.ui.get_sliding());
    advance_clock(MS(50));
    // Read as a frame does: a page that no frame has moved has nothing to slide back.
    assert!(rig.ui.get_sliding());
    rig.ui.invoke_slide(Page::NowPlaying);
    rig.step(None, at + MS(50));
    assert_eq!(rig.ui.get_page(), Page::NowPlaying);
    assert_eq!(rig.ui.get_wave_rise(), 1.0);
    assert!(rig.ui.get_wave_shown());
    assert_eq!(rig.next(at + MS(50)), None);
}

#[test]
fn what_arrives_while_a_page_slides_is_final_at_once() {
    for (from, to) in BETWEEN {
        let mut rig = Rig::new();
        rig.rest_on(from, START + MS(500));
        let at = START + MS(1000);
        rig.play(&song("two", Some("two")), at);
        rig.model.apply(&levels("two"), at);
        rig.step(None, at);
        rig.ui.invoke_slide(to);
        // The change of page has been seen: only the slide is left.
        rig.step(None, at + MS(10));
        assert_eq!(rig.title(), "one", "still waited for");
        advance_clock(MS(100));
        assert!(rig.ui.get_sliding());
        rig.step(Some(Some(pixels("two", 55))), at + MS(110));
        assert_eq!(rig.title(), "two");
        let shown = (rig.ui.get_fade(), rig.ui.get_wave_rise());
        assert_eq!(shown, (1.0, 1.0), "to {to:?}");
        assert!(rig.freed() && rig.ui.get_wave_shown());
        assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
        assert_eq!(rig.next(at + MS(110)), None);
        rig.slid();
        rig.step(None, at + MS(400));
        assert_eq!(rig.ui.get_fade(), 1.0);
    }
}

struct Unsent;

impl CommandSink for Unsent {
    fn send(&self, _: UiCommand) -> Result<(), Busy> {
        Ok(())
    }
}

/// The binary looks at the next update or step only: the slide would begin over the fade.
#[test]
fn the_first_frame_of_a_slide_has_no_fade() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.model.apply(&levels("two"), at);
    let two = rig.mixed("two", 55);
    rig.step(Some(Some(two)), at);
    assert_ne!(gray_of(&rig.ui.get_backdrop()), Some(55));
    render_capture(&rig.ui, 720, 720).unwrap();
    let Rig { ui, model } = rig;
    let model = Rc::new(RefCell::new(model));
    wire_commands(&ui, model.clone(), Rc::new(Unsent), move || at + MS(40));
    assert!(ui.get_fade() < 1.0 && ui.get_wave_rise() < 1.0);
    ui.invoke_slide(Page::Clock);
    advance_clock(MS(1));
    assert!(ui.get_sliding());
    assert_eq!((ui.get_fade(), ui.get_wave_rise()), (1.0, 1.0));
    assert_eq!(ui.get_old_cover(), Image::default());
    assert_eq!(gray_of(&ui.get_backdrop()), Some(55));
    assert_eq!(model.borrow().transition.next(at + MS(40)), None);
}

/// The Now Playing or Clock page under a page chosen in its menu comes back with the menu over it.
#[test]
fn a_page_left_to_the_menu_and_back_ends_the_fade_and_shows_none_under_the_menu() {
    for root in [Page::NowPlaying, Page::Clock] {
        let mut rig = Rig::new();
        wire_navigation(&rig.ui, Navigator::at(root, false));
        let at = START + MS(1000);
        rig.rest_on(root, at);
        rig.play(&song("two", Some("two")), at);
        rig.step(Some(Some(pixels("two", 55))), at);
        render_capture(&rig.ui, 720, 720).unwrap();
        assert!(rig.ui.get_fade() < 1.0, "{root:?}");

        let Rig { ui, model } = rig;
        let model = Rc::new(RefCell::new(model));
        wire_commands(&ui, model.clone(), Rc::new(Unsent), move || at + MS(40));
        ui.invoke_open_menu();
        ui.invoke_choose(Page::Alarms);
        advance_clock(MS(1));
        assert_eq!(ui.get_fade(), 1.0, "{root:?}");
        assert_eq!(model.borrow().transition.next(at + MS(40)), None);

        let mut rig = Rig {
            ui,
            model: model.borrow().clone(),
        };
        rig.slid();
        rig.step(None, at + MS(500));
        rig.ui.invoke_back();
        assert_eq!((rig.ui.get_page(), rig.ui.get_menu_open()), (root, true));
        rig.slid();
        rig.step(None, at + MS(1000));
        rig.play(&song("three", Some("three")), at + MS(1100));
        rig.step(Some(Some(pixels("three", 200))), at + MS(1100));
        assert_eq!(rig.ui.get_fade(), 1.0, "under the menu, {root:?}");
        assert_eq!(rig.title(), "three");
        assert!(rig.freed());

        rig.ui.invoke_back();
        assert!(!rig.ui.get_menu_open());
        rig.step(None, at + MS(1200));
        assert_eq!(rig.ui.get_fade(), 1.0, "{root:?}");
        advance_clock(MS(200));
        rig.play(&song("four", Some("four")), at + MS(1300));
        rig.step(Some(Some(pixels("four", 90))), at + MS(1300));
        assert!(rig.ui.get_fade() < 1.0, "seen again, {root:?}");
    }
}

/// As on Now Playing: the old set stays whole, for the wait at most.
#[test]
fn the_tile_of_the_menu_changes_its_cover_with_its_title() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.ui.invoke_open_menu();
    render_capture(&rig.ui, 720, 720).unwrap();
    let tile = |rig: &Rig| {
        let cover = rig.ui.get_has_cover().then(|| rig.ui.get_menu_cover());
        let title = String::from(rig.ui.get_menu_now().title);
        (title, cover.and_then(|image| gray_of(&image)))
    };
    assert_eq!(tile(&rig), ("one".into(), Some(255)));

    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    assert_eq!(tile(&rig), ("one".into(), Some(255)));
    rig.step(Some(Some(pixels("two", 55))), at + MS(300));
    assert_eq!(tile(&rig), ("two".into(), Some(55)));
    assert_eq!(rig.ui.get_fade(), 1.0);

    let at = at + MS(5000);
    rig.play(&song("three", Some("three")), at);
    rig.step(None, at + COVER_WAIT - MS(1));
    assert_eq!(tile(&rig), ("two".into(), Some(55)));
    rig.step(None, at + COVER_WAIT);
    assert_eq!(tile(&rig), ("three".into(), None));

    rig.play(&song("four", None), at + MS(9000));
    rig.step(None, at + MS(9000));
    assert_eq!(tile(&rig), ("four".into(), None));
}

#[test]
fn a_menu_still_closing_covers_the_page() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.ui.invoke_open_menu();
    // Drawn, as on screen: a shade that no frame has read has nothing to close from.
    render_capture(&rig.ui, 720, 720).unwrap();
    advance_clock(MS(200));
    assert_eq!(rig.ui.get_menu_shade(), 1.0);
    rig.ui.invoke_close_menu();
    assert!(!rig.ui.get_menu_open());
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    assert_eq!(rig.ui.get_fade(), 1.0);
    assert_eq!(rig.title(), "two");
    assert!(rig.freed());
    advance_clock(MS(50));
    assert!(rig.ui.get_menu_shade() > 0.0);
    rig.step(None, at + MS(50));
    assert_eq!(rig.next(at + MS(50)), None);
    advance_clock(MS(200));
    assert_eq!(rig.ui.get_menu_shade(), 0.0);
    rig.play(&song("three", Some("three")), at + MS(500));
    rig.step(Some(Some(pixels("three", 99))), at + MS(500));
    assert_eq!(rig.ui.get_fade(), 0.125);
}

#[test]
fn a_change_of_track_during_the_slide_to_the_queue_is_final_and_one_after_it_fades() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.ui.invoke_open(Page::Queue);
    assert!(rig.ui.get_sliding());
    rig.play(&song("two", Some("two")), at);
    rig.model.apply(&levels("two"), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    assert_eq!((rig.ui.get_fade(), rig.ui.get_wave_rise()), (1.0, 1.0));
    assert_eq!(rig.title(), "two");
    assert_eq!(gray_of(&rig.ui.get_cover()), Some(55));
    assert!(rig.freed() && rig.ui.get_wave_shown());
    assert_eq!(rig.next(at), None);
    rig.slid();
    assert_eq!(rig.ui.get_page(), Page::Queue);
    rig.ui.invoke_back();
    rig.slid();
    rig.step(None, at + MS(400));
    assert_eq!((rig.ui.get_fade(), rig.ui.get_wave_rise()), (1.0, 1.0));
    rig.play(&song("three", Some("three")), at + MS(900));
    rig.step(Some(Some(pixels("three", 99))), at + MS(900));
    assert_eq!(rig.ui.get_fade(), 0.125);
}

/// It covers the Clock without a change of page.
#[test]
fn the_alarm_editor_over_the_clock_ends_the_fade() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.rest_on(Page::Clock, at);
    rig.play(&song("two", Some("two")), at);
    rig.step(Some(Some(pixels("two", 55))), at);
    assert!(rig.ui.get_fade() < 1.0);

    let Rig { ui, model } = rig;
    let model = Rc::new(RefCell::new(model));
    wire_commands(&ui, model.clone(), Rc::new(Unsent), move || at + MS(10));
    ui.invoke_add_alarm();
    assert!(ui.get_editor().open);
    assert_eq!(ui.get_page(), Page::Clock);
    let mut rig = Rig {
        ui,
        model: model.borrow().clone(),
    };
    rig.step(None, at + MS(40));
    assert_eq!(rig.ui.get_fade(), 1.0);
    assert!(rig.freed());
    assert_eq!(rig.next(at + MS(40)), None);

    rig.play(&song("three", Some("three")), at + MS(1000));
    rig.step(Some(Some(pixels("three", 200))), at + MS(1000));
    assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("three", 1.0));
}

#[test]
fn back_to_the_track_shown_before_the_other_cover_is_decoded() {
    let mut rig = Rig::new();
    let at = START + MS(1000);
    rig.play(&song("two", Some("two")), at);
    rig.step(None, at);
    assert_eq!(rig.next(at), Some(at + COVER_WAIT));
    rig.play(&song("one", Some("one")), at + MS(100));
    rig.step(None, at + MS(100));
    assert_eq!(rig.next(at + MS(100)), None, "nothing is waited for");
    // Too late, then the cover of the track that is back, asked again.
    for late in [pixels("two", 55), pixels("one", 255)] {
        rig.step(Some(Some(late)), at + MS(200));
        assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("one", 1.0));
        assert_eq!(gray_of(&rig.ui.get_cover()), Some(255));
        assert_eq!(rig.next(at + MS(200)), None);
    }
}

#[test]
fn a_track_without_a_cover_gone_in_the_same_turn_leaves_the_cover() {
    let there_and_back = |rig: &mut Rig, at| {
        rig.play(&song("bare", None), at);
        rig.play(&song("one", Some("one")), at);
        rig.step(Some(None), at);
        assert_eq!((rig.title().as_str(), rig.ui.get_fade()), ("one", 1.0));
        assert!(rig.ui.get_has_cover());
        assert_eq!(gray_of(&rig.ui.get_cover()), Some(255));
    };
    let at = START + MS(1000);
    let mut rig = Rig::new();
    there_and_back(&mut rig, at);
    // The bars are those of this cover: they do not wait for it.
    rig.model.apply(&levels("one"), at + MS(50));
    rig.step(None, at + MS(50));
    assert!(rig.ui.get_wave_shown());
    rig.step(Some(Some(pixels("one", 255))), at + MS(500));
    assert_eq!(rig.ui.get_fade(), 1.0);
    assert_eq!(rig.next(at + MS(500)), None);
    // Its cover does not come again.
    let mut rig = Rig::new();
    there_and_back(&mut rig, at);
    rig.step(None, at + COVER_WAIT);
    assert_eq!(rig.ui.get_fade(), 0.125);
    assert!(!rig.ui.get_has_cover());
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

/// The played bars of the square page.
fn bars_at(elapsed: Duration) -> i32 {
    let total = LENGTH;
    Played { elapsed, total }.bars(Span::of(496.0 / 9.0))
}

#[test]
fn the_played_part_and_a_seek_are_right_while_the_bars_rise() {
    let mut rig = Rig::new();
    let at = START + LENGTH / 2;
    rig.model.apply(&levels("one"), at);
    rig.step(None, at);
    let half = bars_at(LENGTH / 2);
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
    let quarter = bars_at(LENGTH / 4);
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
fn bars_that_wait_for_a_cover_keep_their_played_part() {
    let mut rig = Rig::new();
    let at = START + LENGTH / 2;
    rig.model.apply(&levels("one"), at);
    rig.step(None, at);
    let half = bars_at(LENGTH / 2);
    // The second skip leaves the bars of the first track too.
    for (name, after) in [("two", 1000), ("three", 1500)] {
        rig.play(&song(name, Some(name)), at + MS(after));
        rig.step(None, at + MS(after));
        assert_eq!(rig.title(), "one");
        assert_eq!(rig.ui.get_wave_played(), half, "{name}");
    }
    rig.step(Some(Some(pixels("three", 55))), at + MS(1600));
    let start = bars_at(MS(100));
    assert!(start < half);
    assert_eq!(rig.ui.get_wave_played(), start);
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
