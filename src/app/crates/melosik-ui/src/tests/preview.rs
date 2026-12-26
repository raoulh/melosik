//! The full screen preview of a night theme: how it is walked, left and kept.

use super::*;
use crate::render::advance_clock;
use melosik_core::{NightTheme, RingSound, Ringing, SettingsView, UiUpdate};
use slint::platform::WindowEvent;

const S: fn(u64) -> Duration = Duration::from_secs;

const CLOSE: (f32, f32) = (52.0, 44.0);
const USE: (f32, f32) = (360.0, 648.0);

fn rest(ui: &AppWindow) {
    render_capture(ui, 720, 720).unwrap();
    let slide = ui.global::<Theme>().get_slide_time().unsigned_abs();
    render::render_after(ui, 720, 720, Duration::from_millis(slide)).unwrap();
    render_capture(ui, 720, 720).unwrap();
}

/// The preview of the theme of `row`, opened by a tap in the list.
fn opened(row: u8) -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
    let (ui, model, sink) = alarms_with_sink("night-theme");
    let (x, y) = settings_row(row);
    tap(&ui, x, y);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::NightPreview);
    (ui, model, sink)
}

fn refresh(ui: &AppWindow, model: &RefCell<Model>, update: &UiUpdate) {
    model.borrow_mut().apply(update, Duration::ZERO);
    let wall = &scenes::all()[0].wall;
    present(ui, &model.borrow(), wall, Duration::ZERO);
    rest(ui);
}

fn themed(night_theme: NightTheme) -> UiUpdate {
    UiUpdate::Settings(SettingsView {
        night_theme,
        ..Default::default()
    })
}

fn shown(ui: &AppWindow) -> NightTint {
    ui.get_night_preview().theme
}

/// A finger set down at `from` and moved to `to`, still on the screen.
fn pull(ui: &AppWindow, y: f32, from: f32, to: f32) {
    press(ui, (from, y));
    for step in 1..=8_u8 {
        let x = from + (to - from) * f32::from(step) / 8.0;
        let position = slint::LogicalPosition::new(x, y);
        ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        advance_clock(Duration::from_millis(16));
    }
}

fn drag(ui: &AppWindow, from: f32, to: f32) {
    pull(ui, 300.0, from, to);
    release(ui, (to, 300.0));
    rest(ui);
}

/// The screen once a press and its fade would be over.
fn settled(ui: &AppWindow) -> Vec<slint::Rgb8Pixel> {
    render::render_after(ui, 720, 720, Duration::from_millis(500)).unwrap();
    render::render_after(ui, 720, 720, Duration::from_millis(500))
        .unwrap()
        .pixels
}

#[test]
fn a_swipe_or_a_notch_leaves_no_key_lit() {
    let white = settled(&opened(1).0);
    let (ui, _model, _sink) = opened(0);
    let amber = settled(&ui);
    // Starting on the key, which lets go as soon as the finger is seen to swipe.
    pull(&ui, USE.1, 500.0, 200.0);
    assert!(settled(&ui) == amber);
    release(&ui, (200.0, USE.1));
    rest(&ui);
    assert!(settled(&ui) == white);

    let (ui, model, _sink) = opened(0);
    refresh(&ui, &model, &UiUpdate::Knob(1));
    assert!(settled(&ui) == white);
}

#[test]
fn a_tap_on_a_theme_opens_its_preview_and_keeps_nothing() {
    for (row, tint) in [
        (0, NightTint::Amber),
        (1, NightTint::White),
        (2, NightTint::Red),
    ] {
        let (ui, _model, sink) = opened(row);
        assert_eq!(shown(&ui), tint);
        assert!(
            sink.sent
                .borrow()
                .iter()
                .all(|c| !matches!(c, UiCommand::Setting(SettingChange::NightTheme(_))))
        );
        assert_eq!(knob_uses(&sink), [true]);
    }
}

#[test]
fn the_knob_walks_the_themes_and_stops_at_both_ends() {
    let (ui, model, sink) = opened(0);
    for (steps, tint) in [
        (-1, NightTint::Amber),
        (1, NightTint::White),
        (1, NightTint::Red),
        (1, NightTint::Red),
        (-1, NightTint::White),
        (-5, NightTint::Amber),
        (7, NightTint::Red),
    ] {
        refresh(&ui, &model, &UiUpdate::Knob(steps));
        assert_eq!(shown(&ui), tint, "{steps}");
    }
    assert!(asked(&sink).is_empty(), "the volume is left alone");
    assert_eq!(knob_uses(&sink), [true]);
}

#[test]
fn a_swipe_goes_to_the_next_or_the_previous_theme() {
    let (ui, _model, sink) = opened(0);
    for (from, to, tint) in [
        (200.0, 520.0, NightTint::Amber),
        (520.0, 200.0, NightTint::White),
        (520.0, 200.0, NightTint::Red),
        (520.0, 200.0, NightTint::Red),
        (200.0, 520.0, NightTint::White),
    ] {
        drag(&ui, from, to);
        assert_eq!(ui.get_page(), Page::NightPreview, "{from} to {to}");
        assert_eq!(shown(&ui), tint, "{from} to {to}");
    }
    assert!(asked(&sink).is_empty());
}

#[test]
fn use_this_theme_keeps_the_one_shown_and_returns_to_the_list() {
    let (ui, model, sink) = opened(0);
    refresh(&ui, &model, &UiUpdate::Knob(2));
    tap(&ui, USE.0, USE.1);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::NightTheme);
    let kept: Vec<NightTheme> = sink
        .sent
        .borrow()
        .iter()
        .filter_map(|c| match c {
            UiCommand::Setting(SettingChange::NightTheme(theme)) => Some(*theme),
            _ => None,
        })
        .collect();
    assert_eq!(kept, [NightTheme::Red]);
    assert_eq!(knob_uses(&sink), [true, false]);
    assert!(model.borrow().preview_view().is_none());
    refresh(&ui, &model, &themed(NightTheme::Red));
    assert_eq!(ui.get_night_theme().selected, NightTint::Red);
}

#[test]
fn a_theme_changed_elsewhere_leaves_the_preview_alone() {
    let (ui, model, sink) = opened(0);
    refresh(&ui, &model, &themed(NightTheme::White));
    assert_eq!(shown(&ui), NightTint::Amber);
    tap(&ui, USE.0, USE.1);
    assert!(
        sink.sent
            .borrow()
            .contains(&UiCommand::Setting(SettingChange::NightTheme(
                NightTheme::Amber
            )))
    );
}

#[test]
fn the_slide_to_a_preview_ends_when_the_night_comes() {
    let (ui, model, _sink) = alarms_with_sink("night-theme");
    let (x, y) = settings_row(2);
    tap(&ui, x, y);
    let slide = ui.global::<Theme>().get_slide_time().unsigned_abs();
    advance_clock(Duration::from_millis(slide) / 5);
    assert!(ui.get_sliding());
    ui.set_asleep(true);
    ui.set_at_rest(true);
    advance_clock(Duration::ZERO);
    assert!(!ui.get_sliding());
    ui.set_asleep(false);
    doze(&ui, &model, AmbientView::Awake);
    assert_eq!(ui.get_page(), Page::NightPreview);
    assert_eq!(shown(&ui), NightTint::Red);
}

#[test]
fn the_close_key_keeps_the_old_theme() {
    let (ui, model, sink) = opened(1);
    tap(&ui, CLOSE.0, CLOSE.1);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::NightTheme);
    assert_eq!(knob_uses(&sink), [true, false]);
    assert!(model.borrow().preview_view().is_none());
    assert!(
        sink.sent
            .borrow()
            .iter()
            .all(|c| !matches!(c, UiCommand::Setting(SettingChange::NightTheme(_))))
    );
}

/// Lets `seconds` pass and returns how often the preview reported itself in use.
fn reports(sink: &Sink, seconds: u32) -> usize {
    let before = sink.touches.get();
    for _ in 0..seconds {
        advance_clock(S(1));
        advance_clock(Duration::from_millis(1));
    }
    sink.touches.get() - before
}

fn goes_quiet(sink: &Sink) {
    reports(sink, 300);
    assert_eq!(reports(sink, 10), 0);
}

#[test]
fn a_preview_left_alone_stays_awake_for_five_minutes() {
    let (ui, _model, sink) = opened(0);
    assert!(reports(&sink, 290) >= 285);
    assert!(reports(&sink, 20) <= 10);
    assert_eq!(reports(&sink, 60), 0);
    assert_eq!(ui.get_page(), Page::NightPreview, "by day nothing changes");
}

#[test]
fn a_touch_or_a_notch_gives_a_preview_five_more_minutes() {
    let (ui, model, sink) = opened(0);
    goes_quiet(&sink);
    tap(&ui, 360.0, 300.0);
    rest(&ui);
    assert!(reports(&sink, 290) >= 285, "after a touch");
    goes_quiet(&sink);
    // Already at the first theme: a notch that changes nothing is still a use.
    refresh(&ui, &model, &UiUpdate::Knob(-1));
    assert_eq!(shown(&ui), NightTint::Amber);
    assert!(reports(&sink, 290) >= 285, "after a notch");
}

#[test]
fn the_night_clock_leaves_the_preview_to_come_back_to() {
    let (ui, model, sink) = opened(1);
    goes_quiet(&sink);
    doze(&ui, &model, AmbientView::NightClock);
    assert_eq!(ui.get_page(), Page::NightPreview);
    assert_eq!(knob_uses(&sink), [true, false]);
    assert_eq!(reports(&sink, 10), 0);
    let before = sink.touches.get();
    tap(&ui, USE.0, USE.1);
    assert_eq!(sink.touches.get(), before + 1, "the wake and nothing else");

    doze(&ui, &model, AmbientView::Awake);
    assert_eq!(knob_uses(&sink), [true, false, true]);
    assert_eq!(shown(&ui), NightTint::White);
    assert!(reports(&sink, 290) >= 285);
    assert!(
        sink.sent
            .borrow()
            .iter()
            .all(|c| !matches!(c, UiCommand::Setting(SettingChange::NightTheme(_))))
    );
}

/// In standby the day Clock covers nothing: the preview would stay on the screen.
#[test]
fn the_end_of_the_night_in_standby_leaves_the_preview_for_the_clock() {
    let (ui, model, sink) = opened(1);
    doze(&ui, &model, AmbientView::NightClock);
    assert_eq!(ui.get_page(), Page::NightPreview);
    doze(&ui, &model, AmbientView::DayClock);
    advance_clock(Duration::ZERO);
    assert_eq!(ui.get_page(), Page::Clock);
    assert_eq!(knob_uses(&sink).last(), Some(&false), "the volume again");
    let chosen = |c: &UiCommand| matches!(c, UiCommand::Setting(SettingChange::NightTheme(_)));
    assert!(!sink.sent.borrow().iter().any(chosen));
}

#[test]
fn a_ringing_alarm_covers_the_preview_and_takes_the_knob_back() {
    let (ui, model, sink) = opened(0);
    let ringing = Ringing {
        id: "1".into(),
        sound: RingSound::Server,
    };
    refresh(&ui, &model, &UiUpdate::AlarmRinging(Some(ringing)));
    assert!(ui.get_ringing());
    assert_eq!(knob_uses(&sink), [true, false]);
    // Where "Use this theme" is, under the alarm.
    tap(&ui, USE.0, USE.1);
    assert!(
        sink.sent
            .borrow()
            .iter()
            .all(|c| !matches!(c, UiCommand::Setting(SettingChange::NightTheme(_))))
    );
    refresh(&ui, &model, &UiUpdate::AlarmRinging(None));
    assert_eq!(ui.get_page(), Page::NightPreview);
    assert_eq!(knob_uses(&sink), [true, false, true]);
}
