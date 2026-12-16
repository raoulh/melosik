/// Issues a ticket per request and accepts only the answer to the latest one: a page that arrives
/// after the user moved on, or a status read older than the last event, is dropped.
#[derive(Debug, Default)]
pub struct Latest {
    current: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

impl Latest {
    /// Starts a request, replacing any request still in flight.
    pub fn begin(&mut self) -> Ticket {
        self.current = self.current.wrapping_add(1);
        Ticket(self.current)
    }

    /// Cancels the request in flight without starting another.
    pub fn cancel(&mut self) {
        self.current = self.current.wrapping_add(1);
    }

    pub fn accepts(&self, ticket: Ticket) -> bool {
        ticket.0 == self.current
    }

    /// Takes `value` only if `ticket` is still the latest request.
    pub fn apply<T>(&self, ticket: Ticket, value: T, state: &mut T) -> bool {
        let ok = self.accepts(ticket);
        if ok {
            *state = value;
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_after_replacement_does_not_change_state() {
        let mut latest = Latest::default();
        let mut state = "home";
        let first = latest.begin();
        let second = latest.begin();
        assert!(!latest.apply(first, "albums", &mut state));
        assert_eq!(state, "home");
        assert!(latest.apply(second, "radios", &mut state));
        assert_eq!(state, "radios");
    }

    #[test]
    fn response_after_cancel_does_not_change_state() {
        let mut latest = Latest::default();
        let mut state = 1;
        let ticket = latest.begin();
        latest.cancel();
        assert!(!latest.apply(ticket, 2, &mut state));
        assert_eq!(state, 1);
        assert!(!latest.accepts(ticket));
    }
}
