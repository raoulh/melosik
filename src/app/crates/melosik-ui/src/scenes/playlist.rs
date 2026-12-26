//! The page that names the playlist the queue is saved as, up to its answers.

use std::time::Duration;

use melosik_core::{LmsAnswer, LmsFailure, LmsReply, LmsRequest, QueueSaved, UiCommand, UiUpdate};

use super::{Art, Scene, T, connected, keyboard, model, scene};
use crate::Page;
use crate::keyboard::keys::Key;
use crate::text::Lang;
use crate::view::Model;

const LONGEST: &str = "Sunday morning with the windows open and the coffee on";
const LONG_FR: &str = "Dimanche matin les fenêtres ouvertes et le café";

fn typed(lang: Lang, text: &str) -> Model {
    let updates = [connected(), UiUpdate::Settings(keyboard::posted(lang))];
    let mut m = model(lang, &updates, true);
    m.playlist_open();
    if let Some(keyboard) = m.keyboard_mut() {
        for c in text.chars() {
            keyboard.press(Key::Char(c));
        }
    }
    m
}

fn short(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Sunday morning",
        Lang::Fr => "Dimanche matin",
    }
}

fn sent(lang: Lang, text: &str) -> (Model, Option<UiCommand>) {
    let mut m = typed(lang, text);
    let send = m
        .keyboard()
        .and_then(|k| k.keys(lang).iter().position(|k| k.key == Key::Send));
    let request = send.and_then(|index| m.keyboard_press(index, Duration::ZERO));
    (m, request)
}

fn answered(lang: Lang, text: &str, result: Result<QueueSaved, LmsFailure>) -> Model {
    let (mut m, request) = sent(lang, text);
    if let Some(UiCommand::Lms(LmsRequest { ticket, .. })) = request {
        let result = result.map(LmsReply::QueueSaved);
        m.apply(&UiUpdate::Answer(LmsAnswer { ticket, result }), T);
    }
    m
}

pub(super) fn all() -> Vec<Scene> {
    use Lang::{En, Fr};
    let page = |name, model| scene(name, Page::PlaylistName, model, Some(Art::Warm));
    let said = |name, lang, saved| page(name, answered(lang, short(lang), Ok(saved)));
    let failed = |name, lang, failure| page(name, answered(lang, short(lang), Err(failure)));
    let refused = || LmsFailure::Failed("database is locked".into());
    vec![
        page("playlist-empty", typed(En, "")),
        page("playlist-empty-fr", typed(Fr, "")),
        page("playlist-filled", typed(En, short(En))),
        page("playlist-filled-fr", typed(Fr, short(Fr))),
        page("playlist-filled-long", typed(En, LONGEST)),
        page("playlist-waiting", sent(En, short(En)).0),
        page("playlist-waiting-fr", sent(Fr, short(Fr)).0),
        said("playlist-no-folder", En, QueueSaved::NoFolder),
        said("playlist-no-folder-fr", Fr, QueueSaved::NoFolder),
        page(
            "playlist-no-folder-long-fr",
            answered(Fr, LONG_FR, Ok(QueueSaved::NoFolder)),
        ),
        said("playlist-scanning", En, QueueSaved::Scanning),
        said("playlist-scanning-fr", Fr, QueueSaved::Scanning),
        said("playlist-not-written", En, QueueSaved::NotWritten),
        said("playlist-not-written-fr", Fr, QueueSaved::NotWritten),
        failed("playlist-server-down", En, LmsFailure::NotConnected),
        failed("playlist-server-down-fr", Fr, LmsFailure::NotConnected),
        failed("playlist-refused", En, refused()),
        failed("playlist-refused-fr", Fr, refused()),
        said("playlist-replace", En, QueueSaved::Exists),
        said("playlist-replace-fr", Fr, QueueSaved::Exists),
    ]
}
