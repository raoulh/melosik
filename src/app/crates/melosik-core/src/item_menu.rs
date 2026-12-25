//! The menu LMS gives for one item, a row of Browse or a track of the queue:
//! docs/software/lms.md, "Menu of an item".

use std::borrow::Cow;
use std::collections::VecDeque;

use crate::{
    ActionKind, Lane, LmsAction, LmsAnswer, LmsFailure, LmsReply, LmsRequest, MENU_PAGE,
    MenuCommand, MenuItem, Ticket, Tickets, Track,
};

/// Runs awaiting their answer. The app's command queue holds 8 and one more is in flight; the
/// last slot is for the run about to be refused, which must not push out a live one.
const MAX_RUNS: usize = 10;

/// What a menu is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuOf {
    /// A Browse row, by its `more` command.
    Row(MenuCommand),
    /// A track of the queue at `index`; LMS answers with commands on that index.
    Queued { track: i64, index: u32 },
}

/// The actions the screens draw as keys, told by their command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KnownAction {
    Play,
    PlayNext,
    AddToEnd,
    /// Queue only.
    Remove,
}

impl MenuCommand {
    /// Tells an action by its command alone: its text is in the server's language.
    pub fn known_action(&self) -> Option<KnownAction> {
        let cmd: Vec<&str> = self.cmd.iter().map(String::as_str).collect();
        let verb = match cmd[..] {
            ["playlist", "jump", _] => return Some(KnownAction::Play),
            ["playlist", "move", _, _] => return Some(KnownAction::PlayNext),
            ["playlist", "delete", _] => return Some(KnownAction::Remove),
            ["playlistcontrol"] => self.params.iter().find(|(k, _)| k == "cmd")?.1.as_str(),
            // The favourites and the plugins: `<query> playlist play|insert|add`.
            [_, .., "playlist", verb] => verb,
            _ => return None,
        };
        match verb {
            "load" | "play" => Some(KnownAction::Play),
            "insert" => Some(KnownAction::PlayNext),
            "add" => Some(KnownAction::AddToEnd),
            _ => None,
        }
    }

    /// Names a track of the queue by its index: on a queue that changed, it acts on another one.
    pub fn names_an_index(&self) -> bool {
        let verb = self.cmd.get(1).map(String::as_str);
        let playlist = self.cmd.first().is_some_and(|c| c == "playlist");
        playlist && matches!(verb, Some("jump" | "move" | "delete"))
            || self.params.iter().any(|(k, _)| k == "playlist_index")
    }

    /// Whether the indexes read before it may name other tracks after it. A jump moves none.
    pub fn changes_the_queue(&self) -> bool {
        self.known_action().is_some() && self.cmd.get(1).is_none_or(|verb| verb != "jump")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemEntry {
    /// In the server's language.
    pub text: String,
    pub command: MenuCommand,
}

impl ItemEntry {
    /// Opens a list; otherwise it acts and its answer holds nothing to show.
    pub fn opens(&self) -> bool {
        self.command.paged
    }

    /// Adds the item to the favourites, which the screens draw apart. Removing it does not.
    pub fn saves_favorite(&self) -> bool {
        self.command.cmd == ["favorites", "add"]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ItemMenu {
    pub title: Option<String>,
    /// Each action at most once; one that LMS left out is absent.
    pub known: Vec<(KnownAction, MenuCommand)>,
    /// The other entries, in LMS order.
    pub entries: Vec<ItemEntry>,
}

impl ItemMenu {
    pub fn known(&self, action: KnownAction) -> Option<&MenuCommand> {
        self.known
            .iter()
            .find(|(k, _)| *k == action)
            .map(|(_, c)| c)
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty() && self.entries.is_empty()
    }
}

impl MenuItem {
    /// None: this row has no menu, or one that asks for a text first.
    pub fn menu(&self) -> Option<MenuOf> {
        self.actions
            .iter()
            .find(|(kind, command)| *kind == ActionKind::More && !command.needs_input())
            .map(|(_, command)| MenuOf::Row(command.clone()))
    }
}

impl Track {
    /// The menu of this track at `index` of the queue; None without an id to ask it by.
    pub fn menu(&self, index: u32) -> Option<MenuOf> {
        self.id.map(|track| MenuOf::Queued { track, index })
    }
}

/// The requests of the item menu, one menu open at a time. The menu and the commands run from
/// it have their own lane: closing a menu drops its answer, not the failure of a command.
#[derive(Debug)]
pub struct ItemMenuRequests {
    menus: Tickets,
    awaited: Option<Ticket>,
    runs: Tickets,
    running: VecDeque<Ticket>,
}

/// An answer still awaited.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemMenuAnswer<'a> {
    Menu(Result<&'a ItemMenu, Cow<'a, LmsFailure>>),
    Ran(Result<(), &'a LmsFailure>),
}

impl Default for ItemMenuRequests {
    fn default() -> Self {
        Self {
            menus: Tickets::new(Lane::ItemMenu),
            awaited: None,
            runs: Tickets::new(Lane::ItemRun),
            running: VecDeque::new(),
        }
    }
}

impl ItemMenuRequests {
    /// Opens a menu, or asks it again; the answer of the one before is no longer awaited.
    pub fn open(&mut self, of: MenuOf) -> LmsRequest {
        let ticket = self.menus.issue();
        self.awaited = Some(ticket);
        LmsRequest {
            ticket,
            action: LmsAction::ItemMenu(of),
        }
    }

    /// The request still awaited, for [`crate::UiCommand::DropItemMenu`]: LMS performs one
    /// command at a time, and the next key would wait for this one.
    #[must_use]
    pub fn close(&mut self) -> Option<Ticket> {
        self.awaited.take()
    }

    /// Runs a command that acts. One that opens a list goes to Browse, which pages it.
    pub fn run(&mut self, command: &MenuCommand) -> LmsRequest {
        let ticket = self.runs.issue();
        if self.running.len() == MAX_RUNS {
            self.running.pop_front();
        }
        self.running.push_back(ticket);
        LmsRequest {
            ticket,
            action: LmsAction::Menu {
                command: MenuCommand {
                    paged: false,
                    ..command.clone()
                },
                input: None,
                start: 0,
                count: MENU_PAGE,
            },
        }
    }

    /// The command queue did not take `request`: no answer will come for it.
    pub fn refused(&mut self, request: &LmsRequest) {
        self.awaited.take_if(|t| *t == request.ticket);
        self.running.retain(|t| *t != request.ticket);
    }

    /// The server is replaced: what it still answers to the runs says nothing of the new one.
    pub fn forget_runs(&mut self) {
        self.running.clear();
    }

    /// None: a late answer, or one that is not for the item menu. Each run is answered once.
    pub fn answer<'a>(&mut self, answer: &'a LmsAnswer) -> Option<ItemMenuAnswer<'a>> {
        if self.awaited.take_if(|t| *t == answer.ticket).is_some() {
            match &answer.result {
                Ok(LmsReply::ItemMenu(menu)) => Some(ItemMenuAnswer::Menu(Ok(menu))),
                // The request is over: without a failure the sheet would wait for ever.
                Ok(_) => Some(ItemMenuAnswer::Menu(Err(Cow::Owned(LmsFailure::Failed(
                    "the answer is not a menu".into(),
                ))))),
                Err(why) => Some(ItemMenuAnswer::Menu(Err(Cow::Borrowed(why)))),
            }
        } else if let Some(at) = self.running.iter().position(|t| *t == answer.ticket) {
            self.running.remove(at);
            Some(ItemMenuAnswer::Ran(answer.result.as_ref().map(|_| ())))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{INPUT, TAGGED_INPUT};

    fn command(paged: bool) -> MenuCommand {
        MenuCommand {
            cmd: vec!["albuminfo".into(), "items".into()],
            params: vec![("album_id".into(), "1".into())],
            paged,
            next_window: None,
        }
    }

    fn queued(index: u32) -> MenuOf {
        MenuOf::Queued { track: -7, index }
    }

    fn menu(title: &str) -> ItemMenu {
        ItemMenu {
            title: Some(title.into()),
            ..ItemMenu::default()
        }
    }

    fn reply(request: &LmsRequest, result: Result<LmsReply, LmsFailure>) -> LmsAnswer {
        LmsAnswer {
            ticket: request.ticket,
            result,
        }
    }

    #[test]
    fn a_row_has_a_menu_by_its_more_action_only() {
        let mut item = MenuItem {
            text: "Album".into(),
            actions: vec![(ActionKind::Go, command(true))],
            ..MenuItem::default()
        };
        assert_eq!(item.menu(), None);
        let more = MenuCommand {
            cmd: vec!["trackinfo".into(), "items".into()],
            ..command(true)
        };
        item.actions.push((ActionKind::More, more.clone()));
        assert_eq!(item.menu(), Some(MenuOf::Row(more.clone())));
        for marker in [INPUT, TAGGED_INPUT] {
            let mut asks = more.clone();
            asks.params.push(("search".into(), marker.into()));
            item.actions = vec![(ActionKind::More, asks)];
            assert_eq!(item.menu(), None, "{marker}");
        }
    }

    #[test]
    fn a_command_on_an_index_of_the_queue_is_told_from_the_others() {
        let of = |cmd: &[&str], params: &[(&str, &str)]| MenuCommand {
            cmd: cmd.iter().map(|c| (*c).to_owned()).collect(),
            params: params
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            ..MenuCommand::default()
        };
        for verb in ["jump", "move", "delete"] {
            assert!(of(&["playlist", verb, "3"], &[]).names_an_index(), "{verb}");
        }
        assert!(of(&["trackinfo", "items"], &[("playlist_index", "3")]).names_an_index());
        for cmd in [
            &["playlist", "clear"][..],
            &["playlistcontrol"],
            &["radios", "playlist", "delete"],
            &["playlist"],
            &[],
        ] {
            let command = of(cmd, &[("track_id", "3")]);
            assert!(!command.names_an_index(), "{cmd:?}");
        }
    }

    #[test]
    fn what_changes_the_queue_is_told_from_what_does_not() {
        let of = |cmd: &[&str], verb: &str| {
            let command = MenuCommand {
                cmd: cmd.iter().map(|c| (*c).to_owned()).collect(),
                params: vec![("cmd".to_owned(), verb.to_owned())],
                ..MenuCommand::default()
            };
            command.changes_the_queue()
        };
        for verb in ["load", "insert", "add"] {
            assert!(of(&["playlistcontrol"], verb), "{verb}");
        }
        assert!(of(&["playlist", "move", "3", "1"], ""));
        assert!(of(&["playlist", "delete", "3"], ""));
        assert!(of(&["radios", "playlist", "play"], ""));
        assert!(!of(&["playlist", "jump", "3"], ""));
        assert!(!of(&["favorites", "add"], ""));
        assert!(!of(&["trackinfo", "items"], ""));
    }

    #[test]
    fn a_queued_track_has_a_menu_by_its_id() {
        let mut track = Track::default();
        assert_eq!(track.menu(2), None);
        track.id = Some(-7);
        assert_eq!(track.menu(2), Some(queued(2)));
    }

    #[test]
    fn an_absent_action_is_none_and_a_menu_can_be_empty() {
        let mut m = menu("t");
        assert!(m.is_empty());
        m.known.push((KnownAction::Remove, command(false)));
        assert!(!m.is_empty());
        assert_eq!(m.known(KnownAction::Remove), Some(&command(false)));
        assert_eq!(m.known(KnownAction::Play), None);
        let mut m = menu("t");
        m.entries.push(ItemEntry {
            text: "More Info".into(),
            command: command(true),
        });
        assert!(!m.is_empty());
        assert!(m.entries[0].opens());
        m.entries[0].command.paged = false;
        assert!(!m.entries[0].opens());
        let entry = |cmd: [&str; 2]| ItemEntry {
            text: String::new(),
            command: MenuCommand {
                cmd: cmd.map(str::to_owned).to_vec(),
                ..command(false)
            },
        };
        assert!(entry(["favorites", "add"]).saves_favorite());
        assert!(!entry(["jivefavorites", "delete"]).saves_favorite());
        assert!(!entry(["favorites", "delete"]).saves_favorite());
    }

    #[test]
    fn opening_a_second_menu_drops_the_answer_of_the_first() {
        let mut r = ItemMenuRequests::default();
        let first = r.open(queued(1));
        assert_eq!(first.action, LmsAction::ItemMenu(queued(1)));
        let second = r.open(queued(2));
        let late = reply(&first, Ok(LmsReply::ItemMenu(menu("first"))));
        assert_eq!(r.answer(&late), None);
        let expected = menu("second");
        let current = reply(&second, Ok(LmsReply::ItemMenu(expected.clone())));
        assert_eq!(
            r.answer(&current),
            Some(ItemMenuAnswer::Menu(Ok(&expected)))
        );
    }

    #[test]
    fn closing_a_menu_drops_its_answer_and_its_failure() {
        let mut r = ItemMenuRequests::default();
        let asked = r.open(queued(1));
        assert_eq!(r.close(), Some(asked.ticket));
        assert_eq!(r.close(), None, "dropped once");
        let late = reply(&asked, Ok(LmsReply::ItemMenu(menu("late"))));
        assert_eq!(r.answer(&late), None);
        assert_eq!(r.answer(&reply(&asked, Err(LmsFailure::Expired))), None);
        let again = r.open(queued(1));
        assert_eq!(
            r.answer(&reply(&again, Err(LmsFailure::NotConnected))),
            Some(ItemMenuAnswer::Menu(Err(Cow::Owned(
                LmsFailure::NotConnected
            ))))
        );
        assert_eq!(r.close(), None, "answered: nothing to drop");
        let refused = r.open(queued(1));
        r.refused(&refused);
        assert_eq!(r.close(), None, "never sent: nothing to drop");
    }

    #[test]
    fn a_run_is_sent_unpaged_and_answered_after_the_menu_closed() {
        let mut r = ItemMenuRequests::default();
        r.open(queued(1));
        let run = r.run(&command(true));
        assert!(r.close().is_some_and(|t| t.lane == Lane::ItemMenu));
        match &run.action {
            LmsAction::Menu { command, input, .. } => {
                assert!(!command.paged);
                assert_eq!(command.params, [("album_id".into(), "1".into())]);
                assert_eq!(*input, None);
            }
            other => panic!("{other:?}"),
        }
        let done = reply(&run, Ok(LmsReply::Done));
        assert_eq!(r.answer(&done), Some(ItemMenuAnswer::Ran(Ok(()))));
        assert_eq!(r.answer(&done), None);
    }

    #[test]
    fn a_second_run_does_not_hide_the_failures_of_the_first() {
        let failure = LmsFailure::Failed("timeout".into());
        let ran = Some(ItemMenuAnswer::Ran(Err(&failure)));
        let mut r = ItemMenuRequests::default();
        let first = r.run(&command(false));
        let second = r.run(&command(false));
        assert_eq!(r.answer(&reply(&first, Err(failure.clone()))), ran);
        assert_eq!(
            r.answer(&reply(&second, Ok(LmsReply::Done))),
            Some(ItemMenuAnswer::Ran(Ok(())))
        );
        let first = r.run(&command(false));
        let second = r.run(&command(false));
        assert_eq!(r.answer(&reply(&first, Err(failure.clone()))), ran);
        assert_eq!(r.answer(&reply(&second, Err(failure.clone()))), ran);
        assert_eq!(r.answer(&reply(&second, Err(failure.clone()))), None);
    }

    #[test]
    fn the_runs_awaited_are_bounded() {
        let mut r = ItemMenuRequests::default();
        let runs: Vec<LmsRequest> = (0..=MAX_RUNS).map(|_| r.run(&command(false))).collect();
        assert_eq!(r.answer(&reply(&runs[0], Ok(LmsReply::Done))), None);
        for run in &runs[1..] {
            assert!(r.answer(&reply(run, Ok(LmsReply::Done))).is_some());
        }
    }

    #[test]
    fn a_forgotten_run_is_not_answered_and_the_next_one_is() {
        let mut r = ItemMenuRequests::default();
        let old = r.run(&command(false));
        r.forget_runs();
        let new = r.run(&command(false));
        assert_eq!(r.answer(&reply(&old, Ok(LmsReply::Done))), None);
        assert_eq!(
            r.answer(&reply(&new, Ok(LmsReply::Done))),
            Some(ItemMenuAnswer::Ran(Ok(())))
        );
    }

    #[test]
    fn a_refused_run_leaves_its_slot() {
        let mut r = ItemMenuRequests::default();
        let live: Vec<LmsRequest> = (1..MAX_RUNS).map(|_| r.run(&command(false))).collect();
        for _ in 0..2 {
            let refused = r.run(&command(false));
            r.refused(&refused);
            assert_eq!(r.answer(&reply(&refused, Ok(LmsReply::Done))), None);
        }
        for run in &live {
            assert!(r.answer(&reply(run, Ok(LmsReply::Done))).is_some());
        }
    }

    #[test]
    fn an_answer_of_another_kind_fails_and_one_of_another_lane_is_not_heard() {
        let mut r = ItemMenuRequests::default();
        let asked = r.open(queued(1));
        let done = reply(&asked, Ok(LmsReply::Done));
        let Some(ItemMenuAnswer::Menu(Err(why))) = r.answer(&done) else {
            panic!("no failure");
        };
        assert!(matches!(*why, LmsFailure::Failed(_)), "{why:?}");
        assert_eq!(r.close(), None, "still awaited");
        let mut browse = Tickets::new(Lane::Browse);
        let other = LmsAnswer {
            ticket: browse.issue(),
            result: Ok(LmsReply::Done),
        };
        assert_eq!(r.answer(&other), None);
    }
}
