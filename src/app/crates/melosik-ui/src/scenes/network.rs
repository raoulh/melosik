//! The network page, the first start and the row of the settings.

use melosik_core::{
    CurrentWifi, ForgetError, ForgetFailed, Join, JoinError, JoinState, Level, Mac, NetworkView,
    Security, SettingsView, Ssid, UiUpdate, Wifi, WifiNetwork, Wired,
};
use slint::{ModelRc, SharedString, VecModel};

use super::keyboard::posted;
use super::{Art, Scene, T, alarm, connected, model, scene, settings};
use crate::keyboard::keys::Key;
use crate::text::Lang;
use crate::view::Model;
use crate::{NetworkData, NetworkIcon, NetworkRow, Page, SettingsData};

const HOME: &str = "Livebox-4F2A";
const OTHER: &str = "Freebox-Salon";
/// Locally administered: no device carries them.
const WIFI_MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x27]);
const WIRED_MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x31]);
const TYPED: &str = "Soleil-2026";
/// As long as a name can be, in wide letters.
const WIDEST: &str = "MAISON WWW MAMIE ET GRAND-PAPA M";

fn guest(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Guest",
        Lang::Fr => "Invités",
    }
}

fn network(name: &str, level: Level, security: Security) -> Option<WifiNetwork> {
    Some(WifiNetwork {
        ssid: Ssid::new(name)?,
        level,
        security,
        mixed: false,
        known: name == HOME,
    })
}

pub(super) fn wifi(networks: Vec<WifiNetwork>) -> NetworkView {
    NetworkView {
        wired: Some(Wired::NoCable),
        wifi: Some(Wifi {
            ready: true,
            networks: Some(networks),
            ..Default::default()
        }),
        host: None,
    }
}

pub(super) fn around(lang: Lang) -> Vec<WifiNetwork> {
    [
        network(HOME, Level::Good, Security::Password),
        network(OTHER, Level::Fair, Security::Password),
        network(guest(lang), Level::Weak, Security::Open),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn with_wifi(mut view: NetworkView, change: impl FnOnce(&mut Wifi)) -> NetworkView {
    if let Some(wifi) = &mut view.wifi {
        change(wifi);
    }
    view
}

fn on(view: NetworkView, name: &str) -> NetworkView {
    let current = Ssid::new(name).map(|ssid| CurrentWifi {
        ssid,
        level: Some(Level::Good),
        address: Some([192, 168, 1, 27].into()),
        mac: Some(WIFI_MAC),
    });
    with_wifi(view, |wifi| wifi.current = current)
}

/// The networks of the mockup, on the first one.
pub(super) fn home(lang: Lang) -> NetworkView {
    on(wifi(around(lang)), HOME)
}

pub(super) fn plugged(view: NetworkView) -> NetworkView {
    NetworkView {
        wired: Some(Wired::Connected {
            address: Some([192, 168, 1, 31].into()),
            mac: Some(WIRED_MAC),
        }),
        ..view
    }
}

/// Every kind of row, and more of them than the page holds.
fn many() -> NetworkView {
    let more = [
        network("Café de l’Étang", Level::Good, Security::Open),
        network(WIDEST, Level::Weak, Security::Password),
        network("Bureau", Level::Fair, Security::Unsupported),
        network("Atelier", Level::Weak, Security::Password),
    ];
    let mut networks = around(Lang::En);
    networks.extend(more.into_iter().flatten());
    // Both a protected and an open point answer to these names.
    for network in &mut networks[..3] {
        network.mixed = true;
    }
    plugged(on(wifi(networks), HOME))
}

fn joining(view: NetworkView, name: &str, state: JoinState) -> NetworkView {
    let join = Ssid::new(name).map(|ssid| Join { ssid, state });
    with_wifi(view, |wifi| wifi.join = join)
}

pub(super) fn player(lang: Lang, settings: SettingsView, view: NetworkView) -> Model {
    let updates = [
        connected(),
        UiUpdate::Settings(settings),
        UiUpdate::AlarmDefaultVolume(Some(35)),
        UiUpdate::Networks(view),
    ];
    model(lang, &updates, true)
}

fn opened(lang: Lang, view: NetworkView) -> Model {
    let mut m = player(lang, posted(lang), view);
    m.network_open(T);
    m
}

fn page(name: &'static str, model: Model) -> Scene {
    scene(name, Page::Network, model, Some(Art::Warm))
}

/// The keyboard over `OTHER`, with `text` typed.
fn typing(lang: Lang, text: &str) -> Model {
    let mut m = opened(lang, home(lang));
    m.network_pick(1, T);
    if let Some(keyboard) = m.keyboard_mut() {
        for c in text.chars() {
            keyboard.press(Key::Char(c));
        }
    }
    m
}

/// The password sent, and the service at work on it.
fn connecting(lang: Lang) -> Model {
    let mut m = typing(lang, TYPED);
    let send = m
        .keyboard()
        .and_then(|k| k.keys(lang).iter().position(|k| k.key == Key::Send));
    if let Some(index) = send {
        m.keyboard_press(index, T);
    }
    while m.network_next(T).is_some() {
        m.network_sent();
    }
    let view = joining(home(lang), OTHER, JoinState::Connecting);
    m.apply(&UiUpdate::Networks(view), T);
    m
}

fn ended(lang: Lang, view: NetworkView, state: JoinState) -> Model {
    let mut m = connecting(lang);
    m.apply(&UiUpdate::Networks(joining(view, OTHER, state)), T);
    m
}

fn failed(lang: Lang, error: JoinError) -> Model {
    ended(lang, home(lang), JoinState::Failed(error))
}

fn joined(lang: Lang, view: NetworkView, saved: bool) -> Model {
    ended(lang, on(view, OTHER), JoinState::Joined { saved })
}

fn detail(lang: Lang, view: NetworkView) -> Model {
    let mut m = opened(lang, view);
    m.network_pick(0, T);
    m
}

fn asking(lang: Lang) -> Model {
    let mut m = detail(lang, home(lang));
    m.network_other(T);
    m
}

fn not_forgotten(lang: Lang) -> Model {
    let mut m = asking(lang);
    m.network_main(T);
    while m.network_next(T).is_some() {
        m.network_sent();
    }
    let failed = Ssid::new(HOME).map(|ssid| ForgetFailed {
        ssid,
        error: ForgetError::NotSaved,
    });
    let view = with_wifi(wifi(around(lang)), |wifi| wifi.forget_failed = failed);
    m.apply(&UiUpdate::Networks(view), T);
    m
}

fn first_start(lang: Lang, view: NetworkView) -> Model {
    let settings = SettingsView {
        network_chosen: false,
        ..posted(lang)
    };
    let mut m = player(lang, settings, view);
    m.network_open(T);
    m
}

fn unknown(lang: Lang) -> NetworkView {
    let mut networks = around(lang);
    for network in &mut networks {
        network.known = false;
    }
    wifi(networks)
}

pub(super) fn searching() -> NetworkView {
    with_wifi(wifi(Vec::new()), |wifi| {
        wifi.networks = None;
        wifi.searching = true;
    })
}

fn out_of_order() -> NetworkView {
    with_wifi(wifi(Vec::new()), |wifi| wifi.ready = false)
}

fn unplugged() -> NetworkView {
    NetworkView {
        wired: Some(Wired::NoCable),
        ..NetworkView::default()
    }
}

fn settings_row(name: &'static str, lang: Lang, view: NetworkView) -> Scene {
    let model = player(lang, posted(lang), view);
    scene(name, Page::Settings, model, Some(Art::Warm))
}

/// Each state in a language, under the names of its captures.
fn states(lang: Lang, names: [&'static str; 23]) -> Vec<Scene> {
    let [
        list,
        no_cable,
        with_unsupported,
        password,
        wait,
        wrong,
        toast,
        details,
        forget,
        empty,
        first,
        search,
        gone,
        silent,
        refused,
        unavailable,
        unsaved,
        unsupported,
        kept,
        service,
        no_wire,
        row,
        row_wired,
    ] = names;
    let mut office = around(lang);
    office.extend(network("Bureau", Level::Fair, Security::Unsupported));
    let office = on(wifi(office), HOME);
    let mut unsupported_picked = opened(lang, office.clone());
    unsupported_picked.network_pick(3, T);
    vec![
        page(list, opened(lang, plugged(home(lang)))),
        page(no_cable, opened(lang, home(lang))),
        page(with_unsupported, opened(lang, office)),
        page(password, typing(lang, "")),
        page(wait, connecting(lang)),
        page(wrong, failed(lang, JoinError::WrongPassword)),
        page(toast, joined(lang, plugged(home(lang)), true)),
        page(details, detail(lang, home(lang))),
        page(forget, asking(lang)),
        page(empty, opened(lang, wifi(Vec::new()))),
        page(first, first_start(lang, unknown(lang))),
        page(search, opened(lang, searching())),
        page(gone, failed(lang, JoinError::NotFound)),
        page(silent, failed(lang, JoinError::NoAnswer)),
        page(refused, failed(lang, JoinError::Refused)),
        page(unavailable, failed(lang, JoinError::Unavailable)),
        page(unsaved, joined(lang, home(lang), false)),
        page(unsupported, unsupported_picked),
        page(kept, not_forgotten(lang)),
        page(service, opened(lang, out_of_order())),
        page(no_wire, opened(lang, unplugged())),
        settings_row(row, lang, home(lang)),
        settings_row(row_wired, lang, plugged(home(lang))),
    ]
}

/// `scene` with the longer words of `change` over what its model says.
fn longer(scene: Scene, change: impl FnOnce(&mut NetworkData)) -> Scene {
    let mut data = scene.model.network_view(T);
    change(&mut data);
    Scene {
        network_text: Some(data),
        ..scene
    }
}

fn said(data: &mut NetworkData, texts: [&str; 4]) {
    let texts: [SharedString; 4] = texts.map(Into::into);
    [data.head, data.text, data.main, data.other] = texts;
}

fn long_rows() -> ModelRc<NetworkRow> {
    let row = |label: &str, sub: &str, icon| NetworkRow {
        label: label.into(),
        sub: sub.into(),
        icon,
        ..Default::default()
    };
    ModelRc::new(VecModel::from(vec![
        NetworkRow {
            checked: true,
            fixed: true,
            ..row(
                "Wired Ethernet network",
                "Connected at address 192.168.1.31",
                NetworkIcon::Lan,
            )
        },
        NetworkRow {
            checked: true,
            locked: true,
            ..row(
                HOME,
                "Currently connected · several protections",
                NetworkIcon::WifiGood,
            )
        },
        NetworkRow {
            locked: true,
            ..row(OTHER, "", NetworkIcon::WifiFair)
        },
        row("Guest", "Open network, no password", NetworkIcon::WifiWeak),
    ]))
}

/// The mockup's texts of +30 %, and as much for those it does not have.
fn long() -> Vec<Scene> {
    let en = Lang::En;
    let list = |data: &mut NetworkData| {
        data.title = "Network connection".into();
        data.rows = long_rows();
    };
    vec![
        longer(page("network-list-30", opened(en, plugged(home(en)))), list),
        longer(
            page("network-connected-30", joined(en, plugged(home(en)), true)),
            |data| {
                list(data);
                data.toast = "The player is now connected to Freebox-Salon".into();
            },
        ),
        longer(page("network-connecting-30", connecting(en)), |data| {
            said(data, ["Now connecting…", "", "", "Cancel the attempt"]);
        }),
        longer(
            page(
                "network-wrong-password-30",
                failed(en, JoinError::WrongPassword),
            ),
            |data| {
                said(
                    data,
                    [
                        "The password is wrong",
                        "Freebox-Salon did not accept this password. Everything you typed is kept.",
                        "Correct the password",
                        "Cancel, go back",
                    ],
                );
            },
        ),
        longer(page("network-details-30", detail(en, home(en))), |data| {
            said(
                data,
                [
                    "Signal strength: good",
                    "Internet Protocol address: 192.168.1.27",
                    "",
                    "Forget this wireless network",
                ],
            );
        }),
        longer(page("network-forget-30", asking(en)), |data| {
            said(
                data,
                [
                    "Forget the network Livebox-4F2A?",
                    "The password is erased from the player. Without a network cable, it goes offline.",
                    "Forget the network",
                    "Cancel, go back",
                ],
            );
        }),
        longer(
            page("network-none-30", opened(en, wifi(Vec::new()))),
            |data| {
                data.title = "Network connection".into();
                said(
                    data,
                    [
                        "No wireless network in range",
                        "Please check that the router is switched on and close enough to the player.",
                        "Start searching again",
                        "",
                    ],
                );
            },
        ),
        longer(
            page("network-first-start-30", first_start(en, unknown(en))),
            |data| {
                data.title = "Choose your wireless network".into();
                data.other = "Skip this step for now".into();
            },
        ),
        longer(
            page("network-refused-30", failed(en, JoinError::Refused)),
            |data| {
                said(
                    data,
                    [
                        "The network cannot be joined",
                        "The Wi-Fi service on the player did not accept this network or its own password.",
                        "Start another attempt",
                        "Cancel, go back",
                    ],
                );
            },
        ),
        longer(
            page("network-not-saved-30", joined(en, home(en), false)),
            |data| {
                said(
                    data,
                    [
                        "The network is not saved",
                        "It could not be saved on the player: it will be lost at the next start.",
                        "I understand",
                        "",
                    ],
                );
            },
        ),
        longer(
            page("network-not-forgotten-30", not_forgotten(en)),
            |data| {
                said(
                    data,
                    [
                        "This change is not saved",
                        "Livebox-4F2A is still stored on the player, together with its own password if there is one. It will be back again after the next start of the player.",
                        "I understand",
                        "",
                    ],
                );
            },
        ),
        Scene {
            settings_text: Some(SettingsData {
                network: "Network connection".into(),
                network_sub: "Livebox-4F2A of the living room".into(),
                network_icon: NetworkIcon::WifiGood,
                ..settings::long_settings()
            }),
            ..scene(
                "settings-network-30",
                Page::Settings,
                player(en, posted(en), home(en)),
                Some(Art::Warm),
            )
        },
    ]
}

pub(super) fn all() -> Vec<Scene> {
    let mut scenes = states(
        Lang::En,
        [
            "network-list",
            "network-list-no-cable",
            "network-list-unsupported",
            "network-password",
            "network-connecting",
            "network-wrong-password",
            "network-connected",
            "network-details",
            "network-forget",
            "network-none",
            "network-first-start",
            "network-searching",
            "network-not-found",
            "network-no-answer",
            "network-refused",
            "network-unavailable",
            "network-not-saved",
            "network-unsupported",
            "network-not-forgotten",
            "network-no-service",
            "network-unplugged",
            "settings-network",
            "settings-wired",
        ],
    );
    scenes.extend(states(
        Lang::Fr,
        [
            "network-list-fr",
            "network-list-no-cable-fr",
            "network-list-unsupported-fr",
            "network-password-fr",
            "network-connecting-fr",
            "network-wrong-password-fr",
            "network-connected-fr",
            "network-details-fr",
            "network-forget-fr",
            "network-none-fr",
            "network-first-start-fr",
            "network-searching-fr",
            "network-not-found-fr",
            "network-no-answer-fr",
            "network-refused-fr",
            "network-unavailable-fr",
            "network-not-saved-fr",
            "network-unsupported-fr",
            "network-not-forgotten-fr",
            "network-no-service-fr",
            "network-unplugged-fr",
            "settings-network-fr",
            "settings-wired-fr",
        ],
    ));
    for (name, lang) in [
        ("settings-network-end", Lang::En),
        ("settings-network-end-fr", Lang::Fr),
    ] {
        scenes.push(settings::end(settings_row(name, lang, home(lang))));
    }
    scenes.extend(long());
    scenes.push(page("network-list-many", opened(Lang::En, many())));
    let mut wide = opened(Lang::Fr, on(wifi(around(Lang::Fr)), WIDEST));
    wide.network_pick(0, T);
    wide.network_other(T);
    scenes.push(page("network-forget-widest-fr", wide));
    let wired = plugged(NetworkView::default());
    scenes.push(page("network-wired-only", opened(Lang::En, wired)));
    // The cable stays above what a list without a network says.
    let bare = plugged(wifi(Vec::new()));
    scenes.push(page("network-none-wired", opened(Lang::En, bare)));
    let down = |lang| {
        let updates = [
            alarm(),
            UiUpdate::Networks(searching()),
            UiUpdate::Network(false),
        ];
        model(lang, &updates, false)
    };
    scenes.push(scene(
        "clock-network-down-fr",
        Page::Clock,
        down(Lang::Fr),
        None,
    ));
    scenes
}
