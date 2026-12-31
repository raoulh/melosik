//! The pages asked to LMS and not answered yet, one per screen: beside the orders, so that a
//! slow one holds no key.

use futures_util::future::AbortHandle;
use melosik_core::Ticket;

#[derive(Default)]
pub struct Pages {
    out: Vec<(Ticket, AbortHandle)>,
}

impl Pages {
    /// A page was sent. Gives the one the same screen no longer awaits, for the caller to answer.
    pub fn sent(&mut self, ticket: Ticket, request: AbortHandle) -> Option<Ticket> {
        let before = self.take(|t| t.lane == ticket.lane);
        self.out.push((ticket, request));
        before
    }

    /// Whether somebody waits for this answer.
    pub fn answered(&mut self, ticket: Ticket) -> bool {
        self.take(|t| t == ticket).is_some()
    }

    pub fn leave(&mut self, left: impl Fn(Ticket) -> bool) {
        while self.take(&left).is_some() {}
    }

    /// Forgets them all; gives their tickets.
    pub fn clear(&mut self) -> Vec<Ticket> {
        std::iter::from_fn(|| self.take(|_| true)).collect()
    }

    fn take(&mut self, which: impl Fn(Ticket) -> bool) -> Option<Ticket> {
        let at = self.out.iter().position(|(ticket, _)| which(*ticket))?;
        let (ticket, request) = self.out.remove(at);
        request.abort();
        Some(ticket)
    }
}

#[cfg(test)]
mod tests {
    use std::future::{Pending, pending};

    use futures_util::future::{Abortable, abortable};
    use melosik_core::Lane;

    use super::*;

    fn ticket(lane: Lane, seq: u64) -> Ticket {
        Ticket { lane, seq }
    }

    fn send(pages: &mut Pages, ticket: Ticket) -> (Abortable<Pending<()>>, Option<Ticket>) {
        let (request, handle) = abortable(pending());
        (request, pages.sent(ticket, handle))
    }

    #[test]
    fn a_screen_has_one_page_out_and_the_last_asked_wins() {
        let mut pages = Pages::default();
        let (first, before) = send(&mut pages, ticket(Lane::Browse, 1));
        assert_eq!(before, None);
        let (other, before) = send(&mut pages, ticket(Lane::Pick, 1));
        assert_eq!(before, None, "another screen");
        let (second, before) = send(&mut pages, ticket(Lane::Browse, 2));
        assert_eq!(before, Some(ticket(Lane::Browse, 1)));
        assert!(first.is_aborted());
        assert!(!other.is_aborted() && !second.is_aborted());
        assert!(!pages.answered(ticket(Lane::Browse, 1)), "given up");
        assert!(pages.answered(ticket(Lane::Browse, 2)));
        assert!(!pages.answered(ticket(Lane::Browse, 2)), "once");
    }

    #[test]
    fn a_page_left_is_given_up_and_the_others_stay() {
        let mut pages = Pages::default();
        let (browse, _) = send(&mut pages, ticket(Lane::Browse, 3));
        let (queue, _) = send(&mut pages, ticket(Lane::Queue, 3));
        pages.leave(|t| t.lane == Lane::Browse && t.seq <= 2);
        assert!(!browse.is_aborted(), "asked after the one left");
        pages.leave(|t| t.lane == Lane::Browse && t.seq <= 3);
        assert!(browse.is_aborted() && !queue.is_aborted());
        assert_eq!(pages.clear(), [ticket(Lane::Queue, 3)]);
        assert!(queue.is_aborted());
        assert_eq!(pages.clear(), []);
    }
}
