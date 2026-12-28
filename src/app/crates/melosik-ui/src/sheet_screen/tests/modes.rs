//! Repeat and shuffle on the window: the keys of the queue, the pill and its sheet, and what a
//! shuffle in flight holds.

use melosik_core::{ConnectionState, Lane, LmsAction, QueueSaved, Repeat, Shuffle, Tickets};

use super::queue::track_menu;
use super::stale::no_row_acts;
use super::*;
use crate::queue::tests::playing;
use crate::{ModeData, QueueState, render_capture};

const ALL: [u32; 5] = [0, 1, 2, 3, 4];
const MIXED: [u32; 5] = [0, 3, 1, 4, 2];

impl Rig {
    /// The Queue page of the tracks of [`ALL`], with both modes known.
    fn modes(repeat: Repeat, shuffle: Shuffle) -> Self {
        let rig = Self::queue(&ALL);
        rig.says_modes(repeat, shuffle, 1.0);
        rig
    }

    fn says_modes(&self, repeat: Repeat, shuffle: Shuffle, stamp: f64) {
        let np = NowPlaying {
            repeat: Some(repeat),
            shuffle: Some(shuffle),
            ..playing(0, 5, stamp)
        };
        self.screens.apply(&self.ui, &UiUpdate::NowPlaying(np));
    }

    /// The "Playback" sheet, up over Now Playing.
    fn playback(repeat: Repeat, shuffle: Shuffle) -> Self {
        let rig = Self::modes(repeat, shuffle);
        rig.playing(Some(0));
        rig.ui.invoke_now_modes();
        assert!(rig.ui.get_sheet_open());
        assert!(rig.ui.get_sheet().modes);
        rig.up();
        rig
    }

    /// The value shown, and whether the control is greyed.
    fn repeat(&self) -> (i32, bool) {
        shown(&self.ui.get_repeat_mode())
    }

    fn shuffle(&self) -> (i32, bool) {
        shown(&self.ui.get_shuffle_mode())
    }

    fn banner(&self) -> Option<String> {
        let data = self.ui.get_queue_data();
        data.banner.then(|| data.banner_title.into())
    }
}

fn shown(mode: &ModeData) -> (i32, bool) {
    assert!(mode.shown);
    (mode.value, mode.dim)
}

fn lost() -> Option<String> {
    Some("Couldn’t do that".into())
}

#[test]
fn a_shuffle_holds_every_row_until_its_order_is_read() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    assert!(!rig.ui.get_order_held());
    rig.ui.invoke_next_shuffle();
    let asked = rig.last();
    assert_eq!(asked.action, LmsAction::SetShuffle(Shuffle::Tracks));
    assert_eq!(asked.ticket.lane, Lane::Shuffle);
    assert!(rig.ui.get_order_held());
    assert_eq!(rig.shuffle(), (0, true), "the value stays that of LMS");
    assert_eq!(rig.repeat(), (0, false));
    no_row_acts(&rig);

    rig.answer(&asked, Ok(LmsReply::Done));
    assert_eq!(rig.shuffle(), (0, true));
    no_row_acts(&rig);

    rig.says_modes(Repeat::Off, Shuffle::Tracks, 2.0);
    assert_eq!(rig.shuffle().0, 1);
    assert!(!rig.third_plays());
    rig.reads(&MIXED);
    assert_eq!(rig.shuffle(), (1, false));
    assert!(!rig.ui.get_order_held());
    assert!(rig.third_plays());
    assert_eq!(rig.banner(), None);
}

#[test]
fn a_track_in_hand_or_being_moved_takes_no_shuffle() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    rig.row_menu(1, track_menu());
    rig.ui.invoke_sheet_key(2);
    rig.gone();
    assert!(rig.ui.get_queue_data().moving);
    let sent = rig.sent();
    rig.ui.invoke_next_shuffle();
    assert_eq!(rig.sent(), sent);
    assert!(rig.ui.get_order_held());

    rig.ui.invoke_queue_play(3);
    let moved = rig.last();
    assert!(matches!(moved.action, LmsAction::QueueMove { .. }));
    let sent = rig.sent();
    rig.ui.invoke_next_shuffle();
    rig.answer(&moved, Ok(LmsReply::Done));
    rig.ui.invoke_next_shuffle();
    assert_eq!(rig.sent(), sent);
    assert!(rig.ui.get_order_held());
    assert_eq!(
        rig.shuffle(),
        (0, false),
        "no change of the mode is under way"
    );
}

#[test]
fn a_removal_under_way_takes_no_shuffle() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    assert!(rig.swipe(2));
    rig.ui.invoke_queue_remove(2);
    assert_eq!(rig.last().action, LmsAction::QueueRemove(2));
    let sent = rig.sent();
    rig.ui.invoke_next_shuffle();
    rig.ui.invoke_set_shuffle(2);
    assert_eq!(rig.sent(), sent);
    rig.ui.invoke_next_repeat();
    assert_eq!(
        rig.last().action,
        LmsAction::SetRepeat(Repeat::One),
        "it names no track"
    );
}

#[test]
fn the_track_of_an_open_sheet_is_found_again_after_a_shuffle_made_elsewhere() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    rig.row_menu(3, track_menu());
    assert_eq!(rig.dims(), [false; 3]);
    rig.says_modes(Repeat::Off, Shuffle::Tracks, 2.0);
    assert_eq!(rig.dims(), [true; 3]);
    let sent = rig.sent();
    for key in 0..3 {
        rig.ui.invoke_sheet_key(key);
    }
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.sent(), sent);

    rig.reads(&MIXED);
    rig.gives_menu(3, 1);
    assert_eq!(rig.dims(), [false, true, false], "it plays next already");
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.last().action, LmsAction::QueueRemove(1));
}

#[test]
fn a_revealed_remove_does_nothing_once_the_shuffle_left() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    assert!(rig.swipe(2));
    rig.ui.invoke_next_shuffle();
    let sent = rig.sent();
    rig.ui.invoke_queue_remove(2);
    assert_eq!(rig.sent(), sent);
}

#[test]
fn a_second_touch_waits_for_the_value_of_the_first() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    let sent = rig.sent();
    rig.ui.invoke_next_shuffle();
    rig.ui.invoke_next_shuffle();
    assert_eq!(rig.sent(), sent + 1);
    rig.ui.invoke_next_repeat();
    rig.ui.invoke_next_repeat();
    assert_eq!(rig.sent(), sent + 2);
    let asked = rig.last();
    assert_eq!(asked.action, LmsAction::SetRepeat(Repeat::One));
    assert_eq!(rig.repeat(), (0, true));

    rig.says_modes(Repeat::One, Shuffle::Off, 1.0);
    rig.answer(&asked, Ok(LmsReply::Done));
    assert_eq!(rig.repeat(), (1, false));
    rig.ui.invoke_next_repeat();
    assert_eq!(rig.last().action, LmsAction::SetRepeat(Repeat::All));
}

#[test]
fn an_answer_lost_gives_the_keys_back_with_the_old_value() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Albums);
    rig.ui.invoke_next_shuffle();
    let asked = rig.last();
    assert_eq!(asked.action, LmsAction::SetShuffle(Shuffle::Off));
    rig.wait(Duration::from_secs(25));
    assert_eq!(rig.shuffle(), (2, false));
    assert_eq!(rig.banner(), lost());
    rig.answer(&asked, Ok(LmsReply::Done));
    assert_eq!(rig.shuffle(), (2, false), "a late answer teaches nothing");

    let rig = Rig::modes(Repeat::One, Shuffle::Off);
    rig.ui.invoke_next_repeat();
    rig.wait(Duration::from_secs(25));
    assert_eq!(rig.repeat(), (1, false));
    assert_eq!(rig.banner(), lost());
}

#[test]
fn a_change_lms_took_but_never_showed_is_given_up() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    rig.ui.invoke_next_repeat();
    rig.answer(&rig.last(), Ok(LmsReply::Done));
    assert_eq!(rig.repeat(), (0, true));
    rig.wait(Duration::from_secs(3));
    assert_eq!(rig.repeat(), (0, false));

    rig.ui.invoke_next_shuffle();
    rig.answer(&rig.last(), Ok(LmsReply::Done));
    rig.wait(Duration::from_secs(3));
    assert_eq!(rig.shuffle(), (0, false));
    assert_eq!(rig.banner(), lost());
}

#[test]
fn a_change_that_could_not_leave_is_told_and_holds_nothing() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    rig.sink.full.set(true);
    rig.ui.invoke_next_shuffle();
    assert_eq!(rig.banner(), lost());
    assert_eq!(rig.shuffle(), (0, false));
    assert!(!rig.ui.get_order_held());
    rig.sink.full.set(false);
    assert!(rig.third_plays());
}

#[test]
fn the_playback_sheet_stays_open_and_follows_lms() {
    let rig = Rig::playback(Repeat::Off, Shuffle::Tracks);
    rig.ui.invoke_set_repeat(2);
    let asked = rig.last();
    assert_eq!(asked.action, LmsAction::SetRepeat(Repeat::All));
    assert_eq!(rig.repeat(), (0, true));
    rig.answer(&asked, Ok(LmsReply::Done));
    rig.says_modes(Repeat::All, Shuffle::Tracks, 1.0);
    assert_eq!(rig.repeat(), (2, false));
    assert!(rig.ui.get_sheet_open());

    let sent = rig.sent();
    for at in [-1, 2, 3] {
        rig.ui.invoke_set_repeat(at);
    }
    rig.ui.invoke_set_shuffle(1);
    rig.ui.invoke_set_shuffle(9);
    assert_eq!(rig.sent(), sent, "the value it has, or none");

    rig.says_modes(Repeat::One, Shuffle::Albums, 2.0);
    assert_eq!((rig.repeat().0, rig.shuffle().0), (1, 2));
    assert!(rig.ui.get_sheet_open());
    rig.ui.invoke_sheet_close();
    rig.gone();
    assert_eq!(rig.toast(), None);
}

#[test]
fn a_refusal_is_told_over_the_playback_sheet() {
    let rig = Rig::playback(Repeat::Off, Shuffle::Tracks);
    rig.ui.invoke_set_shuffle(2);
    let refused = LmsFailure::Failed("no".into());
    rig.answer(&rig.last(), Err(refused));
    assert_eq!(rig.shuffle(), (1, false));
    assert!(rig.ui.get_sheet_open());
    let (title, _, error) = rig.toast().unwrap();
    assert_eq!((title.as_str(), error), ("Couldn’t do that", true));
    assert!(rig.ui.get_toast().above, "over the values it gives back");
}

#[test]
fn a_saved_playlist_is_told_clear_of_the_playback_sheet() {
    let rig = Rig::playback(Repeat::Off, Shuffle::Tracks);
    let shot = || {
        advance_clock(Duration::from_secs(1));
        render_capture(&rig.ui, 720, 720).unwrap().pixels
    };
    let sheet = 720 * (720 - 376);
    let before = shot();
    let ticket = Tickets::new(Lane::Playlist).issue();
    let result = Ok(LmsReply::QueueSaved(QueueSaved::Saved));
    rig.screens.answer(&rig.ui, LmsAnswer { ticket, result });
    let after = shot();
    assert_eq!(
        rig.toast(),
        Some(("Playlist saved".into(), String::new(), false))
    );
    assert!(rig.ui.get_sheet_open() && rig.ui.get_sheet().modes);
    assert!(before[..sheet] != after[..sheet], "the banner shows");
    assert!(before[sheet..] == after[sheet..], "it covers no segment");
}

#[test]
fn a_refusal_with_no_playback_sheet_is_told_at_its_usual_place() {
    let rig = Rig::playback(Repeat::Off, Shuffle::Tracks);
    rig.ui.invoke_set_shuffle(2);
    let asked = rig.last();
    rig.ui.invoke_sheet_close();
    rig.answer(&asked, Err(LmsFailure::Failed("no".into())));
    let toast = rig.ui.get_toast();
    assert!(toast.shown && !toast.above);
}

#[test]
fn the_playback_sheet_opens_over_no_other() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    rig.playing(Some(0));
    rig.ui.invoke_now_menu();
    rig.ui.invoke_now_modes();
    assert!(!rig.ui.get_sheet().modes);
}

#[test]
fn a_shuffle_from_now_playing_holds_the_menu_of_its_track() {
    let rig = Rig::playback(Repeat::Off, Shuffle::Off);
    rig.ui.invoke_set_shuffle(1);
    rig.answer(&rig.last(), Ok(LmsReply::Done));
    rig.ui.invoke_sheet_close();
    rig.gone();
    rig.ui.invoke_now_menu();
    assert!(rig.ui.get_sheet_open());
    rig.up();
    rig.gives_more(track_menu());
    assert_eq!(rig.row_dims(), [true, false], "the one that names an index");
    let sent = rig.sent();
    rig.ui.invoke_sheet_row(0);
    assert_eq!(rig.sent(), sent);
}

#[test]
fn a_radio_says_so_and_a_track_its_place() {
    let rig = Rig::modes(Repeat::Off, Shuffle::Off);
    let pill = rig.ui.get_pill();
    assert_eq!(
        (pill.shown, pill.live, &*pill.text),
        (true, false, "1 of 5")
    );
    let radio = NowPlaying {
        repeat: Some(Repeat::Off),
        shuffle: Some(Shuffle::Off),
        track: Some(Track {
            id: Some(-94_909_262_013_720),
            url: Some("http://radio/stream".into()),
            ..Track::default()
        }),
        ..playing(0, 1, 2.0)
    };
    rig.screens.apply(&rig.ui, &UiUpdate::NowPlaying(radio));
    let pill = rig.ui.get_pill();
    assert_eq!(
        (pill.shown, pill.live, &*pill.text),
        (true, true, "Live radio")
    );
}

#[test]
fn unknown_modes_show_no_control() {
    let rig = Rig::queue(&ALL);
    assert!(!rig.ui.get_pill().shown);
    assert!(!rig.ui.get_repeat_mode().shown);
    assert!(!rig.ui.get_shuffle_mode().shown);
    let sent = rig.sent();
    rig.ui.invoke_next_repeat();
    rig.ui.invoke_next_shuffle();
    assert_eq!(rig.sent(), sent);
    assert_eq!(rig.ui.get_queue_data().state, QueueState::Ready);
}

#[test]
fn a_server_or_a_network_lost_keeps_the_values_greyed() {
    let losses = [
        UiUpdate::Network(false),
        UiUpdate::Connection(ConnectionState::Connecting),
    ];
    for loss in losses {
        let rig = Rig::modes(Repeat::One, Shuffle::Albums);
        rig.screens.apply(&rig.ui, &loss);
        assert_eq!(rig.repeat(), (1, true));
        assert_eq!(rig.shuffle(), (2, true));
        let sent = rig.sent();
        rig.ui.invoke_next_repeat();
        rig.ui.invoke_next_shuffle();
        assert_eq!(rig.sent(), sent);
    }
}

#[test]
fn the_modes_follow_the_language() {
    let rig = Rig::modes(Repeat::All, Shuffle::Albums);
    let texts = |rig: &Rig| {
        let (repeat, shuffle) = (rig.ui.get_repeat_mode(), rig.ui.get_shuffle_mode());
        [
            rig.ui.get_pill().text,
            repeat.text,
            shuffle.text,
            rig.ui.get_modes_labels().one_track,
        ]
        .map(String::from)
    };
    let english = texts(&rig);
    let french = UiUpdate::Settings(SettingsView {
        language: Language::French,
        ..SettingsView::default()
    });
    rig.screens.apply(&rig.ui, &french);
    assert_eq!(rig.ui.get_pill().text, "1 sur 5");
    for (en, fr) in english.iter().zip(texts(&rig)) {
        assert_ne!(*en, fr);
    }
}
