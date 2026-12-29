//! The player turned off: what its Clock draws, what it covers, what the one touch does. The key
//! of the menu that turns it off, and the page that chooses when it does so by itself.

use super::night::{TINTS, shade_of, shows};
use super::*;
use crate::render::{advance_clock, redrawn};
use melosik_core::{IdleDelay, NowPlaying, RingSound, Ringing, SettingsView, Track, UiUpdate};
use slint::Rgb8Pixel;

const S: fn(u64) -> Duration = Duration::from_secs;

const OFF: [AmbientView; 2] = [AmbientView::OffDay, AmbientView::OffNight];
/// The power key of the menu.
const POWER: (f32, f32) = (60.0, 44.0);
/// Rows of the time, of the header above it and of the alarm line, at 720×720.
const HEADER: std::ops::Range<usize> = 0..720 * 170;
const ALARM: std::ops::RangeFrom<usize> = 720 * 600..;

fn rings(id: Option<&str>) -> UiUpdate {
    UiUpdate::AlarmRinging(id.map(|id| Ringing {
        id: id.into(),
        sound: RingSound::Server,
    }))
}

#[test]
fn off_at_night_is_the_night_color_on_black() {
    let ui = offscreen_window().unwrap();
    for (name, tint) in TINTS {
        for name in [format!("off-{name}"), format!("off-{name}-no-alarm")] {
            let pixels = capture_of(&ui, &name);
            assert!(pixels.contains(&tint), "{name}");
            let other = pixels.iter().find(|p| !shade_of(**p, tint));
            assert_eq!(other, None, "{name}");
        }
    }
}

#[test]
fn off_by_day_is_white_on_a_plain_dark_ground() {
    let ui = offscreen_window().unwrap();
    let pixels = capture_of(&ui, "off-day");
    let ground = pixels[0];
    assert!(luma(ground) > 0 && luma(ground) < 90, "{ground:?}");
    assert!(pixels[HEADER].iter().all(|p| *p == ground), "no key");
    assert!(pixels.contains(&Rgb8Pixel::new(255, 255, 255)));
    let brighter = |p: &Rgb8Pixel| p.r >= ground.r && p.g >= ground.g && p.b >= ground.b;
    assert!(pixels.iter().all(brighter), "nothing but the text");
}

#[test]
fn without_an_alarm_there_is_no_line_and_nothing_else_moves() {
    let ui = offscreen_window().unwrap();
    for name in ["off-day", "off-night-amber"] {
        let with = capture_of(&ui, name);
        let without = capture_of(&ui, &format!("{name}-no-alarm"));
        let ground = with[0];
        assert!(with[ALARM].iter().any(|p| *p != ground), "{name}");
        assert!(without[ALARM].iter().all(|p| *p == ground), "{name}");
        assert!(with[..ALARM.start] == without[..ALARM.start], "{name}");
    }
}

/// Between two embedded sizes the digits come from the larger set that fits, not from the next
/// one down.
#[test]
fn the_digits_of_a_600_px_screen_are_drawn_at_200_px() {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("off-night-white-no-alarm");
    let lines = |width: u32, height: u32| {
        show_scene(&ui, &scene, width, height).unwrap();
        let pixels = render_capture(&ui, width, height).unwrap().pixels;
        let above_date = (height as usize * 430 / 720) * width as usize;
        pixels[..above_date]
            .chunks(width as usize)
            .filter(|line| line.iter().any(|p| luma(*p) > 60))
            .count()
    };
    let at_240 = lines(720, 720);
    let at_200 = lines(1024, 600);
    assert!(at_240 > 150, "{at_240} lines");
    let expected = at_240 * 200 / 240;
    assert!(at_200.abs_diff(expected) <= 2, "{at_200} for {expected}");
}

#[test]
fn the_power_key_closes_the_menu_and_turns_the_player_off() {
    let (ui, model, sink) = alarms_with_sink("menu");
    assert!(ui.get_menu_open() && !ui.get_off());
    tap(&ui, POWER.0, POWER.1);
    assert!(!ui.get_menu_open());
    assert_eq!(*sink.sent.borrow(), [UiCommand::Standby(true)]);
    shows(&ui, &model, AmbientView::OffDay);
    assert!(ui.get_off());
    assert_eq!(ui.get_page(), Page::Clock);
    let off = render_capture(&ui, 720, 720).unwrap().pixels;
    assert!(off[HEADER].iter().all(|p| *p == off[0]), "the menu is gone");
}

#[test]
fn the_whole_screen_takes_one_touch_that_only_wakes() {
    // The menu key, the time, the cards of the Clock and the alarm line.
    let places = [
        POWER,
        (360.0, 300.0),
        (180.0, 500.0),
        (540.0, 500.0),
        (360.0, 676.0),
        (4.0, 716.0),
    ];
    for off in OFF {
        for at in places {
            let (ui, model, sink) = alarms_with_sink("clock-day");
            shows(&ui, &model, off);
            assert!(ui.get_off());
            press(&ui, at);
            assert_eq!(sink.touches.get(), 1, "{off:?} {at:?}: as it lands");
            shows(&ui, &model, AmbientView::Awake);
            release(&ui, at);
            render_capture(&ui, 720, 720).unwrap();
            assert!(!ui.get_off() && !ui.get_menu_open(), "{off:?} {at:?}");
            assert_eq!(ui.get_page(), Page::Clock, "{off:?} {at:?}");
            assert!(sink.sent.borrow().is_empty(), "{off:?} {at:?}");
        }
    }
}

/// The app turns the player on; until it says so, the pages stay covered.
#[test]
fn a_whole_tap_leaves_the_view_until_the_player_is_on() {
    for off in OFF {
        let (ui, model, sink) = alarms_with_sink("clock-day");
        shows(&ui, &model, off);
        tap(&ui, POWER.0, POWER.1);
        assert_eq!(sink.touches.get(), 1);
        assert!(ui.get_off() && !ui.get_menu_open(), "{off:?}");
        assert!(sink.sent.borrow().is_empty(), "{off:?}");
    }
}

#[test]
fn what_was_open_is_closed_when_the_view_leaves() {
    const SLIDING: &str = "the keyboard on its way in";
    const SLIDING_WIDE: &str = "the wide keyboard on its way in";
    for off in OFF {
        for name in [
            "menu",
            "alarm-edit",
            "queue",
            "now-playing",
            "delete",
            "name",
            "search",
            "search-keyboard",
            "album-menu",
            "settings",
            "idle",
            "night-preview-amber",
            SLIDING,
            SLIDING_WIDE,
        ] {
            let (ui, model, sink) = match name {
                SLIDING => keyboard_slide::entering((720, 720)),
                SLIDING_WIDE => keyboard_slide::entering((1280, 720)),
                _ => alarms_with_sink(name),
            };
            let sheet = ui.as_weak();
            ui.on_sheet_close(move || sheet.unwrap().set_sheet_open(false));
            shows(&ui, &model, off);
            shows(&ui, &model, AmbientView::Awake);
            assert!(!ui.get_off(), "{off:?} {name}");
            assert_eq!(ui.get_page(), Page::Clock, "{off:?} {name}");
            assert!(!ui.get_menu_open() && !ui.get_editor().open, "{name}");
            assert!(!ui.get_confirm().open, "{off:?} {name}");
            assert!(!ui.get_sheet_open() && !ui.get_sliding(), "{name}");
            assert_eq!(ui.get_keyboard(), KeyboardData::default(), "{name}");
            let mut sent = sink.sent.borrow().clone();
            sent.retain(|c| !matches!(c, UiCommand::TakeKnob(_)));
            assert!(sent.is_empty(), "{off:?} {name}: {sent:?}");
            ui.invoke_back();
            ui.invoke_end_slide();
            assert_eq!(ui.get_page(), Page::Clock, "{name}: nothing left below");
        }
    }
}

// The screen is already at rest here: turning off is the only change the page can follow.
#[test]
fn a_player_turned_off_under_the_night_clock_wakes_on_the_clock() {
    let (ui, model, _sink) = alarms_with_sink("night-preview-amber");
    shows(&ui, &model, AmbientView::NightClock);
    assert_eq!(ui.get_page(), Page::NightPreview, "kept under the night");
    shows(&ui, &model, AmbientView::OffNight);
    shows(&ui, &model, AmbientView::Awake);
    assert_eq!(ui.get_page(), Page::Clock);
    ui.invoke_back();
    ui.invoke_end_slide();
    assert_eq!(ui.get_page(), Page::Clock, "nothing left below");
}

#[test]
fn an_alarm_rings_over_the_view_then_gives_it_back() {
    let wall = scene_named("off-day").wall;
    for (name, expected) in [
        ("off-day", "ringing"),
        ("off-night-red", "off-night-red-ringing"),
    ] {
        let keys = capture_of(&offscreen_window().unwrap(), expected);
        let (ui, model, sink) = alarms_with_sink(name);
        let off = render_capture(&ui, 720, 720).unwrap().pixels;
        let show = |id: Option<&str>| {
            model.borrow_mut().apply(&rings(id), S(1));
            present(&ui, &model.borrow(), &wall, S(1));
            render_capture(&ui, 720, 720).unwrap().pixels
        };
        let rung = show(Some("1"));
        assert!(ui.get_ringing() && ui.get_off(), "{name}");
        assert!(rung[720 * 250..] == keys[720 * 250..], "{name}: its keys");
        assert!(show(None) == off, "{name}");
        assert_eq!(sink.touches.get(), 0, "{name}");
    }
}

#[test]
fn no_volume_banner_shows_over_the_view_unless_an_alarm_rings() {
    for name in ["off-day", "off-night-amber"] {
        let (ui, model, _sink) = alarms_with_sink(name);
        let wall = scene_named(name).wall;
        let off = render_capture(&ui, 720, 720).unwrap().pixels;
        model.borrow_mut().apply(&UiUpdate::Volume(42), S(1));
        present(&ui, &model.borrow(), &wall, S(1));
        assert!(!redrawn(S(1)), "{name}");
        assert!(render_capture(&ui, 720, 720).unwrap().pixels == off);

        model.borrow_mut().apply(&rings(Some("1")), S(2));
        present(&ui, &model.borrow(), &wall, S(2));
        let quiet = render_capture(&ui, 720, 720).unwrap().pixels;
        model.borrow_mut().apply(&UiUpdate::Volume(43), S(6));
        present(&ui, &model.borrow(), &wall, S(6));
        let banner = render_capture(&ui, 720, 720).unwrap().pixels;
        assert!(ui.get_volume_shown() && banner != quiet, "{name}: ringing");
    }
}

#[test]
fn the_view_is_drawn_once_a_minute_while_updates_come() {
    for name in ["off-day", "off-night-amber"] {
        let ui = offscreen_window().unwrap();
        let mut scene = scene_named(name);
        show_scene(&ui, &scene, 720, 720).unwrap();
        render_capture(&ui, 720, 720).unwrap();
        for secs in 1..60 {
            let now = UiUpdate::NowPlaying(NowPlaying {
                elapsed: S(secs),
                volume: Some(secs as u8),
                track: Some(Track {
                    title: format!("Track {secs}"),
                    ..Default::default()
                }),
                ..Default::default()
            });
            scene.model.apply(&now, S(secs));
            present(&ui, &scene.model, &scene.wall, S(secs));
            assert!(!redrawn(S(1)), "{name}: second {secs}");
        }
        scene.wall.minute += 1;
        present(&ui, &scene.model, &scene.wall, S(60));
        assert!(redrawn(S(1)), "{name}: the minute");
        assert!(!redrawn(S(1)), "{name}: once");
    }
}

/// Middle of a choice of the page "Turn off when idle".
fn delay_row(row: usize) -> (f32, f32) {
    (300.0, 96.0 + 48.0 + 100.0 * row as f32)
}

#[test]
fn a_delay_is_set_at_once_and_its_page_stays() {
    let (ui, model, sink) = alarms_with_sink("settings");
    let wall = scene_named("settings").wall;
    let (x, y) = settings_row(&ui, Setting::Idle);
    tap(&ui, x, y);
    ui.invoke_end_slide();
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(ui.get_page(), Page::IdleDelay);
    let labels = [
        "1 minute",
        "5 minutes",
        "15 minutes",
        "30 minutes",
        "1 hour",
        "Never",
    ];
    for (row, delay) in IdleDelay::ALL.into_iter().enumerate() {
        sink.sent.borrow_mut().clear();
        let (x, y) = delay_row(row);
        tap(&ui, x, y);
        let change = SettingChange::TurnOffWhenIdle(delay);
        assert_eq!(*sink.sent.borrow(), [UiCommand::Setting(change)]);
        // The settings task posts back what it saved.
        let saved = UiUpdate::Settings(SettingsView {
            turn_off_when_idle: delay,
            ..Default::default()
        });
        model.borrow_mut().apply(&saved, S(1));
        present(&ui, &model.borrow(), &wall, S(1));
        assert_eq!(ui.get_page(), Page::IdleDelay, "{delay:?}");
        assert_eq!(ui.get_idle().selected, row as i32, "{delay:?}");
        assert_eq!(ui.get_settings().idle_sub, labels[row], "{delay:?}");
        advance_clock(S(1));
    }
    tap(&ui, POWER.0, POWER.1);
    ui.invoke_end_slide();
    assert_eq!(ui.get_page(), Page::Settings);
}

#[test]
fn a_row_that_is_no_delay_sets_nothing() {
    let (ui, _model, sink) = alarms_with_sink("idle");
    for row in [-1, IdleDelay::ALL.len() as i32] {
        ui.invoke_choose_idle(row);
    }
    assert!(sink.sent.borrow().is_empty());
}
