//! What the Clock and Now Playing screens show, from the state the io thread sends. Pure: the
//! caller passes the monotonic time and the local wall time.

use std::time::Duration;

use melosik_core::{
    ConnectionState, Lane, LmsAction, LmsAnswer, LmsFailure, LmsRequest, NextAlarm, NowPlaying,
    PlayMode, Tickets, UiCommand, UiUpdate,
};

use crate::text::{self, Label, Lang};
use crate::{ClockData, MenuData, NowData, NowState, PlayCard, RingingData};

/// The snooze length when the config gives none, as in the alarm config.
pub const DEFAULT_SNOOZE_MIN: u32 = 9;

/// The volume overlay stays this long after the last change.
pub const VOLUME_HIDE_AFTER: Duration = Duration::from_secs(2);

/// Local time, already converted from the system clock and the time zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallClock {
    /// 0 is Monday.
    pub weekday: u8,
    pub day: u8,
    /// 1 is January.
    pub month: u8,
    pub hour: u8,
    pub minute: u8,
}

/// A key of the Now Playing transport row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransportKey {
    Toggle,
    Previous,
    Next,
    /// Fraction of the track, from the start of the progress bar.
    Seek(f32),
}

#[derive(Clone, Debug)]
pub struct Model {
    lang: Lang,
    server_host: String,
    connection: ConnectionState,
    connection_at: Duration,
    network_up: bool,
    now: Option<NowPlaying>,
    now_at: Duration,
    has_cover: bool,
    volume: u8,
    volume_at: Option<Duration>,
    next_alarm: Option<NextAlarm>,
    transport: Tickets,
    transport_failure: Option<LmsFailure>,
    ringing: bool,
    snooze_min: u32,
}

impl Model {
    pub fn new(lang: Lang, server_host: impl Into<String>) -> Self {
        Self {
            lang,
            server_host: server_host.into(),
            connection: ConnectionState::default(),
            connection_at: Duration::ZERO,
            network_up: true,
            now: None,
            now_at: Duration::ZERO,
            has_cover: false,
            volume: 0,
            volume_at: None,
            next_alarm: None,
            transport: Tickets::new(Lane::Transport),
            transport_failure: None,
            ringing: false,
            snooze_min: DEFAULT_SNOOZE_MIN,
        }
    }

    /// The snooze length of the alarm config, for the resume time the ring screen shows.
    pub fn with_snooze_min(mut self, minutes: u32) -> Self {
        self.snooze_min = minutes;
        self
    }

    /// Whether the ring screen covers everything else.
    pub fn ringing(&self) -> bool {
        self.ringing
    }

    /// The ring screen at `wall`. The resume time is the wall time plus the snooze length: a
    /// clock change during the snooze is not foreseen.
    pub fn ringing_view(&self, wall: &WallClock) -> RingingData {
        let lang = self.lang;
        const DAY: u32 = 24 * 60;
        let minutes =
            (u32::from(wall.hour) * 60 + u32::from(wall.minute) + self.snooze_min % DAY) % DAY;
        let resume = text::clock_time((minutes / 60) as u8, (minutes % 60) as u8);
        RingingData {
            header: lang.ringing_header(None).into(),
            time: text::clock_time(wall.hour, wall.minute).into(),
            snooze: lang.label(Label::Snooze).into(),
            snooze_detail: lang.snooze_detail(self.snooze_min, &resume).into(),
            stop: lang.label(Label::Stop).into(),
            stop_detail: lang.label(Label::StopDetail).into(),
        }
    }

    /// The request for a transport key, from what LMS last reported; None when the key has
    /// nothing to act on. The screen keeps showing what LMS reports until it moves.
    pub fn transport(&mut self, key: TransportKey) -> Option<UiCommand> {
        let action = match key {
            TransportKey::Toggle => match self.now.as_ref().map(|n| n.mode) {
                Some(PlayMode::Play) => LmsAction::Pause,
                _ => LmsAction::Play,
            },
            TransportKey::Previous => LmsAction::Previous,
            TransportKey::Next => LmsAction::Next,
            TransportKey::Seek(fraction) => {
                let total = self.track()?.duration?;
                // mul_f32 panics on NaN.
                let fraction = fraction.is_finite().then(|| fraction.clamp(0.0, 1.0))?;
                LmsAction::Seek(total.mul_f32(fraction))
            }
        };
        self.transport_failure = None;
        Some(UiCommand::Lms(LmsRequest {
            ticket: self.transport.issue(),
            action,
        }))
    }

    /// Why the latest transport request failed; not shown yet.
    pub fn transport_failure(&self) -> Option<&LmsFailure> {
        self.transport_failure.as_ref()
    }

    /// The queue to the io thread was full: the latest request will get no answer.
    pub fn transport_refused(&mut self) {
        self.transport_failure = Some(LmsFailure::Busy);
    }

    /// An answer to an older request than the lane's latest is dropped.
    fn answer(&mut self, answer: &LmsAnswer) {
        if self.transport.is_latest(answer.ticket) {
            self.transport_failure = answer.result.as_ref().err().cloned();
        }
    }

    /// Returns whether the update changes one of the two screens.
    pub fn apply(&mut self, update: &UiUpdate, at: Duration) -> bool {
        match update {
            UiUpdate::Connection(state) => {
                self.connection = state.clone();
                self.connection_at = at;
            }
            UiUpdate::NowPlaying(now) => {
                if self.now.is_some() && now.volume != self.volume {
                    self.volume_at = Some(at);
                }
                self.volume = now.volume;
                self.now = Some(now.clone());
                self.now_at = at;
            }
            UiUpdate::Volume(volume) => {
                self.volume = *volume;
                self.volume_at = Some(at);
            }
            UiUpdate::Network(up) => self.network_up = *up,
            UiUpdate::NextAlarm(next) => self.next_alarm = next.clone(),
            UiUpdate::AlarmRinging(on) => self.ringing = *on,
            UiUpdate::Answer(answer) => {
                self.answer(answer);
                return false;
            }
            _ => return false,
        }
        true
    }

    pub fn label(&self, label: Label) -> &'static str {
        self.lang.label(label)
    }

    /// The decoded cover of the current track is ready, or gone.
    pub fn set_has_cover(&mut self, has_cover: bool) {
        self.has_cover = has_cover;
    }

    /// When the volume overlay must be hidden, for the caller's single-shot timer.
    pub fn volume_hide_at(&self) -> Option<Duration> {
        self.volume_at.map(|t| t + VOLUME_HIDE_AFTER)
    }

    fn track(&self) -> Option<&melosik_core::Track> {
        self.now.as_ref().and_then(|n| n.track.as_ref())
    }

    /// What error panels show under "Server unreachable".
    pub fn unreachable_detail(&self, at: Duration) -> String {
        match self.retry_secs(at) {
            Some(secs) => self.lang.unreachable_host(&self.server_host, secs),
            None => self.server_host.clone(),
        }
    }

    fn retry_secs(&self, at: Duration) -> Option<u64> {
        match self.connection {
            ConnectionState::Retrying { delay, .. } => {
                let left = delay.saturating_sub(at.saturating_sub(self.connection_at));
                Some(left.as_millis().div_ceil(1000) as u64)
            }
            _ => None,
        }
    }

    pub fn clock_view(&self, wall: &WallClock, at: Duration) -> ClockData {
        let lang = self.lang;
        let mut data = ClockData {
            time: text::clock_time(wall.hour, wall.minute).into(),
            date: lang.date(wall.weekday, wall.day, wall.month).into(),
            alarm_key: lang.label(Label::NextAlarm).into(),
            no_alarm: lang.label(Label::NoAlarm).into(),
            play_key: lang.label(Label::Playing).into(),
            ..Default::default()
        };
        if let Some(next) = &self.next_alarm {
            data.has_alarm = true;
            data.alarm_time = text::clock_time(next.hour, next.minute).into();
            data.alarm_label = lang.alarm_label(next.day, &next.source).into();
        }
        let (card, label) = if !self.network_up {
            data.banner = true;
            data.banner_title = lang.label(Label::NoNetwork).into();
            data.banner_sub = lang.label(Label::WifiLost).into();
            (PlayCard::Warn, lang.label(Label::NoNetwork).to_owned())
        } else if self.retry_secs(at).is_some() {
            (
                PlayCard::Warn,
                lang.label(Label::ServerUnreachable).to_owned(),
            )
        } else if let Some(track) = self.track() {
            data.has_cover = self.has_cover;
            let label = if track.artist.is_empty() {
                track.title.clone()
            } else {
                format!("{} · {}", track.title, track.artist)
            };
            (PlayCard::Track, label)
        } else {
            (
                PlayCard::Nothing,
                lang.label(Label::NothingPlaying).to_owned(),
            )
        };
        data.play = card;
        data.play_text = label.into();
        data
    }

    pub fn now_view(&self, at: Duration) -> NowData {
        let lang = self.lang;
        let mut data = NowData {
            volume: i32::from(self.volume),
            volume_text: lang.percent(self.volume).into(),
            volume_shown: self.volume_hide_at().is_some_and(|end| at < end),
            ..Default::default()
        };
        let retry = self.retry_secs(at);
        let (state, title, sub, action) = if let (Some(secs), None) = (retry, self.track()) {
            (
                NowState::Unreachable,
                lang.label(Label::ServerUnreachable),
                lang.unreachable_host(&self.server_host, secs),
                Some(Label::Retry),
            )
        } else if self.now.is_none() {
            (
                NowState::Loading,
                "",
                lang.label(Label::Loading).to_owned(),
                None,
            )
        } else if self.track().is_none() {
            (
                NowState::Nothing,
                lang.label(Label::NothingPlaying),
                lang.label(Label::ChooseMusic).to_owned(),
                Some(Label::Browse),
            )
        } else {
            (NowState::Playing, "", String::new(), None)
        };
        data.state = state;
        data.state_title = title.into();
        data.state_sub = sub.into();
        data.state_action = action.map(|a| lang.label(a)).unwrap_or_default().into();
        // A network loss keeps whatever the screen shows and explains it in the banner; it
        // comes before the server error, which it usually causes.
        if !self.network_up {
            data.error_shown = true;
            data.error_title = lang.label(Label::NoNetwork).into();
            data.error_sub = lang.label(Label::WifiLost).into();
        } else if let (Some(secs), NowState::Playing) = (retry, state) {
            data.error_shown = true;
            data.error_title = lang.label(Label::ServerUnreachable).into();
            data.error_sub = lang.retrying_in(secs).into();
        }
        if state != NowState::Playing {
            return data;
        }
        let (Some(now), Some(track)) = (&self.now, self.track()) else {
            return data;
        };
        let mut elapsed = now.elapsed;
        if now.mode == PlayMode::Play {
            elapsed += at.saturating_sub(self.now_at);
        }
        if let Some(total) = track.duration {
            elapsed = elapsed.min(total);
            data.total = text::duration(total).into();
            if !total.is_zero() {
                data.progress = (elapsed.as_secs_f64() / total.as_secs_f64()) as f32;
            }
        }
        data.elapsed = text::duration(elapsed).into();
        data.title = track.title.as_str().into();
        data.artist = track.artist.as_str().into();
        data.album = track.album.as_str().into();
        data.playing = now.mode == PlayMode::Play;
        data.has_cover = self.has_cover;
        data
    }

    pub fn menu_view(&self) -> MenuData {
        let lang = self.lang;
        let tracks = self.now.as_ref().map_or(0, |n| n.tracks);
        let alarms_sub = match &self.next_alarm {
            Some(next) => lang.alarm_when(next.day, &text::clock_time(next.hour, next.minute)),
            None => lang.label(Label::NoAlarm).to_owned(),
        };
        MenuData {
            title: lang.label(Label::Menu).into(),
            clock: lang.label(Label::Clock).into(),
            now: lang.label(Label::NowPlaying).into(),
            now_sub: self.track().map(|t| t.title.as_str()).unwrap_or("").into(),
            queue: lang.label(Label::Queue).into(),
            queue_sub: if tracks == 0 {
                Default::default()
            } else {
                lang.tracks(tracks).into()
            },
            browse: lang.label(Label::Browse).into(),
            alarms: lang.label(Label::Alarms).into(),
            alarms_sub: alarms_sub.into(),
            settings: lang.label(Label::Settings).into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use melosik_core::{AlarmDay, LmsReply, Ticket, Track};

    const S: fn(u64) -> Duration = Duration::from_secs;

    fn wall() -> WallClock {
        WallClock {
            weekday: 0,
            day: 30,
            month: 11,
            hour: 6,
            minute: 42,
        }
    }

    #[test]
    fn the_ring_screen_follows_the_alarm_and_resumes_after_the_snooze() {
        let mut m = Model::new(Lang::En, "lms");
        assert!(!m.ringing());
        assert!(m.apply(&UiUpdate::AlarmRinging(true), S(1)));
        assert!(m.ringing());
        let ring = m.ringing_view(&wall());
        assert_eq!(ring.header, "Alarm");
        assert_eq!(ring.time, "06:42");
        assert_eq!(ring.snooze, "Snooze");
        assert_eq!(ring.snooze_detail, "9 min · resumes at 06:51");
        assert_eq!(ring.stop, "Stop");
        assert_eq!(ring.stop_detail, "Turns this alarm off");
        let late = WallClock {
            hour: 23,
            minute: 58,
            ..wall()
        };
        assert_eq!(
            m.ringing_view(&late).snooze_detail,
            "9 min · resumes at 00:07"
        );
        let m = Model::new(Lang::Fr, "lms").with_snooze_min(30);
        let ring = m.ringing_view(&late);
        assert_eq!(ring.snooze_detail, "30 min · reprend à 00:28");
        assert_eq!(
            (ring.snooze.as_str(), ring.stop.as_str()),
            ("Répéter", "Arrêter")
        );
        let day = Model::new(Lang::En, "lms").with_snooze_min(24 * 60 + 5);
        assert_eq!(
            day.ringing_view(&wall()).snooze_detail,
            "1445 min · resumes at 06:47"
        );
        let mut m = m;
        m.apply(&UiUpdate::AlarmRinging(true), S(1));
        m.apply(&UiUpdate::AlarmRinging(false), S(2));
        assert!(!m.ringing());
    }

    fn playing(mode: PlayMode, volume: u8, track: Option<Track>) -> UiUpdate {
        UiUpdate::NowPlaying(NowPlaying {
            mode,
            volume,
            elapsed: S(80),
            track,
            ..Default::default()
        })
    }

    fn track(artist: &str, duration: Option<Duration>) -> Track {
        Track {
            title: "Teardrop".into(),
            artist: artist.into(),
            album: "Mezzanine".into(),
            duration,
            cover: None,
        }
    }

    fn retrying(delay: u64) -> UiUpdate {
        UiUpdate::Connection(ConnectionState::Retrying {
            attempt: 1,
            delay: S(delay),
        })
    }

    #[test]
    fn clock_face_and_alarm_card() {
        let mut m = Model::new(Lang::En, "lms");
        let c = m.clock_view(&wall(), S(0));
        assert_eq!(c.time, "06:42");
        assert_eq!(c.date, "Monday, November 30");
        assert_eq!(c.alarm_key, "Next alarm");
        assert_eq!(c.no_alarm, "No alarm");
        assert_eq!(c.play_key, "Playing");
        assert!(!c.has_alarm);
        assert_eq!(c.play, PlayCard::Nothing);
        assert_eq!(c.play_text, "Nothing playing");
        assert!(!c.banner);

        let next = NextAlarm {
            hour: 7,
            minute: 5,
            day: AlarmDay::Tomorrow,
            source: "Radio Nova".into(),
        };
        assert!(m.apply(&UiUpdate::NextAlarm(Some(next)), S(0)));
        let c = m.clock_view(&wall(), S(0));
        assert!(c.has_alarm);
        assert_eq!(c.alarm_time, "07:05");
        assert_eq!(c.alarm_label, "Tomorrow · Radio Nova");
        m.apply(&UiUpdate::NextAlarm(None), S(0));
        assert!(!m.clock_view(&wall(), S(0)).has_alarm);
    }

    #[test]
    fn clock_play_card_states() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.set_has_cover(true);
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("Massive Attack", None))),
            S(0),
        );
        let c = m.clock_view(&wall(), S(0));
        assert_eq!(c.play, PlayCard::Track);
        assert_eq!(c.play_text, "Teardrop · Massive Attack");
        assert!(c.has_cover);
        assert_eq!(c.play_key, "En lecture");

        m.apply(&playing(PlayMode::Play, 30, Some(track("", None))), S(0));
        assert_eq!(m.clock_view(&wall(), S(0)).play_text, "Teardrop");

        m.apply(&retrying(5), S(0));
        let c = m.clock_view(&wall(), S(0));
        assert_eq!(c.play, PlayCard::Warn);
        assert_eq!(c.play_text, "Serveur injoignable");
        assert!(!c.has_cover);
        assert!(!c.banner);

        m.apply(&UiUpdate::Network(false), S(0));
        let c = m.clock_view(&wall(), S(0));
        assert_eq!(c.play, PlayCard::Warn);
        assert_eq!(c.play_text, "Pas de réseau");
        assert!(c.banner);
        assert_eq!(c.banner_title, "Pas de réseau");
        assert_eq!(c.banner_sub, "Wi-Fi perdu · l’heure reste affichée");
    }

    #[test]
    fn now_playing_interpolates_while_playing() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(
            &playing(
                PlayMode::Play,
                30,
                Some(track("Massive Attack", Some(S(245)))),
            ),
            S(10),
        );
        let n = m.now_view(S(10));
        assert_eq!(n.state, NowState::Playing);
        assert_eq!(n.title, "Teardrop");
        assert_eq!(n.artist, "Massive Attack");
        assert_eq!(n.album, "Mezzanine");
        assert_eq!(n.elapsed, "1:20");
        assert_eq!(n.total, "4:05");
        assert!((n.progress - 80.0 / 245.0).abs() < 1e-6);
        assert!(n.playing);
        assert!(!n.volume_shown);
        assert!(!n.error_shown);
        assert_eq!(m.now_view(S(15)).elapsed, "1:25");
        assert_eq!(m.now_view(S(1000)).elapsed, "4:05");
        assert!((m.now_view(S(1000)).progress - 1.0).abs() < 1e-6);

        m.apply(
            &playing(PlayMode::Pause, 30, Some(track("x", Some(S(245))))),
            S(20),
        );
        let n = m.now_view(S(60));
        assert_eq!(n.elapsed, "1:20");
        assert!(!n.playing);
    }

    #[test]
    fn radio_without_duration_has_no_progress() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&playing(PlayMode::Play, 30, Some(track("FIP", None))), S(0));
        let n = m.now_view(S(5));
        assert_eq!(n.elapsed, "1:25");
        assert_eq!(n.total, "");
        assert_eq!(n.progress, 0.0);
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("FIP", Some(S(0))))),
            S(0),
        );
        let n = m.now_view(S(5));
        assert_eq!(n.progress, 0.0);
        assert_eq!(n.total, "0:00");
    }

    #[test]
    fn now_playing_state_screens() {
        let mut m = Model::new(Lang::En, "lms.local");
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Loading);
        assert_eq!(n.state_title, "");
        assert_eq!(n.state_sub, "Loading…");
        assert_eq!(n.state_action, "");
        assert!(!n.error_shown);

        m.apply(&retrying(5), S(0));
        let n = m.now_view(S(1));
        assert_eq!(n.state, NowState::Unreachable);
        assert_eq!(n.state_title, "Server unreachable");
        assert_eq!(n.state_sub, "lms.local · retrying in 4 s");
        assert_eq!(n.state_action, "Retry");
        assert_eq!(m.now_view(S(9)).state_sub, "lms.local · retrying in 0 s");
        assert_eq!(
            m.now_view(Duration::from_millis(500)).state_sub,
            "lms.local · retrying in 5 s"
        );

        let connected = UiUpdate::Connection(ConnectionState::Connected {
            version: "9".into(),
        });
        m.apply(&connected, S(2));
        m.apply(&playing(PlayMode::Stop, 30, None), S(2));
        let n = m.now_view(S(2));
        assert_eq!(n.state, NowState::Nothing);
        assert_eq!(n.state_title, "Nothing playing");
        assert_eq!(n.state_sub, "Choose music or a radio");
        assert_eq!(n.state_action, "Browse");

        assert!(!n.error_shown);
    }

    #[test]
    fn the_unreachable_detail_counts_down_while_retrying() {
        let mut m = Model::new(Lang::En, "lms.local");
        assert_eq!(m.unreachable_detail(S(0)), "lms.local");
        m.apply(&retrying(5), S(0));
        assert_eq!(m.unreachable_detail(S(1)), "lms.local · retrying in 4 s");
        assert_eq!(
            m.unreachable_detail(S(1)),
            m.now_view(S(1)).state_sub.as_str()
        );
    }

    #[test]
    fn network_down_is_a_banner_over_the_kept_screen() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.apply(&UiUpdate::Network(false), S(0));
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Loading);
        assert!(n.error_shown);
        assert_eq!(n.error_title, "Pas de réseau");
        assert_eq!(n.error_sub, "Wi-Fi perdu · l’heure reste affichée");

        m.apply(&retrying(5), S(0));
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Unreachable);
        assert_eq!(n.state_action, "Réessayer");
        assert_eq!(n.error_title, "Pas de réseau");

        m.apply(
            &playing(PlayMode::Play, 30, Some(track("a", Some(S(245))))),
            S(0),
        );
        let n = m.now_view(S(1));
        assert_eq!(n.state, NowState::Playing);
        assert_eq!(n.title, "Teardrop");
        assert_eq!(n.elapsed, "1:21");
        assert_eq!(n.error_title, "Pas de réseau");
        assert_eq!(n.state_action, "");

        m.apply(&UiUpdate::Network(true), S(2));
        let n = m.now_view(S(2));
        assert_eq!(n.error_title, "Serveur injoignable");
        assert_eq!(n.error_sub, "Nouvelle tentative dans 3 s");
    }

    #[test]
    fn unreachable_with_a_track_keeps_the_player_and_shows_the_banner() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("a", Some(S(245))))),
            S(0),
        );
        m.apply(&retrying(12), S(0));
        let n = m.now_view(S(0));
        assert_eq!(n.state, NowState::Playing);
        assert!(n.error_shown);
        assert_eq!(n.error_title, "Serveur injoignable");
        assert_eq!(n.error_sub, "Nouvelle tentative dans 12 s");
    }

    #[test]
    fn volume_overlay_shows_on_a_change_then_hides() {
        let mut m = Model::new(Lang::Fr, "lms");
        m.apply(&playing(PlayMode::Play, 30, Some(track("a", None))), S(0));
        assert_eq!(m.volume_hide_at(), None);
        m.apply(&playing(PlayMode::Play, 30, Some(track("a", None))), S(1));
        assert_eq!(m.volume_hide_at(), None);

        m.apply(&playing(PlayMode::Play, 35, Some(track("a", None))), S(3));
        assert_eq!(m.volume_hide_at(), Some(S(5)));
        let n = m.now_view(S(4));
        assert!(n.volume_shown);
        assert_eq!(n.volume, 35);
        assert_eq!(n.volume_text, "35\u{a0}%");
        assert!(!m.now_view(S(5)).volume_shown);

        assert!(m.apply(&UiUpdate::Volume(40), S(10)));
        let n = m.now_view(S(11));
        assert!(n.volume_shown);
        assert_eq!(n.volume, 40);

        m.apply(&UiUpdate::Network(false), S(10));
        let n = m.now_view(S(11));
        assert_eq!(n.state, NowState::Playing);
        assert!(n.error_shown);
        assert!(n.volume_shown, "the knob gives feedback under the banner");
    }

    #[test]
    fn volume_shows_on_an_idle_screen() {
        let mut m = Model::new(Lang::En, "lms");
        m.apply(&UiUpdate::Volume(20), S(1));
        let n = m.now_view(S(2));
        assert_eq!(n.state, NowState::Loading);
        assert!(n.volume_shown);
        assert_eq!(n.volume, 20);
    }

    #[test]
    fn menu_entries_and_subtitles() {
        let mut m = Model::new(Lang::En, "lms");
        let d = m.menu_view();
        assert_eq!(d.title, "Menu");
        assert_eq!(d.clock, "Clock");
        assert_eq!(d.now, "Now playing");
        assert_eq!(d.queue, "Queue");
        assert_eq!(d.browse, "Browse");
        assert_eq!(d.alarms, "Alarms");
        assert_eq!(d.settings, "Settings");
        assert_eq!(d.now_sub, "");
        assert_eq!(d.queue_sub, "");
        assert_eq!(d.alarms_sub, "No alarm");

        m.apply(
            &UiUpdate::NowPlaying(NowPlaying {
                tracks: 12,
                track: Some(track("Massive Attack", None)),
                ..Default::default()
            }),
            S(0),
        );
        let next = |day| NextAlarm {
            hour: 7,
            minute: 0,
            day,
            source: "Radio Nova".into(),
        };
        m.apply(&UiUpdate::NextAlarm(Some(next(AlarmDay::Tomorrow))), S(0));
        let d = m.menu_view();
        assert_eq!(d.now_sub, "Teardrop");
        assert_eq!(d.queue_sub, "12 tracks");
        assert_eq!(d.alarms_sub, "Tomorrow 07:00");

        m.apply(&UiUpdate::NextAlarm(Some(next(AlarmDay::Today))), S(0));
        assert_eq!(m.menu_view().alarms_sub, "Today 07:00");
        m.apply(&UiUpdate::NextAlarm(Some(next(AlarmDay::Weekday(3)))), S(0));
        assert_eq!(m.menu_view().alarms_sub, "Thursday 07:00");

        m.apply(
            &UiUpdate::NowPlaying(NowPlaying {
                tracks: 1,
                ..Default::default()
            }),
            S(0),
        );
        let d = m.menu_view();
        assert_eq!(d.queue_sub, "1 track");
        assert_eq!(d.now_sub, "");
    }

    #[test]
    fn menu_in_french() {
        let mut m = Model::new(Lang::Fr, "lms");
        let d = m.menu_view();
        assert_eq!(d.clock, "Horloge");
        assert_eq!(d.now, "Lecture en cours");
        assert_eq!(d.queue, "File d'attente");
        assert_eq!(d.browse, "Parcourir");
        assert_eq!(d.alarms, "Réveils");
        assert_eq!(d.settings, "Réglages");
        assert_eq!(d.alarms_sub, "Aucun réveil");
        m.apply(
            &UiUpdate::NowPlaying(NowPlaying {
                tracks: 3,
                ..Default::default()
            }),
            S(0),
        );
        assert_eq!(m.menu_view().queue_sub, "3 titres");
    }

    #[test]
    fn unrelated_updates_change_nothing() {
        let mut m = Model::new(Lang::En, "lms");
        assert!(!m.apply(&UiUpdate::Alarms(Vec::new()), S(0)));
        assert!(m.apply(&UiUpdate::Connection(ConnectionState::Connecting), S(0)));
    }

    fn action(command: Option<UiCommand>) -> (u64, LmsAction) {
        match command {
            Some(UiCommand::Lms(LmsRequest { ticket, action })) => {
                assert_eq!(ticket.lane, Lane::Transport);
                (ticket.seq, action)
            }
            other => panic!("not a transport request: {other:?}"),
        }
    }

    #[test]
    fn transport_keys_ask_lms_from_what_it_last_reported() {
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (1, LmsAction::Play)
        );
        let song = Some(track("Massive Attack", Some(S(200))));
        m.apply(&playing(PlayMode::Play, 30, song.clone()), S(0));
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (2, LmsAction::Pause)
        );
        assert!(m.now_view(S(0)).playing, "no optimistic state");
        m.apply(&playing(PlayMode::Pause, 30, song.clone()), S(0));
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (3, LmsAction::Play)
        );
        m.apply(&playing(PlayMode::Stop, 30, song), S(0));
        assert_eq!(
            action(m.transport(TransportKey::Toggle)),
            (4, LmsAction::Play)
        );
        assert_eq!(
            action(m.transport(TransportKey::Previous)),
            (5, LmsAction::Previous)
        );
        assert_eq!(
            action(m.transport(TransportKey::Next)),
            (6, LmsAction::Next)
        );
    }

    #[test]
    fn seek_is_a_fraction_of_the_track_kept_on_the_bar() {
        let mut m = Model::new(Lang::En, "lms");
        assert_eq!(
            m.transport(TransportKey::Seek(0.5)),
            None,
            "nothing playing"
        );
        m.apply(&playing(PlayMode::Play, 30, Some(track("A", None))), S(0));
        assert_eq!(
            m.transport(TransportKey::Seek(0.5)),
            None,
            "a radio has no length"
        );
        m.apply(
            &playing(PlayMode::Play, 30, Some(track("A", Some(S(200))))),
            S(0),
        );
        let seek = |m: &mut Model, f: f32| action(m.transport(TransportKey::Seek(f))).1;
        assert_eq!(seek(&mut m, 0.25), LmsAction::Seek(S(50)));
        assert_eq!(seek(&mut m, 1.5), LmsAction::Seek(S(200)));
        assert_eq!(seek(&mut m, -0.5), LmsAction::Seek(S(0)));
        assert_eq!(m.transport(TransportKey::Seek(f32::NAN)), None);
        assert_eq!(m.transport(TransportKey::Seek(f32::INFINITY)), None);
    }

    #[test]
    fn only_the_latest_transport_answer_counts() {
        let mut m = Model::new(Lang::En, "lms");
        let answer = |seq, result| {
            UiUpdate::Answer(LmsAnswer {
                ticket: Ticket {
                    lane: Lane::Transport,
                    seq,
                },
                result,
            })
        };
        m.transport(TransportKey::Next);
        m.transport(TransportKey::Next);
        assert!(!m.apply(&answer(1, Err(LmsFailure::NotConnected)), S(0)));
        assert_eq!(m.transport_failure(), None, "an older answer is stale");
        let other = UiUpdate::Answer(LmsAnswer {
            ticket: Ticket {
                lane: Lane::Queue,
                seq: 2,
            },
            result: Err(LmsFailure::NotConnected),
        });
        m.apply(&other, S(0));
        assert_eq!(m.transport_failure(), None, "another lane's answer");
        m.apply(&answer(2, Err(LmsFailure::Failed("no".into()))), S(0));
        assert_eq!(
            m.transport_failure(),
            Some(&LmsFailure::Failed("no".into()))
        );
        m.apply(&answer(2, Ok(LmsReply::Done)), S(0));
        assert_eq!(m.transport_failure(), None);
        m.transport_refused();
        assert_eq!(m.transport_failure(), Some(&LmsFailure::Busy));
        m.transport(TransportKey::Previous);
        assert_eq!(
            m.transport_failure(),
            None,
            "a new request clears the last failure"
        );
    }
}
