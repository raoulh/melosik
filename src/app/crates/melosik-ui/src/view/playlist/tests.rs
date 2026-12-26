//! The states of the playlist name page.

use std::time::Duration;

use melosik_core::{Ticket, UiUpdate};

use super::*;
use crate::Page;
use crate::keyboard::keys::Key;
use crate::text::Lang;

const NOW: Duration = Duration::from_secs(50);

fn opened() -> Model {
    let mut m = Model::new(Lang::En, "lms");
    m.playlist_open();
    m
}

fn type_in(m: &mut Model, text: &str) {
    for c in text.chars() {
        m.keyboard_mut().unwrap().press(Key::Char(c));
    }
}

fn press_save(m: &mut Model) -> Option<UiCommand> {
    let keys = m.keyboard().unwrap().keys(Lang::En);
    let send = keys.iter().position(|k| k.key == Key::Send).unwrap();
    m.keyboard_press(send, NOW)
}

/// The ticket of a save, and whether it replaces.
fn asked(command: Option<UiCommand>, name: &str) -> (Ticket, bool) {
    let Some(UiCommand::Lms(LmsRequest {
        ticket,
        action: LmsAction::QueueSave {
            name: sent,
            replace,
        },
    })) = command
    else {
        panic!("{command:?}");
    };
    assert_eq!(sent, name);
    (ticket, replace)
}

fn save(m: &mut Model, text: &str) -> Ticket {
    type_in(m, text);
    let (ticket, replace) = asked(press_save(m), text.trim());
    assert!(!replace, "nothing is replaced unasked");
    ticket
}

fn answer(m: &mut Model, ticket: Ticket, result: Result<LmsReply, LmsFailure>) {
    let redraw = m.apply(&UiUpdate::Answer(LmsAnswer { ticket, result }), NOW);
    assert!(redraw, "the page is drawn again");
}

fn said(m: &mut Model, ticket: Ticket, saved: QueueSaved) {
    answer(m, ticket, Ok(LmsReply::QueueSaved(saved)));
}

fn text(m: &Model) -> &str {
    m.keyboard().unwrap().field().text()
}

fn note(m: &Model) -> Option<Label> {
    m.keyboard().unwrap().note()
}

#[test]
fn the_page_opens_on_an_empty_field() {
    let mut m = opened();
    assert_eq!(text(&m), "");
    assert_eq!(m.keyboard_page(), Page::PlaylistName);
    assert_eq!(m.keyboard_placeholder(), "Playlist name");
    assert!(m.keyboard_knob());
    assert!(press_save(&mut m).is_none());
    m.playlist_leave();
    assert!(m.keyboard().is_none());
}

#[test]
fn a_name_goes_from_typing_to_saved() {
    let mut m = opened();
    let ticket = save(&mut m, " loft ");
    assert!(!m.playlist_saved());
    assert!(!m.keyboard().unwrap().can_send(), "one save at a time");
    assert!(press_save(&mut m).is_none());
    type_in(&mut m, "x");
    assert_eq!(text(&m), " loft ", "the name sent is the one shown");
    said(&mut m, ticket, QueueSaved::Saved);
    assert!(m.playlist_saved());
    assert_eq!(text(&m), " loft ");
    m.playlist_leave();
    assert!(!m.playlist_saved());
}

#[test]
fn a_name_that_exists_is_replaced_once_confirmed() {
    let mut m = opened();
    assert_eq!(m.playlist_confirm(), ConfirmData::default());
    let ticket = save(&mut m, "a/b ");
    said(&mut m, ticket, QueueSaved::Exists);
    let confirm = m.playlist_confirm();
    assert!(confirm.open);
    assert_eq!(confirm.title, "Replace this playlist?");
    assert_eq!(confirm.detail, "a b", "the name of the server");
    assert_eq!((&*confirm.cancel, &*confirm.ok), ("Cancel", "Replace"));
    assert!(!confirm.ok_dim);
    assert!(!m.keyboard_knob(), "the keyboard is covered");
    let (ticket, replace) = asked(m.playlist_replace(), "a/b");
    assert!(replace);
    assert_eq!(m.playlist_confirm(), ConfirmData::default());
    assert!(!m.keyboard().unwrap().can_send());
    said(&mut m, ticket, QueueSaved::Saved);
    assert!(m.playlist_saved());
}

#[test]
fn a_replacement_is_sent_from_the_confirmation_only() {
    let mut m = opened();
    assert!(m.playlist_replace().is_none());
    save(&mut m, "loft");
    assert!(m.playlist_replace().is_none());
    m.playlist_cancel();
    assert!(!m.keyboard().unwrap().can_send(), "the save goes on");
}

#[test]
fn cancel_comes_back_to_the_text() {
    let mut m = opened();
    let ticket = save(&mut m, "loft");
    said(&mut m, ticket, QueueSaved::Exists);
    m.playlist_cancel();
    assert!(!m.playlist_confirm().open);
    assert_eq!((text(&m), note(&m)), ("loft", None));
    let ticket = save_again(&mut m, "s");
    said(&mut m, ticket, QueueSaved::Saved);
    assert!(m.playlist_saved());
}

#[test]
fn another_server_closes_the_question_and_keeps_the_text() {
    let mut m = opened();
    let ticket = save(&mut m, "loft");
    said(&mut m, ticket, QueueSaved::Exists);
    m.apply(&UiUpdate::ServerChanged, NOW);
    assert!(m.playlist_replace().is_none());
    assert!(!m.playlist_confirm().open);
    assert_eq!((text(&m), note(&m)), ("loft", None));
    let (_, replace) = asked(press_save(&mut m), "loft");
    assert!(!replace);
}

/// Adds `more` to what is typed, then saves.
fn save_again(m: &mut Model, more: &str) -> Ticket {
    type_in(m, more);
    let whole = text(m).trim().to_owned();
    let (ticket, replace) = asked(press_save(m), &whole);
    assert!(!replace);
    ticket
}

#[test]
fn every_failure_keeps_the_text_and_says_why() {
    let saved = |s| Ok(LmsReply::QueueSaved(s));
    for (result, why) in [
        (saved(QueueSaved::NoFolder), Label::NoPlaylistFolder),
        (saved(QueueSaved::Scanning), Label::ScanRunning),
        (saved(QueueSaved::NotWritten), Label::ServerCannotWrite),
        (Err(LmsFailure::NotConnected), Label::ServerUnreachable),
        (Err(LmsFailure::Expired), Label::ServerUnreachable),
        (Err(LmsFailure::Busy), Label::NotSaved),
        (Err(LmsFailure::Failed("no".into())), Label::NotSaved),
    ] {
        let mut m = opened();
        let ticket = save(&mut m, "loft");
        answer(&mut m, ticket, result);
        assert!(!m.playlist_saved());
        assert_eq!((text(&m), note(&m)), ("loft", Some(why)));
        let ticket = save_again(&mut m, "");
        assert_eq!(note(&m), None, "sent again as it is");
        said(&mut m, ticket, QueueSaved::Scanning);
        type_in(&mut m, "s");
        assert_eq!(note(&m), None, "it was about the other name");
    }
}

#[test]
fn a_full_queue_says_that_nothing_was_saved() {
    let mut m = opened();
    m.keyboard_refused();
    assert_eq!(note(&m), None);
    let ticket = save(&mut m, "loft");
    said(&mut m, ticket, QueueSaved::Exists);
    m.playlist_replace().unwrap();
    m.playlist_refused();
    assert_eq!(note(&m), Some(Label::NotSaved));
    assert_eq!(text(&m), "loft");
}

#[test]
fn only_the_answer_to_the_last_save_counts() {
    let mut m = opened();
    let first = save(&mut m, "loft");
    m.playlist_leave();
    m.playlist_open();
    said(&mut m, first, QueueSaved::Saved);
    assert!(!m.playlist_saved(), "nothing is sent for this page yet");
    let second = save(&mut m, "attic");
    said(&mut m, first, QueueSaved::Exists);
    assert!(!m.playlist_confirm().open);
    said(&mut m, second, QueueSaved::Exists);
    assert_eq!(m.playlist_confirm().detail, "attic");
}

#[test]
fn an_answer_or_a_refusal_after_leaving_changes_nothing() {
    let mut m = opened();
    let ticket = save(&mut m, "loft");
    m.playlist_leave();
    m.keyboard_refused();
    m.playlist_cancel();
    said(&mut m, ticket, QueueSaved::Exists);
    assert!(m.keyboard().is_none());
    assert_eq!(m.playlist_confirm(), ConfirmData::default());
    assert!(m.playlist_replace().is_none());
}
