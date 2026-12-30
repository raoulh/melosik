//! The sheets and the questions of a strip, over the Clock and the menu: what a finger finds on
//! them and around them, and the room their words have.

use super::*;
use crate::scale::STRIP_HEIGHT;
use crate::tests::delete::finger;
use slint::Rgb8Pixel;

/// What a key of the modes leaves on each side of its icon and its words.
const PAD: f32 = 8.0;

/// Left and top of a sheet, 1200 wide against the bottom edge.
fn sheet(size: (u32, u32), high: f32) -> (f32, f32) {
    ((canvas(size) - 1200.0) / 2.0, STRIP_HEIGHT - high)
}

/// Height of a sheet with this many rows under its keys: no more than the design draws.
fn under_keys(rows: u8) -> f32 {
    (306.0 + 103.0 * f32::from(rows)).min(512.0)
}

type Said = Rc<RefCell<Vec<String>>>;

/// What the keys tell the app, which does nothing of it.
fn listen(ui: &AppWindow) -> Said {
    let said = Said::default();
    let say = |what: &'static str| {
        let said = said.clone();
        move || said.borrow_mut().push(what.into())
    };
    ui.on_sheet_close(say("close"));
    ui.on_sheet_retry(say("retry"));
    ui.on_sheet_more(say("more"));
    ui.on_confirm_cancel(say("cancel"));
    ui.on_confirm_ok(say("ok"));
    ui.on_queue_clear_cancel(say("cancel"));
    ui.on_queue_clear_ok(say("ok"));
    ui.on_playlist_replace_cancel(say("cancel"));
    ui.on_playlist_replace_ok(say("ok"));
    let tell = |what: &'static str| {
        let said = said.clone();
        move |value: i32| said.borrow_mut().push(format!("{what} {value}"))
    };
    ui.on_sheet_key(tell("key"));
    ui.on_sheet_row(tell("row"));
    ui.on_set_repeat(tell("repeat"));
    ui.on_set_shuffle(tell("shuffle"));
    said
}

/// What a touch there says, with the page behind left as it was.
fn touch(screen: &Screen, said: &Said, at: (f32, f32)) -> Vec<String> {
    let before = screen.found();
    said.borrow_mut().clear();
    screen.tap(at);
    assert_eq!(screen.found(), before, "{at:?}: the page behind");
    said.borrow().clone()
}

/// A key answers up to its corners, and only there. Only the sides that touch nothing else.
fn is_a_key(screen: &Screen, said: &Said, place: [f32; 4], says: &str) {
    assert!(place[2] >= KEY && place[3] >= KEY, "{says}: {place:?}");
    for at in corners(place) {
        assert_eq!(touch(screen, said, at), [says], "{at:?} of {place:?}");
    }
    for at in around(place) {
        let other = touch(screen, said, at);
        assert!(!other.contains(&says.into()), "{says}: beside, {at:?}");
    }
}

#[test]
fn the_three_keys_of_a_strip_sheet_answer_up_to_their_corners() {
    for size in STRIP_SIZES {
        for (name, rows) in [("strip-sheet-album-fr", 1), ("strip-sheet-many", 7)] {
            let (left, top) = sheet(size, under_keys(rows));
            let screen = Screen::named(name, size);
            let said = listen(&screen.ui);
            for rank in 0..3_u8 {
                let x = left + 24.0 + 392.0 * f32::from(rank);
                let place = [x, top + 108.0, 368.0, 136.0];
                is_a_key(&screen, &said, place, &format!("key {rank}"));
            }
        }
    }
}

#[test]
fn the_rows_of_a_strip_sheet_answer_from_one_end_to_the_other() {
    for size in STRIP_SIZES {
        // Under the keys, then under the title alone.
        for (name, high, first) in [
            ("strip-sheet-many", 512.0, 260.0),
            ("strip-sheet-queue", 360.0, 108.0),
        ] {
            let (left, top) = sheet(size, high);
            let screen = Screen::named(name, size);
            let said = listen(&screen.ui);
            for rank in 0..2_u8 {
                let y = top + first + 103.0 * f32::from(rank);
                for at in corners([left, y, 1200.0, 103.0]) {
                    let row = format!("row {rank}");
                    assert_eq!(touch(&screen, &said, at), [row], "{name} {size:?} {at:?}");
                }
            }
        }
    }
}

#[test]
fn a_long_strip_sheet_scrolls_to_its_last_row_and_shows_where_it_stands() {
    for size in STRIP_SIZES {
        let (left, top) = sheet(size, 512.0);
        let screen = Screen::named("strip-sheet-many", size);
        let said = listen(&screen.ui);
        let unit = screen.unit();
        let mark = |screen: &Screen, y: f32| {
            let pixels = screen.rest();
            let row = (y * unit) as usize * size.0 as usize;
            // The mark, and the bare row beside it.
            let at = |x: f32| pixels[row + (x * unit) as usize];
            at(left + 1195.0) != at(left + 1180.0)
        };
        assert!(mark(&screen, top + 290.0), "{size:?}: at the start");
        assert!(!mark(&screen, 580.0), "{size:?}: at the start");

        let last = screen.ui.get_sheet_rows().iter().count() - 1;
        for _ in 0..last {
            let path = [560.0, 380.0, 380.0].map(|y| ((left + 600.0) * unit, y * unit));
            finger(&screen.ui, 100, &path);
            screen.rest();
        }
        assert!(said.borrow().is_empty(), "{size:?}: a slide chose a row");
        assert!(!mark(&screen, top + 290.0), "{size:?}: at the end");
        assert!(mark(&screen, 580.0), "{size:?}: at the end");
        let end = touch(&screen, &said, (left + 600.0, 540.0));
        assert_eq!(end, [format!("row {last}")], "{size:?}");

        let short = Screen::named("strip-sheet-queue", size);
        assert!(!mark(&short, 380.0), "{size:?}: nothing to scroll");
    }
}

#[test]
fn a_strip_sheet_closes_by_its_key_and_by_the_veil_up_to_the_ends_of_the_window() {
    for size in STRIP_SIZES {
        let right = canvas(size);
        for (name, high) in [
            ("strip-sheet-many", under_keys(7)),
            ("strip-sheet-album", under_keys(1)),
            ("strip-sheet-over-menu", under_keys(1)),
            ("strip-sheet-queue", 360.0),
            ("strip-sheet-waiting", 360.0),
            ("strip-sheet-unreachable", 360.0),
            ("strip-sheet-modes", 320.0),
        ] {
            let (left, top) = sheet(size, high);
            let screen = Screen::named(name, size);
            let said = listen(&screen.ui);
            let key = [left + 1200.0 - 104.0, top, KEY, KEY];
            let veil = [
                (3.0, 3.0),
                (right - 3.0, 3.0),
                (3.0, 591.0),
                (right - 3.0, 591.0),
                (right / 2.0, top - 4.0),
                (left - 4.0, 400.0),
                (left + 1204.0, 400.0),
            ];
            for at in corners(key).into_iter().chain(veil) {
                assert_eq!(
                    touch(&screen, &said, at),
                    ["close"],
                    "{name} {size:?} {at:?}"
                );
            }
            for at in [
                (key[0] - 4.0, top + 44.0),
                (key[0] + 92.0, top + 44.0),
                (left + 700.0, top + 4.0),
                (key[0] + 44.0, top + 92.0),
            ] {
                assert!(
                    touch(&screen, &said, at).is_empty(),
                    "{name} {size:?} {at:?}"
                );
            }
        }
    }
}

#[test]
fn the_veil_of_a_strip_darkens_the_whole_window() {
    for size in STRIP_SIZES {
        for name in [
            "strip-sheet-album",
            "strip-sheet-modes",
            "strip-question-delete",
        ] {
            let over = Screen::named(name, size).rest();
            let mut scene = scene_named(name);
            scene.sheet = None;
            scene.modes = None;
            scene.confirm_text = Some(ConfirmData::default());
            let bare = Screen::on(scene, size).rest();
            for x in [1, size.0 as usize - 2] {
                for y in [1, size.1 as usize - 2] {
                    let at = y * size.0 as usize + x;
                    let light = |p: Rgb8Pixel| u32::from(p.r) + u32::from(p.g) + u32::from(p.b);
                    assert!(light(over[at]) < light(bare[at]), "{name} {size:?} {x} {y}");
                }
            }
        }
    }
}

/// A page with no form for a strip stays in the middle: its veil does not.
#[test]
fn the_veil_of_a_strip_covers_the_window_over_a_narrower_page() {
    for size in STRIP_SIZES {
        let right = canvas(size);
        for name in ["strip-sheet-album", "strip-sheet-modes"] {
            let mut scene = scene_named(name);
            scene.page = Page::About;
            let screen = Screen::on(scene, size);
            let said = listen(&screen.ui);
            for x in [3.0, right - 3.0] {
                for y in [3.0, 591.0] {
                    assert_eq!(touch(&screen, &said, (x, y)), ["close"], "{name} {size:?}");
                }
            }
        }
    }
}

#[test]
fn the_rest_of_the_menu_and_a_new_try_are_asked_from_a_strip_sheet() {
    for size in STRIP_SIZES {
        let (left, top) = sheet(size, 360.0);
        let screen = Screen::named("strip-sheet-unreachable", size);
        let said = listen(&screen.ui);
        let place = [left + (1200.0 - 256.0) / 2.0, top + 232.0, 256.0, KEY];
        is_a_key(&screen, &said, place, "retry");

        let screen = Screen::named("strip-sheet-more", size);
        let said = listen(&screen.ui);
        let rows = screen.ui.get_sheet_rows().iter().count() as u8;
        let (left, top) = sheet(size, under_keys(rows + 1));
        assert!(rows < 2, "{rows}");
        let y = top + 260.0 + 103.0 * f32::from(rows);
        for at in [(left + 4.0, y + 4.0), (left + 1190.0, y + 40.0)] {
            assert_eq!(touch(&screen, &said, at), ["more"], "{size:?} {at:?}");
        }
    }
}

#[test]
fn the_six_keys_of_the_strip_modes_answer_up_to_their_corners() {
    for size in STRIP_SIZES {
        let (left, top) = sheet(size, 320.0);
        for value in 0..3_u8 {
            let screen = Screen::named("strip-sheet-modes-fr", size);
            let said = listen(&screen.ui);
            // The key of the value in force takes no press.
            let other = i32::from((value + 1) % 3);
            let mode = |now: ModeData| ModeData {
                value: other,
                ..now
            };
            screen.ui.set_repeat_mode(mode(screen.ui.get_repeat_mode()));
            screen
                .ui
                .set_shuffle_mode(mode(screen.ui.get_shuffle_mode()));
            let x = left + 296.0 + 297.0 * f32::from(value);
            for (y, what) in [(104.0, "repeat"), (208.0, "shuffle")] {
                let place = [x, top + y, 286.0, KEY];
                is_a_key(&screen, &said, place, &format!("{what} {value}"));
            }
        }
    }
}

#[test]
fn both_keys_of_a_strip_question_answer_and_nothing_beside_them() {
    for size in STRIP_SIZES {
        let right = canvas(size);
        let left = (right - 900.0) / 2.0;
        for name in [
            "strip-question-delete-fr",
            "strip-question-refused",
            "strip-question-offline",
            "strip-question-clear",
            "strip-question-clear-waiting",
            "strip-question-replace-fr",
        ] {
            let screen = Screen::named(name, size);
            let said = listen(&screen.ui);
            let asked = [
                screen.ui.get_confirm(),
                screen.ui.get_queue_confirm(),
                screen.ui.get_playlist_confirm(),
            ];
            assert!(asked.iter().any(|c| c.open), "{name}: asks nothing");
            is_a_key(&screen, &said, [left + 32.0, 342.0, 402.0, 96.0], "cancel");
            // A dimmed key still tells the press: the queue is what refuses it.
            is_a_key(&screen, &said, [left + 466.0, 342.0, 402.0, 96.0], "ok");
            for at in [
                (3.0, 3.0),
                MENU,
                (right - 3.0, 3.0),
                (right - 200.0, 300.0),
                (3.0, 591.0),
                (right - 3.0, 591.0),
                (right / 2.0, 390.0),
                (right / 2.0, 200.0),
            ] {
                assert!(
                    touch(&screen, &said, at).is_empty(),
                    "{name} {size:?} {at:?}"
                );
            }
        }
    }
}

/// The window takes another form with the sheet or the question open, then its own again.
#[test]
fn a_change_of_shape_keeps_the_sheet_and_the_question_of_a_strip() {
    let size = STRIP_SIZES[0];
    for (name, at, says) in [
        ("strip-sheet-album", (400.0, 360.0), "key 0"),
        ("strip-sheet-modes", (1500.0, 318.0), "close"),
        ("strip-question-delete", (600.0, 390.0), "cancel"),
        ("strip-question-clear", (600.0, 390.0), "cancel"),
    ] {
        let screen = Screen::named(name, size);
        let said = listen(&screen.ui);
        let shown = screen.rest();
        let open = |ui: &AppWindow| {
            let sheet = (ui.get_sheet_open(), ui.get_sheet().title);
            (sheet, ui.get_confirm().open, ui.get_queue_confirm().open)
        };
        let before = open(&screen.ui);
        for other in [(720, 720), (1280, 800)] {
            set_screen(&screen.ui, info(other), None);
            render_capture(&screen.ui, other.0, other.1).unwrap();
            assert_eq!(open(&screen.ui), before, "{name} {other:?}");
            assert!(set_strip(&screen.ui, info(size)));
            assert!(screen.rest() == shown, "{name} {other:?}: another picture");
        }
        assert_eq!(touch(&screen, &said, at), [says], "{name}");
    }
}

/// The widths are those of the design: they are the same on every strip.
#[test]
fn no_text_of_a_strip_sheet_or_question_is_wider_than_its_box() {
    let size = STRIP_SIZES[0];
    let mut seen = 0;
    for scene in scenes::all() {
        let name = scene.name;
        if !name.starts_with("strip-sheet-") && !name.starts_with("strip-question-") {
            continue;
        }
        seen += 1;
        let long = name.ends_with("-long");
        let ui = Screen::on(scene, size).ui;
        let fits = |text: &str, size, weight, room, most| {
            let found = lines(text, size, weight, room);
            let fit = found.is_some_and(|n| n <= most);
            assert!(fit, "{name} {text:?}: {found:?}");
        };
        let sheet = ui.get_sheet();
        for key in ui.get_sheet_keys().iter() {
            fits(&key.text, 28.0, 300.0, 368.0, 2);
        }
        for row in ui.get_sheet_rows().iter() {
            fits(&row.text, 32.0, 300.0, 1200.0 - 96.0 - 88.0, 2);
        }
        fits(&sheet.more_text, 32.0, 300.0, 1200.0 - 96.0 - 88.0, 2);
        fits(&sheet.state_title, 32.0, 300.0, 1200.0 - 48.0, 2);
        fits(&sheet.action, 28.0, 600.0, 256.0 - 16.0, 1);
        if !sheet.of_item {
            fits(&sheet.title, 36.0, 600.0, 900.0, 1);
        }
        if sheet.modes {
            let names = ui.get_modes_labels();
            fits(&names.repeat, 28.0, 300.0, 256.0, 1);
            fits(&names.shuffle, 28.0, 300.0, 256.0, 1);
            fits(&names.off, 28.0, 600.0, 286.0 - 2.0 * PAD, 2);
            for text in [&names.one_track, &names.all, &names.tracks, &names.albums] {
                fits(text, 28.0, 600.0, 286.0 - 2.0 * PAD - 48.0 - 10.0, 2);
            }
        }
        // At its narrowest, over the modes.
        let toast = ui.get_toast();
        fits(&toast.title, 28.0, 600.0, 560.0, 1);
        fits(&toast.subtitle, 28.0, 300.0, 560.0, 1);
        for (asked, most) in [
            (ui.get_confirm(), 1),
            (ui.get_queue_confirm(), 2),
            (ui.get_playlist_confirm(), 2),
        ] {
            // The name of a playlist has no bound.
            if !long {
                fits(&asked.title, 36.0, 600.0, 836.0, most);
            }
            fits(&asked.detail, 28.0, 300.0, 836.0, 2);
            fits(&asked.cancel, 28.0, 600.0, 402.0 - 48.0, 1);
            fits(&asked.ok, 28.0, 600.0, 402.0 - 48.0, 1);
            fits(&asked.banner_title, 28.0, 600.0, 788.0, 1);
            fits(&asked.banner_sub, 28.0, 300.0, 788.0, 1);
        }
    }
    assert!(seen > 40, "{seen}");
}
