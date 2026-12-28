//! A pending snooze: the Clock with and without a banner, and the night clock in its themes.

use melosik_core::{Language, NightTheme, SnoozeEnd, UiUpdate};

use super::{Art, Scene, T, alarm, model, network, night, scene, server};
use crate::text::Lang;
use crate::view::Model;
use crate::{ClockData, Page};

/// Eight minutes after the clock of the scenes.
const END: UiUpdate = UiUpdate::Snoozed(Some(SnoozeEnd {
    hour: 6,
    minute: 50,
}));

fn snoozed(mut model: Model) -> Model {
    model.apply(&END, T);
    model
}

fn asleep(name: &'static str, theme: NightTheme, language: Language) -> Scene {
    let model = model(Lang::En, &night::night(theme, language, true), true);
    scene(name, Page::Clock, snoozed(model), Some(Art::Warm))
}

fn long(name: &'static str, banner_title: &str, model: Model) -> Scene {
    Scene {
        clock_text: Some(ClockData {
            time: super::h24(22, 42),
            date: "Wednesday, September 30".into(),
            banner: !banner_title.is_empty(),
            banner_title: banner_title.into(),
            snoozed: true,
            snooze_line: "It rings again at 22:50 · in 1440 min".into(),
            // The longest of the catalog: its size carries no other glyphs.
            stop: "Arrêter".into(),
            stop_hold: "Press and hold this key".into(),
            ..Default::default()
        }),
        ..scene(name, Page::Clock, model, None)
    }
}

pub(super) fn all(playing: impl Fn(Lang) -> Model) -> Vec<Scene> {
    use Language::{English, French};
    use NightTheme::{Amber, Red, White};
    let down = |lang| {
        let updates = [
            alarm(),
            UiUpdate::Networks(network::searching()),
            UiUpdate::Network(false),
        ];
        snoozed(model(lang, &updates, false))
    };
    let alone = |lang| snoozed(server::alone(lang, server::counting()));
    let day = |name, model, art| scene(name, Page::Clock, model, art);
    let (en, fr) = (Lang::En, Lang::Fr);
    vec![
        day("clock-snooze", snoozed(playing(en)), Some(Art::Warm)),
        day("clock-snooze-fr", snoozed(playing(fr)), Some(Art::Warm)),
        day("clock-snooze-network-down", down(en), None),
        day("clock-snooze-network-down-fr", down(fr), None),
        day("clock-snooze-no-server", alone(en), None),
        day("clock-snooze-no-server-fr", alone(fr), None),
        long("clock-snooze-30", "", snoozed(playing(en))),
        long(
            "clock-snooze-network-down-30",
            "No network connection · the alarm still works",
            down(en),
        ),
        asleep("night-amber-snooze", Amber, English),
        asleep("night-white-snooze", White, English),
        asleep("night-red-snooze", Red, English),
        asleep("night-amber-snooze-fr", Amber, French),
        asleep("night-white-snooze-fr", White, French),
        asleep("night-red-snooze-fr", Red, French),
    ]
}
