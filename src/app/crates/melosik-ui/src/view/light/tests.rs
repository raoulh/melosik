use melosik_core::{LevelView, NotKept, RingSound, Ringing, SettingsView, UiUpdate};

use super::*;
use crate::text::Lang;

const MS: fn(u64) -> Duration = Duration::from_millis;

fn light(floor: u8, day: u8, night: u8) -> LightView {
    let level = |percent, max| LevelView {
        percent,
        min: floor,
        max,
    };
    LightView {
        day: level(day, 100),
        night: level(night, 20),
        follow: None,
    }
}

fn tell(m: &mut Model, light: Option<LightView>, knob: bool) {
    let view = SettingsView {
        light,
        knob,
        ..Default::default()
    };
    m.apply(&UiUpdate::Settings(view), MS(0));
}

/// The page open on a device with a knob.
fn opened(light: LightView) -> Model {
    let mut m = Model::new(Lang::En, "lms");
    tell(&mut m, Some(light), true);
    m.light_open();
    m
}

fn day(percent: u8) -> UiCommand {
    UiCommand::Setting(SettingChange::DayPercent(percent))
}

fn night(percent: u8) -> UiCommand {
    UiCommand::Setting(SettingChange::NightPercent(percent))
}

const END: UiCommand = UiCommand::PreviewLight(None);

/// All the page owes, taken by the device.
fn sent(m: &mut Model) -> Vec<UiCommand> {
    let mut sent = Vec::new();
    while let Some(next) = m.light_next() {
        sent.push(next);
        m.light_sent();
    }
    sent
}

fn turn(m: &mut Model, turns: i32) -> bool {
    m.apply(&UiUpdate::Knob(turns), MS(0))
}

fn levels(m: &Model) -> (i32, i32) {
    let view = m.brightness_view();
    (view.day.percent, view.night.percent)
}

#[test]
fn the_finger_sets_a_level_between_the_bounds_of_its_slider() {
    for floor in [5, 8] {
        let mut m = opened(light(floor, 80, 15));
        for (slider, at_width, percent) in [
            (Slider::Day, -0.2, floor),
            (Slider::Day, 0.0, floor),
            (Slider::Day, f32::NAN, floor),
            (Slider::Day, 0.09, 9),
            (Slider::Day, 0.504, 50),
            (Slider::Day, 0.506, 51),
            (Slider::Day, 1.0, 100),
            (Slider::Day, 1.4, 100),
            (Slider::Night, 0.0, floor),
            (Slider::Night, 0.12, 12),
            (Slider::Night, 0.2, 20),
            (Slider::Night, 0.9, 20),
        ] {
            m.light_press(slider, 0.1);
            m.light_move(at_width);
            assert_eq!(m.light_preview_due(MS(0)), Some(percent), "{at_width}");
            let shown = levels(&m);
            let shown = if slider == Slider::Day {
                shown.0
            } else {
                shown.1
            };
            assert_eq!(shown, i32::from(percent), "{at_width}");
        }
    }
}

#[test]
fn a_level_kept_from_before_and_under_the_floor_shows_as_the_floor() {
    let mut low = light(8, 3, 2);
    // The device may still take less for the night than what the page can be read at.
    low.night.min = 1;
    let m = opened(low);
    assert_eq!(levels(&m), (8, 8));
    assert_eq!(m.light_row().unwrap(), "Day 8% · night 8%");
    low.night.max = 4;
    assert_eq!(levels(&opened(low)).1, 8);
}

#[test]
fn a_preview_leaves_for_each_step_no_faster_than_the_gap() {
    let mut m = opened(light(8, 80, 15));
    m.light_press(Slider::Day, 0.5);
    assert_eq!(m.light_preview_due(MS(1000)), Some(50));
    // Not taken, it stays due.
    assert_eq!(m.light_preview_due(MS(1000)), Some(50));
    m.light_previewed(MS(1000), 50);
    m.light_move(0.502);
    assert_eq!(m.light_preview_due(MS(1500)), None);
    m.light_move(0.51);
    assert_eq!(m.light_preview_due(MS(1099)), None);
    assert_eq!(m.light_preview_due(MS(1100)), Some(51));
    m.light_previewed(MS(1100), 51);
    // The finger rests: the device is told again before it gives the preview up.
    assert_eq!(m.light_preview_due(MS(6099)), None);
    assert_eq!(m.light_preview_due(MS(6100)), Some(51));
}

#[test]
fn the_release_sends_the_level_once_then_ends_the_preview() {
    let mut m = opened(light(8, 80, 15));
    m.light_press(Slider::Night, 0.10);
    m.light_move(0.12);
    assert_eq!(m.light_next(), None, "nothing is kept under the finger");
    assert!(m.brightness_view().night_shown);
    m.light_release();
    assert!(!m.light_dragged() && !m.brightness_view().night_shown);
    assert_eq!(sent(&mut m), [night(12), END]);
    m.light_release();
    m.light_move(0.18);
    m.light_previewed(MS(0), 18);
    assert_eq!(m.light_preview_due(MS(9000)), None);
    assert_eq!(sent(&mut m), []);
    // The new level shows before the settings come back with it, and after.
    assert_eq!(levels(&m), (80, 12));
    tell(&mut m, Some(light(8, 80, 12)), true);
    assert_eq!(levels(&m), (80, 12));
    tell(&mut m, Some(light(8, 80, 17)), true);
    assert_eq!(levels(&m), (80, 17));
}

#[test]
fn a_release_where_the_level_was_only_ends_the_preview() {
    let mut m = opened(light(8, 80, 15));
    m.light_press(Slider::Day, 0.3);
    m.light_move(0.8);
    m.light_release();
    assert_eq!(sent(&mut m), [END]);
}

#[test]
fn a_page_left_with_the_finger_down_keeps_nothing() {
    let leave: [fn(&mut Model); 2] = [Model::light_leave, Model::light_let_go];
    for leave in leave {
        let mut m = opened(light(8, 80, 15));
        m.light_press(Slider::Day, 0.3);
        let asks = m.brightness_view().asks;
        leave(&mut m);
        assert_ne!(m.brightness_view().asks, asks, "the window is told to send");
        assert_eq!(levels(&m), (80, 15));
        assert_eq!(sent(&mut m), [END]);
    }
}

#[test]
fn a_page_left_with_no_finger_on_it_asks_nothing() {
    let mut m = opened(light(8, 80, 15));
    m.light_leave();
    assert_eq!((m.brightness_view().asks, m.light_next()), (0, None));
}

/// What the device did not take yet outlives the page, and a new touch keeps its preview.
#[test]
fn what_is_owed_outlives_the_page() {
    let mut m = opened(light(8, 80, 15));
    m.light_press(Slider::Day, 0.3);
    m.light_release();
    m.light_leave();
    m.light_open();
    assert_eq!(m.light_next(), Some(day(30)));
    m.light_press(Slider::Night, 0.1);
    assert_eq!(sent(&mut m), [day(30)]);
}

#[test]
fn a_touch_is_ignored_on_a_closed_page_and_on_a_device_without_levels() {
    let mut m = opened(light(8, 80, 15));
    m.light_leave();
    m.light_press(Slider::Night, 0.1);
    assert!(!m.light_dragged());
    m.light_open();
    tell(&mut m, None, true);
    m.light_press(Slider::Night, 0.1);
    assert!(!m.light_dragged());
    let view = m.brightness_view();
    assert_eq!(view.title, "Brightness");
    assert!(view.day.label.is_empty() && view.follow.is_empty() && !view.night_circled);
    assert_eq!((m.light_row(), m.light_toggle_follow()), (None, None));
}

/// The levels may go while a finger is on one: its release leaves none to keep.
#[test]
fn levels_that_go_under_the_finger_end_the_preview() {
    let mut m = opened(light(8, 80, 15));
    m.light_press(Slider::Day, 0.3);
    tell(&mut m, None, true);
    m.light_move(0.4);
    assert_eq!(m.light_preview_due(MS(0)), Some(30));
    m.light_leave();
    assert_eq!(sent(&mut m), [END]);
}

#[test]
fn the_knob_moves_the_circled_slider_by_five_points() {
    let mut m = opened(light(8, 80, 15));
    assert!(!m.brightness_view().night_circled);
    let asks = m.brightness_view().asks;
    assert!(turn(&mut m, 1));
    assert_ne!(m.brightness_view().asks, asks);
    assert_eq!(levels(&m), (85, 15));
    assert!(turn(&mut m, -2));
    assert_eq!(levels(&m), (75, 15));
    assert_eq!(sent(&mut m), [day(75)], "the last level of both turns");

    m.light_press(Slider::Night, 0.15);
    assert!(!turn(&mut m, 1), "the finger comes first");
    m.light_release();
    assert_eq!(sent(&mut m), [END]);
    assert!(m.brightness_view().night_circled);
    assert!(turn(&mut m, 1));
    assert_eq!(levels(&m), (75, 20));
    let asks = m.brightness_view().asks;
    assert!(!turn(&mut m, 1), "already at the most");
    assert_eq!(m.brightness_view().asks, asks);
    assert!(turn(&mut m, i32::MIN));
    assert_eq!(levels(&m), (75, 8));
    assert_eq!(sent(&mut m), [night(8)]);
}

#[test]
fn the_page_opens_with_the_day_circled() {
    let mut m = opened(light(8, 80, 15));
    m.light_press(Slider::Night, 0.15);
    m.light_leave();
    m.light_open();
    assert!(!m.brightness_view().night_circled);
}

#[test]
fn the_knob_keeps_the_volume_anywhere_else() {
    let mut m = opened(light(8, 80, 15));
    assert!(m.light_knob());
    let ringing = Ringing {
        id: "a".into(),
        sound: RingSound::Server,
    };
    m.apply(&UiUpdate::AlarmRinging(Some(ringing)), MS(0));
    assert!(!m.light_knob(), "an alarm rings");
    m.apply(&UiUpdate::AlarmRinging(None), MS(0));
    tell(&mut m, Some(light(8, 80, 15)), false);
    assert!(!m.light_knob(), "a device without a knob");
    tell(&mut m, None, true);
    assert!(!m.light_knob(), "a device without levels");
    tell(&mut m, Some(light(8, 80, 15)), true);
    m.light_leave();
    assert!(!m.light_knob());
    turn(&mut m, 1);
    assert_eq!(levels(&m), (80, 15));
}

#[test]
fn the_light_sensor_brings_its_switch_and_names_the_sliders() {
    let mut set = light(8, 80, 15);
    let m = opened(set);
    let view = m.brightness_view();
    assert_eq!(
        (view.day.label, view.night.label),
        ("Day".into(), "Night".into())
    );
    assert!(view.follow.is_empty() && m.light_toggle_follow().is_none());
    for on in [false, true] {
        set.follow = Some(on);
        let m = opened(set);
        let view = m.brightness_view();
        assert_eq!(
            (view.follow.as_str(), view.follow_on),
            ("Follow room light", on)
        );
        let labels = if on {
            ("In a bright room", "In a dark room")
        } else {
            ("Day", "Night")
        };
        assert_eq!((view.day.label.as_str(), view.night.label.as_str()), labels);
        assert_eq!(
            m.light_toggle_follow(),
            Some(UiCommand::Setting(SettingChange::FollowRoom(!on)))
        );
    }
}

#[test]
fn the_hint_tells_of_the_night_on_the_screen_then_of_the_knob() {
    let mut m = opened(light(8, 80, 15));
    let hint = |m: &Model| m.brightness_view().hint.to_string();
    assert_eq!(hint(&m), "The knob moves the circled slider.");
    m.light_press(Slider::Day, 0.5);
    assert_eq!(hint(&m), "The knob moves the circled slider.");
    m.light_press(Slider::Night, 0.12);
    assert_eq!(hint(&m), "Screen shows the night level");
    m.light_release();
    tell(&mut m, Some(light(8, 80, 15)), false);
    assert_eq!(hint(&m), "");
    assert!(!m.brightness_view().knob);
}

#[test]
fn settings_hold_the_rows_of_what_the_device_has() {
    let both = |follow| {
        Some(LightView {
            follow,
            ..light(8, 80, 15)
        })
    };
    for (levels, room_offered, kept) in [
        (None, false, false),
        (None, true, true),
        (both(None), false, true),
        (both(Some(true)), true, false),
    ] {
        let mut m = Model::new(Lang::En, "lms");
        let mut view = SettingsView {
            light: levels,
            not_kept: (!kept).then_some(NotKept::Storage),
            ..Default::default()
        };
        view.night.room_offered = room_offered;
        m.apply(&UiUpdate::Settings(view), MS(0));
        let rows = m.settings_view(MS(0));
        let expected = if levels.is_some() {
            ("Brightness", "Day 80% · night 15%")
        } else {
            ("", "")
        };
        assert_eq!(
            (rows.brightness.as_str(), rows.brightness_sub.as_str()),
            expected
        );
        assert_eq!(rows.night, "Night");
        assert!(rows.night_sub.ends_with("Amber"), "{}", rows.night_sub);
        m.night_open();
        assert_eq!(m.night_page_view().room.is_empty(), !room_offered);
    }
}
