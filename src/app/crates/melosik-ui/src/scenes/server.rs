//! The LMS server page, and the pages of a player without a server.

use std::time::{Duration, Instant};

use melosik_core::{
    ListedServer, NextSearch, ServerAddress, ServerCommand, ServerOutcome, ServerView,
    SettingsView, UiCommand, UiUpdate,
};
use slint::{ModelRc, VecModel};

use super::keyboard::posted;
use super::{Art, Scene, T, alarm, connected, h24, model, now, scene, settings};
use crate::keyboard::keys::Key;
use crate::text::Lang;
use crate::view::Model;
use crate::{
    ClockData, Page, ServerData, ServerIcon, ServerRow, ServerRowKind, ServerStage, SettingsData,
    WrittenTime,
};

const LIVING: &str = "192.168.1.20";
const TYPED: &str = "192.168.1.30";
/// The longest name a host may have in one label.
const LONG_HOST: &str = "lyrion-music-server-of-the-whole-family-on-the-second-floor-nas";

fn listed(name: &str, host: &str) -> ListedServer {
    ListedServer {
        name: name.into(),
        address: ServerAddress {
            host: host.into(),
            port: 9000,
        },
    }
}

/// What the search lists for a player that follows a server.
fn found(lang: Lang) -> ServerView {
    let (living, attic) = match lang {
        Lang::En => ("Living room", "Attic NAS"),
        Lang::Fr => ("Salon", "NAS du grenier"),
    };
    ServerView {
        joined: Some(listed(living, LIVING)),
        found: vec![listed(living, LIVING), listed(attic, "192.168.1.42")],
        ..Default::default()
    }
}

fn missing(next: NextSearch) -> ServerView {
    ServerView {
        missing: Some(next),
        ..Default::default()
    }
}

/// Twenty-eight seconds before the next search, as the mockup has it.
pub(super) fn counting() -> ServerView {
    missing(NextSearch::At(Instant::now() + Duration::from_secs(28)))
}

fn still_searching() -> ServerView {
    ServerView {
        searching: true,
        ..missing(NextSearch::Running)
    }
}

fn followed(lang: Lang) -> Model {
    let updates = [connected(), UiUpdate::Settings(posted(lang))];
    model(lang, &updates, true)
}

/// A player that never had a server.
pub(super) fn alone(lang: Lang, view: ServerView) -> Model {
    let settings = SettingsView {
        server: None,
        ..posted(lang)
    };
    let updates = [
        UiUpdate::Settings(settings),
        alarm(),
        now(None, 35),
        UiUpdate::Server(view),
    ];
    model(lang, &updates, false)
}

fn opened(mut m: Model, view: ServerView) -> Model {
    m.server_open();
    m.apply(&UiUpdate::Server(view), T);
    m
}

fn page(name: &'static str, model: Model) -> Scene {
    scene(name, Page::Server, model, Some(Art::Warm))
}

/// The address entry, its text typed but not sent.
fn typing(lang: Lang, text: &str) -> Model {
    let mut m = opened(followed(lang), found(lang));
    // The last row of the list opens the entry.
    m.server_pick(found(lang).found.len() + 1);
    if let Some(keyboard) = m.keyboard_mut() {
        for c in text.chars() {
            keyboard.press(Key::Char(c));
        }
    }
    m
}

/// The typed address, sent, and the number of its attempt.
fn trying(lang: Lang, address: &str) -> (Model, u32) {
    let mut m = typing(lang, address);
    let send = m
        .keyboard()
        .and_then(|k| k.keys(lang).iter().position(|k| k.key == Key::Send));
    let attempt = match send.and_then(|index| m.keyboard_press(index, Duration::ZERO)) {
        Some(UiCommand::Server(ServerCommand::Choose { attempt, .. })) => attempt,
        _ => 0,
    };
    (m, attempt)
}

fn ended(lang: Lang, address: &str, outcome: ServerOutcome) -> Model {
    let (mut m, attempt) = trying(lang, address);
    let chosen = matches!(outcome, ServerOutcome::Connected(_)).then(|| listed("", address));
    let view = ServerView {
        joined: chosen.clone().or(found(lang).joined),
        chosen: chosen.map(|s| s.address),
        outcome: Some((attempt, outcome)),
        ..found(lang)
    };
    m.apply(&UiUpdate::Server(view), T);
    m
}

fn fixed(lang: Lang) -> Model {
    let updates = [
        connected(),
        UiUpdate::Settings(SettingsView {
            server_locked: true,
            ..posted(lang)
        }),
        UiUpdate::AlarmDefaultVolume(Some(35)),
    ];
    model(lang, &updates, true)
}

/// Each state in a language, under the names of its captures.
fn states(lang: Lang, names: [&'static str; 11]) -> Vec<Scene> {
    let [
        searching,
        list,
        entry,
        connecting,
        connected,
        silent,
        none,
        set,
        row,
        clock,
        clock_searching,
    ] = names;
    let name = String::from(TYPED);
    vec![
        page(
            searching,
            opened(alone(lang, counting()), still_searching()),
        ),
        page(list, opened(followed(lang), found(lang))),
        page(entry, typing(lang, "192.168.1.3")),
        page(connecting, trying(lang, TYPED).0),
        page(
            connected,
            ended(lang, TYPED, ServerOutcome::Connected(name)),
        ),
        page(silent, ended(lang, TYPED, ServerOutcome::NotAnswering)),
        page(none, opened(alone(lang, counting()), counting())),
        page(set, opened(fixed(lang), ServerView::default())),
        scene(row, Page::Settings, fixed(lang), Some(Art::Warm)),
        scene(clock, Page::Clock, alone(lang, counting()), None),
        scene(
            clock_searching,
            Page::Clock,
            alone(lang, missing(NextSearch::Running)),
            None,
        ),
    ]
}

fn long_state(icon: ServerIcon, texts: [&str; 4]) -> ServerData {
    let [head, text, main, other] = texts.map(Into::into);
    ServerData {
        stage: ServerStage::State,
        title: "Lyrion Music Server".into(),
        icon,
        head,
        text,
        main,
        other,
        ..Default::default()
    }
}

fn long_list() -> ServerData {
    let row = |kind, label: &str, sub: &str, on| ServerRow {
        kind,
        label: label.into(),
        sub: sub.into(),
        on,
    };
    ServerData {
        stage: ServerStage::List,
        title: "Lyrion Music Server".into(),
        rows: ModelRc::new(VecModel::from(vec![
            row(
                ServerRowKind::Automatic,
                "Automatic server search",
                "Currently: Living room · 192.168.1.20",
                true,
            ),
            row(
                ServerRowKind::Server,
                "Living room",
                "192.168.1.20:9000",
                false,
            ),
            row(
                ServerRowKind::Server,
                "Attic NAS of the whole family, second floor",
                "192.168.1.42:9000",
                false,
            ),
            row(
                ServerRowKind::Enter,
                "Enter a server address manually",
                "",
                false,
            ),
        ])),
        ..Default::default()
    }
}

/// The mockup's texts of +30 %.
fn long() -> Vec<Scene> {
    let en = Lang::En;
    let text = |scene, data| Scene {
        server_text: Some(data),
        ..scene
    };
    vec![
        text(
            page("server-list-30", opened(followed(en), found(en))),
            long_list(),
        ),
        text(
            page(
                "server-searching-30",
                opened(alone(en, counting()), still_searching()),
            ),
            long_state(
                ServerIcon::Spinner,
                [
                    "Searching for the music servers…",
                    "",
                    "",
                    "Enter a server yourself",
                ],
            ),
        ),
        text(
            page("server-connecting-30", trying(en, TYPED).0),
            ServerData {
                bare: true,
                ..long_state(
                    ServerIcon::Spinner,
                    [
                        "Now connecting to the server 192.168.1.30:9000…",
                        "",
                        "",
                        "Cancel the attempt",
                    ],
                )
            },
        ),
        text(
            page(
                "server-connected-30",
                ended(en, TYPED, ServerOutcome::Connected(TYPED.into())),
            ),
            ServerData {
                toast: "Now connected to Attic NAS of the whole family, second floor".into(),
                ..long_list()
            },
        ),
        text(
            page(
                "server-not-answering-30",
                ended(en, TYPED, ServerOutcome::NotAnswering),
            ),
            long_state(
                ServerIcon::Warn,
                [
                    "192.168.1.30:9000 is not answering at all",
                    "Check that the server is switched on and that the address is the right one.",
                    "Change the server address",
                    "Go back to automatic search",
                ],
            ),
        ),
        text(
            page("server-none-30", opened(alone(en, counting()), counting())),
            long_state(
                ServerIcon::Cloud,
                [
                    "No music server was found",
                    "Please check that Lyrion Music Server is running on this network.",
                    "Start searching again",
                    "Enter a server yourself",
                ],
            ),
        ),
        text(
            page("server-fixed-30", opened(fixed(en), ServerView::default())),
            ServerData {
                stage: ServerStage::Fixed,
                title: "Lyrion Music Server".into(),
                head: "192.168.1.20:9000".into(),
                text: "This server was chosen when the player started.\n\
                       It cannot be changed from this screen."
                    .into(),
                main: "Set when the player started".into(),
                ..Default::default()
            },
        ),
        Scene {
            settings_text: Some(SettingsData {
                server_locked: true,
                ..settings::long_settings()
            }),
            ..scene(
                "settings-server-fixed-30",
                Page::Settings,
                fixed(en),
                Some(Art::Warm),
            )
        },
        Scene {
            clock_text: Some(ClockData {
                time: WrittenTime {
                    hour: "6".into(),
                    ..h24(6, 42)
                },
                date: "Wednesday, September 30".into(),
                no_server: true,
                banner: true,
                banner_title: "No server found on this network · searching again in 30 s".into(),
                search: "Search the network again".into(),
                search_sub: "The next search starts in 30 s".into(),
                enter: "Enter a server address".into(),
                enter_sub: "Settings · LMS music server".into(),
                alarm_line: "Next alarm · Wednesday 7:00 · Radio Nova".into(),
                ..Default::default()
            }),
            ..scene(
                "clock-no-server-30",
                Page::Clock,
                alone(en, counting()),
                None,
            )
        },
    ]
}

pub(super) fn all() -> Vec<Scene> {
    let mut scenes = states(
        Lang::En,
        [
            "server-searching",
            "server-list",
            "server-entry",
            "server-connecting",
            "server-connected",
            "server-not-answering",
            "server-none",
            "server-fixed",
            "settings-server-fixed",
            "clock-no-server",
            "clock-server-search",
        ],
    );
    scenes.extend(states(
        Lang::Fr,
        [
            "server-searching-fr",
            "server-list-fr",
            "server-entry-fr",
            "server-connecting-fr",
            "server-connected-fr",
            "server-not-answering-fr",
            "server-none-fr",
            "server-fixed-fr",
            "settings-server-fixed-fr",
            "clock-no-server-fr",
            "clock-server-search-fr",
        ],
    ));
    let now = |name, lang| scene(name, Page::NowPlaying, alone(lang, counting()), None);
    scenes.push(now("now-no-server", Lang::En));
    scenes.push(now("now-no-server-fr", Lang::Fr));
    scenes.push(Scene {
        now_state: Some([
            "No music server was found",
            "Please check that Lyrion Music Server is running.",
            "Start searching again",
        ]),
        ..now("now-no-server-30", Lang::En)
    });
    let silent = |lang| ended(lang, LONG_HOST, ServerOutcome::NotAnswering);
    scenes.push(page("server-long-host", silent(Lang::En)));
    scenes.push(page("server-long-host-fr", silent(Lang::Fr)));
    scenes.extend(long());
    scenes
}
