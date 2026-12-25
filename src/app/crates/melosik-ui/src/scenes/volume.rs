//! The "Alarm volume" page over the editor and from Settings, and the editor of an alarm with
//! its own volume.

use melosik_core::{Language, SettingsView, UiUpdate};

use super::{Art, Scene, T, alarm_list, connected, model, retrying, scene};
use crate::text::Lang;
use crate::view::Model;
use crate::{Page, VolumeData};

const DEFAULT: u8 = 35;

/// The editor on the first alarm, which rings at `volume`.
fn editing(lang: Lang, volume: u8) -> Model {
    let mut list = alarm_list("Radio Nova", "Morning playlist");
    list[0].spec.volume = Some(volume);
    let updates = [
        connected(),
        UiUpdate::AlarmDefaultVolume(Some(DEFAULT)),
        UiUpdate::Alarms(list),
    ];
    let mut m = model(lang, &updates, false);
    m.editor_open(0);
    m
}

fn for_alarm(lang: Lang, volume: u8) -> Model {
    let mut m = editing(lang, volume);
    assert!(m.volume_open_alarm(), "an alarm with a volume");
    m
}

fn from_settings(language: Language, state: UiUpdate, volume: u8) -> Model {
    let view = SettingsView {
        language,
        waveform: true,
        ..Default::default()
    };
    let updates = [
        state,
        UiUpdate::Settings(view),
        UiUpdate::AlarmDefaultVolume(Some(volume)),
    ];
    let mut m = model(Lang::En, &updates, false);
    m.volume_open_default();
    m
}

/// The labels of the mockup's +30 % screens.
fn long(scene: Scene) -> Scene {
    Scene {
        volume_text: Some(VolumeData {
            title: "Alarm volume level".into(),
            default_label: "Use the default volume".into(),
            default_sub: "Same value as in Settings: 35%".into(),
            note: "Default value for every new alarm and for the built-in alarm sound.".into(),
            ..scene.model.volume_view(T)
        }),
        ..scene
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Page::{AlarmVolume, Alarms};
    let warm = Some(Art::Warm);
    let settings = |name, language, state| {
        let model = from_settings(language, state, DEFAULT);
        scene(name, AlarmVolume, model, None)
    };
    let settings_at = |name, volume| {
        let model = from_settings(Language::English, connected(), volume);
        scene(name, AlarmVolume, model, None)
    };
    let (en, fr) = (Language::English, Language::French);
    vec![
        scene("alarm-edit-own-volume", Alarms, editing(Lang::En, 45), warm),
        scene(
            "alarm-edit-own-volume-fr",
            Alarms,
            editing(Lang::Fr, 45),
            warm,
        ),
        scene("alarm-volume-own", Alarms, for_alarm(Lang::En, 45), warm),
        scene("alarm-volume-own-fr", Alarms, for_alarm(Lang::Fr, 45), warm),
        long(scene(
            "alarm-volume-own-30",
            Alarms,
            for_alarm(Lang::En, 45),
            None,
        )),
        scene(
            "alarm-volume-default",
            Alarms,
            for_alarm(Lang::En, 35),
            warm,
        ),
        scene(
            "alarm-volume-default-fr",
            Alarms,
            for_alarm(Lang::Fr, 35),
            warm,
        ),
        long(scene(
            "alarm-volume-default-30",
            Alarms,
            for_alarm(Lang::En, 35),
            None,
        )),
        // The widest value.
        scene(
            "alarm-volume-full-fr",
            Alarms,
            for_alarm(Lang::Fr, 100),
            None,
        ),
        scene("alarm-volume-empty", Alarms, for_alarm(Lang::En, 0), None),
        scene("alarm-volume-min", Alarms, for_alarm(Lang::En, 10), None),
        // Set from another controller: only "+" works.
        scene(
            "alarm-volume-under-min",
            Alarms,
            for_alarm(Lang::En, 6),
            None,
        ),
        settings("alarm-volume-settings", en, connected()),
        settings("alarm-volume-settings-fr", fr, connected()),
        long(settings("alarm-volume-settings-30", en, connected())),
        settings_at("alarm-volume-settings-empty", 0),
        settings_at("alarm-volume-settings-min", 10),
        settings_at("alarm-volume-settings-full", 100),
        settings("alarm-volume-unreachable", en, retrying()),
        settings("alarm-volume-unreachable-fr", fr, retrying()),
        settings("alarm-volume-network-down", en, UiUpdate::Network(false)),
    ]
}
