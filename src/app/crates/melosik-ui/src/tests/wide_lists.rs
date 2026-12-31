//! The wide layout of the lists: fingers on the Alarms page, texts of Alarms, Browse and the queue.

use super::date_time::width;
use super::delete::finger;
use super::wide::{Screen, WIDE, time_width};
use super::*;
use melosik_core::{LmsAction, LmsRequest};

const PITCH: f32 = 104.0;
/// Middle of the first row.
const FIRST: f32 = 150.0;
/// Of the question, in its square.
const DELETE: (f32, f32) = (508.0, 450.0);

fn row(line: u8) -> f32 {
    FIRST + PITCH * f32::from(line)
}

fn swipe(screen: &Screen, from: (f32, f32), dx: f32) {
    let unit = screen.unit();
    let to = ((from.0 + dx) * unit, from.1 * unit);
    finger(&screen.ui, 16, &[(from.0 * unit, from.1 * unit), to]);
    screen.rest();
}

#[test]
fn an_alarm_opens_over_the_whole_row_and_its_switch_is_at_the_right_end() {
    for size in WIDE {
        for (list, last) in [("alarms", 2), ("alarms-six", 3)] {
            for line in [0, last] {
                let screen = Screen::named(list, size);
                let right = screen.width() - 24.0;
                for x in [28.0, 700.0, right - 156.0] {
                    screen.tap((x, row(line)));
                    assert!(screen.ui.get_editor().open, "{size:?} {list} {line} {x}");
                    screen.ui.invoke_editor_back();
                    screen.rest();
                }
                assert!(asked(&screen.sink).is_empty(), "{size:?} {list}");
                screen.tap((right - 72.0, row(line)));
                assert!(!screen.ui.get_editor().open, "{size:?} {list} {line}");
                assert_eq!(asked(&screen.sink).len(), 1, "{size:?} {list} {line}");
            }
        }
    }
}

/// The mark of the alarms list as (top, height), in canvas units: lighter than the page beside it.
fn list_mark(ui: &AppWindow, (w, h): (u32, u32)) -> Option<(f32, f32)> {
    let shot = render_capture(ui, w, h).unwrap();
    let unit = h as f32 / 720.0;
    let column = |back: f32| w - (back * unit) as u32;
    let red = |back, y| i32::from(shot.pixel(column(back), y).r);
    let lit: Vec<u32> = ((100.0 * unit) as u32..(576.0 * unit) as u32)
        .filter(|&y| red(8.0, y) - red(3.0, y) > 40)
        .collect();
    let (first, last) = (*lit.first()?, *lit.last()?);
    assert_eq!(lit.len() as u32, last + 1 - first, "one mark");
    Some((first as f32 / unit, lit.len() as f32 / unit))
}

#[test]
fn the_alarms_list_has_a_mark_only_when_longer_than_its_place() {
    const TOP: f32 = 100.0;
    let squares = [(720, 720), (480, 480), (1080, 1080)];
    for size in squares.into_iter().chain(WIDE) {
        let pitch = if size.0 == size.1 { 124.0 } else { PITCH };
        for (list, rows, place) in [
            ("alarms", 3.0, 476.0),
            // The rows of an absent server just fill their place.
            ("alarms-absent", 0.0, 300.0),
            ("alarms-four-network-down", 4.0, 332.0),
            ("alarms-six", 6.0, 476.0),
        ] {
            let ui = offscreen_window().unwrap();
            show_scene(&ui, &scene_named(list), size.0, size.1).unwrap();
            let found = list_mark(&ui, size);
            let content = rows * pitch;
            if content <= place {
                assert_eq!(found, None, "{size:?} {list}");
                continue;
            }
            let (top, high) = found.unwrap_or_else(|| panic!("{size:?} {list}: no mark"));
            let near = |a: f32, b: f32| (a - b).abs() < 4.0;
            assert!(near(top, TOP), "{size:?} {list}: {top}");
            assert!(
                near(high, place * place / content),
                "{size:?} {list}: {high}"
            );

            let unit = size.1 as f32 / 720.0;
            let at = |y: f32| (400.0 * unit, y * unit);
            finger(&ui, 16, &[at(420.0), at(-80.0)]);
            let (top, high) = list_mark(&ui, size).unwrap();
            assert!(
                near(top + high, TOP + place),
                "{size:?} {list}: {top} {high}"
            );
        }
    }
}

#[test]
fn nothing_answers_between_two_alarms_nor_beside_them() {
    for size in WIDE {
        for list in ["alarms", "alarms-six"] {
            let screen = Screen::named(list, size);
            let before = screen.found();
            for x in [300.0, screen.width() - 96.0] {
                screen.tap((x, FIRST + PITCH / 2.0));
            }
            for x in [12.0, screen.width() - 12.0] {
                screen.tap((x, FIRST));
            }
            assert_eq!(screen.found(), before, "{size:?} {list}");
            assert!(!screen.ui.get_editor().open, "{size:?} {list}");
        }
    }
}

#[test]
fn an_alarm_swiped_far_enough_asks_before_it_is_deleted() {
    for size in WIDE {
        for (list, second) in [("alarms", "3"), ("alarms-six", "1")] {
            let screen = Screen::named(list, size);
            let right = screen.width() - 24.0;
            for x in [300.0, right - 200.0] {
                swipe(&screen, (x, row(1)), -60.0);
                let shown = screen.ui.get_alarm_swipe();
                assert!(!shown.open && shown.shown == 0.0, "{size:?} {list} {x}");
            }
            swipe(&screen, (right - 200.0, row(1)), -200.0);
            let shown = screen.ui.get_alarm_swipe();
            assert!(shown.open && shown.row == 1, "{size:?} {list}");
            assert!(asked(&screen.sink).is_empty(), "{size:?} {list}");

            screen.tap((right - 64.0, row(1)));
            assert!(screen.ui.get_confirm().open, "{size:?} {list}");
            assert!(asked(&screen.sink).is_empty(), "{size:?} {list}");
            screen.tap_in_square(DELETE);
            let id = second.to_owned();
            let deleted = [LmsAction::AlarmDelete { id }];
            assert_eq!(asked(&screen.sink), deleted, "{size:?} {list}");
        }
    }
}

/// The id of the alarm a finger opens at `y` on a canvas 720 high, read from what OK sends:
/// nothing for an alarm without a day.
fn opened_at(
    ui: &AppWindow,
    model: &RefCell<Model>,
    sink: &Sink,
    (w, h): (u32, u32),
    y: f32,
) -> Option<String> {
    let unit = h as f32 / 720.0;
    tap(ui, w as f32 / 2.0, y * unit);
    assert!(ui.get_editor().open, "{w}x{h}");
    ui.invoke_editor_ok();
    let sent = sink.sent.borrow_mut().pop();
    let id = sent.map(|command| {
        let UiCommand::Lms(LmsRequest { ticket, action }) = command else {
            panic!("{w}x{h}: {command:?}");
        };
        let LmsAction::AlarmUpdate { id, .. } = action else {
            panic!("{w}x{h}: {action:?}");
        };
        let result = Ok(LmsReply::Done);
        let update = UiUpdate::Answer(LmsAnswer { ticket, result });
        model.borrow_mut().apply(&update, Duration::ZERO);
        id
    });
    ui.invoke_editor_back();
    assert!(!ui.get_editor().open, "{w}x{h}");
    render_capture(ui, w, h).unwrap();
    id
}

fn resize(ui: &AppWindow, (width_px, height_px): (u32, u32)) {
    let screen = ScreenInfo {
        width_px,
        height_px,
        diagonal_mm: None,
    };
    set_screen(ui, screen, None);
    render_capture(ui, width_px, height_px).unwrap();
}

#[test]
fn the_alarms_stay_in_place_when_the_window_changes_size() {
    const SQUARE: (u32, u32) = (720, 720);
    // The third row before the scroll and the fourth after it, at the pitch of both forms.
    const AT: f32 = 355.0;
    let (ui, model, sink) = alarms_with_sink("alarms-six");
    let opened = |size| opened_at(&ui, &model, &sink, size, AT);
    assert_eq!(opened(SQUARE), None);
    // Held at its end, or the list would run on.
    finger(&ui, 100, &[(300.0, 500.0), (300.0, 350.0), (300.0, 350.0)]);
    render::advance_clock(Duration::from_secs(2));
    render_capture(&ui, SQUARE.0, SQUARE.1).unwrap();
    let fourth = Some("2".to_owned());
    assert_eq!(opened(SQUARE), fourth);
    for size in WIDE.into_iter().chain([SQUARE]) {
        resize(&ui, size);
        assert_eq!(ui.get_wide(), size != SQUARE);
        assert_eq!(opened(size), fourth, "{size:?}");
    }
}

#[test]
fn alarms_scrolled_at_any_size_stay_in_place_at_the_next_one() {
    const AT: f32 = 355.0;
    for size in WIDE {
        let (ui, model, sink) = alarms_with_sink("alarms-six");
        let opened = |size| opened_at(&ui, &model, &sink, size, AT);
        resize(&ui, size);
        assert_eq!(opened(size), None, "{size:?}");
        let unit = size.1 as f32 / 720.0;
        let path = [500.0, 350.0, 350.0].map(|y| (300.0 * unit, y * unit));
        finger(&ui, 100, &path);
        render::advance_clock(Duration::from_secs(2));
        render_capture(&ui, size.0, size.1).unwrap();
        for next in [size, (720, 720)] {
            resize(&ui, next);
            assert_eq!(opened(next).as_deref(), Some("2"), "{size:?} {next:?}");
        }
    }
}

/// Scrolled to its end, the list has less than it showed, then nothing.
#[test]
fn alarms_deleted_with_a_change_of_size_leave_a_list_that_answers() {
    for size in WIDE {
        let (ui, model, sink) = alarms_with_sink("alarms-six");
        finger(&ui, 100, &[(300.0, 500.0), (300.0, 350.0), (300.0, 350.0)]);
        render::advance_clock(Duration::from_secs(2));
        render_capture(&ui, 720, 720).unwrap();
        let turn = |alarms, size| {
            let mut told = model.borrow_mut();
            told.apply(&UiUpdate::Alarms(alarms), Duration::ZERO);
            present(&ui, &told, &scene_named("alarms-six").wall, Duration::ZERO);
            resize(&ui, size);
        };
        turn(scenes::alarm_list("Radio Nova", "Morning playlist"), size);
        for (at, id) in [(0, "1"), (2, "2")] {
            let opened = opened_at(&ui, &model, &sink, size, row(at));
            assert_eq!(opened.as_deref(), Some(id), "{size:?}");
        }
        turn(Vec::new(), (720, 720));
        tap(&ui, 360.0, row(1));
        assert!(!ui.get_editor().open, "{size:?}");
        assert!(sink.sent.borrow().is_empty(), "{size:?}");
    }
}

/// Guards the length of the strings, in both languages, not the drawing: the widths of the boxes
/// are written here. The titles of the tracks are cut where they end; these are read whole.
#[test]
fn no_string_of_the_wide_lists_is_too_long_for_its_place() {
    let mut told = 0;
    for size in WIDE {
        let canvas = 720.0 * size.0 as f32 / size.1 as f32;
        let mut fits = |what: &str, text: &str, size: f32, weight, room: f32| {
            let found = width(text, size, weight);
            told += usize::from(!text.is_empty());
            assert!(found <= room, "{canvas} {what} {text:?}: {found} > {room}");
        };
        let ui = offscreen_window().unwrap();
        let pages = [Page::Alarms, Page::Browse, Page::Queue];
        for scene in scenes::all().iter().filter(|s| pages.contains(&s.page)) {
            show_scene(&ui, scene, size.0, size.1).unwrap();
            let name = scene.name;
            let alarms = ui.get_alarms();
            let header = canvas - 240.0;
            fits(name, &alarms.title, 36.0, 600.0, header);
            for alarm in alarms.rows.iter() {
                // Up to a gap before the label.
                let time = time_width(&alarm.time, 56.0, 28.0, 600.0);
                assert!(time <= 264.0 - 28.0 - 16.0, "{name} {}: {time}", alarm.time);
                let label = canvas - 48.0 - 264.0 - 140.0;
                for line in alarm.label.lines() {
                    fits(name, line, 28.0, 300.0, label);
                }
            }
            let head = ui.get_browse_head();
            if head.shown {
                fits(name, &head.kind, 36.0, 600.0, header);
                // Broken between its two halves when it takes two lines.
                for half in head.count.split(" · ") {
                    fits(name, half, 28.0, 300.0, 300.0);
                }
                // Its row is as wide as the tracks, less the two keys at its end.
                let play = canvas - 372.0 - 214.0 - 140.0;
                fits(name, &head.play, 28.0, 600.0, play);
            }
            let queue = ui.get_queue_data();
            fits(name, &queue.title, 36.0, 600.0, header);
            fits(name, &queue.hint, 28.0, 300.0, canvas - 48.0);
            let half = (canvas - 64.0) / 2.0;
            for mode in [ui.get_repeat_mode(), ui.get_shuffle_mode()] {
                fits(name, &mode.text, 28.0, 600.0, half - 48.0 - 12.0 - 16.0);
            }
            let banner = canvas - 48.0 - 96.0 - 16.0;
            for text in [&alarms.banner_title, &queue.banner_title] {
                fits(name, text, 28.0, 600.0, banner);
            }
        }
    }
    assert!(told > 500, "{told}");
}
