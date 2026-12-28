//! The item menus asked to LMS, one at a time: it works on each to its end even when nobody
//! waits for it any more, and does nothing else meanwhile.

use melosik_core::{LmsAction, LmsRequest, Ticket};

#[derive(Default)]
pub struct ItemMenus {
    out: Option<Out>,
    waiting: Option<LmsRequest>,
}

struct Out {
    action: LmsAction,
    /// None: nobody waits for its answer any more.
    ticket: Option<Ticket>,
}

/// What a new request changes.
#[derive(Debug, PartialEq)]
pub struct Asked {
    /// To send now; None when the request waits for its turn, or for the one already out.
    pub send: Option<LmsRequest>,
    /// No longer awaited, for the caller to answer.
    pub given_up: Vec<Ticket>,
}

impl ItemMenus {
    pub fn ask(&mut self, request: LmsRequest) -> Asked {
        let mut given_up: Vec<Ticket> = self.waiting.take().map(|r| r.ticket).into_iter().collect();
        let send = match &mut self.out {
            None => {
                self.out = Some(Out {
                    action: request.action.clone(),
                    ticket: Some(request.ticket),
                });
                Some(request)
            }
            Some(out) if out.action == request.action => {
                given_up.extend(out.ticket.replace(request.ticket));
                None
            }
            Some(out) => {
                given_up.extend(out.ticket.take());
                self.waiting = Some(request);
                None
            }
        };
        Asked { send, given_up }
    }

    /// The one out is answered: who waits for it, if anyone still does.
    pub fn answered(&mut self) -> Option<Ticket> {
        self.out.take().and_then(|out| out.ticket)
    }

    /// The one whose turn it is, once none is out.
    pub fn next_turn(&mut self) -> Option<LmsRequest> {
        if self.out.is_some() {
            return None;
        }
        let request = self.waiting.take()?;
        self.ask(request).send
    }

    pub fn leave(&mut self, left: impl Fn(Ticket) -> bool) {
        if let Some(out) = &mut self.out {
            out.ticket.take_if(|t| left(*t));
        }
        self.waiting.take_if(|r| left(r.ticket));
    }

    /// Forgets both; gives those that somebody waited for.
    pub fn clear(&mut self) -> impl Iterator<Item = Ticket> + use<> {
        let out = self.answered();
        let waiting = self.waiting.take().map(|r| r.ticket);
        out.into_iter().chain(waiting)
    }
}

#[cfg(test)]
mod tests {
    use melosik_core::{Lane, MenuOf};

    use super::*;

    fn menu(seq: u64, track: i64) -> LmsRequest {
        LmsRequest {
            ticket: ticket(seq),
            action: LmsAction::ItemMenu(MenuOf::Queued { track, index: 0 }),
        }
    }

    fn ticket(seq: u64) -> Ticket {
        Ticket {
            lane: Lane::ItemMenu,
            seq,
        }
    }

    fn held(given_up: &[u64]) -> Asked {
        Asked {
            send: None,
            given_up: given_up.iter().copied().map(ticket).collect(),
        }
    }

    #[test]
    fn the_same_item_asked_again_takes_over_the_request_already_out() {
        let mut menus = ItemMenus::default();
        assert_eq!(menus.ask(menu(1, 7)).send, Some(menu(1, 7)));
        assert_eq!(menus.ask(menu(2, 7)), held(&[1]));
        assert!(menus.next_turn().is_none(), "one is out");
        assert_eq!(menus.answered(), Some(ticket(2)));
        assert!(menus.next_turn().is_none());
    }

    #[test]
    fn a_sheet_closed_and_opened_again_on_the_same_item_sends_nothing_more() {
        let mut menus = ItemMenus::default();
        menus.ask(menu(1, 7));
        menus.leave(|t| t.seq <= 1);
        assert_eq!(menus.ask(menu(2, 7)), held(&[]));
        assert_eq!(menus.answered(), Some(ticket(2)));
    }

    #[test]
    fn another_item_waits_its_turn_and_only_the_last_one_does() {
        let mut menus = ItemMenus::default();
        menus.ask(menu(1, 7));
        assert_eq!(menus.ask(menu(2, 8)), held(&[1]));
        assert_eq!(menus.ask(menu(3, 9)), held(&[2]));
        assert_eq!(menus.answered(), None, "the first is awaited by nobody");
        assert_eq!(menus.next_turn(), Some(menu(3, 9)));
        assert_eq!(menus.answered(), Some(ticket(3)));
    }

    #[test]
    fn back_to_the_first_item_waits_for_it_and_not_for_the_other() {
        let mut menus = ItemMenus::default();
        menus.ask(menu(1, 7));
        menus.ask(menu(2, 8));
        assert_eq!(menus.ask(menu(3, 7)), held(&[2]));
        assert_eq!(menus.answered(), Some(ticket(3)));
        assert!(menus.next_turn().is_none());
    }

    #[test]
    fn a_sheet_left_gives_its_turn_away() {
        let mut menus = ItemMenus::default();
        menus.ask(menu(1, 7));
        menus.ask(menu(2, 8));
        menus.leave(|t| t.seq < 2);
        assert!(menus.waiting.is_some());
        menus.leave(|t| t.seq <= 2);
        assert_eq!(menus.answered(), None);
        assert!(menus.next_turn().is_none());
    }

    #[test]
    fn a_session_given_up_answers_whoever_waits() {
        let mut menus = ItemMenus::default();
        menus.ask(menu(1, 7));
        assert_eq!(menus.clear().collect::<Vec<_>>(), [ticket(1)]);
        menus.ask(menu(2, 7));
        menus.ask(menu(3, 8));
        assert_eq!(menus.clear().collect::<Vec<_>>(), [ticket(3)]);
        assert_eq!(menus.ask(menu(4, 8)).send, Some(menu(4, 8)));
    }
}
