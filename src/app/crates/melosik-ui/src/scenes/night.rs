//! The night clock in its three themes, the alarm that rings over it, the Night theme page and
//! its preview.

use melosik_core::{
    AlarmDay, AmbientView, Language, NextAlarm, NightTheme, RingSound, Ringing, SettingsView,
    UiUpdate,
};

use super::{Art, Scene, model, now, scene, settings::posted, track, waveform};
use crate::text::Lang;
use crate::{NightPreviewData, NightThemeData, NightTint, Page};

/// Asleep over a playing track, which the night clock does not show.
pub(super) fn night(theme: NightTheme, language: Language, alarm: bool) -> [UiUpdate; 5] {
    let next = alarm.then(|| NextAlarm {
        hour: 6,
        minute: 45,
        day: AlarmDay::Today,
        source: "Radio Nova".into(),
        built_in: false,
    });
    [
        now(Some(track("Teardrop", "Massive Attack", "Mezzanine")), 35),
        waveform::levels(),
        UiUpdate::Settings(SettingsView {
            night_theme: theme,
            ..posted(language)
        }),
        UiUpdate::NextAlarm(next),
        UiUpdate::Ambient(AmbientView { asleep: true }),
    ]
}

fn asleep(name: &'static str, theme: NightTheme, language: Language, alarm: bool) -> Scene {
    let updates = night(theme, language, alarm);
    let model = model(Lang::En, &updates, true);
    scene(name, Page::Clock, model, Some(Art::Warm))
}

fn ringing(name: &'static str, theme: NightTheme, language: Language) -> Scene {
    let mut updates = night(theme, language, true).to_vec();
    let id = "1".into();
    let sound = RingSound::Server;
    updates.push(UiUpdate::AlarmRinging(Some(Ringing { id, sound })));
    let model = model(Lang::En, &updates, true);
    scene(name, Page::Clock, model, Some(Art::Warm))
}

fn choice(name: &'static str, theme: NightTheme, language: Language) -> Scene {
    let updates = [UiUpdate::Settings(SettingsView {
        night_theme: theme,
        ..posted(language)
    })];
    let model = model(Lang::En, &updates, true);
    scene(name, Page::NightTheme, model, Some(Art::Warm))
}

fn preview(name: &'static str, theme: NightTheme, language: Language, alarm: bool) -> Scene {
    let [now, waveform, settings, next, _] = night(theme, language, alarm);
    let mut model = model(Lang::En, &[now, waveform, settings, next], true);
    model.preview_open(theme);
    scene(name, Page::NightPreview, model, Some(Art::Warm))
}

fn long_preview() -> NightPreviewData {
    NightPreviewData {
        theme: NightTint::White,
        name: "Softly dimmed white".into(),
        use_label: "Use this night theme".into(),
        turns: 0,
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Language::{English, French};
    use NightTheme::{Amber, Red, White};
    vec![
        asleep("night-amber", Amber, English, true),
        asleep("night-white", White, English, true),
        asleep("night-red", Red, English, true),
        asleep("night-amber-fr", Amber, French, true),
        asleep("night-white-fr", White, French, true),
        asleep("night-red-fr", Red, French, true),
        asleep("night-amber-no-alarm", Amber, English, false),
        asleep("night-white-no-alarm", White, English, false),
        asleep("night-red-no-alarm", Red, English, false),
        asleep("night-amber-no-alarm-fr", Amber, French, false),
        asleep("night-white-no-alarm-fr", White, French, false),
        asleep("night-red-no-alarm-fr", Red, French, false),
        ringing("night-amber-ringing", Amber, English),
        ringing("night-white-ringing", White, English),
        ringing("night-red-ringing", Red, English),
        ringing("night-red-ringing-fr", Red, French),
        choice("night-theme", Amber, English),
        choice("night-theme-fr", Red, French),
        Scene {
            night_theme_text: Some(long_choice()),
            ..choice("night-theme-30", White, English)
        },
        preview("night-preview-amber", Amber, English, true),
        preview("night-preview-white", White, English, true),
        preview("night-preview-red", Red, English, true),
        preview("night-preview-amber-fr", Amber, French, true),
        preview("night-preview-white-fr", White, French, true),
        preview("night-preview-red-fr", Red, French, true),
        preview("night-preview-amber-no-alarm", Amber, English, false),
        Scene {
            night_preview_text: Some(long_preview()),
            ..preview("night-preview-30", White, English, true)
        },
    ]
}

/// Labels 30 % longer than the English ones.
fn long_choice() -> NightThemeData {
    NightThemeData {
        title: "Night display theme".into(),
        amber: "Warm amber".into(),
        white: "Softly dimmed white".into(),
        red: "Very dark red".into(),
        selected: NightTint::White,
        sample: "06:45".into(),
        note: "Tap on a theme to see it on the full screen.".into(),
    }
}
