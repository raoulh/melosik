//! The strip form of Now playing: what its keys and the queue beside them take from a finger,
//! where a seek lands, which drag slides the page.

use super::super::delete::finger;
use super::super::wide::playing::holds;
use super::*;
use melosik_core::LmsAction;

const PLAYING: &str = "strip-now-waveform-light";
const SECONDS: f32 = 245.0;
const PANE: f32 = 1286.0;
const ROWS: f32 = 88.0;
const PITCH: f32 = 101.0;
const BARS: [f32; 4] = [702.0, 200.0, 540.0, 88.0];

#[derive(Clone, Debug, PartialEq)]
enum Did {
    Nothing,
    Menu,
    Modes,
    Row(i32),
    Asked(LmsAction),
}

/// Now playing with its calls to the pages recorded.
struct Watched {
    screen: Screen,
    modes: Rc<RefCell<i32>>,
    played: Rc<RefCell<Vec<i32>>>,
    firsts: Rc<RefCell<Vec<i32>>>,
}

impl Watched {
    fn named(name: &str, size: (u32, u32)) -> Self {
        let screen = Screen::named(name, size);
        let modes = Rc::new(RefCell::new(0));
        let played = Rc::new(RefCell::new(Vec::new()));
        let firsts = Rc::new(RefCell::new(Vec::new()));
        let count = modes.clone();
        screen.ui.on_now_modes(move || *count.borrow_mut() += 1);
        let rows = played.clone();
        screen
            .ui
            .on_queue_play(move |row| rows.borrow_mut().push(row));
        let seen = firsts.clone();
        screen
            .ui
            .on_queue_scrolled(move |first, _| seen.borrow_mut().push(first));
        let mut pill = screen.ui.get_pill();
        pill.shown = true;
        pill.text = "3 of 12".into();
        screen.ui.set_pill(pill);
        screen.rest();
        Self {
            screen,
            modes,
            played,
            firsts,
        }
    }

    fn did(&self) -> Did {
        let ui = &self.screen.ui;
        assert_eq!(ui.get_page(), Page::NowPlaying);
        let asked = self.screen.asked();
        let played = self.played.borrow().clone();
        match (
            ui.get_menu_open(),
            *self.modes.borrow(),
            &played[..],
            &asked[..],
        ) {
            (false, 0, [], []) => Did::Nothing,
            (true, 0, [], []) => Did::Menu,
            (false, 1, [], []) => Did::Modes,
            (false, 0, [row], []) => Did::Row(*row),
            (false, 0, [], [action]) => Did::Asked(action.clone()),
            other => panic!("{other:?}"),
        }
    }
}

fn after_a_tap(name: &str, size: (u32, u32), at: (f32, f32)) -> Did {
    let watched = Watched::named(name, size);
    watched.screen.tap(at);
    watched.did()
}

/// A finger along the queue, slow enough to be taken by it and not by the page, and at rest
/// before it lifts: the list does not glide on.
fn scroll(screen: &Screen, from: (f32, f32), to: (f32, f32)) {
    let unit = screen.unit();
    let [from, to] = [from, to].map(|(x, y)| (x * unit, y * unit));
    finger(&screen.ui, 30, &[from, to, to]);
    render::advance_clock(Duration::from_secs(2));
    screen.rest();
}

fn row(canvas: f32, rank: usize) -> [f32; 4] {
    [PANE, ROWS + rank as f32 * PITCH, canvas - PANE, 100.0]
}

#[test]
fn each_key_of_the_strip_now_playing_answers_up_to_its_corners_and_not_past_them() {
    for size in STRIP_SIZES {
        for (place, does) in [
            ([12.0, 0.0, KEY, KEY], Did::Menu),
            ([780.0, 360.0, KEY, KEY], Did::Asked(LmsAction::Previous)),
            ([912.0, 344.0, 120.0, 120.0], Did::Asked(LmsAction::Pause)),
            ([1076.0, 360.0, KEY, KEY], Did::Asked(LmsAction::Next)),
            ([792.0, 486.0, 360.0, KEY], Did::Modes),
        ] {
            for at in corners(place) {
                assert_eq!(after_a_tap(PLAYING, size, at), does, "{size:?} {at:?}");
            }
            for at in around(place).into_iter().filter(|at| at.1 > 0.0) {
                assert_eq!(
                    after_a_tap(PLAYING, size, at),
                    Did::Nothing,
                    "{size:?} {at:?}"
                );
            }
        }
    }
}

#[test]
fn a_row_of_the_queue_beside_the_track_plays_from_one_end_to_the_other() {
    for size in STRIP_SIZES {
        for rank in 0..5 {
            for at in corners(row(canvas(size), rank)) {
                assert_eq!(
                    after_a_tap(PLAYING, size, at),
                    Did::Row(rank as i32),
                    "{size:?} {at:?}"
                );
            }
        }
        // The title of the pane, and the edge of the page.
        for at in [(PANE + 100.0, 44.0), (PANE - 4.0, 300.0)] {
            assert_eq!(
                after_a_tap(PLAYING, size, at),
                Did::Nothing,
                "{size:?} {at:?}"
            );
        }
    }
}

#[test]
fn a_finger_scrolls_the_queue_beside_the_track_and_nothing_else() {
    for size in STRIP_SIZES {
        let watched = Watched::named(PLAYING, size);
        let x = PANE + 150.0;
        let moved = watched
            .screen
            .moved(|_| scroll(&watched.screen, (x, 480.0), (x, 330.0)))
            .unwrap();
        assert!(moved.0.start >= PANE - 1.0, "{size:?} {moved:?}");
        assert!(moved.1.start >= ROWS - 1.0, "{size:?} {moved:?}");
        assert_eq!(watched.did(), Did::Nothing, "{size:?}");
        assert_eq!(watched.firsts.borrow().last(), Some(&0), "{size:?}");
        // Six tracks scroll by a row and a bit: the last one is then whole.
        let last = canvas(size) - 60.0;
        watched.screen.tap((last, 540.0));
        assert_eq!(watched.did(), Did::Row(5), "{size:?}");
    }
}

#[test]
fn a_sideways_slide_from_the_queue_turns_the_page() {
    for size in STRIP_SIZES {
        let far = canvas(size) - 40.0;
        for y in [44.0, 140.0, 440.0] {
            let watched = Watched::named(PLAYING, size);
            watched.screen.drag((PANE + 40.0, y), (far, y));
            assert_eq!(watched.screen.ui.get_page(), Page::Clock, "{size:?} {y}");
            assert!(watched.played.borrow().is_empty(), "{size:?} {y}");
            // Slow enough for the list to be offered the touch before the page takes it.
            let watched = Watched::named(PLAYING, size);
            scroll(&watched.screen, (PANE + 40.0, y), (far, y));
            assert_eq!(watched.screen.ui.get_page(), Page::Clock, "{size:?} {y}");
            assert!(watched.played.borrow().is_empty(), "{size:?} {y}");
        }
    }
}

#[test]
fn a_drag_on_the_strip_waveform_seeks_and_one_beside_it_turns_the_page() {
    let [x, y, w, h] = BARS;
    for size in STRIP_SIZES {
        for (at, to) in [(y + 3.0, y + 40.0), (y + h - 3.0, y + 40.0)] {
            let watched = Watched::named(PLAYING, size);
            watched.screen.drag((x + w * 0.25, at), (x + w * 0.75, to));
            match watched.did() {
                Did::Asked(LmsAction::Seek(to)) => {
                    assert!((to.as_secs_f32() - SECONDS * 0.75).abs() < 0.5, "{to:?}");
                }
                other => panic!("{size:?} {at}: {other:?}"),
            }
        }
        for at in [(x + 60.0, y - 4.0), (x + 60.0, y + h + 4.0)] {
            let watched = Watched::named(PLAYING, size);
            watched.screen.drag(at, (at.0 + 400.0, at.1));
            assert_eq!(watched.screen.ui.get_page(), Page::Clock, "{size:?} {at:?}");
        }
    }
}

#[test]
fn the_keys_of_the_strip_now_playing_rise_above_the_low_battery_banner() {
    let name = "strip-battery-now-low";
    for size in STRIP_SIZES {
        for (place, does) in [
            ([780.0, 292.0, KEY, KEY], Did::Asked(LmsAction::Previous)),
            ([912.0, 276.0, 120.0, 120.0], Did::Asked(LmsAction::Pause)),
            ([1076.0, 292.0, KEY, KEY], Did::Asked(LmsAction::Next)),
            ([792.0, 418.0, 360.0, KEY], Did::Modes),
        ] {
            for at in corners(place) {
                assert_eq!(after_a_tap(name, size, at), does, "{size:?} {at:?}");
            }
        }
    }
}

#[test]
fn the_last_row_beside_the_track_scrolls_clear_of_the_low_battery_banner() {
    for size in STRIP_SIZES {
        let watched = Watched::named("strip-battery-now-low", size);
        let x = PANE + 150.0;
        for _ in 0..3 {
            scroll(&watched.screen, (x, 480.0), (x, 180.0));
        }
        // The touch area of the banner starts at 506: the row ends there. Its top is touched,
        // for a row left at the bottom of the canvas also shows a few pixels over the banner.
        watched.screen.tap((x, 506.0 - PITCH + 3.0));
        assert_eq!(watched.did(), Did::Row(5), "{size:?}");
    }
}

#[test]
fn a_banner_over_the_strip_now_playing_pushes_the_queue_down_and_spares_the_keys() {
    let name = "strip-now-network-down";
    for size in STRIP_SIZES {
        let far = canvas(size) - 40.0;
        for at in [(PANE + 4.0, 184.0), (far, 276.0)] {
            assert_eq!(after_a_tap(name, size, at), Did::Row(0), "{size:?} {at:?}");
        }
        assert_eq!(after_a_tap(name, size, (far, 174.0)), Did::Nothing);
        let watched = Watched::named(name, size);
        let x = PANE + 150.0;
        for _ in 0..3 {
            scroll(&watched.screen, (x, 560.0), (x, 200.0));
        }
        watched.screen.tap((x, 585.0));
        assert_eq!(watched.did(), Did::Row(5), "{size:?}");
    }
}

#[test]
fn no_message_of_the_strip_now_playing_covers_its_keys() {
    for size in STRIP_SIZES {
        for name in ["strip-now-key-refused-fr", "strip-track-error-now-fr"] {
            for (place, does) in [
                ([780.0, 360.0, KEY, KEY], Did::Asked(LmsAction::Previous)),
                ([1076.0, 360.0, KEY, KEY], Did::Asked(LmsAction::Next)),
                ([792.0, 486.0, 360.0, KEY], Did::Modes),
            ] {
                for at in corners(place) {
                    assert_eq!(after_a_tap(name, size, at), does, "{name} {size:?} {at:?}");
                }
            }
        }
    }
}

#[test]
fn the_texts_and_times_of_the_strip_now_playing_stay_between_the_cover_and_the_queue() {
    for size in STRIP_SIZES {
        for name in [
            "strip-now",
            "strip-now-fr",
            "strip-now-long",
            "strip-now-hours",
            "strip-now-radio-fr",
            "strip-now-network-down",
            "strip-battery-now-low",
        ] {
            let watched = Watched::named(name, size);
            let screen = &watched.screen;
            let texts = screen
                .moved(|ui| {
                    let mut track = ui.get_track();
                    track.title = "".into();
                    track.artist = "".into();
                    track.album = "".into();
                    ui.set_track(track);
                })
                .unwrap();
            assert!(
                holds(&(690.0..1254.0), &texts.0),
                "{name} {size:?} {texts:?}"
            );
            let times = screen.moved(|ui| {
                let mut track = ui.get_track();
                track.total = "".into();
                ui.set_track(track);
                let mut time = ui.get_time();
                time.elapsed = "".into();
                ui.set_time(time);
            });
            let Some((x, y)) = times else { continue };
            assert!(holds(&(658.0..PANE), &x), "{name} {size:?} {x:?}");
            assert!(y.end <= 344.0, "{name} {size:?} {y:?}");
        }
    }
}

#[test]
fn a_tap_on_the_strip_waveform_seeks_up_to_both_ends() {
    let [x, y, w, h] = BARS;
    for size in STRIP_SIZES {
        for (at, part) in [(x + 1.0, 0.0), (x + w / 2.0, 0.5), (x + w - 1.0, 1.0)] {
            match after_a_tap(PLAYING, size, (at, y + h / 2.0)) {
                Did::Asked(LmsAction::Seek(to)) => {
                    let off = (to.as_secs_f32() - SECONDS * part).abs();
                    assert!(off < 1.5, "{size:?} {part}: {to:?}");
                }
                other => panic!("{size:?} {at}: {other:?}"),
            }
        }
    }
}

#[test]
fn only_the_strip_now_playing_has_the_queue_beside_it() {
    for size in STRIP_SIZES {
        let screen = Screen::named(PLAYING, size);
        assert!(screen.ui.get_queue_beside());
        screen.ui.set_page(Page::Clock);
        assert!(!screen.ui.get_queue_beside());
    }
    assert!(
        !Screen::named("now-playing", (1280, 720))
            .ui
            .get_queue_beside()
    );
    let square = offscreen_window().unwrap();
    show_scene(&square, &scene_named("now-playing"), 720, 720).unwrap();
    assert!(!square.get_queue_beside());
}

#[test]
fn each_state_of_the_queue_beside_the_track_has_its_own_drawing() {
    let drawn = |name: &str| {
        let (w, h) = STRIP_SIZES[0];
        let screen = Screen::named(name, (w, h));
        render_capture(&screen.ui, w, h).unwrap().pixels
    };
    let resting = drawn("strip-now");
    for state in [
        "long",
        "end",
        "loading",
        "empty",
        "refused",
        "down",
        "play-refused",
    ] {
        assert!(
            drawn(&format!("strip-now-queue-{state}")) != resting,
            "{state}"
        );
    }
}

#[test]
fn no_text_of_the_strip_now_playing_is_wider_than_its_box() {
    // The icon of a banner, its margin and the one after the text.
    const BANNER: f32 = 120.0;
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let fits = |text: &str, size: f32, weight: f32, room: f32| {
            let found = width(text, size, weight);
            assert!(found <= room, "{canvas} {text:?}: {found} > {room}");
        };
        let notice = canvas - 24.0 - (canvas - 564.0).clamp(1188.0, 1310.0) - BANNER;
        for lang in text::Lang::ALL {
            for label in [
                text::Label::CouldntPlay,
                text::Label::CouldntAct,
                text::Label::ServerUnreachable,
            ] {
                fits(lang.label(label), 28.0, 600.0, notice);
            }
            // The one message of the queue that takes two lines.
            let mut line = String::new();
            let mut lines = 1;
            for word in lang.label(text::Label::CouldntLoad).split(' ') {
                let longer = format!("{line} {word}").trim().to_owned();
                line = if width(&longer, 28.0, 600.0) > notice {
                    lines += 1;
                    word.to_owned()
                } else {
                    longer
                };
            }
            assert!(lines <= 2, "{canvas}: {lines} lines");
            fits(
                lang.label(text::Label::Queue),
                36.0,
                600.0,
                canvas - PANE - 48.0,
            );
        }
        for scene in strip_scenes(Page::NowPlaying, false) {
            let view = scene.model.now_view(scene.at);
            fits(&view.error_title, 28.0, 600.0, canvas - 48.0 - BANNER);
            fits(&view.error_sub, 28.0, 300.0, canvas - 48.0 - BANNER);
        }
    }
}
