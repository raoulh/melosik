//! The wide Now playing: what each of its keys takes, where a seek lands, which drag slides the
//! page, and the room its words have.

use super::*;
use crate::tests::press::move_to;
use melosik_core::{LmsAction, LmsRequest};
use std::cell::Cell;
use std::ops::Range;

const PLAYING: &str = "now-waveform-light";
const SECONDS: f32 = 245.0;
const COLUMN: f32 = 648.0;
const COVER_END: f32 = 616.0;
const BARS: f32 = 736.0;
/// The middle of the waveform, up and down.
const WAVE_Y: f32 = 488.0;

type Clear = fn(&mut TrackData);

#[derive(Clone, Debug, PartialEq)]
enum Did {
    Nothing,
    Menu,
    Queue,
    Modes,
    Asked(LmsAction),
}

impl Screen {
    /// The width of the waveform.
    fn bars(&self) -> f32 {
        self.width() - 848.0
    }

    pub(in crate::tests) fn asked(&self) -> Vec<LmsAction> {
        let sent = self.sink.sent.borrow();
        let action = |command: &UiCommand| match command {
            UiCommand::Lms(LmsRequest { action, .. }) => action.clone(),
            other => panic!("{other:?}"),
        };
        sent.iter().map(action).collect()
    }

    pub(in crate::tests) fn drag(&self, from: (f32, f32), to: (f32, f32)) {
        self.drag_with(from, to, || ());
    }

    /// Calls `each` after each step of the finger.
    pub(in crate::tests) fn drag_with(&self, from: (f32, f32), to: (f32, f32), each: impl Fn()) {
        const STEPS: u8 = 8;
        let unit = self.unit();
        let at = |part: f32| {
            let along = |a: f32, b: f32| (a + (b - a) * part) * unit;
            (along(from.0, to.0), along(from.1, to.1))
        };
        press(&self.ui, at(0.0));
        for step in 1..=STEPS {
            move_to(&self.ui, at(f32::from(step) / f32::from(STEPS)));
            each();
        }
        release(&self.ui, at(1.0));
        self.ui.invoke_end_slide();
        self.rest();
    }

    /// The columns and the rows, in the canvas, of all that `change` moves on the screen.
    pub(in crate::tests) fn moved(
        &self,
        change: impl Fn(&AppWindow),
    ) -> Option<(Range<f32>, Range<f32>)> {
        let before = self.rest();
        change(&self.ui);
        let after = self.rest();
        let row = self.size.0 as usize;
        let places: Vec<_> = (0..before.len())
            .filter(|at| before[*at] != after[*at])
            .map(|at| (at % row, at / row))
            .collect();
        let range = |of: fn(&(usize, usize)) -> usize| {
            let low = places.iter().map(of).min()? as f32;
            let high = places.iter().map(of).max()? as f32 + 1.0;
            Some(low / self.unit()..high / self.unit())
        };
        Some((range(|at| at.0)?, range(|at| at.1)?))
    }
}

/// Whether `inner` lies in `outer`, the edge of a letter being shared by two pixels.
pub(in crate::tests) fn holds(outer: &Range<f32>, inner: &Range<f32>) -> bool {
    outer.start - 2.0 <= inner.start && inner.end <= outer.end + 2.0
}

fn after_a_tap(size: (u32, u32), at: (f32, f32)) -> Did {
    let screen = Screen::named(PLAYING, size);
    let modes = Rc::new(Cell::new(0));
    let count = modes.clone();
    screen.ui.on_now_modes(move || count.set(count.get() + 1));
    let mut pill = screen.ui.get_pill();
    pill.shown = true;
    pill.text = "Shuffle songs".into();
    screen.ui.set_pill(pill);
    screen.rest();
    screen.tap(at);
    let asked = screen.asked();
    match (screen.ui.get_page(), screen.ui.get_menu_open(), modes.get()) {
        (Page::NowPlaying, false, 0) if asked.is_empty() => Did::Nothing,
        (Page::NowPlaying, false, 0) if asked.len() == 1 => Did::Asked(asked[0].clone()),
        (Page::NowPlaying, true, 0) if asked.is_empty() => Did::Menu,
        (Page::Queue, false, 0) if asked.is_empty() => Did::Queue,
        (Page::NowPlaying, false, 1) if asked.is_empty() => Did::Modes,
        other => panic!("{size:?} {at:?}: {other:?} {asked:?}"),
    }
}

#[test]
fn each_key_answers_up_to_its_corners_and_not_past_them() {
    for size in WIDE {
        let width = size.0 as f32 * 720.0 / size.1 as f32;
        let middle = COLUMN + (width - COLUMN - 24.0) / 2.0;
        for (x, y, w, h, does) in [
            (16.0, 0.0, 88.0, 88.0, Did::Menu),
            ((width - 360.0) / 2.0, 0.0, 360.0, 88.0, Did::Modes),
            (width - 104.0, 0.0, 88.0, 88.0, Did::Queue),
            (
                middle - 192.0,
                576.0,
                88.0,
                88.0,
                Did::Asked(LmsAction::Previous),
            ),
            (
                middle - 60.0,
                560.0,
                120.0,
                120.0,
                Did::Asked(LmsAction::Pause),
            ),
            (
                middle + 104.0,
                576.0,
                88.0,
                88.0,
                Did::Asked(LmsAction::Next),
            ),
        ] {
            for x in [x + 4.0, x + w - 4.0] {
                for y in [y + 4.0, y + h - 4.0] {
                    assert_eq!(after_a_tap(size, (x, y)), does, "{size:?} {x},{y}");
                }
            }
            let beside = [
                (x - 4.0, y + h / 2.0),
                (x + w + 4.0, y + h / 2.0),
                (x + w / 2.0, y - 4.0),
                (x + w / 2.0, y + h + 4.0),
            ];
            for at in beside.into_iter().filter(|at| at.1 > 0.0) {
                assert_eq!(after_a_tap(size, at), Did::Nothing, "{size:?} {at:?}");
            }
        }
    }
}

fn seeks_to(screen: &Screen, seconds: f32) -> bool {
    match &screen.asked()[..] {
        [LmsAction::Seek(to)] => (to.as_secs_f32() - seconds).abs() < 0.2,
        _ => false,
    }
}

#[test]
fn a_tap_seeks_where_the_finger_is_up_to_both_ends_of_the_bar() {
    for size in WIDE {
        for waveform in [true, false] {
            let tapped = |of_x: fn(f32) -> f32, y: f32| {
                let screen = Screen::named(PLAYING, size);
                screen.ui.set_wave_shown(waveform);
                screen.rest();
                screen.tap((BARS + of_x(screen.bars()), y));
                screen
            };
            let what = format!("{size:?} waveform {waveform}");
            let part = SECONDS / tapped(|_| 0.0, 0.0).bars();
            for y in [448.0, WAVE_Y, 528.0] {
                assert!(seeks_to(&tapped(|_| 1.0, y), part), "{what} {y}: start");
                let middle = tapped(|w| w / 2.0, y);
                assert!(seeks_to(&middle, SECONDS / 2.0), "{what} {y}: middle");
                let end = tapped(|w| w - 1.0, y);
                assert!(seeks_to(&end, SECONDS - part), "{what} {y}: end");
            }
            for beside in [
                tapped(|_| -4.0, WAVE_Y),
                tapped(|w| w + 4.0, WAVE_Y),
                tapped(|w| w / 2.0, 440.0),
                tapped(|w| w / 2.0, 536.0),
            ] {
                assert_eq!(beside.found(), (Page::NowPlaying, false, 0), "{what}");
            }
        }
    }
}

#[test]
fn a_drag_from_the_waveform_seeks_where_it_ends_and_leaves_the_page_still() {
    for size in WIDE {
        let dragged = |from: f32, to: f32, y: f32| {
            let screen = Screen::named(PLAYING, size);
            let at = |part: f32| BARS + part * screen.bars();
            screen.drag((at(from), WAVE_Y), (at(to), y));
            assert_eq!(screen.ui.get_page(), Page::NowPlaying, "{size:?}");
            screen
        };
        for (from, to, reached) in [
            (0.02, 0.75, 0.75),
            (0.98, 0.25, 0.25),
            (0.1, 1.06, 1.0),
            (0.9, -0.5, 0.0),
        ] {
            let screen = dragged(from, to, WAVE_Y);
            assert!(
                seeks_to(&screen, reached * SECONDS),
                "{size:?} {from} {to}: {:?}",
                screen.asked()
            );
        }
        // The finger gives the seek up when it leaves the bar upwards or downwards.
        for y in [400.0, 600.0] {
            assert_eq!(dragged(0.2, 0.7, y).asked(), [], "{size:?} {y}");
        }
    }
}

#[test]
fn a_drag_that_ends_on_another_track_seeks_nothing() {
    for size in WIDE {
        let dragged = |title: Option<&str>| {
            let screen = Screen::named(PLAYING, size);
            let at = |part: f32| (BARS + part * screen.bars(), WAVE_Y);
            let steps = Cell::new(0);
            screen.drag_with(at(0.2), at(0.7), || {
                screen.later(Duration::from_millis(40));
                steps.set(steps.get() + 1);
                // The bar is told of the finger only 100 ms after it lands.
                if let (5, Some(title)) = (steps.get(), title) {
                    let mut track = screen.ui.get_track();
                    track.title = title.into();
                    screen.ui.set_track(track);
                }
            });
            assert_eq!(screen.ui.get_page(), Page::NowPlaying, "{size:?}");
            screen.asked()
        };
        assert_eq!(dragged(None).len(), 1, "{size:?}");
        assert_eq!(dragged(Some("Next")), [], "{size:?}");
    }
}

#[test]
fn a_tap_on_the_bar_of_the_square_seeks_only_in_the_track_it_was_pressed_on() {
    let tapped = |title: Option<&str>| {
        let (ui, model, sink) = alarms_with_sink(PLAYING);
        let size = (720, 720);
        let screen = Screen {
            ui,
            sink,
            model,
            size,
            high: 720.0,
        };
        assert!(!screen.ui.get_wide());
        let at = (360.0, WAVE_Y);
        press(&screen.ui, at);
        // The bar is told of the finger only 100 ms after it lands.
        screen.later(Duration::from_millis(200));
        if let Some(title) = title {
            let mut track = screen.ui.get_track();
            track.title = title.into();
            screen.ui.set_track(track);
            screen.later(Duration::ZERO);
        }
        release(&screen.ui, at);
        screen.rest();
        screen
    };
    let same = tapped(None);
    assert!(seeks_to(&same, SECONDS / 2.0), "{:?}", same.asked());
    assert_eq!(tapped(Some("Next")).asked(), []);
}

#[test]
fn a_drag_from_the_bar_of_a_radio_slides_to_the_clock() {
    for size in WIDE {
        let screen = Screen::named("now-radio", size);
        let at = |part: f32| (BARS + part * screen.bars(), WAVE_Y);
        screen.drag(at(0.1), at(0.9));
        assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?}");
    }
}

#[test]
fn a_drag_from_beside_the_waveform_slides_to_the_clock() {
    for size in WIDE {
        let width = size.0 as f32 * 720.0 / size.1 as f32;
        for from in [
            (60.0, 300.0),
            (300.0, 400.0),
            (BARS - 6.0, WAVE_Y),
            (BARS + 40.0, 436.0),
            (BARS + 40.0, 540.0),
        ] {
            let screen = Screen::named(PLAYING, size);
            screen.drag(from, (from.0 + 400.0, from.1));
            assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?} {from:?}");
        }
        // The finger comes to the bar and leaves the glass there: it seeks nothing.
        for (from, to) in [
            ((BARS - 20.0, WAVE_Y), (BARS + 90.0, WAVE_Y)),
            ((BARS + 40.0, 400.0), (BARS + 40.0, WAVE_Y)),
        ] {
            let screen = Screen::named(PLAYING, size);
            screen.drag_with(from, to, || {
                screen.later(Duration::from_millis(40));
            });
            assert_eq!(screen.asked(), [], "{size:?} {from:?}");
        }
        let screen = Screen::named(PLAYING, size);
        screen.drag((width - 60.0, WAVE_Y), (width - 460.0, WAVE_Y));
        // Nothing lies on that side of the page.
        assert_eq!(screen.found(), (Page::NowPlaying, false, 0), "{size:?}");
    }
}

#[test]
fn the_texts_of_a_track_stay_in_their_column() {
    for size in WIDE {
        for name in [
            "now-playing",
            "now-playing-long",
            "now-playing-greek",
            "now-playing-cyrillic",
            "now-playing-latin-ext",
            "now-playing-fr",
            "now-radio",
            "now-radio-fr",
            "now-key-refused-long",
        ] {
            let screen = Screen::named(name, size);
            let column = COLUMN..screen.width() - 24.0;
            let clear: [(Range<f32>, Clear); 3] = [
                (128.0..216.0, |track| track.title = "".into()),
                (220.0..300.0, |track| track.artist = "".into()),
                (304.0..372.0, |track| track.album = "".into()),
            ];
            let mut seen = 0;
            for (rows, clear) in clear {
                let moved = screen.moved(|ui| {
                    let mut track = ui.get_track();
                    clear(&mut track);
                    ui.set_track(track);
                });
                let Some((x, y)) = moved else { continue };
                seen += 1;
                let what = format!("{name} {size:?}: {x:?} {y:?}");
                assert!(holds(&column, &x) && holds(&rows, &y), "{what}");
            }
            assert!(seen >= 2, "{name} {size:?}");
        }
    }
}

#[test]
fn a_time_of_hours_covers_neither_the_cover_nor_the_waveform() {
    for size in WIDE {
        for text in ["2:41", "59:59", "4:44:44", "12:34:56"] {
            let screen = Screen::named(PLAYING, size);
            screen.ui.set_time(TimeData {
                elapsed: text.into(),
                ..screen.ui.get_time()
            });
            screen.ui.set_track(TrackData {
                total: text.into(),
                ..screen.ui.get_track()
            });
            let (elapsed, _) = screen
                .moved(|ui| {
                    ui.set_time(TimeData {
                        elapsed: "".into(),
                        ..ui.get_time()
                    });
                })
                .unwrap();
            let (total, _) = screen
                .moved(|ui| {
                    ui.set_track(TrackData {
                        total: "".into(),
                        ..ui.get_track()
                    });
                })
                .unwrap();
            let what = format!("{text} {size:?}: {elapsed:?} {total:?}");
            assert!(holds(&(COVER_END + 4.0..BARS - 4.0), &elapsed), "{what}");
            let after = BARS + screen.bars() + 4.0;
            assert!(holds(&(after..screen.width() - 4.0), &total), "{what}");
        }
    }
}

#[test]
fn the_words_of_a_state_stay_in_its_panel() {
    for size in WIDE {
        for name in [
            "now-loading",
            "now-nothing",
            "now-unreachable",
            "now-no-server",
            "now-no-server-fr",
            "now-network-down",
            "now-network-down-unreachable-fr",
            "now-error-banner",
            "now-key-refused",
            "now-key-refused-fr",
            "now-key-refused-long",
            "now-key-unreachable",
            "now-key-unreachable-fr",
        ] {
            let screen = Screen::named(name, size);
            let now = screen.ui.get_now();
            let panel = if now.state == NowState::Loading {
                COLUMN + 48.0..screen.width() - 72.0
            } else {
                48.0..screen.width() - 48.0
            };
            let words = screen.moved(|ui| {
                ui.set_now(NowData {
                    state_title: "".into(),
                    state_sub: "".into(),
                    state_action: "".into(),
                    ..ui.get_now()
                });
            });
            // The spinner of a page that loads turns meanwhile: only what must be there is read.
            let banner = now.error_shown.then(|| {
                screen
                    .moved(|ui| {
                        ui.set_now(NowData {
                            error_title: "".into(),
                            error_sub: "".into(),
                            ..ui.get_now()
                        });
                    })
                    .unwrap()
            });
            assert!(words.is_some() || banner.is_some(), "{name}");
            for (x, _) in words.iter() {
                assert!(holds(&panel, x), "{name} {size:?}: {x:?}");
            }
            for (x, _) in banner.iter() {
                let inside = 24.0..screen.width() - 48.0;
                assert!(holds(&inside, x), "{name} {size:?}: {x:?}");
            }
        }
    }
}
