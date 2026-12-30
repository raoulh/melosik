//! The battery on the pages: the icon of the header, the banner over a page and its touch, the
//! page that chooses how the level is shown.

use super::settings::choice_row;
use super::*;
use crate::render::advance_clock;
use crate::scenes::battery::{LOW, UNSURE, alarm_in_three_minutes, offered, on_battery};
use melosik_core::{
    BatteryLevel, BatteryState, BatteryView, Language, NetworkView, RingSound, Ringing, UiUpdate,
    Wired,
};
use slint::Rgb8Pixel;

const S: fn(u64) -> Duration = Duration::from_secs;
const PLUGGED: BatteryView = BatteryView {
    state: BatteryState::Charging,
    percent: None,
    low: false,
};
/// Middle of the banner over a page, and of the back key, at 720×720.
const BANNER: (f32, f32) = (360.0, 664.0);
const BACK: (f32, f32) = (60.0, 44.0);
/// Middle of the banner of the clock.
const CLOCK_BANNER: (f32, f32) = (360.0, 355.0);

/// The pixels of a part of the screen: left, top, right, bottom.
fn part(pixels: &[Rgb8Pixel], area: (usize, usize, usize, usize)) -> Vec<Rgb8Pixel> {
    let (left, top, right, bottom) = area;
    (top..bottom)
        .flat_map(|y| pixels[y * 720 + left..y * 720 + right].iter().copied())
        .collect()
}

fn scene_with(ui: &AppWindow, scene: &mut scenes::Scene, battery: BatteryView) -> Vec<Rgb8Pixel> {
    scene.model.apply(&UiUpdate::Battery(Some(battery)), S(1));
    show_scene(ui, scene, 720, 720).unwrap();
    render_capture(ui, 720, 720).unwrap().pixels
}

/// What the app does with a reading that comes while a page is shown.
fn told(ui: &AppWindow, model: &RefCell<Model>, wall: &WallClock, update: &UiUpdate) {
    model.borrow_mut().apply(update, S(1));
    present(ui, &model.borrow(), wall, S(1));
    render_capture(ui, 720, 720).unwrap();
}

#[test]
fn every_header_shows_the_icon_on_battery_and_nothing_when_plugged_in() {
    let ui = offscreen_window().unwrap();
    let mut all = scenes::all();
    let names = [
        "now-playing",
        "menu",
        "browse",
        "browse-albums-list",
        "opened-album",
        "queue",
        "alarms-six",
        "alarm-edit",
        "settings",
        "language",
        "idle",
        "night-theme",
        "brightness",
        "night-page",
        "date-time",
        "time-zone",
        "cities-europe",
        "set-clock",
        "server-list",
    ];
    // Right half of the header, where the icon and the right key are.
    let right = (400, 0, 720, 88);
    for name in names {
        let scene = all.iter_mut().find(|scene| scene.name == name).unwrap();
        show_scene(&ui, scene, 720, 720).unwrap();
        let bare = render_capture(&ui, 720, 720).unwrap().pixels;
        let plugged = scene_with(&ui, scene, PLUGGED);
        assert!(plugged == bare, "{name}: plugged in");
        for battery in [on_battery(60), UNSURE] {
            let shown = scene_with(&ui, scene, battery);
            assert!(
                part(&shown, right) != part(&bare, right),
                "{name}: {battery:?}"
            );
        }
    }
}

#[test]
fn the_field_of_a_search_stops_before_the_icon_whatever_its_words() {
    let ui = offscreen_window().unwrap();
    let mut all = scenes::all();
    let corner = (624, 0, 720, 88);
    let mut shown = |name: &str, battery| {
        let scene = all.iter_mut().find(|scene| scene.name == name).unwrap();
        part(&scene_with(&ui, scene, battery), corner)
    };
    let long = shown("search-found-long", on_battery(60));
    assert!(long == shown("search-found", on_battery(60)));
    // Plugged in, the field and its words take that place again.
    assert!(shown("search-found-long", PLUGGED) != shown("search-found", PLUGGED));
}

#[test]
fn the_dark_screens_show_the_battery_at_every_size_and_the_theme_preview_does_not() {
    let ui = offscreen_window().unwrap();
    let mut all = scenes::all();
    for (name, expected) in [
        ("night-amber", true),
        ("off-night-white", true),
        ("night-preview-amber", false),
    ] {
        let scene = all.iter_mut().find(|scene| scene.name == name).unwrap();
        for (width, height) in SIZES {
            let [without, with] = [PLUGGED, on_battery(60)].map(|battery| {
                scene.model.apply(&UiUpdate::Battery(Some(battery)), S(1));
                show_scene(&ui, scene, width, height).unwrap();
                render_capture(&ui, width, height).unwrap().pixels
            });
            assert_eq!(with != without, expected, "{name} at {width}x{height}");
        }
    }
}

#[test]
fn the_low_banner_is_over_the_pages_but_not_over_what_is_asked_typed_or_rung() {
    let ui = offscreen_window().unwrap();
    let mut all = scenes::all();
    let expected = [
        ("now-playing", true),
        ("menu", true),
        ("alarms-six", true),
        ("alarm-edit", true),
        ("settings", true),
        ("brightness", true),
        ("night-page", true),
        ("date-time", true),
        ("time-zone", true),
        ("cities-europe", true),
        // Its keys reach the bottom: the header says it.
        ("set-clock", false),
        ("browse-albums-list", true),
        ("search", true),
        ("search-found", true),
        ("ringing", false),
        ("night-amber", false),
        ("night-preview-amber", false),
        ("off-day", false),
        ("delete", false),
        ("queue-clear", false),
        ("playlist-replace", false),
        ("name", false),
        ("playlist-empty", false),
        ("search-keyboard", false),
        ("night-sheet", false),
    ];
    let band = (60, 630, 660, 698);
    for (name, shown) in expected {
        let scene = all.iter_mut().find(|scene| scene.name == name).unwrap();
        // Not low, so that the icon of the header is there both times.
        let before = scene_with(&ui, scene, on_battery(18));
        let low = scene_with(&ui, scene, LOW);
        assert!(ui.get_battery_banner().open, "{name}");
        assert_eq!(part(&low, band) != part(&before, band), shown, "{name}");
    }
}

#[test]
fn no_piece_of_the_note_at_the_foot_of_a_page_sticks_out_of_the_low_banner() {
    let ui = offscreen_window().unwrap();
    let mut all = scenes::all();
    for name in ["night-page", "night-page-fr", "brightness", "brightness-fr"] {
        let scene = all.iter_mut().find(|scene| scene.name == name).unwrap();
        scene.model.apply(&UiUpdate::Battery(Some(LOW)), S(1));
        for (width, height) in squares() {
            show_scene(&ui, scene, width, height).unwrap();
            let shown = render_capture(&ui, width, height).unwrap().pixels;
            let (mut night, mut light) = (ui.get_night_page(), ui.get_brightness());
            assert!(!night.tip.is_empty() || !light.hint.is_empty(), "{name}");
            night.tip = "".into();
            light.hint = "".into();
            ui.set_night_page(night);
            ui.set_brightness(light);
            let bare = render_capture(&ui, width, height).unwrap().pixels;
            assert!(shown == bare, "{name} at {width}x{height}");
        }
    }
}

#[test]
fn a_touch_closes_the_banner_and_the_page_under_it_answers_again() {
    let (ui, model, sink) = alarms_with_sink("alarms-six");
    let wall = scene_named("alarms-six").wall;
    let low = UiUpdate::Battery(Some(LOW));
    told(&ui, &model, &wall, &low);
    assert!(ui.get_battery_banner().open);
    tap(&ui, BANNER.0, BANNER.1);
    assert!(!ui.get_battery_banner().open);
    assert!(!ui.get_editor().open, "the touch is for the banner alone");
    assert_eq!(ui.get_page(), Page::Alarms);
    assert!(sink.sent.borrow().is_empty());
    // The next readings of the same low battery leave it closed.
    let lower = BatteryView {
        percent: Some(12),
        ..LOW
    };
    told(&ui, &model, &wall, &UiUpdate::Battery(Some(lower)));
    assert!(!ui.get_battery_banner().open);
    // The key to add an alarm is under it.
    tap(&ui, BANNER.0, BANNER.1);
    assert!(ui.get_editor().open);
}

#[test]
fn a_touch_closes_the_banner_over_the_menu_and_leaves_the_tile_under_it_for_the_next() {
    let wall = scene_named("menu").wall;
    // Of the banner over each of the last two tiles.
    for (x, under) in [(184.0, Page::Alarms), (536.0, Page::Settings)] {
        let (ui, model, sink) = alarms_with_sink("menu");
        let page = ui.get_page();
        told(&ui, &model, &wall, &UiUpdate::Battery(Some(LOW)));
        assert!(ui.get_battery_banner().open);
        tap(&ui, x, BANNER.1);
        assert!(!ui.get_battery_banner().open);
        assert!(ui.get_menu_open(), "{under:?}");
        assert_eq!(ui.get_page(), page);
        assert!(sink.sent.borrow().is_empty());
        render_capture(&ui, 720, 720).unwrap();
        tap(&ui, x, BANNER.1);
        assert!(!ui.get_menu_open(), "{under:?}");
        assert_eq!(ui.get_page(), under);
    }
}

#[test]
fn a_banner_closed_on_a_page_is_still_on_the_clock_and_a_touch_leaves_it() {
    let (ui, model, _sink) = alarms_with_sink("clock-network-down");
    let wall = scene_named("clock-network-down").wall;
    let cable = NetworkView {
        wired: Some(Wired::NoCable),
        ..NetworkView::default()
    };
    told(&ui, &model, &wall, &UiUpdate::Networks(cable));
    told(&ui, &model, &wall, &UiUpdate::Battery(Some(LOW)));
    ui.invoke_close_battery_banner();
    told(&ui, &model, &wall, &alarm_in_three_minutes());
    for _ in 0..2 {
        assert!(ui.get_clock().banner);
        assert_eq!(ui.get_clock().banner_title, "Battery low");
        // It is in the place of "No network", which opens the network page.
        tap(&ui, CLOCK_BANNER.0, CLOCK_BANNER.1);
        ui.invoke_end_slide();
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!(ui.get_page(), Page::Clock);
    }
    told(&ui, &model, &wall, &UiUpdate::Battery(Some(PLUGGED)));
    assert_eq!(ui.get_clock().banner_title, "No network");
    tap(&ui, CLOCK_BANNER.0, CLOCK_BANNER.1);
    ui.invoke_end_slide();
    assert_eq!(ui.get_page(), Page::Network);
}

#[test]
fn the_banner_leaves_by_itself_when_plugged_in() {
    let (ui, model, _sink) = alarms_with_sink("alarms-six");
    let wall = scene_named("alarms-six").wall;
    told(&ui, &model, &wall, &UiUpdate::Battery(Some(LOW)));
    assert!(ui.get_battery_banner().open);
    told(&ui, &model, &wall, &UiUpdate::Battery(Some(PLUGGED)));
    assert!(!ui.get_battery_banner().open);
    tap(&ui, BANNER.0, BANNER.1);
    assert!(ui.get_editor().open);
}

#[test]
fn an_alarm_that_rings_covers_the_banner_and_its_keys_answer() {
    let (ui, model, sink) = alarms_with_sink("now-playing");
    let wall = scene_named("now-playing").wall;
    let ring = UiUpdate::AlarmRinging(Some(Ringing {
        id: "1".into(),
        sound: RingSound::Server,
    }));
    told(&ui, &model, &wall, &ring);
    let alone = render_capture(&ui, 720, 720).unwrap().pixels;
    told(&ui, &model, &wall, &UiUpdate::Battery(Some(LOW)));
    assert!(render_capture(&ui, 720, 720).unwrap().pixels == alone);
    for (y, asked) in [(360.0, UiCommand::Snooze), (587.0, UiCommand::StopAlarm)] {
        sink.sent.borrow_mut().clear();
        tap(&ui, 360.0, y);
        assert_eq!(*sink.sent.borrow(), [asked]);
        advance_clock(S(2));
    }
    told(&ui, &model, &wall, &UiUpdate::AlarmRinging(None));
    assert!(ui.get_battery_banner().open, "back once the alarm is over");
}

#[test]
fn the_level_setting_is_set_at_once_and_its_page_stays() {
    let (ui, model, sink) = alarms_with_sink("battery-settings");
    let wall = scene_named("battery-settings").wall;
    let (x, y) = settings_row(&ui, Setting::Battery);
    tap(&ui, x, y);
    ui.invoke_end_slide();
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(ui.get_page(), Page::BatteryLevel);
    let levels = [
        (1, BatteryLevel::Percent, "Percentage"),
        (0, BatteryLevel::Bar, "Bar"),
    ];
    for (row, level, sub) in levels {
        sink.sent.borrow_mut().clear();
        let (x, y) = choice_row(row);
        tap(&ui, x, y);
        let change = SettingChange::BatteryLevel(level);
        assert_eq!(*sink.sent.borrow(), [UiCommand::Setting(change)]);
        // The settings task posts back what it saved.
        let saved = UiUpdate::Settings(offered(Language::English, level));
        told(&ui, &model, &wall, &saved);
        assert_eq!(ui.get_page(), Page::BatteryLevel);
        assert_eq!(ui.get_battery_level().selected, i32::from(row));
        assert_eq!(ui.get_settings().battery_sub, sub);
        advance_clock(S(1));
    }
    tap(&ui, BACK.0, BACK.1);
    ui.invoke_end_slide();
    assert_eq!(ui.get_page(), Page::Settings);
}

#[test]
fn a_device_without_a_battery_has_no_row_for_it() {
    let (ui, _model, sink) = alarms_with_sink("settings");
    assert_eq!(ui.get_settings().battery_sub, "");
    let (x, y) = settings_row(&ui, Setting::Idle);
    tap(&ui, x, y + 90.0);
    ui.invoke_end_slide();
    assert_ne!(ui.get_page(), Page::BatteryLevel);
    assert!(
        !sink
            .sent
            .borrow()
            .iter()
            .any(|sent| matches!(sent, UiCommand::Setting(SettingChange::BatteryLevel(_))))
    );
}
