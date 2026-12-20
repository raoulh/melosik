//! The screens' commands, sorted on the UI thread to the task that carries them out:
//! docs/software/ui.md, "Command path".

use melosik_alarm::AlarmInput;
use melosik_core::{Busy, CommandSink, LmsRequest, UiCommand};
use tokio::sync::mpsc::{self, error::TrySendError};

use crate::alarm;

/// LMS commands waiting behind the one in flight: room for a burst of taps during a slow
/// request; past it the screen says busy rather than LMS replaying a stale backlog later.
pub const COMMAND_QUEUE: usize = 8;

/// What the screens ask the LMS controller.
#[derive(Clone, Debug, PartialEq)]
pub enum ToLms {
    Perform(LmsRequest),
    /// Skip the rest of the reconnect wait; ignored unless the session is waiting.
    Reconnect,
}

/// One queue per consumer, so that a backlog of LMS commands never holds up Snooze or Stop.
pub struct CommandQueue {
    lms: mpsc::Sender<ToLms>,
    alarm: mpsc::Sender<AlarmInput>,
}

impl CommandQueue {
    pub fn new(lms: mpsc::Sender<ToLms>, alarm: mpsc::Sender<AlarmInput>) -> Self {
        Self { lms, alarm }
    }
}

impl CommandSink for CommandQueue {
    fn send(&self, command: UiCommand) -> Result<(), Busy> {
        if let Some(input) = alarm::from_command(&command) {
            return offer(&self.alarm, input);
        }
        match command {
            UiCommand::Lms(request) => offer(&self.lms, ToLms::Perform(request)),
            UiCommand::Reconnect => offer(&self.lms, ToLms::Reconnect),
            other => {
                tracing::debug!(command = ?other, "ui: command not handled yet, dropped");
                Ok(())
            }
        }
    }
}

/// Never waits: this runs on the UI thread.
fn offer<T>(to: &mpsc::Sender<T>, item: T) -> Result<(), Busy> {
    to.try_send(item).map_err(|e| {
        if let TrySendError::Closed(_) = e {
            tracing::debug!("ui: the command's task is gone");
        }
        Busy
    })
}

#[cfg(test)]
mod tests {
    use melosik_core::{Lane, LmsAction, Ticket};

    use super::*;

    fn queue(
        lms: usize,
    ) -> (
        CommandQueue,
        mpsc::Receiver<ToLms>,
        mpsc::Receiver<AlarmInput>,
    ) {
        let (lms_tx, lms_rx) = mpsc::channel(lms);
        let (alarm_tx, alarm_rx) = mpsc::channel(4);
        (CommandQueue::new(lms_tx, alarm_tx), lms_rx, alarm_rx)
    }

    fn play(seq: u64) -> LmsRequest {
        LmsRequest {
            ticket: Ticket {
                lane: Lane::Transport,
                seq,
            },
            action: LmsAction::Play,
        }
    }

    #[test]
    fn lms_requests_and_reconnect_go_to_the_controller_in_order() {
        let (queue, mut lms, mut alarm) = queue(4);
        queue.send(UiCommand::Lms(play(1))).unwrap();
        queue.send(UiCommand::Reconnect).unwrap();
        queue.send(UiCommand::Lms(play(2))).unwrap();
        assert_eq!(lms.try_recv().unwrap(), ToLms::Perform(play(1)));
        assert_eq!(lms.try_recv().unwrap(), ToLms::Reconnect);
        assert_eq!(lms.try_recv().unwrap(), ToLms::Perform(play(2)));
        assert!(alarm.try_recv().is_err());
    }

    #[test]
    fn snooze_and_stop_reach_the_alarm_inputs() {
        let (queue, mut lms, mut alarm) = queue(4);
        queue.send(UiCommand::Snooze).unwrap();
        queue.send(UiCommand::StopAlarm).unwrap();
        assert_eq!(alarm.try_recv().unwrap(), AlarmInput::Snooze);
        assert_eq!(alarm.try_recv().unwrap(), AlarmInput::Stop);
        assert!(lms.try_recv().is_err());
    }

    #[test]
    fn a_full_lms_queue_says_busy_at_once_and_spares_the_alarm() {
        let (queue, mut lms, mut alarm) = queue(1);
        queue.send(UiCommand::Lms(play(1))).unwrap();
        assert_eq!(queue.send(UiCommand::Lms(play(2))), Err(Busy));
        assert_eq!(queue.send(UiCommand::Reconnect), Err(Busy));
        queue.send(UiCommand::Snooze).unwrap();
        assert_eq!(alarm.try_recv().unwrap(), AlarmInput::Snooze);
        assert_eq!(lms.try_recv().unwrap(), ToLms::Perform(play(1)));
        assert!(lms.try_recv().is_err());
    }

    #[test]
    fn a_gone_consumer_says_busy() {
        let (queue, lms, alarm) = queue(4);
        drop((lms, alarm));
        assert_eq!(queue.send(UiCommand::Lms(play(1))), Err(Busy));
        assert_eq!(queue.send(UiCommand::StopAlarm), Err(Busy));
    }

    #[test]
    fn commands_without_a_handler_are_dropped() {
        let (queue, mut lms, mut alarm) = queue(4);
        queue.send(UiCommand::Standby(true)).unwrap();
        assert!(lms.try_recv().is_err());
        assert!(alarm.try_recv().is_err());
    }
}
