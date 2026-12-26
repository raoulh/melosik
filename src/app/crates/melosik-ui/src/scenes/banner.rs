//! The volume banner over the screens that have something where it goes.

use melosik_core::UiUpdate;

use super::{Scene, T};

const SHOWN: [(&str, &str, u8); 12] = [
    ("volume-0", "clock-day", 0),
    ("volume-100", "now-playing", 100),
    ("volume-fr", "now-playing-fr", 42),
    ("volume-list", "browse-albums-list", 42),
    ("volume-alarms-fr", "alarms-fr", 42),
    ("volume-editor-fr", "alarm-edit-fr", 42),
    ("volume-ringing", "ringing", 42),
    ("volume-night-amber", "night-amber", 42),
    ("volume-night-white", "night-white", 42),
    ("volume-night-red", "night-red", 42),
    ("volume-night-red-ringing", "night-red-ringing", 42),
    ("volume-night-preview-amber", "night-preview-amber", 42),
];

pub(super) fn all(mut from: Vec<Scene>) -> Vec<Scene> {
    SHOWN
        .into_iter()
        .filter_map(|(name, source, volume)| {
            let at = from.iter().position(|scene| scene.name == source)?;
            let mut scene = from.swap_remove(at);
            scene.name = name;
            scene.model.apply(&UiUpdate::Volume(volume), T);
            scene.at = T;
            Some(scene)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_banner_scene_finds_the_screen_it_is_laid_over() {
        let scenes = all(super::super::all());
        assert_eq!(scenes.len(), SHOWN.len());
        for scene in scenes {
            assert!(
                scene.model.now_view(scene.at).volume_shown,
                "{}",
                scene.name
            );
        }
    }
}
