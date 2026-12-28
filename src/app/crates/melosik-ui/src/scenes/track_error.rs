//! The banner of a track LMS cannot play, over the screens that have something where it goes.

use melosik_core::UiUpdate;

use super::{Scene, T};

const SHORT: Option<&str> = Some("Angel");
const LONG: Option<&str> =
    Some("Concerto pour piano et orchestre n° 2 en fa mineur, op. 21 : II. Larghetto");
const GREEK: Option<&str> = Some("Ελληνική μουσική");

const SHOWN: [(&str, &str, Option<&str>); 17] = [
    ("track-error-clock", "clock-day", SHORT),
    ("track-error-clock-fr", "clock-fr", LONG),
    ("track-error-clock-network", "clock-network-down", SHORT),
    ("track-error-now", "now-playing", SHORT),
    ("track-error-now-fr", "now-playing-fr", LONG),
    ("track-error-greek", "now-playing", GREEK),
    ("track-error-untitled", "now-playing", None),
    ("track-error-untitled-fr", "now-playing-fr", None),
    ("track-error-menu", "menu", SHORT),
    ("track-error-menu-fr", "menu-fr", LONG),
    ("track-error-list", "browse-albums-list", SHORT),
    ("track-error-queue", "queue", LONG),
    ("track-error-alarms-fr", "alarms-fr", SHORT),
    ("track-error-settings", "settings", SHORT),
    ("track-error-night-page", "night-page", SHORT),
    ("track-error-ringing", "ringing", SHORT),
    ("track-error-night", "night-amber", SHORT),
];

pub(super) fn all(from: &[Scene]) -> Vec<Scene> {
    SHOWN
        .into_iter()
        .filter_map(|(name, source, title)| {
            let mut scene = from.iter().find(|scene| scene.name == source)?.clone();
            scene.name = name;
            let title = title.map(Into::into);
            scene.model.apply(&UiUpdate::TrackError { title }, T);
            scene.at = T;
            Some(scene)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_track_error_scene_finds_the_screen_it_is_laid_over() {
        let scenes = super::super::all();
        for (name, source, _) in SHOWN {
            assert!(scenes.iter().any(|s| s.name == name), "{name}: {source}");
        }
    }
}
