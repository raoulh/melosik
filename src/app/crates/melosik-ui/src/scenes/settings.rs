//! The Settings and Language screens, and Now Playing with the waveform off.

use std::time::Duration;

use melosik_core::{
    ConnectionState, IdleDelay, Language, NightTheme, NotKept, ServerAddress, SettingsView,
    UiUpdate,
};

use super::{Art, Scene, connected, model, now, scene, track, waveform};
use crate::text::Lang;
use crate::{LanguageData, Page, SettingsData};

/// What the settings task posts for a player that follows a server.
pub(super) fn posted(language: Language) -> SettingsView {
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
    let en = || posted(Language::English);
    let fr = || posted(Language::French);
    let not_kept = |view| SettingsView {
        not_kept: Some(NotKept::Storage),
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
        night: "Night display theme".into(),
        night_sub: "Softly dimmed white".into(),
        waveform: "Playback progress waveform".into(),
        waveform_sub: "Plain bar when the waveform is off".into(),
        waveform_on: true,
        server: "Lyrion Music Server".into(),
        server_sub: "192.168.1.20:9000".into(),
        player: "Player name".into(),
        player_sub: "Kitchen".into(),
        volume: "Alarm start volume".into(),
        volume_sub: "35%".into(),
        language: "Interface language".into(),
        language_sub: "English".into(),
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
