//! Fingers on the network page, on what opens it, and what it asks the service.

use melosik_core::{
    AmbientView, CurrentWifi, Join, JoinState, Level, NetworkCommand, NetworkView, Password,
    RingSound, Ringing, Security, SettingsView, Ssid, UiUpdate, Watch, Wifi, WifiNetwork, Wired,
};

use super::keyboard::{CLOSE, Shown, apply, text};
use super::slide::{rest, slide_time};
use super::*;
use crate::keyboard::keys::Key;

const HOME: &str = "Livebox-4F2A";
const OTHER: &str = "Freebox-Salon";
const TYPED: &str = "Soleil-2026";
/// The buttons of a page without a list, and the banner of the Clock, at scale 1.
const MAIN: (f32, f32) = (360.0, 556.0);
const LAST: (f32, f32) = (360.0, 660.0);
const BANNER: (f32, f32) = (360.0, 355.0);
/// The rows of the list without a cable: the current network, `OTHER`, an open one.
const CURRENT_ROW: u8 = 0;
const OTHER_ROW: u8 = 1;
const OPEN_ROW: u8 = 2;

fn list_row(index: u8) -> (f32, f32) {
    (300.0, 150.0 + 103.0 * f32::from(index))
}

fn touch(ui: &AppWindow, (x, y): (f32, f32)) {
    tap(ui, x, y);
    render_capture(ui, 720, 720).unwrap();
}

fn asked(sink: &Sink) -> Vec<NetworkCommand> {
    let network = |c| match c {
        UiCommand::Network(command) => Some(command),
        _ => None,
    };
    sink.sent.take().into_iter().filter_map(network).collect()
}

fn at() -> Duration {
    scene_named("network-list").at
}

fn page(name: &str) -> Shown {
    let shown = alarms_with_sink(name);
    assert_eq!(shown.0.get_page(), Page::Network, "{name}");
    asked(&shown.2);
    shown
}

fn stage(ui: &AppWindow) -> NetworkStage {
    ui.get_network().stage
}

fn ssid(name: &str) -> Ssid {
    Ssid::new(name).unwrap()
}

fn join(name: &str, typed: Option<&str>) -> NetworkCommand {
    NetworkCommand::Join {
        ssid: ssid(name),
        password: typed.map(|t| Password::new(t.to_owned()).unwrap()),
    }
}

fn network(name: &str) -> WifiNetwork {
    WifiNetwork {
        ssid: ssid(name),
        level: Level::Good,
        security: Security::Password,
        mixed: false,
        known: false,
    }
}

fn networks(names: &[&str]) -> NetworkView {
    NetworkView {
        wired: Some(Wired::NoCable),
        wifi: Some(Wifi {
            ready: true,
            networks: Some(names.iter().map(|n| network(n)).collect()),
            ..Default::default()
        }),
        host: None,
    }
}

fn post(shown: &Shown, view: NetworkView) {
    apply(&shown.0, &shown.1, &UiUpdate::Networks(view), at());
}

fn labels(ui: &AppWindow) -> Vec<String> {
    let rows = ui.get_network().rows;
    rows.iter().map(|r| r.label.to_string()).collect()
}

/// Types on the keyboard shown and taps its send key.
fn send(ui: &AppWindow, model: &RefCell<Model>, typed: &str) {
    let key = {
        let mut model = model.borrow_mut();
        let keyboard = model.keyboard_mut().unwrap();
        for c in typed.chars() {
            keyboard.press(Key::Char(c));
        }
        let keys = keyboard.keys(crate::text::Lang::En);
        keys.iter().position(|k| k.key == Key::Send).unwrap()
    };
    ui.invoke_keyboard_typed(i32::try_from(key).unwrap());
    render_capture(ui, 720, 720).unwrap();
}

#[test]
fn the_settings_row_opens_the_list_and_only_a_page_shown_watches() {
    let (ui, _model, sink) = alarms_with_sink("settings-network");
    asked(&sink);
    touch(&ui, settings_row(&ui, Setting::Network));
    assert_eq!(ui.get_page(), Page::Network);
    assert_eq!(asked(&sink), [NetworkCommand::Watch(Watch::Networks)]);
    touch(&ui, CLOSE);
    assert_eq!(ui.get_page(), Page::Settings);
    assert_eq!(asked(&sink), [NetworkCommand::Watch(Watch::State)]);
    ui.invoke_back();
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(asked(&sink), [NetworkCommand::Watch(Watch::Nothing)]);
}

#[test]
fn the_banner_of_the_clock_opens_the_list() {
    let (ui, _model, sink) = alarms_with_sink("clock-network-down-fr");
    asked(&sink);
    touch(&ui, BANNER);
    assert_eq!(ui.get_page(), Page::Network);
    assert_eq!(asked(&sink), [NetworkCommand::Watch(Watch::Networks)]);
    touch(&ui, CLOSE);
    assert_eq!(ui.get_page(), Page::Clock);
    assert_eq!(asked(&sink), [NetworkCommand::Watch(Watch::Nothing)]);
}

/// Opens or leaves a page and stops on a frame of the slide.
fn slide_part(ui: &AppWindow, go: impl Fn(&AppWindow)) {
    go(ui);
    render::advance_clock(slide_time(ui) / 5);
    render::render_after(ui, 720, 720, Duration::ZERO).unwrap();
    assert!(ui.get_sliding());
}

/// A view that arrives on a frame of the slide, `apply` would end it.
fn post_sliding((ui, model, _): &Shown, view: NetworkView) {
    slide_part(ui, |ui| {
        model
            .borrow_mut()
            .apply(&UiUpdate::Networks(view.clone()), at());
        present(ui, &model.borrow(), &scenes::all()[0].wall, at());
    });
}

#[test]
fn the_page_slides_in_without_its_rows_and_asks_once_still() {
    let shown = alarms_with_sink("settings-network");
    let (ui, _model, sink) = &shown;
    asked(sink);
    slide_part(ui, |ui| ui.invoke_open(Page::Network));
    assert_eq!(ui.get_network().title, "Network");
    assert_eq!(ui.get_network().head, "Looking for networks…");
    post_sliding(&shown, networks(&[OTHER, HOME]));
    assert_eq!(asked(sink), []);
    assert_eq!(labels(ui), [""; 0]);
    rest(ui);
    assert!(!ui.get_sliding());
    assert_eq!(asked(sink), [NetworkCommand::Watch(Watch::Networks)]);
    assert_eq!(stage(ui), NetworkStage::List);
    assert_eq!(labels(ui), [OTHER, HOME]);
}

#[test]
fn the_page_slides_out_as_it_was_and_the_search_ends_with_the_slide() {
    let shown = page("network-list-no-cable");
    let (ui, _model, sink) = &shown;
    let before = labels(ui);
    assert!(!before.is_empty());
    slide_part(ui, |ui| ui.invoke_back());
    post_sliding(&shown, networks(&[HOME]));
    assert_eq!(asked(sink), []);
    assert_eq!(labels(ui), before);
    rest(ui);
    assert!(!ui.get_sliding());
    let level = match ui.get_page() {
        Page::Settings => Watch::State,
        _ => Watch::Nothing,
    };
    assert_eq!(asked(sink), [NetworkCommand::Watch(level)]);
    assert_eq!(labels(ui), [""; 0]);
}

#[test]
fn an_alarm_or_sleep_during_a_slide_is_told_at_once() {
    let asleep = UiUpdate::Ambient(AmbientView::NightClock);
    for (update, level) in [(ring(true), Watch::State), (asleep, Watch::Nothing)] {
        let (ui, model, sink) = page("network-list-no-cable");
        slide_part(&ui, |ui| ui.invoke_open(Page::Settings));
        assert_eq!(asked(&sink), []);
        apply(&ui, &model, &update, at());
        assert_eq!(asked(&sink), [NetworkCommand::Watch(level)]);
    }
}

#[test]
fn a_player_without_wifi_looks_for_nothing_while_its_page_slides_in() {
    let shown = alarms_with_sink("settings-network");
    let ui = &shown.0;
    let cable = NetworkView {
        wired: Some(Wired::NoCable),
        ..NetworkView::default()
    };
    post(&shown, cable);
    slide_part(ui, |ui| ui.invoke_open(Page::Network));
    assert_eq!(ui.get_network().head, "");
    rest(ui);
    assert_ne!(ui.get_network().head, "");
}

#[test]
fn a_ringing_alarm_stops_the_search_and_not_what_a_join_tells() {
    let (ui, model, sink) = page("network-list-no-cable");
    apply(&ui, &model, &ring(true), at());
    assert_eq!(asked(&sink), [NetworkCommand::Watch(Watch::State)]);
    apply(&ui, &model, &ring(false), at());
    rest(&ui);
    assert_eq!(asked(&sink), [NetworkCommand::Watch(Watch::Networks)]);
}

#[test]
fn a_first_start_does_not_search_under_an_alarm() {
    let shown = alarms_with_sink("clock-day");
    let (ui, model, sink) = &shown;
    asked(sink);
    let settings = UiUpdate::Settings(SettingsView::default());
    apply(ui, model, &ring(true), at());
    apply(ui, model, &settings, at());
    let mut unknown = networks(&[]);
    if let Some(wifi) = &mut unknown.wifi {
        wifi.networks = None;
    }
    post(&shown, unknown);
    assert!(ui.get_network().first);
    assert_eq!(asked(sink), [NetworkCommand::Watch(Watch::State)]);
    apply(ui, model, &ring(false), at());
    assert_eq!(asked(sink), [NetworkCommand::Watch(Watch::Networks)]);
}

#[test]
fn the_banner_opens_nothing_without_a_network_in_the_config() {
    let (ui, _model, sink) = alarms_with_sink("clock-network-down");
    touch(&ui, BANNER);
    assert_eq!(ui.get_page(), Page::Clock);
    assert_eq!(asked(&sink), []);
}

#[test]
fn an_open_network_is_joined_at_once_and_a_protected_one_by_the_keyboard() {
    let shown = page("network-list-no-cable");
    let (ui, model, sink) = &shown;
    touch(ui, list_row(OPEN_ROW));
    assert_eq!(asked(sink), [join("Guest", None)]);
    assert_eq!(ui.get_network().head, "Connecting…");
    touch(ui, LAST);
    assert_eq!(asked(sink), [NetworkCommand::Cancel]);
    assert_eq!(stage(ui), NetworkStage::List);

    // The service has taken the cancel: it holds the next join no longer.
    post(&shown, networks(&[HOME, OTHER]));
    touch(ui, list_row(OTHER_ROW));
    assert!(ui.get_keyboard().open);
    assert_eq!(asked(sink), []);
    send(ui, model, TYPED);
    assert!(!ui.get_keyboard().open);
    assert_eq!(asked(sink), [join(OTHER, Some(TYPED))]);
    assert_eq!(ui.get_network().title, OTHER);
}

#[test]
fn correct_it_opens_the_keyboard_on_the_password_typed() {
    let shown = page("network-wrong-password");
    let (ui, model, sink) = &shown;
    touch(ui, MAIN);
    assert_eq!(asked(sink), [NetworkCommand::Cancel]);
    assert!(ui.get_keyboard().open);
    assert_eq!(text(model), TYPED);
    post(&shown, networks(&[HOME, OTHER]));
    send(ui, model, "!");
    assert_eq!(asked(sink), [join(OTHER, Some("Soleil-2026!"))]);
}

#[test]
fn back_goes_up_one_screen_at_a_time() {
    for (name, expected) in [
        ("network-connecting", NetworkStage::List),
        ("network-wrong-password", NetworkStage::List),
        ("network-not-found", NetworkStage::List),
        ("network-unsupported", NetworkStage::List),
        ("network-not-saved", NetworkStage::List),
        ("network-not-forgotten", NetworkStage::List),
        ("network-details", NetworkStage::List),
        ("network-password", NetworkStage::List),
    ] {
        let (ui, model, _sink) = page(name);
        touch(&ui, CLOSE);
        assert_eq!(ui.get_page(), Page::Network, "{name}");
        assert_eq!(stage(&ui), expected, "{name}");
        assert!(!ui.get_keyboard().open, "{name}");
        assert!(model.borrow().keyboard().is_none(), "{name}");
        touch(&ui, CLOSE);
        assert_ne!(ui.get_page(), Page::Network, "{name}");
    }
}

#[test]
fn forgetting_is_asked_then_sent() {
    let (ui, _model, sink) = page("network-list-no-cable");
    touch(&ui, list_row(CURRENT_ROW));
    assert_eq!(stage(&ui), NetworkStage::Detail);
    touch(&ui, LAST);
    assert_eq!(stage(&ui), NetworkStage::Asking);
    touch(&ui, LAST);
    assert_eq!(stage(&ui), NetworkStage::Detail, "cancelled");
    assert_eq!(asked(&sink), []);
    touch(&ui, LAST);
    touch(&ui, MAIN);
    assert_eq!(asked(&sink), [NetworkCommand::Forget(ssid(HOME))]);
    assert_eq!(stage(&ui), NetworkStage::List);
}

#[test]
fn a_list_that_changes_waits_for_the_finger_to_leave() {
    let shown = page("network-list-no-cable");
    let (ui, _model, sink) = &shown;
    post(&shown, networks(&["Attic", "Barn", "Cellar"]));
    let before = labels(ui);
    assert_eq!(before, ["Attic", "Barn", "Cellar"]);
    press(ui, list_row(1));
    render::advance_clock(Duration::from_millis(200));
    render_capture(ui, 720, 720).unwrap();
    post(&shown, networks(&["Yard", "Attic", "Barn", "Cellar"]));
    assert_eq!(labels(ui), before);
    release(ui, list_row(1));
    render_capture(ui, 720, 720).unwrap();
    assert!(ui.get_keyboard().open);
    assert_eq!(ui.get_keyboard().placeholder, "Password for Barn");
    touch(ui, CLOSE);
    assert_eq!(labels(ui), ["Yard", "Attic", "Barn", "Cellar"]);
    assert_eq!(asked(sink), []);
}

#[test]
fn a_service_that_goes_away_ends_the_join() {
    let shown = page("network-connecting");
    let mut gone = networks(&[]);
    if let Some(wifi) = &mut gone.wifi {
        wifi.ready = false;
        wifi.networks = None;
        wifi.join = Some(Join {
            ssid: ssid(OTHER),
            state: JoinState::Failed(melosik_core::JoinError::Unavailable),
        });
    }
    post(&shown, gone);
    assert_eq!(shown.0.get_network().head, "Wi-Fi unavailable");
    touch(&shown.0, LAST);
    assert_eq!(stage(&shown.0), NetworkStage::State);
    assert_eq!(shown.0.get_page(), Page::Network);
}

#[test]
fn falling_asleep_leaves_the_page_and_drops_the_password() {
    let shown = page("network-password");
    let (ui, model, sink) = &shown;
    model
        .borrow_mut()
        .keyboard_mut()
        .unwrap()
        .press(Key::Char('S'));
    let asleep = |asleep| {
        UiUpdate::Ambient(if asleep {
            AmbientView::NightClock
        } else {
            AmbientView::Awake
        })
    };
    apply(ui, model, &asleep(true), at());
    render_capture(ui, 720, 720).unwrap();
    assert_eq!(ui.get_page(), Page::Clock);
    assert!(model.borrow().keyboard().is_none());
    assert_eq!(asked(sink), [NetworkCommand::Watch(Watch::Nothing)]);
    apply(ui, model, &asleep(false), at());
    assert_eq!(asked(sink), []);
}

#[test]
fn a_refused_join_is_sent_again_and_a_cancelled_one_is_not() {
    let (ui, _model, sink) = page("network-list-no-cable");
    sink.full.set(true);
    touch(&ui, list_row(OPEN_ROW));
    assert_eq!(asked(&sink), []);
    sink.full.set(false);
    render::advance_clock(OFFER_RETRY);
    assert_eq!(asked(&sink), [join("Guest", None)]);
    render::advance_clock(OFFER_RETRY);
    assert_eq!(asked(&sink), []);

    let (ui, _model, sink) = page("network-list-no-cable");
    sink.full.set(true);
    touch(&ui, list_row(OPEN_ROW));
    assert_eq!(stage(&ui), NetworkStage::State);
    touch(&ui, LAST);
    assert_eq!(stage(&ui), NetworkStage::List);
    sink.full.set(false);
    render::advance_clock(OFFER_RETRY);
    assert_eq!(asked(&sink), []);
}

#[test]
fn a_network_that_leaves_the_list_keeps_its_password_being_typed() {
    let shown = page("network-list-no-cable");
    let (ui, model, sink) = &shown;
    touch(ui, list_row(OTHER_ROW));
    model
        .borrow_mut()
        .keyboard_mut()
        .unwrap()
        .press(Key::Char('S'));
    post(&shown, networks(&[HOME]));
    assert!(ui.get_keyboard().open);
    assert_eq!(
        ui.get_keyboard().placeholder,
        format!("Password for {OTHER}")
    );
    assert_eq!(text(model), "S");
    send(ui, model, "oleil-2026");
    assert_eq!(asked(sink), [join(OTHER, Some(TYPED))]);

    let mut gone = networks(&[HOME]);
    if let Some(wifi) = &mut gone.wifi {
        wifi.join = Some(Join {
            ssid: ssid(OTHER),
            state: JoinState::Failed(melosik_core::JoinError::NotFound),
        });
    }
    post(&shown, gone);
    assert_eq!(ui.get_network().title, OTHER);
    assert_eq!(ui.get_network().head, "Network not found");
}

fn ring(on: bool) -> UiUpdate {
    UiUpdate::AlarmRinging(on.then(|| Ringing {
        id: "1".to_owned(),
        sound: RingSound::Server,
    }))
}

#[test]
fn a_ringing_alarm_hides_the_password_and_keeps_it() {
    let (ui, model, _sink) = page("network-list-no-cable");
    touch(&ui, list_row(OTHER_ROW));
    for c in TYPED.chars() {
        model
            .borrow_mut()
            .keyboard_mut()
            .unwrap()
            .press(Key::Char(c));
    }
    ui.invoke_keyboard_reveal();
    assert_eq!(ui.get_keyboard_field().first, TYPED);
    apply(&ui, &model, &ring(true), at());
    apply(&ui, &model, &ring(false), at());
    render_capture(&ui, 720, 720).unwrap();
    assert!(ui.get_keyboard().open);
    let first = ui.get_keyboard_field().first;
    assert_eq!(first.chars().count(), TYPED.chars().count());
    assert!(!first.contains("oleil"), "still in clear");
    assert_eq!(text(&model), TYPED);
}

/// The Clock of a player never set up, once its settings and its networks are known.
fn new_player(ringing: bool) -> Shown {
    let shown = alarms_with_sink("clock-day");
    let (ui, model, sink) = &shown;
    if ringing {
        apply(ui, model, &ring(true), at());
    }
    apply(
        ui,
        model,
        &UiUpdate::Settings(SettingsView::default()),
        at(),
    );
    post(&shown, networks(&[OTHER]));
    render_capture(ui, 720, 720).unwrap();
    sink.sent.take();
    shown
}

#[test]
fn a_new_player_is_offered_the_networks_and_a_skip_is_remembered() {
    let shown = new_player(false);
    let (ui, _model, sink) = &shown;
    assert_eq!(ui.get_page(), Page::Network);
    assert_eq!(ui.get_network().title, "Choose your network");
    touch(ui, LAST);
    assert_eq!(ui.get_page(), Page::Clock);
    let sent = sink.sent.take();
    let chosen = UiCommand::Setting(SettingChange::NetworkChosen);
    assert_eq!(sent.iter().filter(|c| **c == chosen).count(), 1, "{sent:?}");
    post(&shown, networks(&[OTHER, HOME]));
    assert_eq!(ui.get_page(), Page::Clock);
}

#[test]
fn a_ringing_alarm_comes_before_the_first_start() {
    let shown = new_player(true);
    let (ui, model, _sink) = &shown;
    assert!(ui.get_ringing());
    assert_eq!(ui.get_page(), Page::Clock);
    apply(ui, model, &ring(false), at());
    render_capture(ui, 720, 720).unwrap();
    assert_eq!(ui.get_page(), Page::Network);
}

#[test]
fn a_known_network_or_a_cable_needs_no_first_start() {
    let mut joined = networks(&[OTHER]);
    if let Some(wifi) = &mut joined.wifi {
        wifi.current = Some(CurrentWifi {
            ssid: ssid(OTHER),
            level: None,
            address: None,
            mac: None,
        });
    }
    let cable = NetworkView {
        wired: Some(Wired::Connected {
            address: None,
            mac: None,
        }),
        ..networks(&[OTHER])
    };
    for view in [joined, cable, NetworkView::default()] {
        let shown = alarms_with_sink("clock-day");
        let settings = UiUpdate::Settings(SettingsView::default());
        apply(&shown.0, &shown.1, &settings, at());
        post(&shown, view);
        render_capture(&shown.0, 720, 720).unwrap();
        assert_eq!(shown.0.get_page(), Page::Clock);
    }
}
