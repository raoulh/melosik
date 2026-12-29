//! The Settings, Language and Turn off when idle screens, and Now Playing with the waveform off.

use std::time::Duration;

use melosik_core::{
    ConnectionState, IdleDelay, Language, LevelView, LightView, NightMode, NightTheme, NightView,
    NotKept, ServerAddress, SettingsView, UiUpdate,
};

use super::{Art, Scene, connected, model, now, scene, track, waveform};
use crate::text::Lang;
use crate::{IdleData, LanguageData, Page, SettingsData};

/// A row of the page, by its name: its place depends on the rows above it and on the scroll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Setting {
    Brightness,
    Night,
    Idle,
    Battery,
    Volume,
    Waveform,
    Network,
    Server,
    Player,
    Clock,
    Language,
    About,
}

/// The rows of each title, from top to bottom. Every place of a row is computed from it.
pub(crate) const GROUPS: [&[Setting]; 4] = [
    &[
        Setting::Brightness,
        Setting::Night,
        Setting::Idle,
        Setting::Battery,
    ],
    &[Setting::Volume, Setting::Waveform],
    &[Setting::Network, Setting::Server, Setting::Player],
    &[Setting::Clock, Setting::Language, Setting::About],
];

// At scale 1.
pub(crate) const VIEW_TOP: f32 = 88.0;
pub(crate) const VIEW_H: f32 = 632.0;
pub(crate) const TITLE_H: f32 = 56.0;
pub(crate) const ROW_H: f32 = 90.0;

/// The rows that a device without a set backlight, a battery nor a network of its own does not
/// have.
pub(crate) const OPTIONAL: &[Setting] = &[Setting::Brightness, Setting::Battery, Setting::Network];

/// Top of `row` in the content, and the height of the whole content, without the `absent` rows.
pub(crate) fn placed(row: Setting, absent: &[Setting]) -> (Option<f32>, f32) {
    let mut top = None;
    let mut y = 0.0;
    for group in GROUPS {
        y += TITLE_H;
        for &other in group.iter().filter(|other| !absent.contains(other)) {
            if other == row {
                top = Some(y);
            }
            y += ROW_H;
        }
    }
    (top, y)
}

/// Height of the middle of `row` on the screen, without the banner, the list being at its top
/// or `at_end`.
pub(crate) fn middle(row: Setting, absent: &[Setting], at_end: bool) -> f32 {
    let (top, content) = placed(row, absent);
    let top = top.unwrap_or_else(|| panic!("no {row:?} row"));
    let above = if at_end { content - VIEW_H } else { 0.0 };
    VIEW_TOP + top - above + ROW_H / 2.0
}

// Of the wide form, at scale 1.
pub(crate) const WIDE_TOP: f32 = 96.0;
pub(crate) const WIDE_TITLE_H: f32 = 44.0;
pub(crate) const WIDE_ROW_H: f32 = 88.0;

/// Middle of `row` in the wide form, the list being at its top. A place in the right column
/// counts from the right edge, below zero.
pub(crate) fn wide_middle(row: Setting, absent: &[Setting]) -> (f32, f32) {
    let columns = [(300.0, &GROUPS[..2]), (-300.0, &GROUPS[2..])];
    for (x, groups) in columns {
        let mut y = WIDE_TOP;
        for group in groups {
            y += WIDE_TITLE_H;
            for &other in group.iter().filter(|other| !absent.contains(other)) {
                if other == row {
                    return (x, y + WIDE_ROW_H / 2.0);
                }
                y += WIDE_ROW_H;
            }
        }
    }
    panic!("no {row:?} row");
}

/// What the settings task posts for a player that follows a server.
pub(crate) fn posted(language: Language) -> SettingsView {
    let player = match language {
        Language::English => "Kitchen",
        Language::French => "Cuisine",
    };
    SettingsView {
        language,
        waveform: true,
        player_name: player.into(),
        player_locked: false,
        server: Some(ServerAddress {
            host: "192.168.1.20".into(),
            port: 9000,
        }),
        server_locked: false,
        network_chosen: true,
        not_kept: None,
        night_theme: NightTheme::Amber,
        turn_off_when_idle: IdleDelay::default(),
        night: NightView {
            mode: NightMode::Hours,
            from: 22 * 60,
            to: 7 * 60,
            room_offered: false,
            idle: Duration::from_secs(60),
        },
        ..SettingsView::default()
    }
}

/// The same on a device whose panel is black below 8 %.
pub(crate) fn lit(language: Language) -> SettingsView {
    let level = |percent, max| LevelView {
        percent,
        min: 8,
        max,
    };
    SettingsView {
        light: Some(LightView {
            day: level(80, 100),
            night: level(15, 20),
            follow: None,
        }),
        ..posted(language)
    }
}

fn shown(name: &'static str, page: Page, view: SettingsView, art: Option<Art>) -> Scene {
    let song = Some(track("Teardrop", "Massive Attack", "Mezzanine"));
    let updates = [
        connected(),
        now(song, 35),
        waveform::levels(),
        UiUpdate::Settings(view),
        UiUpdate::AlarmDefaultVolume(Some(35)),
    ];
    let has_cover = art.is_some();
    scene(name, page, model(Lang::En, &updates, has_cover), art)
}

fn unreachable() -> Scene {
    let updates = [
        UiUpdate::Settings(posted(Language::English)),
        UiUpdate::AlarmDefaultVolume(Some(35)),
        UiUpdate::Connection(ConnectionState::Retrying {
            attempt: 2,
            delay: Duration::from_secs(5),
        }),
    ];
    scene(
        "settings-unreachable",
        Page::Settings,
        model(Lang::En, &updates, false),
        None,
    )
}

pub(super) fn end(scene: Scene) -> Scene {
    Scene {
        settings_end: true,
        ..scene
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Language::{English, French};
    let en = || posted(English);
    let fr = || posted(French);
    let not_kept = |view| SettingsView {
        not_kept: Some(NotKept::Storage),
        ..view
    };
    let repaired = |view| SettingsView {
        repaired: true,
        ..view
    };
    let newer = |view| SettingsView {
        not_kept: Some(NotKept::NewerVersion),
        ..view
    };
    let off = |view| SettingsView {
        waveform: false,
        ..view
    };
    let never = |view| SettingsView {
        turn_off_when_idle: IdleDelay::Never,
        ..view
    };
    let warm = Some(Art::Warm);
    vec![
        shown("settings", Page::Settings, en(), warm),
        shown("settings-fr", Page::Settings, fr(), warm),
        Scene {
            settings_text: Some(long_settings()),
            ..shown("settings-30", Page::Settings, en(), warm)
        },
        Scene {
            settings_text: Some(long_settings()),
            ..end(shown("settings-30-end", Page::Settings, en(), warm))
        },
        shown("settings-light", Page::Settings, lit(English), warm),
        shown("settings-light-fr", Page::Settings, lit(French), warm),
        end(shown(
            "settings-light-end",
            Page::Settings,
            lit(English),
            warm,
        )),
        end(shown("settings-end", Page::Settings, en(), warm)),
        end(shown("settings-end-fr", Page::Settings, fr(), warm)),
        end(shown(
            "settings-not-kept-end",
            Page::Settings,
            not_kept(en()),
            warm,
        )),
        end(shown(
            "settings-not-kept-end-fr",
            Page::Settings,
            not_kept(fr()),
            warm,
        )),
        shown("settings-waveform-off", Page::Settings, off(en()), warm),
        shown("settings-not-kept", Page::Settings, not_kept(en()), warm),
        shown("settings-not-kept-fr", Page::Settings, not_kept(fr()), None),
        shown("settings-repaired", Page::Settings, repaired(en()), warm),
        shown("settings-repaired-fr", Page::Settings, repaired(fr()), warm),
        shown(
            "settings-newer-version-fr",
            Page::Settings,
            newer(fr()),
            warm,
        ),
        unreachable(),
        // Before the settings task has read the file.
        scene(
            "settings-empty",
            Page::Settings,
            model(Lang::En, &[], false),
            None,
        ),
        shown("language", Page::Language, en(), warm),
        shown("language-fr", Page::Language, fr(), warm),
        Scene {
            language_text: Some(long_language()),
            ..shown("language-30", Page::Language, en(), warm)
        },
        shown("idle", Page::IdleDelay, en(), warm),
        shown("idle-fr", Page::IdleDelay, fr(), warm),
        shown("idle-never", Page::IdleDelay, never(en()), warm),
        shown("idle-never-fr", Page::IdleDelay, never(fr()), warm),
        Scene {
            idle_text: Some(long_idle()),
            ..shown("idle-30", Page::IdleDelay, en(), warm)
        },
        shown("now-waveform-off", Page::NowPlaying, off(en()), warm),
        shown("now-waveform-off-fr", Page::NowPlaying, off(fr()), warm),
    ]
}

/// The labels of the mockup's +30 % list.
pub(super) fn long_settings() -> SettingsData {
    SettingsData {
        title: "Alarm clock settings".into(),
        screen_group: "Screen display".into(),
        sound_group: "Sound and alarm clock".into(),
        network_group: "Network and music server".into(),
        device_group: "This device".into(),
        brightness: "Screen brightness level".into(),
        brightness_sub: "By day 100% · during the night 20%".into(),
        night: "Night display".into(),
        night_sub: "From 22:00 to 07:00 · Softly dimmed white".into(),
        idle: "Turn off when nothing plays".into(),
        idle_sub: "15 minutes".into(),
        waveform: "Playback progress waveform".into(),
        waveform_sub: "Plain bar when the waveform is off".into(),
        waveform_on: true,
        server: "Lyrion Music Server".into(),
        server_sub: "192.168.1.20:9000".into(),
        player: "Player name".into(),
        player_sub: "Kitchen".into(),
        volume: "Alarm start volume".into(),
        volume_sub: "35%".into(),
        clock: "Date and local time".into(),
        clock_sub: "Europe/Isle of Man · 24 h".into(),
        language: "Interface language".into(),
        language_sub: "English".into(),
        about: "About this alarm clock".into(),
        about_sub: "Versions, credits and licences".into(),
        ..Default::default()
    }
}

fn long_language() -> LanguageData {
    LanguageData {
        title: "Display language".into(),
        english: "English".into(),
        french: "Français".into(),
        selected: 0,
        note: "Applies immediately. The music server is not restarted.".into(),
    }
}

fn long_idle() -> IdleData {
    IdleData {
        title: "Turn off when nothing plays".into(),
        one_minute: "After one minute".into(),
        five_minutes: "After five minutes".into(),
        quarter_hour: "After fifteen minutes".into(),
        half_hour: "After thirty minutes".into(),
        one_hour: "After one hour".into(),
        never: "Never, always on".into(),
        selected: 1,
    }
}
