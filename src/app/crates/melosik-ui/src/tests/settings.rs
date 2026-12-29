//! The Settings page: its rows under four titles, its scroll and its mark.

use super::slide::{refresh, rest, width};
use super::*;
pub(super) use crate::scenes::settings::Setting;
use crate::scenes::settings::{self, GROUPS, OPTIONAL, ROW_H, TITLE_H, VIEW_H, VIEW_TOP};
use slint::platform::WindowEvent;

const VIEW_BANNER_H: f32 = 510.0;
/// Between the text of a row and its switch or chevron.
const ROW_X: f32 = 300.0;
const MENU_ENTRY: (f32, f32) = (536.0, 632.0);

pub(super) fn absent(ui: &AppWindow) -> Vec<Setting> {
    let data = ui.get_settings();
    let mut absent = OPTIONAL.to_vec();
    absent.retain(|row| match row {
        Setting::Brightness => data.brightness.is_empty(),
        Setting::Battery => data.battery.is_empty(),
        _ => data.network.is_empty(),
    });
    absent
}

fn view_h(ui: &AppWindow) -> f32 {
    if ui.get_settings().banner {
        VIEW_BANNER_H
    } else {
        VIEW_H
    }
}

/// Top of `row` in the content, and the height of the whole content.
fn placed(ui: &AppWindow, row: Setting) -> (Option<f32>, f32) {
    settings::placed(row, &absent(ui))
}

/// Middle of `row` where it is now, at scale 1, in sight or not.
pub(super) fn settings_row_as_is(ui: &AppWindow, row: Setting) -> (f32, f32) {
    let top = placed(ui, row).0;
    let top = top.unwrap_or_else(|| panic!("no {row:?} row"));
    let y = VIEW_TOP + top + ui.get_settings_scroll() + ROW_H / 2.0;
    (ROW_X, y)
}

fn furthest(ui: &AppWindow) -> f32 {
    view_h(ui) - placed(ui, Setting::Night).1
}

/// Middle of `row`, at scale 1. The list is scrolled as little as shows the row whole.
pub(super) fn settings_row(ui: &AppWindow, row: Setting) -> (f32, f32) {
    if ui.get_wide() {
        let (x, y) = settings::wide_middle(row, &absent(ui));
        return (if x < 0.0 { x + width(ui) } else { x }, y);
    }
    let top = settings_row_as_is(ui, row).1 - ROW_H / 2.0 - VIEW_TOP;
    let by = (-top).max(0.0) + (view_h(ui) - top - ROW_H).min(0.0);
    if by != 0.0 {
        assert_eq!(ui.get_page(), Page::Settings);
        let expected = ui.get_settings_scroll() + by;
        turn(ui, by);
        assert_scroll(ui, expected);
    }
    (ROW_X, VIEW_TOP + top + by + ROW_H / 2.0)
}

/// Middle of a row of the pages that show a choice, at scale 1.
pub(super) fn choice_row(index: u8) -> (f32, f32) {
    (ROW_X, 152.0 + 103.0 * f32::from(index))
}

fn turn(ui: &AppWindow, by: f32) {
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: slint::LogicalPosition::new(ROW_X, 400.0),
        delta_x: 0.0,
        delta_y: by,
    });
    render::advance_clock(Duration::from_secs(1));
}

fn to_end(ui: &AppWindow) {
    turn(ui, -10_000.0);
    assert_scroll(ui, furthest(ui));
}

fn assert_scroll(ui: &AppWindow, expected: f32) {
    let found = ui.get_settings_scroll();
    assert!((found - expected).abs() < 0.5, "{found} {expected}");
}

fn drag(ui: &AppWindow, from: f32, to: f32) {
    press(ui, (ROW_X, from));
    for step in 1..=10_u8 {
        ui.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(
                ROW_X,
                from + (to - from) * f32::from(step) / 10.0,
            ),
        });
    }
}

pub(super) fn page_of(row: Setting) -> Option<Page> {
    match row {
        Setting::Brightness => Some(Page::Brightness),
        Setting::Night => Some(Page::Night),
        Setting::Idle => Some(Page::IdleDelay),
        Setting::Battery => Some(Page::BatteryLevel),
        Setting::Volume => Some(Page::AlarmVolume),
        Setting::Waveform => None,
        Setting::Network => Some(Page::Network),
        Setting::Server => Some(Page::Server),
        Setting::Player => Some(Page::PlayerName),
        Setting::Clock => Some(Page::DateTime),
        Setting::Language => Some(Page::Language),
        Setting::About => Some(Page::About),
    }
}

pub(super) fn change(ui: &AppWindow, with: impl FnOnce(&mut SettingsData)) {
    let mut data = ui.get_settings();
    with(&mut data);
    ui.set_settings(data);
    render::advance_clock(Duration::from_millis(50));
}

#[test]
fn each_row_opens_its_page_from_the_top_and_from_the_end() {
    for scene in [
        "settings",
        "settings-light",
        "settings-network",
        "settings-not-kept",
        "settings-repaired",
        "battery-settings",
        "battery-settings-light",
    ] {
        for scrolled in [false, true] {
            for row in GROUPS.concat() {
                let (ui, _model, _sink) = alarms_with_sink(scene);
                let Some(page) = page_of(row).filter(|_| !absent(&ui).contains(&row)) else {
                    continue;
                };
                if scrolled {
                    to_end(&ui);
                }
                let (x, y) = settings_row(&ui, row);
                tap(&ui, x, y);
                assert_eq!(ui.get_page(), page, "{scene} {row:?} {scrolled}");
            }
        }
    }
}

#[test]
fn the_waveform_row_and_its_switch_answer_once_scrolled() {
    for x in [ROW_X, SWITCH.0] {
        let (ui, _model, sink) = alarms_with_sink("settings");
        to_end(&ui);
        let y = settings_row(&ui, Setting::Waveform).1;
        tap(&ui, x, y);
        assert_eq!(
            *sink.sent.borrow(),
            [UiCommand::Setting(melosik_core::SettingChange::Waveform(
                false
            ))]
        );
        assert_eq!(ui.get_page(), Page::Settings);
    }
}

#[test]
fn the_rows_follow_the_scale_of_the_screen() {
    let small = 480.0 / 720.0;
    for (scrolled, row) in [(false, Setting::Server), (true, Setting::About)] {
        let y = settings::middle(row, OPTIONAL, scrolled);
        let ui = offscreen_window().unwrap();
        let mut scene = scene_named("settings");
        scene.settings_end = scrolled;
        show_scene(&ui, &scene, 480, 480).unwrap();
        render_capture(&ui, 480, 480).unwrap();
        tap(&ui, ROW_X * small, y * small);
        assert_eq!(Some(ui.get_page()), page_of(row));
    }
}

#[test]
fn a_drag_moves_the_list_and_opens_nothing() {
    for from in [Setting::Waveform, Setting::Server, Setting::Player] {
        let (ui, _model, sink) = alarms_with_sink("settings");
        let y = settings_row(&ui, from).1;
        let expected = (ui.get_settings_scroll() - 330.0).max(furthest(&ui));
        drag(&ui, y, y - 330.0);
        release(&ui, (ROW_X, y - 330.0));
        held_for(2000);
        assert_eq!(ui.get_page(), Page::Settings);
        assert!(sink.sent.borrow().is_empty());
        assert_scroll(&ui, expected);
    }
}

/// `rows` of two captures, `up` apart, without the scroll mark: its size follows the content.
fn same_rows(
    before: &[slint::Rgb8Pixel],
    after: &[slint::Rgb8Pixel],
    rows: std::ops::Range<usize>,
    up: usize,
) -> bool {
    rows.into_iter().all(|y| {
        let line = |shot: &[slint::Rgb8Pixel], y: usize| shot[y * 720..y * 720 + 700].to_vec();
        line(before, y) == line(after, y - up)
    })
}

#[test]
fn a_network_row_that_goes_leaves_no_gap_and_moves_only_the_rows_below() {
    let (ui, _model, _sink) = alarms_with_sink("settings-network");
    // The picture behind does not scroll with the rows.
    ui.set_has_backdrop(false);
    let top = settings_row(&ui, Setting::Network).1 - ROW_H / 2.0;
    let (top, row) = (top as usize, ROW_H as usize);
    let with = rest(&ui);
    change(&ui, |data| data.network = "".into());
    let without = rest(&ui);
    assert_scroll(&ui, 0.0);
    assert!(same_rows(&with, &without, 0..top, 0));
    assert!(!same_rows(&with, &without, top..top + row, 0));
    assert!(same_rows(&with, &without, top + row..720, row));
}

#[test]
fn a_list_that_shortens_at_its_end_stays_filled() {
    let (ui, _model, _sink) = alarms_with_sink("settings-network");
    to_end(&ui);
    let before = ui.get_settings_scroll();
    change(&ui, |data| data.network = "".into());
    let first = rest(&ui);
    assert_scroll(&ui, before + ROW_H);
    assert_scroll(&ui, furthest(&ui));
    assert!(first == rest(&ui), "in the frame without the row");
}

#[test]
fn a_banner_that_goes_leaves_the_list_at_its_end_even_under_another_page() {
    for under in [false, true] {
        let (ui, model, _sink) = alarms_with_sink("settings-not-kept");
        to_end(&ui);
        if under {
            let (x, y) = settings_row(&ui, Setting::Language);
            tap(&ui, x, y);
            ui.invoke_end_slide();
            rest(&ui);
        }
        let kept = melosik_core::SettingsView::default();
        refresh(&ui, &model, &melosik_core::UiUpdate::Settings(kept));
        rest(&ui);
        assert!(!ui.get_settings().banner);
        if under {
            ui.invoke_back();
            ui.invoke_end_slide();
            rest(&ui);
        }
        assert_eq!(ui.get_page(), Page::Settings);
        assert_scroll(&ui, furthest(&ui));
    }
}

#[test]
fn the_list_comes_back_where_it_was_and_starts_at_the_top_from_the_menu() {
    for row in [Setting::Player, Setting::Language] {
        let (ui, _model, _sink) = alarms_with_sink("settings");
        settings_row(&ui, Setting::Language);
        turn(&ui, 20.0);
        let (kept, shot) = (ui.get_settings_scroll(), rest(&ui));
        assert!(kept < 0.0 && kept > furthest(&ui), "{kept}");
        // Tapped where it shows, whole or not.
        let (x, y) = settings_row_as_is(&ui, row);
        tap(&ui, x, y);
        ui.invoke_end_slide();
        assert_eq!(Some(ui.get_page()), page_of(row));
        rest(&ui);
        ui.invoke_back();
        ui.invoke_end_slide();
        assert_scroll(&ui, kept);
        held_for(500);
        assert!(rest(&ui) == shot, "{row:?}");

        tap(&ui, BACK.0, BACK.1);
        ui.invoke_end_slide();
        rest(&ui);
        tap(&ui, MENU_ENTRY.0, MENU_ENTRY.1);
        ui.invoke_end_slide();
        rest(&ui);
        assert_eq!(ui.get_page(), Page::Settings);
        assert_scroll(&ui, 0.0);
    }
}

#[test]
fn a_list_at_its_end_with_an_optional_row_comes_back_there() {
    let (ui, _model, _sink) = alarms_with_sink("settings-network");
    to_end(&ui);
    let kept = ui.get_settings_scroll();
    let (x, y) = settings_row_as_is(&ui, Setting::Language);
    tap(&ui, x, y);
    ui.invoke_end_slide();
    assert_eq!(ui.get_page(), Page::Language);
    rest(&ui);
    ui.invoke_back();
    ui.invoke_end_slide();
    rest(&ui);
    assert_scroll(&ui, kept);
}

/// The lines the scroll mark covers, first and last.
fn mark(ui: &AppWindow) -> (f32, f32) {
    let shot = render_capture(ui, 720, 720).unwrap();
    let lit: Vec<u32> = (0..720)
        .filter(|&y| shot.pixel(712, y) != shot.pixel(718, y))
        .collect();
    let (first, last) = (lit[0], lit[lit.len() - 1]);
    assert_eq!(lit.len() as u32, last + 1 - first, "one mark");
    (first as f32, (last + 1) as f32)
}

fn assert_mark(ui: &AppWindow, top: f32, bottom: f32) {
    let found = mark(ui);
    let off = (found.0 - top).abs().max((found.1 - bottom).abs());
    assert!(off <= 1.5, "{found:?} {top} {bottom}");
}

#[test]
fn the_mark_goes_from_the_top_to_the_bottom_of_the_view() {
    for scene in [
        "settings",
        "settings-light",
        "settings-network",
        "settings-not-kept",
        "settings-repaired",
    ] {
        let (ui, _model, _sink) = alarms_with_sink(scene);
        ui.set_has_backdrop(false);
        let view = view_h(&ui);
        let h = view * view / placed(&ui, Setting::Night).1;
        assert_mark(&ui, VIEW_TOP, VIEW_TOP + h);
        to_end(&ui);
        assert_mark(&ui, VIEW_TOP + view - h, VIEW_TOP + view);
    }
}

/// A finger cannot pull the list past an end: its position is set there.
#[test]
fn the_mark_stays_in_the_view_when_the_list_is_set_past_an_end() {
    let (ui, _model, _sink) = alarms_with_sink("settings-not-kept");
    ui.set_has_backdrop(false);
    let end = furthest(&ui);
    for (at, past) in [(0.0, 150.0), (end, end - 150.0)] {
        ui.set_settings_scroll(at);
        let expected = mark(&ui);
        ui.set_settings_scroll(past);
        assert_eq!(mark(&ui), expected, "{past}");
        assert_scroll(&ui, past);
    }
}

#[test]
fn the_four_titles_show_in_both_languages() {
    for (scene, titles) in [
        (
            "settings-network",
            ["Screen", "Sound and alarm", "Network and server", "Device"],
        ),
        (
            "settings-network-fr",
            ["Écran", "Son et réveil", "Réseau et serveur", "Appareil"],
        ),
    ] {
        let (ui, _model, _sink) = alarms_with_sink(scene);
        ui.set_has_backdrop(false);
        let blank: [fn(&mut SettingsData) -> &mut slint::SharedString; 4] = [
            |data| &mut data.screen_group,
            |data| &mut data.sound_group,
            |data| &mut data.network_group,
            |data| &mut data.device_group,
        ];
        for ((title, field), group) in titles.into_iter().zip(blank).zip(GROUPS) {
            let gone = absent(&ui);
            let first = group.iter().find(|row| !gone.contains(row)).unwrap();
            let bottom = settings_row(&ui, *first).1 - ROW_H / 2.0;
            assert!(bottom - TITLE_H >= VIEW_TOP, "{title}");
            let (top, bottom) = ((bottom - TITLE_H) as usize, bottom as usize);
            let with = rest(&ui);
            let mut data = ui.get_settings();
            assert_eq!(field(&mut data).as_str(), title);
            change(&ui, |data| *field(data) = "".into());
            let without = rest(&ui);
            let changed: Vec<usize> = (0..720)
                .filter(|&y| !same_rows(&with, &without, y..y + 1, 0))
                .collect();
            assert!(!changed.is_empty(), "{title}");
            assert!(changed.iter().all(|y| (top..bottom).contains(y)), "{title}");
        }
    }
}

/// The text between the brace that opens after `from` and the one that closes it.
fn block(source: &str, from: usize) -> &str {
    let start = from + source[from..].find('{').unwrap() + 1;
    let mut depth = 1;
    for (at, c) in source[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &source[start..start + at];
        }
    }
    panic!("no closing brace");
}

/// A row placed outside the titles, or missing from the table of this file, fails here.
#[test]
fn every_row_of_the_page_is_under_a_title() {
    let source = include_str!("../../ui/settings.slint");
    let page = block(
        source,
        source.find("export component SettingsPage").unwrap(),
    );
    let rows = |text: &str| text.matches("Row {").count();
    let grouped: Vec<usize> = page
        .match_indices("SettingsGroup {")
        .map(|(at, _)| rows(block(page, at)))
        .collect();
    assert_eq!(grouped, GROUPS.map(<[Setting]>::len));
    assert_eq!(rows(page), grouped.iter().sum::<usize>());
}

/// The rows of today never fit in a view: the mark is asked on its own.
mod alone {
    slint::slint! {
        #[edition = "1.19"]
        import { ScrollMark } from "../../ui/components.slint";
        export component Marked inherits Window {
            in property <length> content;
            width: 720px;
            height: 720px;
            background: black;
            ScrollMark {
                y: 100px;
                height: 400px;
                content: root.content;
            }
        }
    }
}

#[test]
fn a_list_that_fits_has_no_mark() {
    offscreen_window().unwrap();
    for (content, lit) in [(300.0, 0), (400.0, 0), (800.0, 200)] {
        let marked = alone::Marked::new().unwrap();
        marked.set_content(content);
        marked.window().set_size(slint::PhysicalSize::new(720, 720));
        let shot = marked.window().take_snapshot().unwrap();
        let found = (0..720)
            .filter(|y| shot.as_slice()[y * 720 + 712].r > 0)
            .count();
        assert_eq!(found, lit, "{content}");
    }
}
