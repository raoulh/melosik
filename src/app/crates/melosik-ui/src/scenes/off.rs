//! The player turned off, by day and in the three night themes, and the alarm that rings then.

use melosik_core::{AmbientView, Language, NightTheme, RingSound, Ringing, UiUpdate};

use super::{Art, Scene, WallClock, model, night::night, scene};
use crate::Page;
use crate::text::Lang;

/// Off over a playing track, which the view does not show.
fn off(ambient: AmbientView, theme: NightTheme, language: Language, alarm: bool) -> Vec<UiUpdate> {
    let mut updates = night(theme, language, alarm).to_vec();
    updates.pop();
    updates.push(UiUpdate::Ambient(ambient));
    updates
}

fn shown(name: &'static str, updates: &[UiUpdate]) -> Scene {
    let model = model(Lang::En, updates, true);
    scene(name, Page::Clock, model, Some(Art::Warm))
}

fn by_day(name: &'static str, language: Language, alarm: bool) -> Scene {
    let updates = off(AmbientView::OffDay, NightTheme::Amber, language, alarm);
    shown(name, &updates)
}

fn by_night(name: &'static str, theme: NightTheme, language: Language, alarm: bool) -> Scene {
    shown(name, &off(AmbientView::OffNight, theme, language, alarm))
}

fn ringing(name: &'static str) -> Scene {
    let (theme, language) = (NightTheme::Red, Language::English);
    let mut updates = off(AmbientView::OffNight, theme, language, true);
    let id = "1".into();
    let sound = RingSound::Server;
    updates.push(UiUpdate::AlarmRinging(Some(Ringing { id, sound })));
    shown(name, &updates)
}

/// The longest date of the two languages.
fn wednesday() -> WallClock {
    WallClock {
        weekday: 2,
        day: 30,
        month: 9,
        year: 2026,
        hour: 20,
        minute: 48,
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Language::{English, French};
    use NightTheme::{Amber, Red, White};
    vec![
        by_day("off-day", English, true),
        by_day("off-day-fr", French, true),
        by_day("off-day-no-alarm", English, false),
        by_day("off-day-no-alarm-fr", French, false),
        Scene {
            wall: wednesday(),
            ..by_day("off-day-long-date-fr", French, true)
        },
        by_night("off-night-amber", Amber, English, true),
        by_night("off-night-white", White, English, true),
        by_night("off-night-red", Red, English, true),
        by_night("off-night-amber-fr", Amber, French, true),
        by_night("off-night-white-fr", White, French, true),
        by_night("off-night-red-fr", Red, French, true),
        by_night("off-night-amber-no-alarm", Amber, English, false),
        by_night("off-night-white-no-alarm", White, English, false),
        by_night("off-night-red-no-alarm", Red, English, false),
        by_night("off-night-amber-no-alarm-fr", Amber, French, false),
        by_night("off-night-white-no-alarm-fr", White, French, false),
        by_night("off-night-red-no-alarm-fr", Red, French, false),
        ringing("off-night-red-ringing"),
    ]
}
