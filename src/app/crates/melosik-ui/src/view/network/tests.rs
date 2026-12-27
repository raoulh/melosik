//! The network page of the model.

use melosik_core::{ForgetFailed, SettingsView, UiUpdate};
use slint::Model as _;

use super::*;
use crate::keyboard::keys::Key;

const NOW: Duration = Duration::from_secs(50);
const TYPED: &str = "Soleil-2026";

fn ssid(name: &str) -> Ssid {
    Ssid::new(name).unwrap()
}

fn password(text: &str) -> Password {
    Password::new(text.into()).unwrap()
}

fn network(name: &str, security: Security) -> WifiNetwork {
    WifiNetwork {
        ssid: ssid(name),
        level: Level::Fair,
        security,
        mixed: false,
        known: false,
    }
}

fn current(name: &str) -> Option<CurrentWifi> {
    Some(CurrentWifi {
        ssid: ssid(name),
        level: Some(Level::Good),
        address: Some([192, 168, 1, 40].into()),
        mac: None,
    })
}

fn wifi(networks: Vec<WifiNetwork>) -> NetworkView {
    NetworkView {
        wired: None,
        wifi: Some(Wifi {
            ready: true,
            networks: Some(networks),
            ..Default::default()
        }),
        host: None,
    }
}

/// On "Home", with a protected, an open and an unsupported network around.
fn home() -> NetworkView {
    let mut view = wifi(vec![
        network("Attic", Security::Password),
        network("Home", Security::Password),
        network("Cafe", Security::Open),
        network("Office", Security::Unsupported),
    ]);
    view.wifi.as_mut().unwrap().current = current("Home");
    view
}

/// `view` with a join of `name` as the service tells it.
fn joining(mut view: NetworkView, name: &str, state: JoinState) -> NetworkView {
    let ssid = ssid(name);
    view.wifi.as_mut().unwrap().join = Some(Join { ssid, state });
    view
}

fn with_wifi(mut view: NetworkView, change: impl Fn(&mut Wifi)) -> NetworkView {
    change(view.wifi.as_mut().unwrap());
    view
}

fn plugged(mut view: NetworkView) -> NetworkView {
    let address = Some([10, 0, 0, 7].into());
    view.wired = Some(Wired::Connected { address, mac: None });
    view
}

fn post(m: &mut Model, view: &NetworkView) {
    m.apply(&UiUpdate::Networks(view.clone()), NOW);
}

fn told(m: &mut Model, network_chosen: bool) {
    let settings = SettingsView {
        network_chosen,
        ..Default::default()
    };
    m.apply(&UiUpdate::Settings(settings), NOW);
}

/// The page opened on `view` from the settings.
fn opened(view: &NetworkView) -> Model {
    let mut m = Model::new(Lang::En, "lms");
    told(&mut m, true);
    post(&mut m, view);
    m.network_open(NOW);
    m
}

fn shown(m: &Model) -> NetworkData {
    m.network_view(NOW)
}

/// The labels of the page, those of a state or a question.
fn said(m: &Model) -> [String; 4] {
    let data = shown(m);
    [data.head, data.text, data.main, data.other].map(|text| text.to_string())
}

fn labels(m: &Model) -> Vec<String> {
    let rows = shown(m).rows;
    rows.iter().map(|row| row.label.to_string()).collect()
}

/// Everything the service can take now.
fn taken(m: &mut Model, at: Duration) -> Vec<UiCommand> {
    let mut taken = Vec::new();
    while let Some(command) = m.network_next(at).cloned() {
        taken.push(command);
        m.network_sent();
    }
    taken
}

fn join(name: &str, text: Option<&str>) -> UiCommand {
    UiCommand::Network(NetworkCommand::Join {
        ssid: ssid(name),
        password: text.map(password),
    })
}

const CANCEL: UiCommand = UiCommand::Network(NetworkCommand::Cancel);
const CHOSEN: UiCommand = UiCommand::Setting(SettingChange::NetworkChosen);

fn typed(m: &mut Model, text: &str) {
    for c in text.chars() {
        m.keyboard_mut().unwrap().press(Key::Char(c));
    }
}

fn press_send(m: &mut Model) {
    let keys = m.keyboard().unwrap().keys(Lang::En);
    let send = keys.iter().position(|k| k.key == Key::Send).unwrap();
    m.keyboard_press(send, NOW);
}

/// Connecting to "Attic" with a typed password, which the service took.
fn attic() -> Model {
    let mut m = opened(&home());
    m.network_pick(1, NOW);
    typed(&mut m, TYPED);
    press_send(&mut m);
    assert_eq!(taken(&mut m, NOW), [join("Attic", Some(TYPED))]);
    post(&mut m, &joining(home(), "Attic", JoinState::Connecting));
    m
}

#[test]
fn the_current_network_comes_first_with_its_mark() {
    let m = opened(&home());
    let data = shown(&m);
    assert_eq!(data.stage, NetworkStage::List);
    assert_eq!(data.title, "Network");
    assert!(!data.bare);
    assert_eq!(labels(&m), ["Home", "Attic", "Cafe", "Office"]);
    let subs: Vec<_> = data.rows.iter().map(|r| r.sub.to_string()).collect();
    assert_eq!(subs, ["Connected", "", "Open network", "Not supported"]);
    let checked: Vec<_> = data.rows.iter().map(|r| r.checked).collect();
    assert_eq!(checked, [true, false, false, false]);
    let locked: Vec<_> = data.rows.iter().map(|r| r.locked).collect();
    assert_eq!(locked, [true, true, false, true]);
    let icons: Vec<_> = data.rows.iter().map(|r| r.icon).collect();
    assert_eq!(icons[0], NetworkIcon::WifiGood);
    assert_eq!(icons[1], NetworkIcon::WifiFair);
}

#[test]
fn the_wired_row_is_there_only_while_a_cable_is_plugged() {
    let mut m = opened(&plugged(home()));
    let row = shown(&m).rows.row_data(0).unwrap();
    assert_eq!(row.label, "Wired network");
    assert_eq!(row.sub, "Connected · 10.0.0.7");
    assert!(row.checked && row.fixed);
    m.network_pick(0, NOW);
    assert_eq!(shown(&m).stage, NetworkStage::List);

    let mut view = home();
    view.wired = Some(Wired::Connected {
        address: None,
        mac: None,
    });
    post(&mut m, &view);
    assert_eq!(shown(&m).rows.row_data(0).unwrap().sub, "Connected");
    for wired in [Wired::NoCable, Wired::Absent] {
        view.wired = Some(wired);
        post(&mut m, &view);
        assert_eq!(labels(&m)[0], "Home");
    }
}

#[test]
fn a_name_with_several_protections_says_so() {
    let mut view = home();
    for network in view.wifi.as_mut().unwrap().networks.as_mut().unwrap() {
        network.mixed = true;
    }
    let mut m = opened(&view);
    let subs: Vec<_> = shown(&m).rows.iter().map(|r| r.sub.to_string()).collect();
    assert_eq!(
        subs,
        [
            "Connected · several protections",
            "Several protections",
            "Open · several protections",
            "Not supported"
        ]
    );
    m.network_pick(0, NOW);
    assert_eq!(
        shown(&m).text,
        "IP address: 192.168.1.40\nSeveral protections"
    );
}

#[test]
fn the_list_says_why_it_has_no_network() {
    let none = NetworkView::default();
    let cases = [
        (
            NetworkView {
                wired: Some(Wired::NoCable),
                ..none.clone()
            },
            ["No cable plugged in", "Plug in a network cable.", "", ""],
        ),
        (
            with_wifi(wifi(vec![]), |w| w.ready = false),
            [
                "Wi-Fi unavailable",
                "The Wi-Fi service does not answer. Try again in a moment.",
                "",
                "",
            ],
        ),
        (
            with_wifi(wifi(vec![]), |w| w.networks = None),
            ["Looking for networks…", "", "", ""],
        ),
        (
            wifi(vec![]),
            [
                "No network in range",
                "Check that the router is on and close enough.",
                "Search again",
                "",
            ],
        ),
    ];
    for (view, texts) in cases {
        let m = opened(&view);
        assert_eq!(shown(&m).stage, NetworkStage::State);
        assert_ne!(shown(&m).icon, NetworkIcon::None);
        assert_eq!(said(&m), texts);
    }
    let mut m = Model::new(Lang::En, "lms");
    m.network_open(NOW);
    assert_eq!(shown(&m).head, "Wi-Fi unavailable");
}

#[test]
fn the_cable_stays_above_a_wifi_without_networks() {
    let m = opened(&plugged(wifi(vec![])));
    let data = shown(&m);
    assert_eq!(data.stage, NetworkStage::State);
    assert_eq!(labels(&m), ["Wired network"]);
    assert_eq!(data.icon, NetworkIcon::None);
    assert_eq!(data.main, "Search again");

    let mut cable = NetworkView::default();
    cable.wired = plugged(cable.clone()).wired;
    assert_eq!(shown(&opened(&cable)).stage, NetworkStage::List);
}

#[test]
fn a_search_asked_by_hand_shows_to_its_end() {
    let mut m = opened(&wifi(vec![]));
    let search = |on| with_wifi(wifi(vec![]), move |w| w.searching = on);
    // One the service makes by itself does not.
    post(&mut m, &search(true));
    assert_eq!(shown(&m).head, "No network in range");
    post(&mut m, &search(false));

    m.network_main(NOW);
    assert_eq!(
        taken(&mut m, NOW),
        [UiCommand::Network(NetworkCommand::Search)]
    );
    assert_eq!(shown(&m).head, "Looking for networks…");
    post(&mut m, &search(false));
    assert_eq!(shown(&m).head, "Looking for networks…");
    post(&mut m, &search(true));
    assert_eq!(shown(&m).head, "Looking for networks…");
    post(&mut m, &search(false));
    assert_eq!(shown(&m).head, "No network in range");

    // Asked while one runs: that one answers.
    post(&mut m, &search(true));
    m.network_main(NOW);
    assert_eq!(shown(&m).head, "Looking for networks…");
    post(&mut m, &search(false));
    assert_eq!(shown(&m).head, "No network in range");
}

#[test]
fn a_search_that_still_waits_is_not_asked_twice() {
    let mut m = opened(&wifi(vec![]));
    m.network_main(NOW);
    m.network_leave();
    m.network_open(NOW);
    m.network_main(NOW);
    assert_eq!(
        taken(&mut m, NOW),
        [UiCommand::Network(NetworkCommand::Search)]
    );
    // Once it has left, the next one leaves too.
    m.network_leave();
    m.network_open(NOW);
    m.network_main(NOW);
    assert_eq!(
        taken(&mut m, NOW),
        [UiCommand::Network(NetworkCommand::Search)]
    );
}

#[test]
fn only_a_network_that_cannot_be_joined_is_dimmed() {
    let m = opened(&plugged(home()));
    let dimmed: Vec<bool> = shown(&m).rows.iter().map(|row| row.dimmed).collect();
    assert_eq!(dimmed, [false, false, false, false, true]);
}

#[test]
fn the_list_does_not_change_under_a_finger() {
    let mut m = opened(&home());
    m.network_held(true, NOW);
    let fresh = with_wifi(home(), |w| {
        w.networks
            .as_mut()
            .unwrap()
            .insert(0, network("New", Security::Open));
    });
    post(&mut m, &fresh);
    assert_eq!(labels(&m), ["Home", "Attic", "Cafe", "Office"]);
    m.network_pick(2, NOW);
    assert_eq!(taken(&mut m, NOW), [join("Cafe", None)]);

    m.network_back(NOW);
    assert_eq!(labels(&m), ["Home", "New", "Attic", "Cafe", "Office"]);
    m.network_held(true, NOW);
    post(&mut m, &home());
    assert_eq!(labels(&m).len(), 5);
    m.network_held(false, NOW);
    assert_eq!(labels(&m).len(), 4);
}

#[test]
fn an_open_network_is_joined_at_once() {
    let mut m = opened(&home());
    m.network_pick(2, NOW);
    assert_eq!(taken(&mut m, NOW), [join("Cafe", None)]);
    assert_eq!(said(&m), ["Connecting…", "", "", "Cancel"]);
    assert_eq!(shown(&m).title, "Cafe");
    assert_eq!(shown(&m).icon, NetworkIcon::Spinner);

    let mut joined = joining(home(), "Cafe", JoinState::Joined { saved: true });
    joined.wifi.as_mut().unwrap().current = current("Cafe");
    post(&mut m, &joined);
    let data = shown(&m);
    assert_eq!(data.stage, NetworkStage::List);
    assert_eq!(data.toast, "Connected to Cafe");
    assert_eq!(m.network_hide_at(NOW), Some(NOW + JOINED));
    assert_eq!(m.network_view(NOW + JOINED).toast, "");
    assert_eq!(m.network_hide_at(NOW + JOINED), None);
    // Its end is dismissed, or the next join could end the same without a word.
    assert_eq!(taken(&mut m, NOW), [CANCEL]);
}

#[test]
fn a_known_network_is_joined_without_its_password() {
    let view = with_wifi(home(), |w| w.networks.as_mut().unwrap()[0].known = true);
    let mut m = opened(&view);
    m.network_pick(1, NOW);
    assert!(m.keyboard().is_none());
    assert_eq!(taken(&mut m, NOW), [join("Attic", None)]);

    let why = JoinError::WrongPassword;
    post(&mut m, &joining(view, "Attic", JoinState::Failed(why)));
    assert_eq!(shown(&m).text, "Attic did not accept the saved password.");
    m.network_main(NOW);
    assert_eq!(m.keyboard().unwrap().field().text(), "");
}

#[test]
fn a_protected_network_asks_its_password_first() {
    let mut m = opened(&home());
    m.network_pick(1, NOW);
    assert_eq!(m.keyboard().unwrap().kind(), FieldKind::Password);
    assert_eq!(m.network.typing_for(), Some(&ssid("Attic")));
    typed(&mut m, "Soleil-");
    press_send(&mut m);
    assert!(m.keyboard().is_some(), "seven bytes are too few");
    assert!(!m.network_due());
    typed(&mut m, "2");
    press_send(&mut m);
    assert!(m.keyboard().is_none());
    assert_eq!(taken(&mut m, NOW), [join("Attic", Some("Soleil-2"))]);
}

#[test]
fn closing_the_keyboard_drops_what_was_typed() {
    let mut m = opened(&home());
    m.network_pick(1, NOW);
    typed(&mut m, TYPED);
    assert!(!m.network_back(NOW));
    assert_eq!(shown(&m).stage, NetworkStage::List);
    assert!(!m.network_due());
    m.network_pick(1, NOW);
    assert_eq!(m.keyboard().unwrap().field().text(), "");
    typed(&mut m, TYPED);
    m.network_leave();
    assert!(m.keyboard().is_none());
    m.network_open(NOW);
    assert_eq!(shown(&m).stage, NetworkStage::List);
}

#[test]
fn a_wrong_password_is_corrected_on_what_was_typed() {
    let mut m = attic();
    let why = JoinError::WrongPassword;
    post(&mut m, &joining(home(), "Attic", JoinState::Failed(why)));
    assert_eq!(
        said(&m),
        [
            "Wrong password",
            "Attic did not accept it. What you typed is kept.",
            "Correct it",
            "Cancel"
        ]
    );
    assert_eq!(shown(&m).icon, NetworkIcon::Lock);
    m.network_main(NOW);
    assert_eq!(m.keyboard().unwrap().field().text(), TYPED);
    typed(&mut m, "!");
    press_send(&mut m);

    // The new join waits for the end of the last one to be dismissed.
    assert_eq!(taken(&mut m, NOW), [CANCEL]);
    assert_eq!(shown(&m).head, "Connecting…");
    post(&mut m, &joining(home(), "Attic", JoinState::Failed(why)));
    assert_eq!(shown(&m).head, "Connecting…");
    post(&mut m, &home());
    assert_eq!(taken(&mut m, NOW), [join("Attic", Some("Soleil-2026!"))]);
}

#[test]
fn a_join_does_not_wait_for_ever_for_the_last_to_be_dismissed() {
    let mut m = attic();
    let why = JoinError::NoAnswer;
    post(&mut m, &joining(home(), "Attic", JoinState::Failed(why)));
    m.network_main(NOW);
    assert_eq!(taken(&mut m, NOW), [CANCEL]);
    assert!(m.network_due());
    assert_eq!(taken(&mut m, NOW + DISMISSED), [join("Attic", Some(TYPED))]);
}

#[test]
fn every_other_failure_can_be_tried_again_or_left() {
    let cases = [
        (
            JoinError::NotFound,
            ["Network not found", "Attic is no longer in range."],
        ),
        (
            JoinError::NoAnswer,
            ["No answer", "Attic is there but did not answer in time."],
        ),
        (
            JoinError::Unavailable,
            [
                "Wi-Fi unavailable",
                "The Wi-Fi service does not answer. Try again in a moment.",
            ],
        ),
        (
            JoinError::Refused,
            [
                "Cannot join this network",
                "The Wi-Fi service did not accept this network or its password.",
            ],
        ),
    ];
    for (why, [head, text]) in cases {
        let mut m = attic();
        post(&mut m, &joining(home(), "Attic", JoinState::Failed(why)));
        assert_eq!(said(&m), [head, text, "Retry", "Cancel"]);
        let mut left = m.clone();
        left.network_other(NOW);
        assert_eq!(shown(&left).stage, NetworkStage::List);

        m.network_main(NOW);
        post(&mut m, &home());
        assert_eq!(
            taken(&mut m, NOW),
            [CANCEL, join("Attic", Some(TYPED))],
            "{why:?}"
        );
    }
}

#[test]
fn a_service_that_goes_away_ends_the_join() {
    let mut m = attic();
    post(
        &mut m,
        &with_wifi(home(), |w| {
            w.ready = false;
            w.current = None;
            w.networks = None;
        }),
    );
    assert_eq!(said(&m)[0], "Wi-Fi unavailable");
    m.network_back(NOW);
    assert_eq!(said(&m)[0], "Wi-Fi unavailable");
    post(&mut m, &home());
    assert_eq!(labels(&m).len(), 4);
}

#[test]
fn a_join_is_cancelled_wherever_it_is() {
    let mut m = attic();
    m.network_other(NOW);
    assert_eq!(shown(&m).stage, NetworkStage::List);
    // Told before the service took the cancel.
    post(&mut m, &joining(home(), "Attic", JoinState::Connecting));
    assert_eq!(shown(&m).stage, NetworkStage::List);
    assert_eq!(taken(&mut m, NOW), [CANCEL]);

    let mut m = opened(&home());
    m.network_pick(2, NOW);
    assert!(!m.network_back(NOW));
    assert!(!m.network_due(), "the service never heard of it");
}

#[test]
fn the_end_of_another_join_is_not_taken_for_this_one() {
    let mut m = attic();
    let failed = JoinState::Failed(JoinError::NoAnswer);
    post(&mut m, &joining(home(), "Cafe", failed));
    assert_eq!(shown(&m).head, "Connecting…");
    assert!(!m.network_due());

    // Nobody waits for one: it is dismissed.
    let mut m = opened(&home());
    post(&mut m, &joining(home(), "Cafe", failed));
    assert_eq!(shown(&m).stage, NetworkStage::List);
    assert_eq!(taken(&mut m, NOW), [CANCEL]);
}

#[test]
fn a_join_that_still_runs_is_shown_when_the_page_comes_back() {
    let mut m = attic();
    m.network_leave();
    assert_eq!(shown(&m).stage, NetworkStage::None);
    m.network_open(NOW);
    assert_eq!(shown(&m).head, "Connecting…");
    assert_eq!(shown(&m).title, "Attic");
}

#[test]
fn a_join_not_yet_sent_leaves_with_the_page() {
    let mut m = opened(&home());
    m.network_pick(1, NOW);
    typed(&mut m, TYPED);
    press_send(&mut m);
    m.network_leave();
    m.network_watch(Watch::Nothing);
    assert_eq!(
        taken(&mut m, NOW),
        [UiCommand::Network(NetworkCommand::Watch(Watch::Nothing))]
    );
}

#[test]
fn a_network_that_could_not_be_saved_says_so() {
    let mut m = attic();
    let state = JoinState::Joined { saved: false };
    let mut view = joining(home(), "Attic", state);
    view.wifi.as_mut().unwrap().current = current("Attic");
    post(&mut m, &view);
    assert_eq!(
        said(&m),
        [
            "Connected to Attic",
            "It could not be saved: it will be lost at the next start.",
            "OK",
            ""
        ]
    );
    m.network_main(NOW);
    assert_eq!(shown(&m).stage, NetworkStage::List);
    assert_eq!(shown(&m).toast, "");
}

#[test]
fn an_unsupported_network_is_not_asked_for() {
    let mut m = opened(&home());
    m.network_pick(3, NOW);
    assert_eq!(
        said(&m),
        [
            "Cannot join this network",
            "Office uses a protection the player cannot join.",
            "OK",
            ""
        ]
    );
    assert!(!m.network_due());
    m.network_main(NOW);
    assert_eq!(shown(&m).stage, NetworkStage::List);
}

#[test]
fn the_current_network_shows_its_signal_and_address() {
    let cases = [
        (Some(Level::Good), "Signal: good", NetworkIcon::WifiGood),
        (Some(Level::Fair), "Signal: fair", NetworkIcon::WifiFair),
        (Some(Level::Weak), "Signal: weak", NetworkIcon::WifiWeak),
        (None, "Connected", NetworkIcon::WifiGood),
    ];
    let mut m = opened(&home());
    m.network_pick(0, NOW);
    assert_eq!(shown(&m).stage, NetworkStage::Detail);
    assert_eq!(shown(&m).text, "IP address: 192.168.1.40");
    for (level, head, icon) in cases {
        let view = with_wifi(home(), |w| {
            let current = w.current.as_mut().unwrap();
            current.level = level;
            current.address = None;
        });
        post(&mut m, &view);
        let data = shown(&m);
        assert_eq!((data.head.as_str(), data.icon), (head, icon));
        assert_eq!(data.text, "No IP address yet");
        assert_eq!(data.other, "Forget this network");
    }
    // Lost while its page is up.
    post(&mut m, &with_wifi(home(), |w| w.current = None));
    assert_eq!(shown(&m).stage, NetworkStage::List);
}

#[test]
fn a_network_is_forgotten_only_once_confirmed() {
    let mut m = opened(&home());
    m.network_pick(0, NOW);
    m.network_other(NOW);
    assert_eq!(shown(&m).stage, NetworkStage::Asking);
    assert_eq!(
        said(&m),
        [
            "Forget Home?",
            "The password is erased. Without a cable, the player goes offline.",
            "Forget",
            "Cancel"
        ]
    );
    m.network_other(NOW);
    assert_eq!(shown(&m).stage, NetworkStage::Detail);
    m.network_other(NOW);
    assert!(!m.network_back(NOW));
    assert_eq!(shown(&m).stage, NetworkStage::Detail);
    assert!(!m.network_due());

    m.network_other(NOW);
    m.network_main(NOW);
    assert_eq!(shown(&m).stage, NetworkStage::List);
    assert_eq!(
        taken(&mut m, NOW),
        [UiCommand::Network(NetworkCommand::Forget(ssid("Home")))]
    );
}

#[test]
fn a_forget_that_failed_says_so() {
    let cases = [
        (
            ForgetError::NotSaved,
            [
                "Not saved",
                "Home is still stored on the player, with its password if it has one. \
                 It comes back at the next start.",
            ],
        ),
        (
            ForgetError::Unavailable,
            [
                "Network not forgotten",
                "Home may still be known: the Wi-Fi service did not answer.",
            ],
        ),
    ];
    for (error, [head, text]) in cases {
        let failed = with_wifi(home(), |w| {
            let ssid = ssid("Home");
            w.forget_failed = Some(ForgetFailed { ssid, error });
        });
        let mut m = opened(&home());
        // Not under a finger.
        m.network_held(true, NOW);
        post(&mut m, &failed);
        assert_eq!(shown(&m).stage, NetworkStage::List);
        m.network_held(false, NOW);
        assert_eq!(said(&m), [head, text, "OK", ""]);
        assert_eq!(taken(&mut m, NOW), [CANCEL]);
        m.network_main(NOW);
        post(&mut m, &failed);
        assert_eq!(shown(&m).stage, NetworkStage::List, "told once");
    }
}

#[test]
fn back_leaves_the_page_only_from_its_list() {
    let mut m = opened(&home());
    assert!(m.network_back(NOW));
    m.network_pick(3, NOW);
    assert!(!m.network_back(NOW));
    assert!(m.network_back(NOW));
    m.network_leave();
    assert!(m.network_back(NOW));
}

#[test]
fn touches_that_land_on_another_page_do_nothing() {
    let mut m = attic();
    m.network_pick(0, NOW);
    m.network_main(NOW);
    assert_eq!(shown(&m).head, "Connecting…");
    m.network_back(NOW);
    m.network_pick(9, NOW);
    assert_eq!(shown(&m).stage, NetworkStage::List);
    m.network_leave();
    m.network_main(NOW);
    m.network_send(TYPED.into(), NOW);
    assert_eq!(shown(&m).stage, NetworkStage::None);
    assert_eq!(taken(&mut m, NOW), [CANCEL]);
}

#[test]
fn only_the_last_watch_is_sent() {
    let mut m = opened(&home());
    m.network_watch(Watch::State);
    m.network_watch(Watch::Networks);
    m.network_main(NOW);
    m.network_watch(Watch::Nothing);
    let expected = [
        NetworkCommand::Watch(Watch::Networks),
        NetworkCommand::Search,
        NetworkCommand::Watch(Watch::Nothing),
    ];
    assert_eq!(taken(&mut m, NOW), expected.map(UiCommand::Network));
}

#[test]
fn nothing_is_asked_before_a_service_shows_itself() {
    let mut m = Model::new(Lang::En, "lms");
    m.network_watch(Watch::Networks);
    m.network_watch(Watch::State);
    assert_eq!(taken(&mut m, NOW), []);
    post(&mut m, &home());
    let state = UiCommand::Network(NetworkCommand::Watch(Watch::State));
    assert_eq!(taken(&mut m, NOW), [state]);
    post(&mut m, &home());
    assert_eq!(taken(&mut m, NOW), []);
}

#[test]
fn a_service_nothing_needs_is_told_nothing() {
    let mut m = Model::new(Lang::En, "lms");
    m.network_watch(Watch::Networks);
    m.network_watch(Watch::Nothing);
    post(&mut m, &home());
    assert_eq!(taken(&mut m, NOW), []);
}

/// A first start that looks at `view`.
fn started(view: &NetworkView) -> Model {
    let mut m = Model::new(Lang::En, "lms");
    told(&mut m, false);
    post(&mut m, view);
    m
}

#[test]
fn the_first_start_asks_for_a_network_when_it_has_none() {
    let around = vec![network("Attic", Security::Password)];
    let mut m = started(&with_wifi(wifi(vec![]), |w| w.networks = None));
    assert!(shown(&m).first && !shown(&m).wanted, "nothing found yet");
    post(&mut m, &wifi(around));
    assert!(shown(&m).wanted);
    m.network_open(NOW);
    let data = shown(&m);
    assert_eq!(data.title, "Choose your network");
    assert_eq!(data.other, "Skip");
    assert!(data.bare && !data.done);

    m.network_other(NOW);
    assert!(shown(&m).done);
    assert_eq!(shown(&m).title, "Choose your network", "while it slides");
    assert_eq!(taken(&mut m, NOW), [CHOSEN]);
    m.network_leave();
    assert!(!shown(&m).wanted && !shown(&m).first && !shown(&m).done);
}

#[test]
fn the_first_start_asks_nothing_when_a_network_is_there() {
    let known = with_wifi(home(), |w| {
        w.current = None;
        w.networks.as_mut().unwrap()[0].known = true;
    });
    let cable = NetworkView {
        wired: Some(Wired::NoCable),
        ..Default::default()
    };
    for view in [home(), plugged(wifi(vec![])), known, cable] {
        let m = started(&view);
        assert!(!shown(&m).wanted && !shown(&m).first);
    }

    let mut m = Model::new(Lang::En, "lms");
    post(&mut m, &wifi(vec![]));
    assert!(!shown(&m).wanted, "the settings are not read yet");
    told(&mut m, true);
    assert!(!shown(&m).wanted && !shown(&m).first);
}

#[test]
fn a_network_joined_at_the_first_start_closes_it() {
    let around = wifi(vec![network("Attic", Security::Open)]);
    let mut m = started(&around);
    m.network_open(NOW);
    m.network_pick(0, NOW);
    assert_eq!(taken(&mut m, NOW), [join("Attic", None)]);
    let state = JoinState::Joined { saved: true };
    let mut joined = joining(around, "Attic", state);
    joined.wifi.as_mut().unwrap().current = current("Attic");
    post(&mut m, &joined);
    assert!(shown(&m).done);
    assert_eq!(shown(&m).toast, "");
    assert_eq!(taken(&mut m, NOW), [CANCEL, CHOSEN]);
    post(&mut m, &joined);
    assert!(!m.network_due(), "remembered once");
}

#[test]
fn a_cable_plugged_at_the_first_start_waits_for_the_finger() {
    let around = wifi(vec![network("Attic", Security::Open)]);
    let mut m = started(&around);
    m.network_open(NOW);
    m.network_held(true, NOW);
    post(&mut m, &plugged(around));
    assert!(!shown(&m).done);
    m.network_held(false, NOW);
    assert!(shown(&m).done);
}

#[test]
fn the_settings_row_follows_the_network() {
    let summary = |view: &NetworkView| {
        let mut m = Model::new(Lang::En, "lms");
        post(&mut m, view);
        assert!(m.network_there());
        let (text, icon) = m.network_summary();
        (text, icon)
    };
    let row = |text: &str, icon| (text.to_owned(), icon);
    assert_eq!(summary(&home()), row("Home", NetworkIcon::WifiGood));
    assert_eq!(summary(&plugged(home())), row("Wired", NetworkIcon::Lan));
    assert_eq!(
        summary(&wifi(vec![])),
        row("Not connected", NetworkIcon::WifiWeak)
    );
    let away = with_wifi(home(), |w| w.ready = false);
    assert_eq!(summary(&away), row("Unavailable", NetworkIcon::WifiWeak));
    let cable = NetworkView {
        wired: Some(Wired::NoCable),
        ..Default::default()
    };
    assert_eq!(summary(&cable), row("Not connected", NetworkIcon::Lan));

    let mut m = Model::new(Lang::En, "lms");
    assert!(!m.network_there());
    post(&mut m, &NetworkView::default());
    assert!(!m.network_there(), "the config names no network");
}

#[test]
fn nothing_prints_the_password() {
    let mut m = opened(&home());
    m.network_pick(1, NOW);
    typed(&mut m, TYPED);
    assert!(!format!("{:?}", m.network).contains(TYPED));
    press_send(&mut m);
    assert!(!format!("{:?}", m.network).contains(TYPED));
    let why = JoinError::WrongPassword;
    m.network_sent();
    post(&mut m, &joining(home(), "Attic", JoinState::Failed(why)));
    assert!(!format!("{:?}", m.network).contains(TYPED));
}

#[test]
fn an_accent_counts_for_two_in_a_password() {
    let mut m = opened(&home());
    m.network_pick(1, NOW);
    typed(&mut m, "éééé");
    press_send(&mut m);
    assert_eq!(taken(&mut m, NOW), [join("Attic", Some("éééé"))]);
}
