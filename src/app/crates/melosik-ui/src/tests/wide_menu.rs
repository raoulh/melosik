//! The menu over the whole wide screen: its header, the page under it, its opening, an alarm that
//! rings over it, the width of its texts.

use super::date_time::width;
use super::wide::{Screen, WIDE};
use super::*;
use melosik_core::{DateFormat, RingSound, Ringing, UiUpdate};

use crate::view::WallClock;
use crate::written::date;

/// The menu key of a page, and what is there in the menu.
const MENU: (f32, f32) = (60.0, 44.0);
/// Half way of an opening, or nearly.
const PART: Duration = Duration::from_millis(50);

/// One point in each of the six tiles.
fn tiles(width: f32) -> [(f32, f32); 6] {
    let small = |n: f32| (24.0 + (width - 48.0) * (n + 0.5) / 4.0, 580.0);
    [
        (width / 4.0, 270.0),
        (width * 3.0 / 4.0, 270.0),
        small(0.0),
        small(1.0),
        small(2.0),
        small(3.0),
    ]
}

#[test]
fn both_keys_of_the_header_answer_up_to_their_corners() {
    for size in WIDE {
        let width = Screen::named("menu", size).width();
        for (left, sent) in [
            (16.0, vec![UiCommand::Standby(true)]),
            (width - 104.0, Vec::new()),
        ] {
            for (x, y) in [(3.0, 3.0), (85.0, 3.0), (3.0, 85.0), (85.0, 85.0)] {
                let screen = Screen::named("menu", size);
                screen.tap((left + x, y));
                let what = format!("{size:?} {left} {x} {y}");
                assert!(!screen.ui.get_menu_open(), "{what}");
                assert_eq!(screen.ui.get_page(), Page::NowPlaying, "{what}");
                assert_eq!(*screen.sink.sent.borrow(), sent, "{what}");
            }
        }
        let screen = Screen::named("menu", size);
        for (x, y) in [
            (12.0, 44.0),
            (108.0, 44.0),
            (width / 2.0, 44.0),
            (width - 108.0, 44.0),
            (width - 12.0, 44.0),
            (60.0, 92.0),
            (width - 60.0, 92.0),
        ] {
            screen.tap((x, y));
            assert_eq!(screen.found(), (Page::NowPlaying, true, 0), "{size:?} {x}");
        }
    }
}

#[test]
fn the_menu_is_the_same_over_a_wide_page_and_over_one_in_its_square() {
    for size in WIDE {
        let menus = ["clock-day", "night-theme"].map(|name| {
            let screen = Screen::named(name, size);
            let page = screen.ui.get_page();
            let before = screen.rest();
            // A page in its square has a back key there: nothing on it opens the menu.
            if screen.ui.invoke_has_wide(page) {
                screen.tap(MENU);
            } else {
                screen.ui.invoke_open_menu();
                screen.rest();
            }
            assert_eq!(screen.found(), (page, true, 0), "{name} {size:?}");
            screen.tap((screen.width() - 60.0, 44.0));
            assert_eq!(screen.found(), (page, false, 0), "{name} {size:?}");
            assert!(screen.rest() == before, "{name} {size:?}");

            let mut scene = scene_named("menu");
            scene.page = page;
            Screen::on(scene, size).rest()
        });
        assert!(menus[0] == menus[1], "{size:?}");
    }
}

#[test]
fn a_menu_closed_during_its_opening_leaves_the_page_as_it_was() {
    for size in WIDE {
        let screen = Screen::named("clock-day", size);
        let row = size.0 as usize;
        let page = screen.rest();
        screen.tap(MENU);
        let menu = screen.rest();
        screen.ui.invoke_close_menu();
        assert!(screen.rest() == page, "{size:?}");

        // Between the page and the menu, up to both edges of the screen.
        let fades = |shot: &[slint::Rgb8Pixel], what: &str| {
            for columns in [0..row / 8, row * 7 / 8..row] {
                let part = |pixels: &[slint::Rgb8Pixel]| -> Vec<_> {
                    let rows = pixels.chunks(row);
                    rows.flat_map(|line| line[columns.clone()].to_vec())
                        .collect()
                };
                assert!(part(shot) != part(&page), "{what} {size:?} {columns:?}");
                assert!(part(shot) != part(&menu), "{what} {size:?} {columns:?}");
            }
        };
        let key = MENU.0 * screen.unit();
        tap(&screen.ui, key, MENU.1 * screen.unit());
        assert!(screen.ui.get_menu_open() && !screen.ui.get_sliding());
        fades(&screen.later(PART), "opening");
        screen.ui.invoke_close_menu();
        fades(&screen.later(PART / 2), "closing");
        let (x, y) = tiles(screen.width())[5];
        tap(&screen.ui, x * screen.unit(), y * screen.unit());
        assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?}");
        // The menu key is still lit: its fade starts with the first frame past the press.
        screen.rest();
        assert!(screen.rest() == page, "{size:?}");
    }
}

#[test]
fn an_alarm_that_rings_covers_the_open_menu_and_gives_it_back() {
    for (w, h) in WIDE {
        let ringing = Ringing {
            id: "1".into(),
            sound: RingSound::Server,
        };
        let shots = [true, false].map(|menu| {
            let ui = offscreen_window().unwrap();
            let mut scene = scene_named("menu");
            scene.menu = menu;
            show_scene(&ui, &scene, w, h).unwrap();
            let picture = || render_capture(&ui, w, h).unwrap().pixels;
            let before = picture();
            let (wall, at) = (scene.wall, scene.at);
            let model = Rc::new(RefCell::new(scene.model));
            let sink = Rc::new(Sink::default());
            wire_commands(&ui, model.clone(), sink.clone(), move || at);
            let told = |ringing| {
                let update = UiUpdate::AlarmRinging(ringing);
                model.borrow_mut().apply(&update, at);
                present(&ui, &model.borrow(), &wall, at);
                picture()
            };
            let rings = told(Some(ringing.clone()));
            assert!(rings != before, "{w}x{h}");

            let unit = h as f32 / 720.0;
            let width = w as f32 / unit;
            let keys = [MENU, (width - 60.0, 44.0)];
            for (x, y) in tiles(width).into_iter().chain(keys) {
                tap(&ui, x * unit, y * unit);
                assert_eq!(ui.get_page(), Page::NowPlaying, "{w}x{h} {x} {y}");
                assert_eq!(ui.get_menu_open(), menu, "{w}x{h} {x} {y}");
            }
            let standby = UiCommand::Standby(true);
            assert!(!sink.sent.borrow().contains(&standby), "{w}x{h}");
            assert!(told(None) == before, "{w}x{h}: the alarm is over");
            rings
        });
        assert!(shots[0] == shots[1], "{w}x{h}");
    }
}

/// Lines of a text broken at its spaces only: `None` if a word is wider than the box.
pub(super) fn lines(text: &str, size: f32, weight: f32, room: f32) -> Option<usize> {
    let wide = |text: &str| width(text, size, weight) > room;
    let mut count = 1;
    let mut line = String::new();
    for word in text.split_whitespace() {
        if wide(word) {
            return None;
        }
        let longer = format!("{line} {word}");
        if wide(longer.trim_start()) {
            count += 1;
            line = word.to_owned();
        } else {
            line = longer.trim_start().to_owned();
        }
    }
    Some(count)
}

#[test]
fn no_text_of_the_wide_menu_is_wider_than_its_box() {
    let menus: Vec<_> = scenes::all()
        .into_iter()
        .filter(|scene| scene.menu && scene.menu_text.is_none())
        .collect();
    assert!(menus.len() > 12);
    let today = scene_named("menu").wall;
    for size in WIDE {
        let canvas = Screen::named("menu", size).width();
        let (large, small) = ((canvas - 64.0) / 2.0, (canvas - 96.0) / 4.0);
        let on_one = |text: &str, size: f32, weight: f32, room: f32| {
            assert_eq!(lines(text, size, weight, room), Some(1), "{canvas} {text}");
        };
        let on_two = |text: &str, size: f32, weight: f32, room: f32| {
            let count = lines(text, size, weight, room);
            assert!(count.is_some_and(|n| n <= 2), "{canvas} {text}: {count:?}");
        };
        for lang in text::Lang::ALL {
            for (weekday, month) in (0..7).flat_map(|w| (1..=12).map(move |m| (w, m))) {
                let wall = WallClock {
                    weekday,
                    day: 30,
                    month,
                    ..today
                };
                for format in DateFormat::ALL {
                    let date = date(format, lang, &wall);
                    assert!(width(&date, 28.0, 300.0) <= large - 32.0, "{date}");
                }
            }
        }
        for scene in &menus {
            let names = scene.model.menu_view();
            // Beside the icon of the battery, the narrower of the two headers.
            on_one(&names.title, 36.0, 600.0, canvas - 336.0);
            on_one(&names.clock, 40.0, 600.0, large - 32.0);
            on_one(&names.now, 28.0, 300.0, large - 252.0);
            for name in [&names.queue, &names.browse, &names.alarms, &names.settings] {
                on_two(name, 34.0, 600.0, small - 32.0);
            }
            on_two(
                &scene.model.menu_queue_sub(scene.at),
                28.0,
                300.0,
                small - 32.0,
            );
            on_two(&scene.model.menu_alarms_sub(), 28.0, 300.0, small - 32.0);
            let (_, now) = scene.model.menu_now_view(scene.at);
            // The title of a track is cut when it is too long, never what the app says itself.
            if now.artist.is_empty() && !now.live {
                on_two(&now.title, 40.0, 600.0, large - 252.0);
            }
        }
    }
}
