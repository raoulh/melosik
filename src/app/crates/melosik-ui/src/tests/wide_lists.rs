//! Fingers and texts of the Alarms page in the wide layout.

use super::date_time::width;
use super::delete::finger;
use super::wide::{Screen, WIDE};
use super::*;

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
        for list in ["alarms", "alarms-six"] {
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
            let sent = asked(&screen.sink);
            let deleted = matches!(sent[..], [melosik_core::LmsAction::AlarmDelete { .. }]);
            assert!(deleted, "{size:?} {list}: {sent:?}");
        }
    }
}

/// The titles of the tracks are cut where they end; these texts have to be read whole.
#[test]
fn no_text_of_the_wide_lists_is_wider_than_its_box() {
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
                fits(name, &alarm.time, 56.0, 600.0, 200.0);
                let label = canvas - 48.0 - 264.0 - 140.0;
                for line in alarm.label.lines() {
                    fits(name, line, 28.0, 300.0, label);
                }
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
