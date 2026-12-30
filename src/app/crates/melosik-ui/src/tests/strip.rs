//! The strip layout: which screens get it, what a finger finds on the Clock and in the menu from one
//! end to the other, the width of their texts.

use super::date_time::width;
use super::wide::Screen;
use super::wide_menu::lines;
use super::*;
use crate::scenes::strip::STRIP_SIZES;
use crate::view::WallClock;
use crate::written::date;
use melosik_core::{DateFormat, ServerCommand};

mod albums;
mod battery;
mod editor;
mod keyboard;
mod lists;
mod night_volume;
mod pages;
mod playing;
mod ringing;
mod settings;
mod sheet;
mod together;

const MENU: (f32, f32) = (60.0, 44.0);
/// The smallest side of a touch key.
const KEY: f32 = 88.0;

/// Four points just inside a box: left, top, width, height.
fn corners([x, y, w, h]: [f32; 4]) -> [(f32, f32); 4] {
    let (left, right) = (x + 3.0, x + w - 3.0);
    let (top, bottom) = (y + 3.0, y + h - 3.0);
    [(left, top), (right, top), (left, bottom), (right, bottom)]
}

/// Four points just outside, in the middle of each side.
fn around([x, y, w, h]: [f32; 4]) -> [(f32, f32); 4] {
    [
        (x - 4.0, y + h / 2.0),
        (x + w + 4.0, y + h / 2.0),
        (x + w / 2.0, y - 4.0),
        (x + w / 2.0, y + h + 4.0),
    ]
}

/// The six tiles of the menu, from left to right.
fn tile(canvas: f32, rank: usize) -> [f32; 4] {
    let wide = (canvas - 7.0 * 16.0) / 6.0;
    [16.0 + rank as f32 * (wide + 16.0), 120.0, wide, 446.0]
}

fn canvas((w, h): (u32, u32)) -> f32 {
    594.0 * w as f32 / h as f32
}

fn info((width_px, height_px): (u32, u32)) -> ScreenInfo {
    ScreenInfo {
        width_px,
        height_px,
        diagonal_mm: None,
    }
}

#[test]
fn a_screen_of_the_shape_of_a_strip_gets_it_and_no_other() {
    let ui = offscreen_window().unwrap();
    let theme = ui.global::<Theme>();
    let others = [
        ((720, 720), Layout::Square),
        ((1280, 720), Layout::Wide),
        ((1119, 400), Layout::CenteredSquare),
        ((1441, 400), Layout::CenteredSquare),
        ((400, 0), Layout::CenteredSquare),
    ];
    for size in STRIP_SIZES {
        let (layout, scale) = set_screen(&ui, info(size), None);
        assert_eq!(layout, Layout::Strip, "{size:?}");
        assert!(theme.get_strip() && !ui.get_wide(), "{size:?}");
        assert!((scale - size.1 as f32 / 594.0).abs() < 1e-4, "{size:?}");
        assert!((theme.get_scale() - scale).abs() < 1e-4, "{size:?}");
        for (other, layout) in others {
            let (found, scale) = set_screen(&ui, info(other), None);
            assert_eq!(found, layout, "{other:?}");
            assert_eq!(scale, scale_for(info(other), None), "{other:?}");
            assert!(!theme.get_strip(), "{other:?}");
            assert_eq!(ui.get_wide(), layout == Layout::Wide, "{other:?}");
            assert!((theme.get_scale() - scale).abs() < 1e-4, "{other:?}");
        }
    }
}

/// Larger keys would no longer hold in the height.
#[test]
fn neither_the_diagonal_nor_a_forced_scale_changes_the_keys_of_a_strip() {
    let ui = offscreen_window().unwrap();
    for size in STRIP_SIZES {
        let plain = set_screen(&ui, info(size), None);
        for diagonal in [50.0, 193.0, 400.0] {
            let screen = ScreenInfo {
                diagonal_mm: Some(diagonal),
                ..info(size)
            };
            assert_eq!(set_screen(&ui, screen, None), plain, "{size:?} {diagonal}");
        }
        for forced in [0.5, 1.5] {
            let found = set_screen(&ui, info(size), Some(forced));
            assert_eq!(found, plain, "{size:?} {forced}");
        }
    }
}

#[test]
fn the_strip_clock_leads_to_its_cards_and_to_the_menu() {
    for size in STRIP_SIZES {
        let right = canvas(size);
        let alarms = [right - 696.0, 135.0, 324.0, 300.0];
        let playing = [right - 348.0, 135.0, 324.0, 300.0];
        for (place, found) in [
            ([16.0, 0.0, KEY, KEY], (Page::Clock, true, 0)),
            (alarms, (Page::Alarms, false, 0)),
            (playing, (Page::NowPlaying, false, 0)),
        ] {
            for at in corners(place) {
                let screen = Screen::named("strip-clock", size);
                screen.tap(at);
                assert_eq!(screen.found(), found, "{size:?} {at:?}");
            }
            let screen = Screen::named("strip-clock", size);
            for at in around(place) {
                screen.tap(at);
                let still = (Page::Clock, false, 0);
                assert_eq!(screen.found(), still, "{size:?} {at:?}: beside");
            }
        }
    }
}

#[test]
fn the_strip_card_without_alarm_adds_one() {
    for size in STRIP_SIZES {
        let left = canvas(size) - 696.0;
        for x in [left + 28.0, left + 100.0] {
            for y in [188.0 + 4.0, 188.0 + KEY - 4.0] {
                let screen = Screen::named("strip-clock-no-alarm", size);
                screen.tap((x, 135.0 + y));
                assert!(screen.ui.get_editor().open, "{size:?} {x} {y}");
            }
        }
    }
}

/// A banner under the header moves the cards down with the rest; that of a low battery does not.
#[test]
fn the_banner_of_the_strip_clock_answers_from_one_end_to_the_other() {
    for size in STRIP_SIZES {
        let right = canvas(size);
        let place = [24.0, 88.0, right - 48.0, KEY];
        for at in corners(place) {
            let screen = Screen::named("strip-clock-network-down-fr", size);
            screen.tap(at);
            assert_eq!(screen.ui.get_page(), Page::Network, "{size:?} {at:?}");
        }
        for (name, top) in [
            ("strip-clock-network-down", 188.0),
            ("strip-battery-clock-low", 135.0),
        ] {
            let card = [right - 348.0, top, 324.0, 300.0];
            for at in corners(card) {
                let screen = Screen::named(name, size);
                screen.tap(at);
                assert_eq!(screen.ui.get_page(), Page::NowPlaying, "{name} {at:?}");
            }
        }
    }
}

#[test]
fn the_rows_of_the_strip_clock_without_a_server_answer_at_both_ends() {
    for size in STRIP_SIZES {
        let left = canvas(size) - 696.0;
        for x in [left + 4.0, left + 668.0] {
            for y in [188.0 + 4.0, 188.0 + KEY] {
                let screen = Screen::named("strip-clock-no-server", size);
                screen.tap((x, y));
                let sent = screen.sink.sent.borrow();
                let search = UiCommand::Server(ServerCommand::Search);
                assert_eq!(*sent, [search], "{size:?} {x} {y}");

                let screen = Screen::named("strip-clock-no-server", size);
                screen.tap((x, y + 101.0));
                assert_eq!(screen.ui.get_page(), Page::Server, "{size:?} {x} {y}");
            }
        }
    }
}

#[test]
fn the_banner_of_a_track_error_closes_where_the_strip_draws_it() {
    for size in STRIP_SIZES {
        let place = [canvas(size) - 696.0, 446.0, 672.0, 136.0];
        for name in ["strip-track-error-clock", "strip-track-error-menu"] {
            for at in corners(place) {
                let screen = Screen::named(name, size);
                assert!(screen.ui.get_track_error().open, "{name} {size:?}");
                let before = screen.found();
                screen.tap(at);
                assert!(!screen.ui.get_track_error().open, "{name} {size:?} {at:?}");
                assert_eq!(screen.found(), before, "{name} {size:?} {at:?}");
            }
            for x in [place[0] - 8.0, place[0] + place[2] + 8.0] {
                let screen = Screen::named(name, size);
                screen.tap((x, 514.0));
                assert!(screen.ui.get_track_error().open, "{name} {size:?} {x}");
            }
        }
    }
}

#[test]
fn a_touch_anywhere_wakes_the_strip_night_clock() {
    for size in STRIP_SIZES {
        let right = canvas(size);
        for at in [MENU, (4.0, 590.0), (right - 4.0, 4.0), (right / 2.0, 300.0)] {
            let screen = Screen::named("strip-night-amber", size);
            screen.tap(at);
            assert_eq!(screen.sink.touches.get(), 1, "{size:?} {at:?}");
            assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?} {at:?}");
        }
    }
}

#[test]
fn both_keys_of_the_strip_menu_answer_up_to_their_corners() {
    for size in STRIP_SIZES {
        let right = canvas(size);
        let off = [16.0, 0.0, 300.0, KEY];
        let close = [right - 104.0, 0.0, KEY, KEY];
        for (place, sent) in [(off, vec![UiCommand::Standby(true)]), (close, Vec::new())] {
            for at in corners(place) {
                let screen = Screen::named("strip-menu", size);
                screen.tap(at);
                assert!(!screen.ui.get_menu_open(), "{size:?} {at:?}");
                assert_eq!(*screen.sink.sent.borrow(), sent, "{size:?} {at:?}");
            }
            let screen = Screen::named("strip-menu", size);
            let before = screen.found();
            for at in around(place).into_iter().filter(|at| at.1 > 0.0) {
                screen.tap(at);
                assert_eq!(screen.found(), before, "{size:?} {at:?}: beside");
            }
        }
    }
}

#[test]
fn the_six_tiles_of_the_strip_menu_open_their_page() {
    let pages = [
        Page::Clock,
        Page::NowPlaying,
        Page::Queue,
        Page::Browse,
        Page::Alarms,
        Page::Settings,
    ];
    for size in STRIP_SIZES {
        for (rank, page) in pages.into_iter().enumerate() {
            let place = tile(canvas(size), rank);
            for at in corners(place) {
                let screen = Screen::named("strip-menu", size);
                screen.tap(at);
                assert_eq!(screen.ui.get_page(), page, "{size:?} {at:?}");
                assert!(!screen.ui.get_menu_open(), "{size:?} {at:?}");
            }
            let screen = Screen::named("strip-menu", size);
            let before = screen.found();
            for at in around(place) {
                screen.tap(at);
                assert_eq!(screen.found(), before, "{size:?} {at:?}: beside");
            }
        }
    }
}

/// Only the tile of the page under the menu differs from the menu over a page without a tile.
#[test]
fn the_strip_menu_marks_the_page_it_covers() {
    let over = |page: Page, size: (u32, u32)| {
        let mut scene = scene_named("strip-menu");
        scene.page = page;
        Screen::on(scene, size).rest()
    };
    for size in STRIP_SIZES {
        let unit = size.1 as f32 / 594.0;
        let plain = over(Page::About, size);
        for (rank, page) in [
            Page::Clock,
            Page::NowPlaying,
            Page::Queue,
            Page::Browse,
            Page::Alarms,
            Page::Settings,
        ]
        .into_iter()
        .enumerate()
        {
            let shot = over(page, size);
            let [left, _, wide, _] = tile(canvas(size), rank);
            let columns: Vec<_> = (0..shot.len())
                .filter(|i| shot[*i] != plain[*i])
                .map(|i| (i % size.0 as usize) as f32 / unit)
                .collect();
            assert!(!columns.is_empty(), "{size:?} {page:?}");
            let inside = left - 2.0..left + wide + 2.0;
            let stray = columns.iter().find(|x| !inside.contains(x));
            assert_eq!(stray, None, "{size:?} {page:?}");
        }
    }
}

/// What the taller cards of a strip say apart, the other forms say on one line.
#[test]
fn a_card_of_the_clock_gives_its_lines_together_and_apart() {
    for scene in scenes::all().iter().filter(|s| s.page == Page::Clock) {
        let clock = scene.model.clock_view(&scene.wall, scene.at);
        assert_eq!(clock.has_alarm, !clock.alarm_day.is_empty());
        assert!(clock.alarm_label.starts_with(clock.alarm_day.as_str()));
        assert!(clock.alarm_label.ends_with(clock.alarm_source.as_str()));
        let play = scene.model.play_view(scene.at);
        assert!(play.text.starts_with(play.title.as_str()));
        assert!(play.text.ends_with(play.artist.as_str()));
        assert!(!play.title.is_empty(), "{}", scene.name);
    }
    let day = scene_named("strip-clock");
    let clock = day.model.clock_view(&day.wall, day.at);
    assert!(!clock.alarm_source.is_empty() && !clock.banner_low);
    assert_eq!(clock.player, "Kitchen");
    let low = scene_named("strip-battery-clock-low");
    assert!(low.model.clock_view(&low.wall, low.at).banner_low);
}

fn strip_scenes(page: Page, menu: bool) -> Vec<scenes::Scene> {
    let found: Vec<_> = scenes::all()
        .into_iter()
        .filter(|s| s.strip && s.menu == menu && (menu || s.page == page))
        .collect();
    assert!(found.len() > 15);
    found
}

fn dates(lang: text::Lang, today: WallClock) -> Vec<String> {
    (0..7)
        .flat_map(|weekday| (1..=12).map(move |month| (weekday, month)))
        .flat_map(|(weekday, month)| {
            let wall = WallClock {
                weekday,
                day: 30,
                month,
                ..today
            };
            DateFormat::ALL.map(|format| date(format, lang, &wall))
        })
        .collect()
}

#[test]
fn no_text_of_the_strip_clock_is_wider_than_its_box() {
    // Beside a card and its margins, then beside the block that stops a snooze.
    const CARD: f32 = 276.0;
    let today = scene_named("strip-clock").wall;
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let fits = |text: &str, size: f32, weight: f32, room: f32| {
            let found = width(text, size, weight);
            assert!(found <= room, "{canvas} {text:?}: {found} > {room}");
        };
        let zone = canvas - 801.0;
        for lang in text::Lang::ALL {
            for date in dates(lang, today) {
                fits(&date, 32.0, 300.0, zone);
            }
        }
        fits("00:00", 240.0, 200.0, zone);
        for scene in strip_scenes(Page::Clock, false) {
            let view = scene.model.clock_view(&scene.wall, scene.at);
            fits(&view.player, 28.0, 300.0, canvas - 701.0 - 120.0);
            fits(&view.alarm_key, 28.0, 300.0, CARD);
            fits(&view.alarm_day, 32.0, 300.0, CARD);
            fits(&view.no_alarm, 36.0, 600.0, CARD);
            fits(&view.play_key, 28.0, 300.0, CARD);
            fits(&view.alarm_line, 28.0, 300.0, canvas - 701.0 - 48.0);
            fits(&view.snooze_line, 28.0, 300.0, zone - 48.0);
            fits(&view.battery.text, 28.0, 300.0, zone - 48.0 - 70.0);
            fits(&view.banner_title, 28.0, 600.0, canvas - 48.0 - 120.0);
            fits(&view.banner_sub, 28.0, 300.0, canvas - 48.0 - 120.0);
            let play = scene.model.play_view(scene.at);
            if play.card != PlayCard::Track {
                fits(&play.title, 32.0, 300.0, CARD);
            }
        }
    }
}

#[test]
fn no_text_of_the_strip_menu_is_wider_than_its_box() {
    // The label of the key that turns off, beside its icon.
    const OFF: f32 = 300.0 - 48.0 - 12.0;
    let menus = strip_scenes(Page::Clock, true);
    for size in STRIP_SIZES {
        let room = tile(canvas(size), 0)[2] - 32.0;
        let on_two = |text: &str, size: f32, weight: f32| {
            let count = lines(text, size, weight, room);
            assert!(count.is_some_and(|n| n <= 2), "{room} {text}: {count:?}");
        };
        for scene in menus.iter().filter(|s| s.menu_text.is_none()) {
            let names = scene.model.menu_view();
            assert!(width(&names.turn_off, 28.0, 300.0) <= OFF);
            for name in [
                &names.clock,
                &names.queue,
                &names.browse,
                &names.alarms,
                &names.settings,
            ] {
                on_two(name, 32.0, 600.0);
            }
            assert!(width(&names.now, 28.0, 300.0) <= room, "{}", names.now);
            on_two(&scene.model.menu_queue_sub(scene.at), 28.0, 300.0);
            on_two(&scene.model.menu_alarms_sub(), 28.0, 300.0);
            let (_, now) = scene.model.menu_now_view(scene.at);
            if now.artist.is_empty() && !now.live {
                on_two(&now.title, 32.0, 600.0);
            }
        }
    }
}
