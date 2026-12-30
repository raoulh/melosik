//! The strip form of the alarm editor: fingers on each key at its place, the banners, an alarm
//! that rings over it, a window that changes shape, its texts.

use super::super::wide::rings;
use super::*;
use crate::browse_screen::{BrowseScreen, wire_picker};
use crate::scenes::settings::posted;
use crate::text::Lang;
use melosik_core::{
    AmbientView, BatteryState, BatteryView, Language, LmsAction, LmsAnswer, LmsFailure, LmsReply,
    LmsRequest, NightNow, NightSource, NightTheme, SettingsView,
};

const BACK: [f32; 4] = [16.0, 0.0, KEY, KEY];
/// The keys that step the time, and the minutes a day they move it by.
const ARROWS: [([f32; 4], i32); 4] = [
    ([142.0, 96.0, 176.0, KEY], 60),
    ([142.0, 454.0, 176.0, KEY], -60),
    ([494.0, 96.0, 176.0, KEY], 1),
    ([494.0, 454.0, 176.0, KEY], -1),
];
/// Left of the days and of the rows.
const ZONE: f32 = 840.0;
const DAYS: f32 = 144.0;
/// The tops of "Once", of the source and of the volume, 100 high each.
const ROWS: [f32; 3] = [248.0, 351.0, 454.0];
/// The same above a banner, 88 high each.
const RAISED: [f32; 3] = [240.0, 328.0, 416.0];

fn zone(size: (u32, u32)) -> f32 {
    canvas(size) - ZONE - 16.0
}

fn pill_width(size: (u32, u32)) -> f32 {
    ((zone(size) - 6.0 * 16.0) / 7.0).min(132.0)
}

fn pill(size: (u32, u32), day: u8) -> [f32; 4] {
    let wide = pill_width(size);
    [ZONE + f32::from(day) * (wide + 16.0), DAYS, wide, KEY]
}

fn ok(size: (u32, u32)) -> [f32; 4] {
    [canvas(size) - 160.0, 0.0, 144.0, KEY]
}

fn delete(size: (u32, u32)) -> [f32; 4] {
    [canvas(size) - 504.0, 0.0, 336.0, KEY]
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

fn at(screen: &Screen, (x, y): (f32, f32)) -> (f32, f32) {
    (x * screen.unit(), y * screen.unit())
}

/// Of the day, in minutes. A closed editor has no time.
fn minutes(screen: &Screen) -> i32 {
    let editor = screen.ui.get_editor();
    if !editor.open {
        return 0;
    }
    editor.time.hour.parse::<i32>().unwrap() * 60 + editor.time.minute
}

/// All that a finger can change in the editor or open over it.
#[derive(Clone, Debug, PartialEq)]
struct State {
    open: bool,
    minutes: i32,
    days: Vec<bool>,
    once: bool,
    volume: bool,
    picking: bool,
    asked: bool,
    sent: usize,
}

fn state(screen: &Screen) -> State {
    let ui = &screen.ui;
    let editor = ui.get_editor();
    State {
        open: editor.open,
        minutes: minutes(screen),
        days: days_on(ui),
        once: editor.once_on,
        volume: ui.get_alarm_volume().for_alarm,
        picking: ui.get_picking(),
        asked: ui.get_confirm().open,
        sent: screen.sink.sent.borrow().len(),
    }
}

/// Shows what the model of the scene holds, as the loop of the app does after a message.
fn told(screen: &Screen, name: &str, update: &UiUpdate) {
    let scene = scene_named(name);
    screen.model.borrow_mut().apply(update, scene.at);
    present(&screen.ui, &screen.model.borrow(), &scene.wall, scene.at);
    screen.rest();
}

fn done(screen: &Screen) -> UiUpdate {
    answer(screen, Ok(LmsReply::Done))
}

fn answer(screen: &Screen, result: Result<LmsReply, LmsFailure>) -> UiUpdate {
    let sent = screen.sink.sent.borrow();
    let [UiCommand::Lms(LmsRequest { ticket, .. })] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    UiUpdate::Answer(LmsAnswer {
        ticket: *ticket,
        result,
    })
}

/// Taps the corners of a key, each on a new screen, then around it, where nothing answers.
fn only_within(name: &str, size: (u32, u32), key: [f32; 4], after: impl Fn(&mut State)) {
    for point in corners(key) {
        let screen = Screen::named(name, size);
        let mut wanted = state(&screen);
        after(&mut wanted);
        screen.tap(point);
        assert_eq!(state(&screen), wanted, "{name} {size:?} {point:?}");
    }
    let screen = Screen::named(name, size);
    let before = state(&screen);
    for point in around(key) {
        screen.tap(point);
        assert_eq!(state(&screen), before, "{name} {size:?} {point:?}: beside");
    }
}

#[test]
fn each_arrow_of_the_strip_editor_steps_its_field_up_to_its_corners() {
    for size in STRIP_SIZES {
        for (key, by) in ARROWS {
            only_within("strip-editor", size, key, |state| {
                state.minutes = (state.minutes + by).rem_euclid(1440);
            });
        }
    }
}

#[test]
fn a_held_arrow_of_the_strip_editor_repeats_until_it_is_released() {
    for size in STRIP_SIZES {
        for (key, by) in ARROWS {
            let screen = Screen::named("strip-editor", size);
            let before = state(&screen);
            let stepped = |times: i32| State {
                minutes: (before.minutes + times * by).rem_euclid(1440),
                ..before.clone()
            };
            let key = at(&screen, middle(key));
            press(&screen.ui, key);
            held_for(350);
            assert_eq!(state(&screen), stepped(1), "{size:?} {key:?}");
            held_for(350);
            assert_eq!(state(&screen), stepped(4), "{size:?} {key:?}");
            release(&screen.ui, key);
            held_for(1000);
            assert_eq!(state(&screen), stepped(4), "{size:?} {key:?}: released");
        }
    }
}

#[test]
fn each_day_of_the_strip_editor_answers_alone_up_to_its_corners() {
    for size in STRIP_SIZES {
        assert!(pill_width(size) >= KEY, "{size:?}");
        for day in 0..7 {
            only_within("strip-editor", size, pill(size, day), |state| {
                let day = &mut state.days[usize::from(day)];
                *day = !*day;
            });
        }
    }
}

#[test]
fn the_whole_row_of_once_turns_it_and_the_alarm_is_sent_without_repeat() {
    for size in STRIP_SIZES {
        let row = [ZONE, ROWS[0], zone(size), 100.0];
        only_within("strip-editor", size, row, |state| state.once = !state.once);

        let screen = Screen::named("strip-editor", size);
        let days = state(&screen).days;
        screen.tap(middle(row));
        screen.tap(middle(ok(size)));
        let LmsAction::AlarmUpdate { spec, .. } = sent_alarm(&screen.sink) else {
            panic!("{size:?}: not an update");
        };
        assert!(!spec.repeat, "{size:?}");
        assert_eq!(state(&screen).days, days, "{size:?}");
    }
}

#[test]
fn both_rows_of_the_strip_editor_open_their_page_up_to_their_corners() {
    for size in STRIP_SIZES {
        for point in corners([ZONE, ROWS[1], zone(size), 100.0]) {
            let screen = Screen::named("strip-editor", size);
            let picker = BrowseScreen::picker(Lang::En, screen.sink.clone(), None);
            wire_picker(&screen.ui, picker, screen.model.clone(), || Duration::ZERO);
            screen.tap(point);
            let state = state(&screen);
            assert!(state.picking && !state.volume, "{size:?} {point:?}");
        }
        for point in corners([ZONE, ROWS[2], zone(size), 100.0]) {
            let screen = Screen::named("strip-editor", size);
            screen.tap(point);
            let state = state(&screen);
            assert!(state.volume && !state.picking, "{size:?} {point:?}");
        }
    }
}

#[test]
fn ok_sends_the_alarm_of_the_strip_editor_and_back_sends_nothing() {
    for size in STRIP_SIZES {
        only_within("strip-editor", size, BACK, |state| {
            state.open = false;
            state.minutes = 0;
            state.days.clear();
        });
        only_within("strip-editor", size, ok(size), |state| state.sent = 1);
        let screen = Screen::named("strip-editor-no-day", size);
        let before = state(&screen);
        screen.tap(middle(ok(size)));
        assert_eq!(state(&screen), before, "{size:?}: no day");
    }
}

#[test]
fn delete_asks_first_then_closes_the_strip_editor() {
    for size in STRIP_SIZES {
        only_within("strip-editor", size, delete(size), |state| {
            state.asked = true;
        });

        let screen = Screen::named("strip-editor", size);
        let before = state(&screen);
        screen.tap(middle(delete(size)));
        screen.ui.invoke_confirm_cancel();
        assert_eq!(state(&screen), before, "{size:?}: cancelled");

        screen.tap(middle(delete(size)));
        screen.ui.invoke_confirm_ok();
        let action = sent_alarm(&screen.sink);
        assert!(matches!(action, LmsAction::AlarmDelete { .. }), "{size:?}");
        assert!(state(&screen).open, "{size:?}: before the answer");
        let answer = done(&screen);
        told(&screen, "strip-editor", &answer);
        let after = state(&screen);
        assert!(!after.open && !after.asked, "{size:?}: {after:?}");
    }
}

/// Cancel stays active while the request is out: the editor waits for the answer, then closes.
#[test]
fn an_alarm_deleted_after_cancel_closes_the_strip_editor() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-editor", size);
        screen.tap(middle(delete(size)));
        screen.ui.invoke_confirm_ok();
        screen.ui.invoke_confirm_cancel();
        let waiting = state(&screen);
        assert!(waiting.open && !waiting.asked, "{size:?}");
        for key in [ok(size), delete(size)] {
            screen.tap(middle(key));
            assert_eq!(state(&screen), waiting, "{size:?} {key:?}");
        }
        let answer = done(&screen);
        told(&screen, "strip-editor", &answer);
        assert!(!state(&screen).open, "{size:?}");
    }
}

#[test]
fn the_strip_editor_offers_no_deletion_it_cannot_send() {
    for size in STRIP_SIZES {
        for name in [
            "strip-editor-new",
            "strip-editor-saving",
            "strip-editor-network-down",
        ] {
            let screen = Screen::named(name, size);
            let before = state(&screen);
            screen.tap(middle(delete(size)));
            assert_eq!(state(&screen), before, "{name} {size:?}");
        }
    }
}

#[test]
fn an_alarm_gone_from_the_list_is_not_deleted_from_its_strip_editor() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-editor", size);
        let mut others = scenes::alarm_list("FIP", "FIP");
        for alarm in &mut others {
            alarm.id.push('0');
        }
        told(&screen, "strip-editor", &UiUpdate::Alarms(others));
        let before = state(&screen);
        assert!(before.open, "{size:?}");
        screen.tap(middle(delete(size)));
        assert_eq!(state(&screen), before, "{size:?}");
    }
}

#[test]
fn a_refused_deletion_leaves_the_strip_editor_open() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-editor", size);
        let shown = screen.rest();
        screen.tap(middle(delete(size)));
        screen.ui.invoke_confirm_ok();
        let refused = answer(&screen, Err(LmsFailure::Failed("no".into())));
        told(&screen, "strip-editor", &refused);
        let after = state(&screen);
        assert!(after.open && after.asked, "{size:?}");
        assert!(screen.ui.get_confirm().banner, "{size:?}");
        screen.ui.invoke_confirm_cancel();
        assert!(screen.rest() == shown, "{size:?}");
        screen.tap(middle(delete(size)));
        assert!(state(&screen).asked, "{size:?}: it works again");
    }
}

#[test]
fn the_strip_editor_keeps_its_day_form_at_night() {
    for size in STRIP_SIZES {
        let at = |night| {
            let mut scene = scene_named("strip-editor");
            let settings = SettingsView {
                night_theme: if night {
                    NightTheme::Red
                } else {
                    NightTheme::Amber
                },
                ..posted(Language::English)
            };
            let said_by = NightSource::Hours;
            for update in [
                UiUpdate::Settings(settings),
                UiUpdate::Night(NightNow { night, said_by }),
                UiUpdate::Ambient(AmbientView::DayClock),
            ] {
                scene.model.apply(&update, scene.at);
            }
            let screen = Screen::on(scene, size);
            assert!(state(&screen).open, "{size:?}");
            screen.rest()
        };
        assert!(at(true) == at(false), "{size:?}");
    }
}

#[test]
fn nothing_answers_between_the_keys_of_the_strip_editor() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-editor", size);
        let before = state(&screen);
        let shown = screen.rest();
        let right = canvas(size);
        let mut points = vec![
            // The digits, the colon and both sides of the columns.
            (230.0, 319.0),
            (582.0, 319.0),
            (406.0, 319.0),
            (406.0, 140.0),
            (406.0, 498.0),
            (60.0, 140.0),
            (760.0, 498.0),
            (230.0, 575.0),
            // The title, the days' name, both sides of the rows.
            (400.0, 44.0),
            (900.0, 115.0),
            (ZONE - 20.0, 300.0),
            (right - 6.0, 400.0),
            (right - 6.0, 500.0),
            (1200.0, 575.0),
        ];
        let gap = |day| pill(size, day)[0] - 8.0;
        points.extend((1..7).map(|day| (gap(day), DAYS + 44.0)));
        for point in points {
            screen.tap(point);
            assert_eq!(state(&screen), before, "{size:?} {point:?}");
        }
        assert!(screen.rest() == shown, "{size:?}");
    }
}

#[test]
fn the_strip_editor_that_waits_for_its_answer_takes_no_change() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-editor-saving", size);
        let before = state(&screen);
        let arrows = ARROWS.map(|(key, _)| middle(key));
        let rows = ROWS.map(|top| (ZONE + 400.0, top + 50.0));
        let switch = (ZONE + zone(size) - 72.0, ROWS[0] + 50.0);
        let others = [pill(size, 0), pill(size, 6), ok(size)].map(middle);
        for point in arrows.into_iter().chain(rows).chain(others).chain([switch]) {
            screen.tap(point);
            assert_eq!(state(&screen), before, "{size:?} {point:?}");
        }
    }
}

/// The banner covers no key: the rows are raised above it, and it takes the touches it gets.
#[test]
fn the_banner_of_the_strip_editor_leaves_every_key() {
    for name in ["strip-editor-error", "strip-editor-network-down"] {
        for size in STRIP_SIZES {
            let wide = zone(size);
            let screen = Screen::named(name, size);
            assert!(screen.ui.get_editor().banner, "{name}");
            let before = state(&screen);
            for point in corners([ZONE, 508.0, wide, 78.0]) {
                screen.tap(point);
                assert_eq!(state(&screen), before, "{name} {size:?} {point:?}");
            }
            for (key, by) in ARROWS {
                let screen = Screen::named(name, size);
                screen.tap(middle(key));
                assert_eq!(minutes(&screen), before.minutes + by, "{name} {size:?}");
            }
            for point in corners([ZONE, RAISED[0], wide, KEY]) {
                let screen = Screen::named(name, size);
                screen.tap(point);
                assert_ne!(state(&screen).once, before.once, "{name} {point:?}");
            }
            for point in corners([ZONE, RAISED[2], wide, KEY]) {
                let screen = Screen::named(name, size);
                screen.tap(point);
                assert!(state(&screen).volume, "{name} {size:?} {point:?}");
            }
        }
    }
}

/// The touch area of the low battery banner starts 506 below the top.
#[test]
fn the_low_battery_banner_leaves_every_key_of_the_strip_editor() {
    for name in ["strip-editor-low-battery", "strip-editor-low-battery-error"] {
        let error = name.ends_with("error");
        for size in STRIP_SIZES {
            for (mut key, by) in ARROWS {
                if by < 0 {
                    key[1] = 416.0;
                }
                only_within(name, size, key, |state| state.minutes += by);
            }
            let screen = Screen::named(name, size);
            assert_eq!(screen.ui.get_editor().banner, error, "{name}");
            let before = state(&screen);
            for point in corners([ZONE, RAISED[0], zone(size), KEY]) {
                let screen = Screen::named(name, size);
                screen.tap(point);
                assert_ne!(state(&screen).once, before.once, "{name} {point:?}");
            }
            // Its own banner takes the place of the volume, as in the square.
            for point in corners([ZONE, RAISED[2], zone(size), KEY]) {
                let screen = Screen::named(name, size);
                screen.tap(point);
                assert_eq!(state(&screen).volume, !error, "{name} {size:?} {point:?}");
            }
        }
    }
}

/// The low battery banner goes when it is closed: the keys take their places back.
#[test]
fn the_keys_of_the_strip_editor_come_back_down_with_the_battery() {
    let name = "strip-editor-low-battery";
    for size in STRIP_SIZES {
        let screen = Screen::named(name, size);
        let before = minutes(&screen);
        let (down, by) = ARROWS[1];
        // Under the raised key, over the lower one.
        let point = (down[0] + 40.0, down[1] + KEY - 6.0);
        let charged = BatteryView {
            state: BatteryState::Charging,
            percent: None,
            low: false,
        };
        told(&screen, name, &UiUpdate::Battery(Some(charged)));
        assert!(!screen.ui.get_battery_banner().open, "{size:?}");
        screen.tap(point);
        assert_eq!(minutes(&screen), before + by, "{size:?}");
    }
}

/// An alarm rings while a key is held: the time stops there, and the page comes back as it was.
#[test]
fn an_alarm_that_rings_stops_the_held_arrow_of_the_strip_editor() {
    let name = "strip-editor";
    for size in STRIP_SIZES {
        for (key, by) in ARROWS {
            let screen = Screen::named(name, size);
            let key = at(&screen, middle(key));
            press(&screen.ui, key);
            held_for(700);
            told(&screen, name, &rings());
            assert!(screen.ui.get_ringing(), "{size:?}");
            screen.sink.sent.take();
            let before = state(&screen);
            held_for(2000);
            release(&screen.ui, key);
            held_for(1000);
            assert_eq!(state(&screen), before, "{size:?} {by}");
            let points = [BACK, ok(size), delete(size), pill(size, 0), pill(size, 6)];
            for point in points.map(middle) {
                screen.tap(point);
                screen.sink.sent.take();
                assert_eq!(state(&screen), before, "{size:?} {point:?}");
            }
            told(&screen, name, &UiUpdate::AlarmRinging(None));
            screen.sink.sent.take();
            held_for(1000);
            assert_eq!(state(&screen), before, "{size:?} {by}: over");
        }
    }
}

/// The window takes another shape while a key is held: the page keeps what it holds, and the
/// key does not go on without the finger.
#[test]
fn the_editor_goes_from_the_strip_to_another_shape_and_back() {
    let strip = (1280, 400);
    for other in [(1024, 768), (720, 720), (1280, 800)] {
        let screen = Screen::named("strip-editor", strip);
        let turn = |size: (u32, u32)| {
            if size == strip {
                assert!(set_strip(&screen.ui, info(size)));
            } else {
                set_screen(&screen.ui, info(size), None);
            }
            let by = Duration::from_millis(50);
            render::render_after(&screen.ui, size.0, size.1, by).unwrap();
        };
        let first = state(&screen);
        screen.tap(middle([ZONE, ROWS[0], zone(strip), 100.0]));
        screen.tap(middle(pill(strip, 6)));
        let set = state(&screen);
        assert_ne!(set.days, first.days);
        assert_ne!(set.once, first.once);

        let key = at(&screen, middle(ARROWS[0].0));
        press(&screen.ui, key);
        held_for(700);
        turn(other);
        let turned = state(&screen);
        assert_ne!(turned.minutes, set.minutes, "{other:?}: not held");
        held_for(2000);
        release(&screen.ui, key);
        held_for(1000);
        assert_eq!(state(&screen), turned, "{other:?}: went on");
        turn(strip);
        assert_eq!(state(&screen), turned, "{other:?}: back");
        assert_eq!((turned.days, turned.once), (set.days, set.once));
        screen.tap(middle(ARROWS[2].0));
        assert_eq!(minutes(&screen), turned.minutes + 1, "{other:?}");
    }
}

/// The half of the day has its own place, right after the hour and under the colon: the digits
/// stand where they do with 24 hours.
#[test]
fn the_half_of_the_day_stands_under_the_colon() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-editor-12h", size);
        let with = screen.rest();
        let mut editor = screen.ui.get_editor();
        assert!(!editor.time.suffix.is_empty());
        editor.time.suffix = "".into();
        screen.ui.set_editor(editor);
        let without = screen.rest();
        let unit = screen.unit();
        let mut inked = 0;
        for (rank, _) in (with.iter().zip(&without).enumerate()).filter(|(_, (a, b))| a != b) {
            inked += 1;
            let x = (rank as u32 % size.0) as f32 / unit;
            let y = (rank as u32 / size.0) as f32 / unit;
            let inside = (346.0..=466.0).contains(&x) && (370.0..=434.0).contains(&y);
            assert!(inside, "{size:?}: ink at {x} {y}");
        }
        assert!(inked > 100, "{size:?}: {inked}");
    }
}

/// Guards the length of the strings, in both languages, not the drawing: the widths of the boxes
/// are written here. The name of a source is cut where it ends.
#[test]
fn no_string_of_the_strip_editor_is_too_long_for_its_place() {
    let (mut editors, mut banners, mut deletions) = (0, 0, 0);
    for size in STRIP_SIZES {
        let zone = zone(size);
        let fits = |what: &str, text: &str, font: f32, weight, room: f32| {
            let found = width(text, font, weight);
            assert!(found <= room, "{size:?} {what} {text:?}: {found} > {room}");
        };
        for scene in scenes::all() {
            if !scene.name.starts_with("strip-editor") {
                continue;
            }
            let ui = offscreen_window().unwrap();
            show_scene(&ui, &scene, size.0, size.1).unwrap();
            let editor = ui.get_editor();
            assert!(editor.open, "{}", scene.name);
            editors += 1;
            // From the title's place to the battery, which stands before the keys.
            fits(
                "title",
                &editor.title,
                36.0,
                600.0,
                delete(size)[0] - 120.0 - 110.0,
            );
            fits("ok", &editor.ok, 36.0, 600.0, 144.0);
            if !editor.delete.is_empty() {
                deletions += 1;
                fits("delete", &editor.delete, 28.0, 600.0, 336.0 - 32.0);
            }
            fits("days", &editor.days_label, 28.0, 400.0, zone);
            for day in editor.days.iter() {
                fits("day", &day.name, 28.0, 600.0, pill_width(size) - 8.0);
            }
            fits("once", &editor.once, 28.0, 600.0, zone - 24.0 - 140.0 - 8.0);
            let label = zone - 92.0 - 72.0;
            fits("volume", &editor.alarm_volume, 28.0, 600.0, label);
            fits("volume", &editor.volume_sub, 28.0, 300.0, label);
            fits("source", &editor.source, 28.0, 600.0, label);
            // The columns are 348 wide.
            fits("hour", &editor.time.hour, 200.0, 600.0, 348.0);
            fits("half", &editor.time.suffix, 48.0, 600.0, 120.0);
            if editor.banner {
                banners += 1;
                let text = zone - 96.0 - 16.0;
                fits("banner", &editor.banner_title, 28.0, 600.0, text);
                fits("banner", &editor.banner_sub, 28.0, 300.0, text);
            }
        }
    }
    assert!(
        editors > 60 && banners > 10 && deletions > 40,
        "{editors} {banners} {deletions}"
    );
}
