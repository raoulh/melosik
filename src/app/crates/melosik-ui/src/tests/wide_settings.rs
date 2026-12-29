//! The Settings and their pages in the wide form: the two columns, the tracks over the width,
//! the keys that follow the right edge or the middle.

use melosik_core::{
    BatteryLevel, ClockCommand, ClockField, ClockStep, Language, NotKept, SettingsView, TimeFormat,
};

use super::date_time::width;
use super::delete::finger;
use super::press::move_to;
use super::settings::{absent, change, page_of};
use super::wide::{Screen, WIDE};
use super::*;
use crate::scenes::settings::{GROUPS, OPTIONAL, Setting, WIDE_ROW_H, WIDE_TOP, wide_middle};

const BACK: (f32, f32) = (60.0, 44.0);
/// Height of the list under and without the banner of a setting that was not kept.
const VIEW_BANNER_H: f32 = 502.0;
/// Of the higher column with all its rows.
const COLUMN_H: f32 = 616.0;

/// Of the two columns, on a canvas `w` wide.
fn columns(w: f32) -> (f32, f32) {
    let first = ((w - 64.0) / 2.0).max(566.0);
    (first, w - 64.0 - first)
}

impl Screen {
    /// A place below zero counts from the right edge.
    fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (if x < 0.0 { self.width() + x } else { x }, y)
    }

    /// The pages kept in their square have their back key there.
    fn leave(&self) {
        self.ui.invoke_back();
        self.ui.invoke_end_slide();
        self.rest();
    }

    fn sent(&self) -> Vec<UiCommand> {
        self.sink.sent.take()
    }

    /// Without the rows of `absent`, the other ones being there.
    fn without(&self, absent: &[Setting]) {
        let text = |row| {
            if absent.contains(&row) {
                "".into()
            } else {
                "Here".into()
            }
        };
        change(&self.ui, |data| {
            data.brightness = text(Setting::Brightness);
            data.battery = text(Setting::Battery);
            data.network = text(Setting::Network);
        });
        self.rest();
    }

    fn drag_list(&self, x: f32, from: f32, to: f32) {
        let unit = self.unit();
        let x = self.at((x, 0.0)).0 * unit;
        // Slow at its end: a list let go on the move goes on.
        let path = [(x, from * unit), (x, to * unit), (x, to * unit)];
        finger(&self.ui, 30, &path);
        render::advance_clock(Duration::from_secs(2));
        self.rest();
    }

    fn scroll(&self) -> f32 {
        self.ui.get_settings_scroll() / self.unit()
    }
}

/// Every choice of the rows that a device may not have.
fn combinations() -> Vec<Vec<Setting>> {
    (0..1_usize << OPTIONAL.len())
        .map(|bits| {
            let rows = OPTIONAL.iter().enumerate();
            rows.filter(|(at, _)| bits & (1 << at) != 0)
                .map(|(_, row)| *row)
                .collect()
        })
        .collect()
}

#[test]
fn each_row_opens_its_page_whatever_the_absent_ones() {
    for size in WIDE {
        for missing in combinations() {
            let screen = Screen::named("battery-settings-light", size);
            for row in GROUPS.concat() {
                if missing.contains(&row) {
                    continue;
                }
                screen.without(&missing);
                assert_eq!(absent(&screen.ui), missing);
                screen.sent();
                screen.tap(screen.at(wide_middle(row, &missing)));
                let what = format!("{row:?} {missing:?} {size:?}");
                if let Some(page) = page_of(row) {
                    assert_eq!(screen.ui.get_page(), page, "{what}");
                    screen.leave();
                } else {
                    let sent = screen.sent();
                    assert!(
                        matches!(sent[..], [UiCommand::Setting(SettingChange::Waveform(_))]),
                        "{what}: {sent:?}"
                    );
                }
                assert_eq!(screen.ui.get_page(), Page::Settings, "{what}");
            }
        }
    }
}

/// Read as a page of text: the whole left column, then the right one.
#[test]
fn the_rows_keep_the_order_of_the_square() {
    for size in WIDE {
        for missing in combinations() {
            let screen = Screen::named("battery-settings-light", size);
            let mut found = Vec::new();
            for x in [300.0, -300.0] {
                for y in (WIDE_TOP as u16 + 11..720).step_by(22) {
                    screen.without(&missing);
                    screen.sent();
                    screen.tap(screen.at((x, f32::from(y))));
                    let page = screen.ui.get_page();
                    let row = if page != Page::Settings {
                        screen.leave();
                        Some(page)
                    } else if screen.sent().is_empty() {
                        continue;
                    } else {
                        None
                    };
                    if found.last() != Some(&row) {
                        found.push(row);
                    }
                }
            }
            let mut rows = GROUPS.concat();
            rows.retain(|row| !missing.contains(row));
            let expected: Vec<_> = rows.into_iter().map(page_of).collect();
            assert_eq!(found, expected, "{missing:?} {size:?}");
        }
    }
}

#[test]
fn a_row_ends_with_its_column() {
    for size in WIDE {
        let screen = Screen::named("battery-settings-light", size);
        let y = wide_middle(Setting::Night, &[]).1;
        let gap = 32.0 + columns(screen.width()).0;
        for (x, page) in [
            (28.0, Page::Night),
            (gap - 12.0, Page::Night),
            (gap, Page::Settings),
            (gap + 12.0, Page::Server),
            (screen.width() - 28.0, Page::Server),
        ] {
            screen.without(&[]);
            screen.tap((x, y));
            assert_eq!(screen.ui.get_page(), page, "{x} {size:?}");
            if page != Page::Settings {
                screen.tap(BACK);
            }
        }
    }
}

#[test]
fn the_switch_is_at_the_right_of_its_column() {
    for size in WIDE {
        for (name, asked) in [("settings", false), ("settings-waveform-off", true)] {
            let screen = Screen::named(name, size);
            let y = wide_middle(Setting::Waveform, &absent(&screen.ui)).1;
            for x in [30.0, screen.width() / 2.0 - 60.0] {
                screen.tap((x, y));
                let sent = screen.sent();
                assert!(
                    matches!(sent[..], [UiCommand::Setting(SettingChange::Waveform(on))] if on == asked),
                    "{x} {size:?}: {sent:?}"
                );
            }
        }
    }
}

/// Every row, under the banner of a setting that was not kept.
fn overfull() -> scenes::Scene {
    let mut scene = scene_named("settings-network");
    let view = SettingsView {
        light: scenes::settings::lit(Language::English).light,
        not_kept: Some(NotKept::Storage),
        ..scenes::battery::offered(Language::English, BatteryLevel::Bar)
    };
    scene.model.apply(&UiUpdate::Settings(view), scene.at);
    scene
}

#[test]
fn the_two_columns_scroll_as_one_and_stay_where_they_were() {
    let furthest = VIEW_BANNER_H - COLUMN_H;
    for size in WIDE {
        let shots = [300.0, -300.0].map(|x| {
            let screen = Screen::on(overfull(), size);
            assert_eq!(absent(&screen.ui), []);
            assert_eq!(screen.scroll(), 0.0);
            screen.drag_list(x, 500.0, 200.0);
            let found = screen.scroll();
            assert!((found - furthest).abs() < 1.0, "{found} {size:?}");
            let shot = screen.rest();
            // The last row of each column is whole.
            for row in [Setting::Volume, Setting::About] {
                let (x, y) = screen.at(wide_middle(row, &[]));
                screen.tap((x, y + screen.scroll()));
                assert_eq!(Some(screen.ui.get_page()), page_of(row), "{size:?}");
                screen.leave();
                assert_eq!(screen.scroll(), found, "{row:?} {size:?}");
                assert!(screen.rest() == shot, "{row:?} {size:?}");
            }
            shot
        });
        assert!(shots[0] == shots[1], "{size:?}");
    }
}

#[test]
fn rows_gone_from_a_scrolled_list_leave_it_at_its_new_end() {
    for size in WIDE {
        let screen = Screen::on(overfull(), size);
        screen.drag_list(300.0, 500.0, 200.0);
        // One row less in the higher column.
        screen.without(OPTIONAL);
        let found = screen.scroll();
        let end = VIEW_BANNER_H - (COLUMN_H - WIDE_ROW_H);
        assert!((found - end).abs() < 1.0, "{found} {size:?}");
        let shot = screen.rest();
        let direct = Screen::on(overfull(), size);
        direct.without(OPTIONAL);
        direct.drag_list(300.0, 500.0, 200.0);
        assert!(direct.rest() == shot, "{size:?}");
        // Back, they do not move the view.
        screen.without(&[]);
        assert_eq!(screen.scroll(), found, "{size:?}");
        screen.drag_list(300.0, 500.0, 200.0);
        let found = screen.scroll();
        assert!((found - (VIEW_BANNER_H - COLUMN_H)).abs() < 1.0, "{found}");
    }
}

#[test]
fn a_touch_beside_the_keys_of_the_network_to_forget_does_nothing() {
    for size in WIDE {
        let screen = Screen::named("network-forget", size);
        let shown = screen.rest();
        for x in [12.0, 200.0, -200.0, -12.0] {
            for y in (150..720).step_by(60) {
                screen.tap(screen.at((x, y as f32)));
            }
        }
        assert_eq!(screen.found(), (Page::Network, false, 0), "{size:?}");
        assert!(screen.rest() == shown, "{size:?}");
    }
}

#[test]
fn a_list_that_fits_does_not_scroll() {
    for size in WIDE {
        let screen = Screen::named("battery-settings-light", size);
        screen.without(&[]);
        let shot = screen.rest();
        screen.drag_list(300.0, 500.0, 200.0);
        assert_eq!(screen.scroll(), 0.0, "{size:?}");
        assert!(screen.rest() == shot, "{size:?}");
    }
}

#[test]
fn a_track_is_followed_from_one_end_to_the_other() {
    for size in WIDE {
        for (name, tops) in [
            ("brightness", [252.0, 428.0]),
            ("brightness-no-sensor", [140.0, 360.0]),
        ] {
            let screen = Screen::named(name, size);
            let (unit, w) = (screen.unit(), screen.width());
            let levels = || {
                let page = screen.ui.get_brightness();
                [page.day.percent, page.night.percent]
            };
            for (which, top) in tops.into_iter().enumerate() {
                let y = top + 116.0;
                let what = format!("{name} {which} {size:?}");
                let other = levels()[1 - which];
                let place = |percent: f32| ((48.0 + percent / 100.0 * (w - 96.0)) * unit, y * unit);
                // A finger at an end holds the handle by either half.
                for (x, end) in [
                    (20.0, false),
                    (48.0, false),
                    (76.0, false),
                    (w - 76.0, true),
                    (w - 48.0, true),
                    (w - 20.0, true),
                ] {
                    let at = (x * unit, y * unit);
                    press(&screen.ui, place(50.0));
                    let middle = levels()[which];
                    move_to(&screen.ui, at);
                    release(&screen.ui, at);
                    let moved = levels()[which];
                    let near = if end { moved >= middle } else { moved < middle };
                    assert!(near, "{what} {x}: {middle} {moved}");
                    // The touch alone, without a move.
                    press(&screen.ui, at);
                    release(&screen.ui, at);
                    assert_eq!(levels()[which], moved, "{what} {x}");
                }
                press(&screen.ui, place(50.0));
                for percent in [9_u8, 12, 17, 20] {
                    move_to(&screen.ui, place(f32::from(percent)));
                    assert_eq!(levels()[which], i32::from(percent), "{what}");
                }
                for percent in [35_u8, 80, 100] {
                    move_to(&screen.ui, place(f32::from(percent)));
                    let most = [percent, percent.min(20)][which];
                    assert_eq!(levels()[which], i32::from(most), "{what}");
                }
                move_to(&screen.ui, place(0.0));
                assert_eq!(levels()[which], 8, "{what}");
                release(&screen.ui, place(0.0));
                assert_eq!(levels()[1 - which], other, "{what}");
            }
        }
    }
}

#[test]
fn both_ends_of_the_night_rows_and_its_time_keys_answer() {
    for size in WIDE {
        for (x, minutes) in [(-241.0, "22:00"), (-93.0, "07:00")] {
            let screen = Screen::named("night-page", size);
            screen.tap(screen.at((x, 240.0)));
            let page = screen.ui.get_night_page();
            assert!(page.sheet, "{x} {size:?}");
            assert_eq!(page.sheet_time.to_string(), minutes);
        }
        // Row 1 is the first one below the hours.
        let screen = Screen::named("night-page", size);
        for x in [28.0, -28.0] {
            screen.tap(screen.at((x, 336.0)));
            let sent = screen.sent();
            assert!(
                matches!(sent[..], [UiCommand::Setting(SettingChange::NightMode(_))]),
                "{x} {size:?}: {sent:?}"
            );
        }
    }
}

#[test]
fn the_keys_of_the_night_sheet_are_around_the_middle() {
    for size in WIDE {
        let screen = Screen::named("night-sheet", size);
        let time = || screen.ui.get_night_page().sheet_time.to_string();
        let middle = screen.width() / 2.0;
        let (hour, minute) = (middle - 120.0, middle + 120.0);
        let (plus, minus) = (350.0, 560.0);
        assert_eq!(time(), "22:00");
        for (at, expected) in [
            ((hour, plus), "23:00"),
            ((hour, plus), "00:00"),
            ((minute, minus), "00:55"),
            ((hour, minus), "23:55"),
            ((minute, plus), "23:00"),
            ((minute, plus), "23:05"),
            // Beside the keys, on the sheet.
            ((60.0, plus), "23:05"),
            ((screen.width() - 60.0, minus), "23:05"),
        ] {
            screen.tap(at);
            assert_eq!(time(), expected, "{at:?} {size:?}");
        }
        screen.sent();
        screen.tap((middle, 668.0));
        let sent = screen.sent();
        assert!(!screen.ui.get_night_page().sheet);
        assert!(
            matches!(
                sent[..],
                [UiCommand::Setting(SettingChange::NightFrom(at))] if at == 23 * 60 + 5
            ),
            "{sent:?}"
        );
    }
}

#[test]
fn the_veil_over_the_whole_page_closes_the_night_sheet() {
    for size in WIDE {
        for x in [12.0, -12.0] {
            let screen = Screen::named("night-sheet", size);
            screen.tap(screen.at((x, 150.0)));
            assert!(!screen.ui.get_night_page().sheet, "{x} {size:?}");
            assert!(screen.sent().is_empty());
        }
    }
}

#[test]
fn each_key_of_set_date_and_time_steps_its_field() {
    for size in WIDE {
        let screen = Screen::named("set-clock", size);
        let beside = (screen.width() - 720.0) / 2.0;
        for (field, x, up, down) in [
            (ClockField::Hour, 260.0, 164.0, 364.0),
            (ClockField::Minute, 460.0, 164.0, 364.0),
            (ClockField::Day, 144.0, 468.0, 632.0),
            (ClockField::Month, 360.0, 468.0, 632.0),
            (ClockField::Year, 576.0, 468.0, 632.0),
        ] {
            for (y, up) in [(up, true), (down, false)] {
                screen.sent();
                screen.tap((beside + x, y));
                let sent = screen.sent();
                let step = UiCommand::Clock(ClockCommand::Step(ClockStep { field, up }));
                assert_eq!(sent, [step], "{size:?}");
            }
        }
    }
}

#[test]
fn the_keys_of_the_time_format_follow_the_right_edge() {
    for size in WIDE {
        for (x, format) in [(-231.0, TimeFormat::H24), (-93.0, TimeFormat::H12)] {
            for name in ["date-time-formats-only", "date-time-12h"] {
                let screen = Screen::named(name, size);
                let page = screen.ui.get_date_time();
                let above = match (page.offered, page.network_on) {
                    (false, _) => 0.0,
                    (true, true) => 2.0,
                    (true, false) => 3.0,
                };
                screen.sent();
                screen.tap(screen.at((x, 148.0 + 96.0 * above)));
                let mut sent = screen.sent();
                sent.retain(|command| matches!(command, UiCommand::Setting(_)));
                let asked = UiCommand::Setting(SettingChange::TimeFormat(format));
                assert_eq!(sent, [asked], "{name} {x} {size:?}");
            }
        }
    }
}

/// Of a page of the Settings that has a wide form.
fn title(ui: &AppWindow, page: Page) -> Option<slint::SharedString> {
    Some(match page {
        Page::Settings => ui.get_settings().title,
        Page::Brightness => ui.get_brightness().title,
        Page::Night => ui.get_night_page().title,
        Page::IdleDelay => ui.get_idle().title,
        Page::BatteryLevel => ui.get_battery_level().title,
        Page::Language => ui.get_language().title,
        Page::DateTime => ui.get_date_time().title,
        Page::SetClock => ui.get_date_time().set,
        Page::DateFormat => ui.get_date_format().title,
        Page::TimeZone => ui.get_zones().title,
        Page::ZoneCities => ui.get_cities().title,
        Page::Network => ui.get_network().title,
        Page::Server => ui.get_server().title,
        Page::About => ui.get_about().title,
        Page::NetworkInfo => ui.get_network_info().title,
        Page::Licences => ui.get_licences().title,
        Page::LicenceText => ui.get_licence().title,
        _ => return None,
    })
}

/// The labels made long on purpose are cut by an ellipsis: they are left out.
#[test]
fn no_text_is_wider_than_its_box() {
    // The narrowest canvas, and so the narrowest boxes.
    let w = 1152.0;
    let (first, second) = columns(w);
    let cut = RefCell::new(Vec::new());
    let fits = |text: &str, size, weight, room: f32| {
        let found = width(text, size, weight);
        if found > room {
            cut.borrow_mut().push(format!("{text:?}: {found} > {room}"));
        }
    };
    let mut seen = [0; 5];
    let ui = offscreen_window().unwrap();
    for scene in scenes::all() {
        if scene.name.contains("-30") || scene.name.contains("longest") {
            continue;
        }
        if title(&ui, scene.page).is_none() {
            continue;
        }
        show_scene(&ui, &scene, 1280, 800).unwrap();
        fits(&title(&ui, scene.page).unwrap(), 36.0, 600.0, w - 240.0);
        match scene.page {
            Page::Settings => {
                seen[0] += 1;
                let data = ui.get_settings();
                for (title, column) in [
                    (&data.screen_group, first),
                    (&data.sound_group, first),
                    (&data.network_group, second),
                    (&data.device_group, second),
                ] {
                    fits(title, 28.0, 600.0, column - 28.0);
                }
                for (label, sub, column) in [
                    (&data.brightness, &data.brightness_sub, first),
                    (&data.night, &data.night_sub, first),
                    (&data.idle, &data.idle_sub, first),
                    (&data.battery, &data.battery_sub, first),
                    (&data.volume, &data.volume_sub, first),
                    (&data.network, &data.network_sub, second),
                    (&data.server, &data.server_sub, second),
                    (&data.player, &data.player_sub, second),
                    (&data.clock, &data.clock_sub, second),
                    (&data.language, &data.language_sub, second),
                    (&data.about, &data.about_sub, second),
                ] {
                    fits(label, 28.0, 600.0, column - 164.0);
                    fits(sub, 28.0, 300.0, column - 164.0);
                }
                fits(&data.waveform, 28.0, 600.0, first - 248.0);
                fits(&data.waveform_sub, 28.0, 300.0, first - 248.0);
            }
            Page::Brightness => {
                seen[1] += 1;
                let data = ui.get_brightness();
                for level in [&data.day, &data.night] {
                    fits(&level.label, 36.0, 600.0, w - 256.0);
                    fits(&level.value, 36.0, 600.0, 160.0);
                }
                fits(&data.follow, 28.0, 600.0, w - 348.0);
                fits(&data.follow_sub, 28.0, 300.0, w - 348.0);
                fits(&data.hint, 28.0, 300.0, w - 64.0);
            }
            Page::Night => {
                seen[2] += 1;
                let data = ui.get_night_page();
                fits(&data.status, 32.0, 600.0, w - 64.0);
                fits(&data.detail, 28.0, 300.0, w - 64.0);
                fits(&data.tip, 28.0, 300.0, w - 64.0);
                fits(&data.hours, 28.0, 600.0, w - 410.0);
                for time in [&data.from, &data.to] {
                    fits(time, 28.0, 600.0, 130.0);
                }
            }
            Page::BatteryLevel => {
                seen[3] += 1;
                let data = ui.get_battery_level();
                for sub in [&data.bar_sub, &data.percent_sub] {
                    fits(sub, 28.0, 300.0, w - 160.0);
                }
            }
            Page::DateTime => {
                seen[4] += 1;
                let data = ui.get_date_time();
                fits(&data.zone, 28.0, 600.0, w - 140.0);
                fits(&data.zone_sub, 28.0, 300.0, w - 140.0);
                fits(&data.network, 28.0, 600.0, w - 300.0);
                fits(&data.network_sub, 28.0, 300.0, w - 300.0);
                fits(&data.time_format, 28.0, 600.0, w - 420.0);
            }
            _ => {}
        }
    }
    assert!(seen.iter().all(|count| *count >= 3), "{seen:?}");
    assert_eq!(cut.take(), [""; 0]);
}

/// Above the first title and between the last row and the foot, nothing answers.
#[test]
fn nothing_answers_around_the_rows() {
    for size in WIDE {
        let screen = Screen::named("settings", size);
        let missing = absent(&screen.ui);
        let last = wide_middle(Setting::About, &missing).1 + WIDE_ROW_H / 2.0;
        for y in [WIDE_TOP + 20.0, last + 8.0] {
            screen.tap(screen.at((-300.0, y)));
            assert_eq!(screen.found(), (Page::Settings, false, 0), "{y} {size:?}");
        }
    }
}
