use std::time::Duration;

use melosik_core::{NightView, SettingsView, UiUpdate};

use super::*;
use crate::text::Lang;

const MODES: [(NightMode, NightChoice); 4] = [
    (NightMode::Hours, NightChoice::Hours),
    (NightMode::Room, NightChoice::Room),
    (NightMode::Always, NightChoice::Always),
    (NightMode::Never, NightChoice::Never),
];

fn tell(m: &mut Model, night: NightView) {
    let view = SettingsView {
        night,
        ..Default::default()
    };
    m.apply(&UiUpdate::Settings(view), Duration::ZERO);
}

fn night(mode: NightMode, from: u16, to: u16) -> NightView {
    NightView {
        mode,
        from,
        to,
        room_offered: true,
        idle: Duration::from_secs(60),
    }
}

fn opened(view: NightView) -> Model {
    let mut m = Model::new(Lang::En, "lms");
    tell(&mut m, view);
    m.night_open();
    m
}

fn status(m: &mut Model, night: bool, said_by: NightSource) -> (String, String) {
    m.apply(
        &UiUpdate::Night(NightNow { night, said_by }),
        Duration::ZERO,
    );
    let view = m.night_page_view();
    (view.status.into(), view.detail.into())
}

fn time(m: &Model) -> String {
    let view = m.night_page_view();
    format!("{}:{}", view.sheet_hour, view.sheet_minute)
}

#[test]
fn the_page_says_what_the_night_does_and_why() {
    let mut m = opened(night(NightMode::Hours, 22 * 60, 7 * 60));
    let view = m.night_page_view();
    assert!(
        view.status.is_empty() && view.detail.is_empty(),
        "not known yet"
    );
    for (now, said_by, expected) in [
        (
            false,
            NightSource::Hours,
            ("Day now", "Night starts at 22:00"),
        ),
        (true, NightSource::Hours, ("Night now", "Until 07:00")),
        (false, NightSource::Room, ("Day now", "The room is lit")),
        (true, NightSource::Room, ("Night now", "The room is dark")),
        (
            false,
            NightSource::Mode,
            ("Night is off", "The screen keeps the day theme"),
        ),
        (
            true,
            NightSource::Mode,
            ("Night at any hour", "Shows after 1 minute without a touch"),
        ),
    ] {
        let (title, detail) = status(&mut m, now, said_by);
        assert_eq!((title.as_str(), detail.as_str()), expected);
    }
}

#[test]
fn two_equal_hours_announce_no_night() {
    let mut m = opened(night(NightMode::Hours, 420, 420));
    let (title, detail) = status(&mut m, false, NightSource::Hours);
    assert_eq!(
        (title.as_str(), detail.as_str()),
        ("Day now", "The screen keeps the day theme")
    );
}

#[test]
fn the_mode_in_force_is_marked_and_asked_no_more() {
    for (mode, choice) in MODES {
        let m = opened(night(mode, 0, 60));
        assert_eq!(m.night_page_view().selected, choice);
        for (other, asked) in MODES {
            let change = UiCommand::Setting(SettingChange::NightMode(other));
            assert_eq!(m.night_choose(asked), (other != mode).then_some(change));
        }
    }
}

/// The sensor may go while the night follows it: its row stays as long as the page.
#[test]
fn the_row_of_the_room_goes_once_another_mode_is_chosen_and_the_page_left() {
    let mut gone = night(NightMode::Room, 0, 60);
    gone.room_offered = false;
    let mut m = opened(gone);
    assert_eq!(m.night_page_view().room, "When the room is dark");
    gone.mode = NightMode::Never;
    tell(&mut m, gone);
    assert_eq!(m.night_page_view().room, "When the room is dark");
    m.night_leave();
    m.night_open();
    assert_eq!(m.night_page_view().room, "");
    // A sensor that comes brings its row at once.
    gone.room_offered = true;
    tell(&mut m, gone);
    assert_eq!(m.night_page_view().room, "When the room is dark");
}

#[test]
fn the_row_in_settings_names_the_hours_or_the_mode_then_the_theme() {
    for (mode, row) in [
        (NightMode::Hours, "22:03 to 07:00 · Amber"),
        (NightMode::Room, "When the room is dark · Amber"),
        (NightMode::Always, "Always · Amber"),
        (NightMode::Never, "Never · Amber"),
    ] {
        assert_eq!(opened(night(mode, 22 * 60 + 3, 7 * 60)).night_row(), row);
    }
}

#[test]
fn the_hours_wrap_at_midnight_and_the_minutes_at_the_hour() {
    use Field::{Hour, Minute};
    for (from, field, delta, expected) in [
        ((23, 0), Hour, 1, "00:00"),
        ((0, 0), Hour, -1, "23:00"),
        ((12, 30), Hour, 1, "13:30"),
        ((22, 55), Minute, 1, "22:00"),
        ((22, 0), Minute, -1, "22:55"),
        ((22, 10), Minute, 1, "22:15"),
        ((22, 10), Minute, -1, "22:05"),
        ((22, 3), Minute, 1, "22:05"),
        ((22, 3), Minute, -1, "22:00"),
        ((22, 57), Minute, 1, "22:00"),
        ((22, 57), Minute, -1, "22:55"),
    ] {
        let mut m = opened(night(NightMode::Hours, from.0 * 60 + from.1, 0));
        m.night_sheet_open(false);
        assert_eq!(time(&m), format!("{:02}:{:02}", from.0, from.1));
        assert!(m.night_sheet_step(field, delta));
        assert_eq!(time(&m), expected, "{from:?} {delta}");
    }
}

#[test]
fn the_sheet_changes_the_time_it_was_opened_on() {
    let mut m = opened(night(NightMode::Hours, 22 * 60, 7 * 60));
    for (end, title, change) in [
        (false, "Night starts at", SettingChange::NightFrom(23 * 60)),
        (true, "Night ends at", SettingChange::NightTo(8 * 60)),
    ] {
        m.night_sheet_open(end);
        let view = m.night_page_view();
        assert!(view.sheet);
        assert_eq!(view.sheet_title, title);
        assert_eq!(m.night_sheet_change(), None, "the time it has");
        m.night_sheet_step(Field::Hour, 1);
        assert_eq!(m.night_sheet_change(), Some(UiCommand::Setting(change)));
        let view = m.night_page_view();
        assert_eq!((view.from, view.to), ("22:00".into(), "07:00".into()));
    }
}

#[test]
fn a_closed_sheet_takes_no_step_and_changes_nothing() {
    let close: [fn(&mut Model); 3] = [
        Model::night_sheet_close,
        Model::night_leave,
        Model::night_open,
    ];
    let mut m = opened(night(NightMode::Hours, 22 * 60, 7 * 60));
    let mut last = None;
    for close in close {
        m.night_sheet_open(false);
        let generation = m.night_sheet_generation();
        assert!(generation.is_some() && generation != last);
        last = generation;
        m.night_sheet_step(Field::Hour, 1);
        close(&mut m);
        assert!(!m.night_page_view().sheet);
        assert_eq!(m.night_sheet_generation(), None);
        assert!(!m.night_sheet_step(Field::Hour, 1));
        assert_eq!(m.night_sheet_change(), None);
    }
}

#[test]
fn only_the_night_between_set_hours_opens_the_sheet() {
    for (mode, _) in MODES {
        let mut m = opened(night(mode, 0, 60));
        m.night_sheet_open(true);
        assert_eq!(m.night_page_view().sheet, mode == NightMode::Hours);
    }
}
