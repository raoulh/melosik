use std::time::Duration;

use melosik_core::{LmsReply, LmsRequest, Ticket, Track};

use super::*;

fn online() -> UiUpdate {
    UiUpdate::Connection(ConnectionState::Connected {
        version: "9.1.2".to_owned(),
    })
}

fn state(repeat: Repeat, shuffle: Shuffle) -> UiUpdate {
    UiUpdate::NowPlaying(NowPlaying {
        repeat: Some(repeat),
        shuffle: Some(shuffle),
        ..NowPlaying::default()
    })
}

/// Connected, repeat and shuffle off.
fn known() -> Modes {
    let mut m = Modes::default();
    m.apply(&online());
    m.apply(&state(Repeat::Off, Shuffle::Off));
    m
}

fn sent(request: Option<LmsRequest>) -> (Ticket, LmsAction) {
    let request = request.expect("no request");
    (request.ticket, request.action)
}

fn answer(ticket: Ticket, result: Result<LmsReply, LmsFailure>) -> LmsAnswer {
    LmsAnswer { ticket, result }
}

fn done(ticket: Ticket) -> LmsAnswer {
    answer(ticket, Ok(LmsReply::Done))
}

#[test]
fn the_value_shown_is_the_one_lms_gives() {
    let mut m = known();
    let (ticket, action) = sent(m.ask_repeat(Repeat::One));
    assert_eq!(action, LmsAction::SetRepeat(Repeat::One));
    assert_eq!(ticket.lane, Lane::Repeat);
    assert_eq!(m.repeat(), Some(Repeat::Off));
    assert!(m.repeat_waits());
    assert!(!m.shuffle_waits());

    m.answer(&done(ticket));
    assert_eq!(m.repeat(), Some(Repeat::Off), "taken is not yet there");
    assert!(m.repeat_waits());
    m.apply(&state(Repeat::Off, Shuffle::Off));
    assert!(m.repeat_waits(), "an older state confirms nothing");

    m.apply(&state(Repeat::One, Shuffle::Off));
    assert_eq!(m.repeat(), Some(Repeat::One));
    assert!(!m.repeat_waits());
    assert_eq!(m.take_failure(), None);
}

#[test]
fn a_shuffle_waits_for_the_player_state_too() {
    let mut m = known();
    let (ticket, action) = sent(m.ask_shuffle(Shuffle::Albums));
    assert_eq!(action, LmsAction::SetShuffle(Shuffle::Albums));
    assert_eq!(ticket.lane, Lane::Shuffle);
    m.answer(&done(ticket));
    assert_eq!(m.shuffle(), Some(Shuffle::Off));
    assert!(m.shuffle_waits());
    assert_eq!(m.wait(), None, "bounded by the queue");
    m.queue_waits(true);
    assert!(m.shuffle_waits());
    m.apply(&state(Repeat::Off, Shuffle::Albums));
    m.queue_waits(false);
    assert!(!m.shuffle_waits());
    assert_eq!(m.shuffle(), Some(Shuffle::Albums));
    assert_eq!(m.take_failure(), None);
}

#[test]
fn a_state_that_comes_before_the_answer_settles_the_change() {
    let mut m = known();
    let (ticket, _) = sent(m.ask_repeat(Repeat::All));
    m.apply(&state(Repeat::All, Shuffle::Off));
    assert!(!m.repeat_waits());
    m.answer(&done(ticket));
    assert!(!m.repeat_waits());
    m.answer(&answer(ticket, Err(LmsFailure::Expired)));
    assert_eq!(m.take_failure(), None, "it did happen");
}

#[test]
fn one_change_of_a_mode_at_a_time() {
    let mut m = known();
    assert!(m.ask_repeat(Repeat::One).is_some());
    assert!(m.ask_repeat(Repeat::All).is_none());
    assert!(
        m.ask_shuffle(Shuffle::Tracks).is_some(),
        "the other is free"
    );
    assert!(m.ask_shuffle(Shuffle::Off).is_none());
}

#[test]
fn nothing_is_asked_for_the_value_already_there_nor_from_an_unknown_one() {
    let mut m = known();
    assert!(m.ask_repeat(Repeat::Off).is_none());
    assert!(m.ask_shuffle(Shuffle::Off).is_none());
    m.apply(&UiUpdate::NowPlaying(NowPlaying::default()));
    assert_eq!((m.repeat(), m.shuffle()), (None, None));
    assert!(m.ask_repeat(Repeat::One).is_none());
    assert!(m.ask_shuffle(Shuffle::Tracks).is_none());
}

#[test]
fn a_refusal_ends_the_wait_and_keeps_the_old_value() {
    let mut m = known();
    let (repeat, _) = sent(m.ask_repeat(Repeat::One));
    let (shuffle, _) = sent(m.ask_shuffle(Shuffle::Tracks));
    m.answer(&answer(repeat, Err(LmsFailure::Expired)));
    assert!(!m.repeat_waits());
    assert_eq!(m.repeat(), Some(Repeat::Off));
    assert_eq!(
        m.take_failure(),
        Some(LmsFailure::Failed(LmsFailure::Expired.to_string()))
    );
    assert!(m.shuffle_waits());
    m.answer(&answer(shuffle, Err(LmsFailure::NotConnected)));
    assert!(!m.shuffle_waits());
    assert_eq!(m.take_failure(), Some(LmsFailure::NotConnected));
    assert_eq!(m.take_failure(), None, "said once");
}

#[test]
fn a_full_command_queue_lets_the_mode_be_asked_again() {
    let mut m = known();
    assert!(m.ask_repeat(Repeat::One).is_some());
    m.refused(Lane::Queue);
    assert!(m.repeat_waits());
    m.refused(Lane::Repeat);
    assert_eq!(m.take_failure(), Some(LmsFailure::Busy));
    assert!(m.ask_repeat(Repeat::One).is_some());
    assert!(m.ask_shuffle(Shuffle::Tracks).is_some());
    m.refused(Lane::Shuffle);
    assert_eq!(m.take_failure(), Some(LmsFailure::Busy));
    assert!(m.repeat_waits());
    assert!(m.ask_shuffle(Shuffle::Tracks).is_some());
}

#[test]
fn the_answer_to_an_older_change_says_nothing_of_the_new_one() {
    let mut m = known();
    let (old, _) = sent(m.ask_repeat(Repeat::One));
    m.overdue();
    assert!(m.take_failure().is_some());
    let (new, _) = sent(m.ask_repeat(Repeat::All));
    m.answer(&answer(old, Err(LmsFailure::Expired)));
    assert!(m.repeat_waits());
    assert_eq!(m.take_failure(), None);
    m.answer(&done(new));
    assert_eq!(m.wait().map(|(wait, _)| wait), Some(Wait::Playlist));
}

#[test]
fn the_wait_for_a_repeat_mode_is_bounded_at_each_step() {
    let mut m = known();
    assert_eq!(m.wait(), None);
    let (ticket, _) = sent(m.ask_repeat(Repeat::One));
    let (first, id) = m.wait().expect("a wait");
    assert_eq!(first, Wait::Answer);
    m.answer(&done(ticket));
    let (second, next) = m.wait().expect("a wait");
    assert_eq!(second, Wait::Playlist);
    assert_ne!(id, next, "timed anew");
    m.overdue();
    assert_eq!(m.wait(), None);
    assert_eq!(m.repeat(), Some(Repeat::Off));
    assert!(matches!(m.take_failure(), Some(LmsFailure::Failed(_))));
    m.overdue();
    assert_eq!(m.take_failure(), None);
}

#[test]
fn a_shuffle_the_queue_waits_no_more_for_was_not_taken() {
    let mut m = known();
    let (ticket, _) = sent(m.ask_shuffle(Shuffle::Tracks));
    m.answer(&done(ticket));
    m.apply(&state(Repeat::Off, Shuffle::Off));
    m.queue_waits(true);
    assert!(m.shuffle_waits());
    m.queue_waits(false);
    assert!(!m.shuffle_waits());
    assert_eq!(m.shuffle(), Some(Shuffle::Off));
    assert!(matches!(m.take_failure(), Some(LmsFailure::Failed(_))));
}

#[test]
fn a_lost_server_or_network_keeps_the_last_values_and_takes_no_change() {
    let mut m = known();
    m.apply(&state(Repeat::All, Shuffle::Tracks));
    let lost = UiUpdate::Connection(ConnectionState::Connecting);
    for (gone, back) in [
        (lost, online()),
        (UiUpdate::Network(false), UiUpdate::Network(true)),
    ] {
        m.apply(&gone);
        assert!(m.offline());
        assert_eq!(m.repeat(), Some(Repeat::All));
        assert_eq!(m.shuffle(), Some(Shuffle::Tracks));
        assert!(m.ask_repeat(Repeat::Off).is_none());
        assert!(m.ask_shuffle(Shuffle::Off).is_none());
        m.apply(&back);
        assert!(!m.offline());
    }
}

#[test]
fn another_server_has_its_own_modes() {
    let mut m = known();
    let (ticket, _) = sent(m.ask_repeat(Repeat::One));
    assert!(m.ask_shuffle(Shuffle::Tracks).is_some());
    m.apply(&UiUpdate::ServerChanged);
    assert_eq!((m.repeat(), m.shuffle()), (None, None));
    assert!(!m.repeat_waits() && !m.shuffle_waits());
    m.queue_waits(false);
    m.answer(&answer(ticket, Err(LmsFailure::NotConnected)));
    assert_eq!(m.take_failure(), None);
}

#[test]
fn a_radio_is_live_and_a_track_is_not() {
    let playing = |id, secs: Option<u64>| {
        UiUpdate::NowPlaying(NowPlaying {
            track: Some(Track {
                id: Some(id),
                duration: secs.map(Duration::from_secs),
                ..Track::default()
            }),
            ..NowPlaying::default()
        })
    };
    let mut m = Modes::default();
    m.apply(&playing(-7, None));
    assert!(m.live());
    m.apply(&playing(-7, Some(180)));
    assert!(!m.live());
    m.apply(&playing(-7, None));
    m.apply(&UiUpdate::ServerChanged);
    assert!(!m.live());
}
