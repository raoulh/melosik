//! The states of the tiles of the menu, in both languages.

use melosik_core::{Track, UiUpdate};

use super::{Art, Scene, alarm, model, now, retrying, scene, track};
use crate::Page;
use crate::text::Lang;

fn radio() -> Track {
    Track {
        // The server numbers a remote stream below zero.
        id: Some(-94_909_262_013_720),
        duration: None,
        url: Some("http://radio.example/fip".into()),
        ..track("California Soul", "FIP", "")
    }
}

fn long_title() -> Track {
    track(
        "The Great Gig in the Sky and the Other Side of the Moon (2011 Remastered Anniversary Edition)",
        "Afro Medusa",
        "Pasilda",
    )
}

fn open(name: &'static str, lang: Lang, updates: &[UiUpdate], art: Option<Art>) -> Scene {
    Scene {
        menu: true,
        ..scene(name, Page::Clock, model(lang, updates, art.is_some()), art)
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Lang::{En, Fr};
    let song = || now(Some(track("Pasilda", "Afro Medusa", "Pasilda")), 35);
    let nothing = |name, lang| open(name, lang, &[alarm(), now(None, 35)], None);
    let radio = |name, lang| open(name, lang, &[alarm(), now(Some(radio()), 35)], None);
    // The art stays known: nothing of it shows.
    let down = |name, lang, cause| open(name, lang, &[alarm(), song(), cause], Some(Art::Warm));
    let long = |name, lang| {
        let updates = [alarm(), now(Some(long_title()), 35)];
        open(name, lang, &updates, Some(Art::Light))
    };
    let no_alarm = |name, lang| open(name, lang, &[song()], Some(Art::Warm));
    vec![
        nothing("menu-nothing", En),
        nothing("menu-nothing-fr", Fr),
        radio("menu-radio", En),
        radio("menu-radio-fr", Fr),
        down("menu-unreachable", En, retrying()),
        down("menu-unreachable-fr", Fr, retrying()),
        down("menu-network-down", En, UiUpdate::Network(false)),
        down("menu-network-down-fr", Fr, UiUpdate::Network(false)),
        long("menu-long-title", En),
        long("menu-long-title-fr", Fr),
        no_alarm("menu-no-alarm", En),
        no_alarm("menu-no-alarm-fr", Fr),
    ]
}
