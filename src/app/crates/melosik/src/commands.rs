//! The screens' commands, sorted on the UI thread to the task that carries them out:
//! docs/software/ui.md, "Command path".

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use melosik_alarm::AlarmInput;
use melosik_core::{
    Busy, ClockCommand, CommandSink, Lane, LmsAction, LmsRequest, NetworkCommand, ServerCommand,
    SettingChange, UiCommand, Words,
};
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::alarm;
use crate::night::Activity;
use crate::power::PowerPress;

/// LMS commands waiting behind the one in flight: room for a burst of taps during a slow
/// request; past it the screen says busy rather than LMS replaying a stale backlog later.
pub const COMMAND_QUEUE: usize = 8;

/// The last request each lane left: see [`UiCommand::Drop`].
pub type Dropped = HashMap<Lane, u64>;

/// What the screens ask the LMS controller.
#[derive(Clone, Debug, PartialEq)]
pub enum ToLms {
    /// The request and when it was asked: one that waited too long is not performed.
    Perform(LmsRequest, Instant),
    /// A press of the knob without a screen: plays or pauses, by what LMS last told.
    Toggle(Instant),
    /// Skip the rest of the reconnect wait; ignored unless the session is waiting.
    Reconnect,
}

/// One queue per consumer, so that a backlog of LMS commands never holds up Snooze or Stop.
pub struct CommandQueue {
    lms: mpsc::Sender<ToLms>,
    alarm: mpsc::Sender<AlarmInput>,
    settings: mpsc::Sender<SettingChange>,
    names: watch::Sender<String>,
    network: Option<mpsc::Sender<NetworkCommand>>,
    clock: Option<mpsc::Sender<ClockCommand>>,
    dropped: watch::Sender<Dropped>,
    preview: watch::Sender<Option<u8>>,
    server: Option<mpsc::Sender<ServerCommand>>,
    power: Option<mpsc::Sender<PowerPress>>,
    searches: Option<mpsc::Sender<Words>>,
    player_link: watch::Sender<()>,
    knob: Arc<AtomicBool>,
    activity: Arc<Activity>,
}

impl CommandQueue {
    /// `names`: the player's own name, see [`crate::player::IoLinks::rename`].
    /// `knob`: whether the screen takes the knob, see [`crate::ui::knob_to`].
    pub fn new(
        lms: mpsc::Sender<ToLms>,
        alarm: mpsc::Sender<AlarmInput>,
        settings: mpsc::Sender<SettingChange>,
        names: watch::Sender<String>,
        knob: Arc<AtomicBool>,
        activity: Arc<Activity>,
    ) -> Self {
        Self {
            lms,
            alarm,
            settings,
            names,
            network: None,
            clock: None,
            dropped: watch::Sender::default(),
            preview: watch::Sender::default(),
            server: None,
            power: None,
            searches: None,
            player_link: watch::Sender::default(),
            knob,
            activity,
        }
    }

    /// `None` when the config names no network: its commands are then dropped.
    pub fn with_network(self, network: Option<mpsc::Sender<NetworkCommand>>) -> Self {
        Self { network, ..self }
    }

    /// `None` when the config names no clock command: its commands are then dropped.
    pub fn with_clock(self, clock: Option<mpsc::Sender<ClockCommand>>) -> Self {
        Self { clock, ..self }
    }

    /// Told what the screens left, see [`crate::controller::Commands::dropping`]. Not in the
    /// queue of the LMS commands: it would wait behind the very request it drops.
    pub fn with_dropped(self, dropped: watch::Sender<Dropped>) -> Self {
        Self { dropped, ..self }
    }

    /// Told the level a slider asks for. Never full: a slider moves faster than the backlight,
    /// and only its last level counts.
    pub fn with_preview(self, preview: watch::Sender<Option<u8>>) -> Self {
        Self { preview, ..self }
    }

    /// `None` without a screen: nothing chooses a server.
    pub fn with_server(self, server: Option<mpsc::Sender<ServerCommand>>) -> Self {
        Self { server, ..self }
    }

    /// Where the standby asked on the screen goes, with the presses of the button.
    pub fn with_power(self, power: mpsc::Sender<PowerPress>) -> Self {
        Self {
            power: Some(power),
            ..self
        }
    }

    /// Where the searches run on the screen are kept.
    pub fn with_searches(self, searches: mpsc::Sender<Words>) -> Self {
        Self {
            searches: Some(searches),
            ..self
        }
    }

    /// Ends the wait of the player link before its next attempt, see
    /// [`crate::player::IoLinks::search_again`]. Not in the queue of the LMS commands: a server
    /// that does not answer is what fills it.
    pub fn with_player_link(self, player_link: watch::Sender<()>) -> Self {
        Self {
            player_link,
            ..self
        }
    }
}

impl CommandSink for CommandQueue {
    fn send(&self, command: UiCommand) -> Result<(), Busy> {
        if let Some(input) = alarm::from_command(&command) {
            // A lost Snooze or Stop leaves the alarm ringing: never drop one without a trace.
            return offer(&self.alarm, input)
                .inspect_err(|_| tracing::warn!(?command, "ui: alarm command refused"));
        }
        match command {
            UiCommand::Lms(request) => {
                // Before the queue: the player keeps the name even when LMS cannot take it.
                if let LmsAction::Rename(name) = &request.action {
                    self.names.send_replace(name.clone());
                }
                offer(&self.lms, ToLms::Perform(request, Instant::now()))
            }
            UiCommand::Drop(ticket) => {
                self.dropped.send_modify(|dropped| {
                    dropped.insert(ticket.lane, ticket.seq);
                });
                Ok(())
            }
            UiCommand::PreviewLight(percent) => {
                self.preview.send_replace(percent);
                Ok(())
            }
            UiCommand::Reconnect => {
                self.player_link.send_replace(());
                offer(&self.lms, ToLms::Reconnect)
            }
            UiCommand::Setting(change) => offer(&self.settings, change),
            UiCommand::Network(command) => match &self.network {
                Some(network) => offer(network, command),
                None => Ok(()),
            },
            UiCommand::Clock(command) => match &self.clock {
                Some(clock) => offer(clock, command),
                None => Ok(()),
            },
            UiCommand::Server(command) => match &self.server {
                Some(server) => offer(server, command),
                None => Ok(()),
            },
            UiCommand::Standby(on) => match &self.power {
                Some(power) => offer(power, PowerPress::On(!on)),
                None => Ok(()),
            },
            UiCommand::Searched(words) => match &self.searches {
                Some(searches) => offer(searches, words),
                None => Ok(()),
            },
            UiCommand::TakeKnob(taken) => {
                self.knob.store(taken, Relaxed);
                Ok(())
            }
            UiCommand::Touched => {
                self.activity.touched();
                Ok(())
            }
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
        match e {
            TrySendError::Full(_) => tracing::debug!("ui: command queue full, busy"),
            TrySendError::Closed(_) => tracing::debug!("ui: the command's task is gone"),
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
        let (settings_tx, _) = mpsc::channel(1);
        (
            CommandQueue::new(
                lms_tx,
                alarm_tx,
                settings_tx,
                names(),
                Arc::default(),
                Arc::default(),
            ),
            lms_rx,
            alarm_rx,
        )
    }

    fn names() -> watch::Sender<String> {
        watch::Sender::new("Kitchen".into())
    }

    #[test]
    fn a_choice_of_server_has_its_own_queue() {
        let (none, _lms, _alarm) = queue(1);
        let search = || UiCommand::Server(ServerCommand::Search);
        assert_eq!(none.send(search()), Ok(()));
        let (server, mut servers) = mpsc::channel(1);
        let queue = none.with_server(Some(server));
        assert_eq!(queue.send(search()), Ok(()));
        assert_eq!(
            queue.send(UiCommand::Server(ServerCommand::Cancel)),
            Err(Busy)
        );
        assert_eq!(servers.try_recv(), Ok(ServerCommand::Search));
        assert!(servers.try_recv().is_err());
    }

    #[test]
    fn a_search_goes_to_the_list_of_the_last_ones() {
        let (none, _lms, _alarm) = queue(1);
        let search = || UiCommand::Searched("jazz".into());
        assert_eq!(none.send(search()), Ok(()));
        let (to_searches, mut searches) = mpsc::channel(1);
        let queue = none.with_searches(to_searches);
        assert_eq!(queue.send(search()), Ok(()));
        assert_eq!(searches.try_recv(), Ok("jazz".into()));
    }

    #[test]
    fn retry_wakes_the_player_link_even_when_the_lms_queue_is_full() {
        let (queue, mut lms, _alarm) = queue(1);
        let player_link = watch::Sender::default();
        let mut link = player_link.subscribe();
        let queue = queue.with_player_link(player_link);
        queue.send(UiCommand::Snooze).unwrap();
        assert!(!link.has_changed().unwrap());
        assert_eq!(queue.send(UiCommand::Reconnect), Ok(()));
        assert!(link.has_changed().unwrap());
        link.mark_unchanged();
        assert_eq!(queue.send(UiCommand::Reconnect), Err(Busy));
        assert!(link.has_changed().unwrap());
        assert_eq!(lms.try_recv(), Ok(ToLms::Reconnect));
        assert!(lms.try_recv().is_err());
    }

    #[test]
    fn a_rename_reaches_the_player_even_when_the_lms_queue_is_full() {
        let (lms, mut lms_rx) = mpsc::channel(1);
        let (alarm, _alarm_rx) = mpsc::channel(1);
        let (settings, _settings_rx) = mpsc::channel(1);
        let names = names();
        let name = names.subscribe();
        let queue = CommandQueue::new(lms, alarm, settings, names, Arc::default(), Arc::default());
        let rename = |to: &str| {
            let ticket = Ticket {
                lane: Lane::PlayerName,
                seq: 1,
            };
            queue.send(UiCommand::Lms(LmsRequest {
                ticket,
                action: LmsAction::Rename(to.into()),
            }))
        };
        assert_eq!(rename("Bedroom"), Ok(()));
        assert_eq!(*name.borrow(), "Bedroom");
        assert_eq!(rename("Attic"), Err(Busy));
        assert_eq!(*name.borrow(), "Attic");
        assert!(
            matches!(lms_rx.try_recv(), Ok(ToLms::Perform(r, _)) if r.action == LmsAction::Rename("Bedroom".into()))
        );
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

    fn performed(command: ToLms) -> LmsRequest {
        match command {
            ToLms::Perform(request, _) => request,
            other => panic!("not a request: {other:?}"),
        }
    }

    #[test]
    fn lms_requests_and_reconnect_go_to_the_controller_in_order() {
        let (queue, mut lms, mut alarm) = queue(4);
        let before = Instant::now();
        queue.send(UiCommand::Lms(play(1))).unwrap();
        queue.send(UiCommand::Reconnect).unwrap();
        queue.send(UiCommand::Lms(play(2))).unwrap();
        let ToLms::Perform(first, asked) = lms.try_recv().unwrap() else {
            panic!("a request first");
        };
        assert_eq!(first, play(1));
        assert!(asked >= before && asked <= Instant::now());
        assert_eq!(lms.try_recv().unwrap(), ToLms::Reconnect);
        assert_eq!(performed(lms.try_recv().unwrap()), play(2));
        assert!(alarm.try_recv().is_err());
    }

    #[test]
    fn the_screen_takes_and_gives_back_the_knob() {
        let (queue, ..) = queue(1);
        queue.send(UiCommand::TakeKnob(true)).unwrap();
        assert!(queue.knob.load(Relaxed));
        queue.send(UiCommand::TakeKnob(false)).unwrap();
        assert!(!queue.knob.load(Relaxed));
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
        assert_eq!(performed(lms.try_recv().unwrap()), play(1));
        assert!(lms.try_recv().is_err());
    }

    #[test]
    fn a_setting_reaches_its_task() {
        let (lms, mut lms_rx) = mpsc::channel(1);
        let (alarm, _alarm_rx) = mpsc::channel(1);
        let (settings, mut settings_rx) = mpsc::channel(1);
        let queue = CommandQueue::new(
            lms,
            alarm,
            settings,
            names(),
            Arc::default(),
            Arc::default(),
        );
        let change = SettingChange::Waveform(false);
        queue.send(UiCommand::Setting(change)).unwrap();
        assert_eq!(queue.send(UiCommand::Setting(change)), Err(Busy));
        assert_eq!(settings_rx.try_recv().unwrap(), change);
        assert!(lms_rx.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_touch_reaches_the_night() {
        let (lms, _lms_rx) = mpsc::channel(1);
        let (alarm, _alarm_rx) = mpsc::channel(1);
        let (settings, _settings_rx) = mpsc::channel(1);
        let activity = Arc::new(Activity::default());
        let queue = CommandQueue::new(
            lms,
            alarm,
            settings,
            names(),
            Arc::default(),
            activity.clone(),
        );
        queue.send(UiCommand::Touched).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(1), activity.seen.notified())
            .await
            .unwrap();
    }

    #[test]
    fn a_network_command_reaches_its_service_when_there_is_one() {
        let (without, mut lms, _alarm) = queue(1);
        let search = NetworkCommand::Search;
        without.send(UiCommand::Network(search.clone())).unwrap();
        assert!(lms.try_recv().is_err());

        let (network, mut network_rx) = mpsc::channel(1);
        let with = queue(1).0.with_network(Some(network));
        with.send(UiCommand::Network(search.clone())).unwrap();
        assert_eq!(with.send(UiCommand::Network(search.clone())), Err(Busy));
        assert_eq!(network_rx.try_recv().unwrap(), search);
    }

    #[test]
    fn a_clock_command_reaches_its_service_when_there_is_one() {
        let (without, mut lms, _alarm) = queue(1);
        let off = ClockCommand::NetworkTime(false);
        without.send(UiCommand::Clock(off.clone())).unwrap();
        assert!(lms.try_recv().is_err());

        let (clock, mut clock_rx) = mpsc::channel(1);
        let with = queue(1).0.with_clock(Some(clock));
        with.send(UiCommand::Clock(off.clone())).unwrap();
        assert_eq!(with.send(UiCommand::Clock(off.clone())), Err(Busy));
        assert_eq!(clock_rx.try_recv().unwrap(), off);
    }

    #[test]
    fn a_dropped_request_is_told_even_when_the_lms_queue_is_full() {
        let (tell, told) = watch::channel(Dropped::default());
        let (queue, mut lms, _alarm) = queue(1);
        let queue = queue.with_dropped(tell);
        queue.send(UiCommand::Reconnect).unwrap();
        let menu = Ticket {
            lane: Lane::ItemMenu,
            seq: 3,
        };
        queue.send(UiCommand::Drop(menu)).unwrap();
        let page = Ticket {
            lane: Lane::Browse,
            seq: 7,
        };
        queue.send(UiCommand::Drop(page)).unwrap();
        assert_eq!(
            *told.borrow(),
            Dropped::from([(Lane::ItemMenu, 3), (Lane::Browse, 7)])
        );
        assert_eq!(lms.try_recv().unwrap(), ToLms::Reconnect);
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
    fn a_burst_of_previews_leaves_its_last_level_and_each_one_is_told() {
        let (alone, _lms, _alarm) = queue(1);
        let (preview, mut asked) = watch::channel(None);
        alone.send(UiCommand::PreviewLight(Some(7))).unwrap();
        let queue = alone.with_preview(preview);
        for percent in 5..60 {
            queue.send(UiCommand::PreviewLight(Some(percent))).unwrap();
        }
        assert_eq!(*asked.borrow_and_update(), Some(59));
        queue.send(UiCommand::PreviewLight(Some(59))).unwrap();
        assert!(asked.has_changed().unwrap(), "the same level lasts longer");
        queue.send(UiCommand::PreviewLight(None)).unwrap();
        assert_eq!(*asked.borrow_and_update(), None);
    }

    #[test]
    fn commands_without_a_handler_are_dropped() {
        let (queue, mut lms, mut alarm) = queue(4);
        queue.send(UiCommand::Standby(true)).unwrap();
        queue.send(UiCommand::Backlight(50)).unwrap();
        assert!(lms.try_recv().is_err());
        assert!(alarm.try_recv().is_err());
    }

    #[test]
    fn a_standby_asked_on_the_screen_is_a_power_by_its_value() {
        let (none, _lms, _alarm) = queue(1);
        let (power, mut presses) = mpsc::channel(2);
        let queue = none.with_power(power);
        queue.send(UiCommand::Standby(true)).unwrap();
        queue.send(UiCommand::Standby(false)).unwrap();
        assert_eq!(queue.send(UiCommand::Standby(false)), Err(Busy));
        assert_eq!(presses.try_recv(), Ok(PowerPress::On(false)));
        assert_eq!(presses.try_recv(), Ok(PowerPress::On(true)));
    }
}
