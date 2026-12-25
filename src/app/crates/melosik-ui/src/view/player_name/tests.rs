//! The states of the player name page.

use std::time::Duration;

use melosik_core::{LmsFailure, LmsReply, NotKept, Ticket, UiUpdate};

use super::*;
use crate::keyboard::keys::Key;
use crate::text::Lang;

const NOW: Duration = Duration::from_secs(50);

fn opened() -> Model {
    let mut m = Model::new(Lang::En, "lms");
    m.name_open();
    m
}

/// Types `text` then saves: the ticket of the request.
fn save(m: &mut Model, text: &str) -> Ticket {
    let keyboard = m.keyboard_mut().unwrap();
    for c in text.chars() {
        keyboard.press(Key::Char(c));
    }
    let keys = m.keyboard().unwrap().keys(Lang::En);
    let send = keys.iter().position(|k| k.key == Key::Send).unwrap();
    let Some(UiCommand::Lms(request)) = m.keyboard_press(send, Duration::ZERO) else {
        panic!("no request");
    };
    assert_eq!(request.action, LmsAction::Rename(text.trim().into()));
    request.ticket
}

fn answer(m: &mut Model, ticket: Ticket, result: Result<LmsReply, LmsFailure>) {
    m.apply(&UiUpdate::Answer(LmsAnswer { ticket, result }), NOW);
}

#[test]
fn a_name_goes_from_typing_to_saved() {
    let mut m = opened();
    assert_eq!(m.name_view(), NameData::default());
    let ticket = save(&mut m, " loft ");
    assert!(m.keyboard().is_none());
    assert_eq!(m.name_view().stage, NameStage::Saving);
    answer(&mut m, ticket, Ok(LmsReply::Done));
    assert!(m.name_view().done);
    assert_eq!(m.name.saved(NOW), Some("loft"));
    assert_eq!(m.name_hide_at(NOW), Some(NOW + SAVED));
    assert_eq!(m.name.saved(NOW + SAVED), None);
    assert_eq!(m.name_hide_at(NOW + SAVED), None);
}

#[test]
fn the_player_row_does_not_say_saved_under_the_banner() {
    let mut m = opened();
    let ticket = save(&mut m, "loft");
    answer(&mut m, ticket, Ok(LmsReply::Done));
    assert_eq!(m.settings_view(NOW).player_sub, "loft · Saved");
    let mut view = m.settings.clone();
    view.not_kept = Some(NotKept::Storage);
    m.apply(&UiUpdate::Settings(view.clone()), NOW);
    let row = m.settings_view(NOW);
    assert!(row.banner);
    assert_eq!(row.player_sub.as_str(), view.player_name);
    view.not_kept = None;
    m.apply(&UiUpdate::Settings(view), NOW);
    assert_eq!(m.settings_view(NOW).player_sub, "loft · Saved");
}

#[test]
fn every_failure_leaves_the_name_on_the_player_only() {
    for failure in [
        LmsFailure::NotConnected,
        LmsFailure::Busy,
        LmsFailure::Expired,
        LmsFailure::Failed("no".into()),
    ] {
        let mut m = opened();
        let ticket = save(&mut m, "loft");
        answer(&mut m, ticket, Err(failure));
        assert_eq!(m.name_view().stage, NameStage::Local);
        assert!(!m.name_view().done);
        assert_eq!(m.name.saved(NOW), None);
    }
}

#[test]
fn only_the_answer_to_the_last_rename_counts() {
    let mut m = opened();
    let first = save(&mut m, "loft");
    m.name_leave();
    m.name_open();
    let second = save(&mut m, "attic");
    answer(&mut m, first, Ok(LmsReply::Done));
    assert_eq!(m.name_view().stage, NameStage::Saving);
    assert!(!m.name_view().done);
    answer(&mut m, second, Ok(LmsReply::Done));
    assert_eq!(m.name.saved(NOW), Some("attic"));
}

#[test]
fn an_answer_or_a_refusal_after_leaving_changes_nothing() {
    let mut m = opened();
    let ticket = save(&mut m, "loft");
    m.name_leave();
    m.keyboard_refused();
    answer(&mut m, ticket, Ok(LmsReply::Done));
    assert_eq!(m.name_view(), NameData::default());
    assert_eq!(m.name.saved(NOW), None);
}

#[test]
fn opening_the_page_again_stops_saying_saved() {
    let mut m = opened();
    let ticket = save(&mut m, "loft");
    answer(&mut m, ticket, Ok(LmsReply::Done));
    m.name_open();
    assert_eq!(m.name.saved(NOW), None);
}
