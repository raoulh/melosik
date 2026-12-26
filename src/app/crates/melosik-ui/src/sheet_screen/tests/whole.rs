//! The header of an opened list: from its keys to the banner, the queue and the page.

use super::queue::changed;
use super::stale::no_row_acts;
use super::*;
use crate::hold::wire_hold;
use crate::tests::delete::finger;
use crate::{ListAct, render_capture};

const ACTS: [ListAct; 3] = [ListAct::Play, ListAct::Shuffle, ListAct::Add];

fn of_album(cmd: &str, next_window: Option<&str>) -> MenuCommand {
    MenuCommand {
        params: vec![("cmd".into(), cmd.into()), ("album_id".into(), "7".into())],
        next_window: next_window.map(Into::into),
        ..command("playlistcontrol", false)
    }
}

/// An album LMS can play whole.
fn row() -> MenuItem {
    let mode = [("mode", "tracks"), ("album_id", "7")];
    let go = MenuCommand {
        params: mode.map(|(k, v)| (k.into(), v.into())).to_vec(),
        ..command("browselibrary items", true)
    };
    MenuItem {
        text: "Glass Harbour\nNils Vagen".into(),
        actions: vec![
            (ActionKind::Go, go),
            (ActionKind::Play, of_album("load", Some("nowPlaying"))),
            (ActionKind::Add, of_album("add", None)),
        ],
        ..MenuItem::default()
    }
}

impl Rig {
    /// On the page of the album, its tracks read.
    fn on_album(&self) {
        let sent = |rig: &Rig| rig.sink.sent.borrow().len();
        let from = sent(self);
        self.go(Page::Browse);
        self.settle(from, &[]);
        let from = sent(self);
        self.ui.invoke_browse_open_home(0);
        self.settle(from, &[row()]);
        let from = sent(self);
        self.ui.invoke_browse_open(0);
        self.settle(from, &[album(0), album(1)]);
        assert_eq!(self.ui.get_browse_rows().row_count(), 2);
    }

    /// The album over a queue of five, whose rows are known.
    fn over_a_queue() -> Self {
        let rig = Self::queue(&[0, 1, 2, 3, 4]);
        rig.on_album();
        rig
    }

    fn whole(&self, act: ListAct) -> LmsRequest {
        let sent = self.sent();
        self.ui.invoke_browse_whole(act);
        assert_eq!(self.sent(), sent + 1, "{act:?}");
        self.last()
    }

    fn sends_nothing(&self) {
        let sent = self.sent();
        for act in ACTS {
            self.ui.invoke_browse_whole(act);
        }
        assert_eq!(self.sent(), sent);
    }
}

/// The middle of the keys of an album without a cover, at scale 1.
const KEYS: [(ListAct, (f32, f32)); 3] = [
    (ListAct::Play, (300.0, 280.0)),
    (ListAct::Shuffle, (562.0, 280.0)),
    (ListAct::Add, (660.0, 280.0)),
];

/// As the binary runs it: from the finger to the page or to the banner.
#[test]
fn a_key_touched_acts_once_and_its_answer_reaches_the_screen() {
    for (act, key) in KEYS {
        for (result, title, page) in [
            (
                Ok(LmsReply::Done),
                (act == ListAct::Add).then_some("Added to end"),
                if act == ListAct::Add {
                    Page::Browse
                } else {
                    Page::NowPlaying
                },
            ),
            (
                Err(LmsFailure::Failed("no".into())),
                Some("Couldn’t do that"),
                Page::Browse,
            ),
            (Err(LmsFailure::Expired), Some("No response"), Page::Browse),
        ] {
            let rig = Rig::over_a_queue();
            let clock = rig.now.clone();
            wire_hold(&rig.ui, Rc::new(move || clock.get()));
            let touch = || {
                render_capture(&rig.ui, 720, 720).unwrap();
                finger(&rig.ui, 16, &[key]);
            };
            let sent = rig.sent();
            touch();
            assert_eq!(rig.sent(), sent + 1, "{act:?}");
            let asked = rig.last();
            touch();
            assert_eq!(rig.sent(), sent + 1, "{act:?} twice");
            assert_eq!(rig.toast(), None);

            let answer = UiUpdate::Answer(LmsAnswer {
                ticket: asked.ticket,
                result,
            });
            let mut model = rig.model.borrow_mut();
            rig.screens
                .update(&rig.ui, &mut model, answer, rig.now.get());
            drop(model);
            rig.ui.invoke_end_slide();
            let said = rig.toast().map(|t| t.0);
            assert_eq!(said.as_deref(), title, "{act:?}");
            assert_eq!(rig.ui.get_page(), page, "{act:?}");
        }
    }
}

fn banner(title: &str, error: bool) -> Option<(String, String, bool)> {
    Some((title.into(), String::new(), error))
}

#[test]
fn play_all_goes_to_what_plays() {
    for (act, action) in [
        (
            ListAct::Play,
            LmsAction::Menu {
                command: of_album("load", Some("nowPlaying")),
                input: None,
                start: 0,
                count: 0,
            },
        ),
        (
            ListAct::Shuffle,
            LmsAction::PlayShuffled(of_album("load", Some("nowPlaying"))),
        ),
    ] {
        let rig = Rig::over_a_queue();
        let asked = rig.whole(act);
        assert_eq!(asked.action, action);
        rig.sends_nothing();
        rig.answer(&asked, Ok(LmsReply::Done));
        rig.ui.invoke_end_slide();
        assert_eq!(rig.ui.get_page(), Page::NowPlaying);
        assert_eq!(rig.toast(), None);
    }
}

#[test]
fn add_to_end_stays_and_says_so() {
    let rig = Rig::over_a_queue();
    let asked = rig.whole(ListAct::Add);
    assert_eq!(rig.toast(), None, "nothing is said before the answer");
    rig.answer(&asked, Ok(LmsReply::Done));
    assert_eq!(rig.toast(), banner("Added to end", false));
    assert_eq!(rig.ui.get_page(), Page::Browse);
    assert_eq!(rig.ui.get_browse_rows().row_count(), 2);
    rig.wait(Duration::from_secs(2));
    assert_eq!(rig.toast(), None);
    rig.whole(ListAct::Add);
}

#[test]
fn what_fails_is_said_and_the_list_stays() {
    let refused = || Err(LmsFailure::Failed("no".into()));
    for (act, result, title) in [
        (ListAct::Play, refused(), "Couldn’t do that"),
        (ListAct::Shuffle, refused(), "Couldn’t do that"),
        (ListAct::Add, refused(), "Couldn’t do that"),
        // It plays, in its own order.
        (ListAct::Shuffle, Ok(LmsReply::InOrder), "Couldn’t do that"),
        (ListAct::Play, Err(LmsFailure::Expired), "No response"),
    ] {
        let rig = Rig::over_a_queue();
        let asked = rig.whole(act);
        rig.answer(&asked, result);
        assert_eq!(rig.toast(), banner(title, true), "{act:?}");
        assert_eq!(rig.ui.get_page(), Page::Browse);
        assert_eq!(rig.ui.get_browse_data().banner_title, "");
        assert_eq!(rig.ui.get_browse_rows().row_count(), 2);
        rig.whole(act);
    }
}

#[test]
fn a_key_nothing_can_carry_says_so_at_once() {
    for act in ACTS {
        let rig = Rig::over_a_queue();
        rig.sink.full.set(true);
        rig.ui.invoke_browse_whole(act);
        assert_eq!(rig.toast(), banner("Couldn’t do that", true), "{act:?}");
        rig.sink.full.set(false);
        rig.whole(act);
    }
}

/// The rows of the queue keep their old indexes until LMS says what it became.
#[test]
fn the_queue_names_no_row_before_the_new_list() {
    for act in ACTS {
        let rig = Rig::over_a_queue();
        let asked = rig.whole(act);
        rig.go(Page::Queue);
        rig.reads_ahead(&[0, 1, 2, 3, 4]);
        no_row_acts(&rig);
        rig.answer(&asked, Ok(LmsReply::Done));
        no_row_acts(&rig);
        assert_ne!(rig.toast(), changed());
        rig.says(&[5, 6, 7], 2.0);
        rig.reads(&[5, 6, 7]);
        assert!(rig.third_plays(), "{act:?}");
    }
}

#[test]
fn without_the_server_no_key_sends_anything() {
    let rig = Rig::over_a_queue();
    let lost = UiUpdate::Connection(ConnectionState::Disconnected);
    rig.screens.apply(&rig.ui, &lost);
    rig.sends_nothing();
    assert_eq!(rig.toast(), None);
}
