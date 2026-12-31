//! Cometd (Bayeux 1.0, long polling) as served by LMS on `/cometd`, without input/output:
//! the session builds request bodies and decodes reply bodies; the caller does the HTTP.

use std::time::Duration;

use melosik_core::{Mac, NowPlaying, ServerAlarm};
use serde_json::{Value, json};

use crate::json::as_text;
use crate::status::{
    SNOOZE_FIELD, STATUS_TAGS, now_playing_from_status, server_alarm_from_status, server_version,
};

/// How long LMS holds a Cometd `connect`: a transport timeout must exceed it.
pub const CONNECT_HOLD: Duration = Duration::from_secs(60);

pub const COMETD_PATH: &str = "/cometd";

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CometdError {
    #[error("Cometd reply is not a JSON array: {0}")]
    Malformed(String),
    #[error("Cometd refused the request: {0}")]
    Refused(String),
    #[error("no Cometd session")]
    NoSession,
}

/// The LMS strings for a track it cannot open or stream. LMS shows them in its own language and
/// marks no message as an error: only their text tells one.
const ERROR_STRINGS: [&str; 7] = [
    "PROBLEM_OPENING",
    "PROBLEM_CONNECTING",
    "PROBLEM_CONVERT_FILE",
    "PROBLEM_CONVERT_STREAM",
    "PROBLEM_OPENING_REMOTE_URL",
    "PROBLEM_DRM",
    "RETRY_LIMIT_EXCEEDED",
];

/// Ids of the messages the session can live without.
const STRINGS_ID: u64 = 3;
const DISPLAY_ID: u64 = 4;

/// Characters of a refused value that reach the log.
const REFUSED_LEN: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub enum CometdEvent {
    Handshaken,
    PlayerStatus(Box<NowPlaying>, ServerAlarm),
    ServerStatus {
        version: Option<String>,
    },
    /// LMS could not open or stream a track.
    TrackError {
        title: Option<String>,
    },
}

#[derive(Debug)]
pub struct CometdSession {
    player: Mac,
    client_id: Option<String>,
    subscribed: bool,
    /// The texts of `ERROR_STRINGS` in the language of the server, never empty.
    error_texts: Vec<String>,
    /// The last snooze duration refused: each status repeats it, the log does not.
    refused_snooze: Option<String>,
}

impl CometdSession {
    pub fn new(player: Mac) -> Self {
        Self {
            player,
            client_id: None,
            subscribed: false,
            error_texts: Vec::new(),
            refused_snooze: None,
        }
    }

    pub fn client_id(&self) -> Option<&str> {
        self.client_id.as_deref()
    }

    /// Forgets the session: the server drops our subscriptions with it.
    pub fn reset(&mut self) {
        self.client_id = None;
        self.subscribed = false;
        self.error_texts.clear();
    }

    /// Starts a new session; the previous one is forgotten.
    pub fn handshake(&mut self) -> Vec<u8> {
        self.reset();
        json!([{
            "channel": "/meta/handshake",
            "version": "1.0",
            "supportedConnectionTypes": ["long-polling"],
        }])
        .to_string()
        .into_bytes()
    }

    fn connect_message(cid: &str) -> Value {
        json!({"channel": "/meta/connect", "clientId": cid, "connectionType": "long-polling"})
    }

    /// The next long poll, `None` without a session. The first one of a session carries the
    /// subscriptions, which answer at once with the full state: no separate read is needed.
    pub fn next_request(&mut self) -> Option<Vec<u8>> {
        self.client_id.as_ref()?;
        let body = if self.subscribed {
            self.connect()
        } else {
            self.subscribe()
        };
        self.subscribed = true;
        body.ok()
    }

    fn subscribe(&self) -> Result<Vec<u8>, CometdError> {
        let cid = self.client_id.as_deref().ok_or(CometdError::NoSession)?;
        let mac = self.player.to_string();
        // LMS drops what follows a refused message: those the session needs come first.
        let body = json!([
            Self::connect_message(cid),
            {
                "channel": "/slim/subscribe", "clientId": cid, "id": 1,
                "data": {
                    "request": ["", ["serverstatus", "0", "0", "subscribe:60"]],
                    "response": format!("/{cid}/slim/serverstatus"),
                },
            },
            {
                "channel": "/slim/subscribe", "clientId": cid, "id": 2,
                "data": {
                    "request": [mac, ["status", "-", "2", STATUS_TAGS, "subscribe:0", "alarmData:1"]],
                    "response": format!("/{cid}/slim/playerstatus/{mac}"),
                },
            },
            {
                "channel": "/slim/request", "clientId": cid, "id": STRINGS_ID,
                "data": {
                    "request": ["", ["getstring", ERROR_STRINGS.join(",")]],
                    "response": format!("/{cid}/slim/strings"),
                },
            },
            {
                "channel": "/slim/subscribe", "clientId": cid, "id": DISPLAY_ID,
                "data": {
                    "request": [mac, ["displaystatus", "subscribe:showbriefly"]],
                    "response": format!("/{cid}/slim/displaystatus/{mac}"),
                },
            },
        ]);
        Ok(body.to_string().into_bytes())
    }

    fn connect(&self) -> Result<Vec<u8>, CometdError> {
        let cid = self.client_id.as_deref().ok_or(CometdError::NoSession)?;
        Ok(json!([Self::connect_message(cid)]).to_string().into_bytes())
    }

    /// Decodes a reply. A refused meta message (expired client, unknown session) is an error
    /// and resets the session; unknown or malformed data messages are logged and skipped.
    pub fn on_response(&mut self, body: &[u8]) -> Result<Vec<CometdEvent>, CometdError> {
        let msgs: Vec<Value> =
            serde_json::from_slice(body).map_err(|e| CometdError::Malformed(e.to_string()))?;
        let mut events = Vec::new();
        let mut last_error = None;
        for msg in &msgs {
            let channel = msg
                .get("channel")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if channel.starts_with("/meta/") || channel.starts_with("/slim/") {
                let error = msg.get("error").and_then(Value::as_str);
                let refused = msg.get("successful").and_then(Value::as_bool) == Some(false);
                if optional(msg) && !asks_handshake(msg) {
                    if refused || error.is_some() {
                        tracing::warn!(channel, error, "LMS will not tell the track errors");
                    }
                    continue;
                }
                if refused {
                    self.reset();
                    let why = error.unwrap_or("unsuccessful");
                    return Err(CometdError::Refused(format!("{channel}: {why}")));
                }
                if channel == "/meta/handshake" {
                    let cid = msg
                        .get("clientId")
                        .and_then(Value::as_str)
                        .filter(|c| !c.is_empty());
                    let cid = cid.ok_or_else(|| {
                        CometdError::Malformed("handshake without clientId".into())
                    })?;
                    self.client_id = Some(cid.to_owned());
                    events.push(CometdEvent::Handshaken);
                }
                continue;
            }
            let data = msg.get("data");
            match self.own_channel(channel) {
                Some("/slim/strings") => self.keep_error_texts(data),
                Some(rest) if rest == format!("/slim/displaystatus/{}", self.player) => {
                    let shown = data.and_then(|d| d.get("display"));
                    // LMS shows the failure of a missing file twice at once.
                    if let Some(event) = self.track_error(shown, last_error) {
                        last_error = shown;
                        events.push(event);
                    }
                }
                _ => match self.data_event(channel, data) {
                    Some(ev) => events.push(ev),
                    None => tracing::warn!(channel, "Cometd message ignored"),
                },
            }
        }
        Ok(events)
    }

    fn own_channel<'a>(&self, channel: &'a str) -> Option<&'a str> {
        channel
            .strip_prefix('/')?
            .strip_prefix(self.client_id.as_deref()?)
    }

    fn keep_error_texts(&mut self, data: Option<&Value>) {
        let text = |name: &&str| {
            let text = data?.get(*name)?.as_str()?.trim();
            // LMS gives an empty text, or the name itself, for a string it does not have.
            (!text.is_empty() && text != *name).then(|| text.to_owned())
        };
        let unknown: Vec<&str> = ERROR_STRINGS
            .into_iter()
            .filter(|name| text(name).is_none())
            .collect();
        self.error_texts = ERROR_STRINGS.iter().filter_map(text).collect();
        if self.error_texts.is_empty() {
            tracing::warn!("LMS gives no error text: track errors will not be told");
        } else if !unknown.is_empty() {
            tracing::debug!(?unknown, "LMS error strings missing");
        }
    }

    /// `None` for all else LMS shows on its players: what plays, what was added, the sleep.
    fn track_error(&self, display: Option<&Value>, last: Option<&Value>) -> Option<CometdEvent> {
        if display == last {
            return None;
        }
        let display = display?;
        // Also the type of messages that are no errors.
        if display.get("type")?.as_str()? != "popupplay" {
            return None;
        }
        let mut lines = display.get("text")?.as_array()?.iter();
        let words = lines.next()?.as_str()?.trim();
        if !self.error_texts.iter().any(|t| t == words) {
            return None;
        }
        tracing::info!(words, "LMS cannot play a track");
        // Without a title, LMS gives the address of the track.
        let title = lines
            .next()
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty() && !t.contains("://"));
        Some(CometdEvent::TrackError {
            title: title.map(str::to_owned),
        })
    }

    fn data_event(&mut self, channel: &str, data: Option<&Value>) -> Option<CometdEvent> {
        let rest = self.own_channel(channel)?;
        let data = data?;
        if rest == "/slim/serverstatus" {
            return Some(CometdEvent::ServerStatus {
                version: server_version(data),
            });
        }
        // Events for another player cannot come from our subscription: never published.
        if rest == format!("/slim/playerstatus/{}", self.player) {
            let now_playing = now_playing_from_status(data).ok()?;
            let alarm = server_alarm_from_status(data);
            self.warn_refused_snooze(data, &alarm);
            return Some(CometdEvent::PlayerStatus(Box::new(now_playing), alarm));
        }
        None
    }

    fn warn_refused_snooze(&mut self, data: &Value, alarm: &ServerAlarm) {
        let refused = data
            .get(SNOOZE_FIELD)
            .filter(|_| alarm.snooze.is_none())
            .map(|v| as_text(v).unwrap_or_else(|| "not a number".into()))
            .map(|v| v.chars().take(REFUSED_LEN).collect::<String>());
        if refused != self.refused_snooze {
            if let Some(value) = &refused {
                tracing::warn!(value, "LMS snooze duration ignored");
            }
            self.refused_snooze = refused;
        }
    }
}

/// LMS gives an id back as a number or as a string.
fn optional(msg: &Value) -> bool {
    let id = msg.get("id").and_then(as_text);
    id.is_some_and(|id| [STRINGS_ID, DISPLAY_ID].iter().any(|o| o.to_string() == id))
}

fn asks_handshake(msg: &Value) -> bool {
    let advice = msg.get("advice").and_then(|a| a.get("reconnect"));
    advice.and_then(Value::as_str) == Some("handshake")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use melosik_core::{PlayMode, ServerAlarmState};

    use super::*;

    const MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x01]);

    fn session() -> CometdSession {
        let mut s = CometdSession::new(MAC);
        s.on_response(include_bytes!("../fixtures/cometd_handshake.json"))
            .unwrap();
        s
    }

    fn parse(body: &[u8]) -> Value {
        serde_json::from_slice(body).unwrap()
    }

    #[test]
    fn handshake_gives_a_client_id() {
        let mut s = CometdSession::new(MAC);
        assert_eq!(s.next_request(), None);
        assert_eq!(s.connect(), Err(CometdError::NoSession));
        assert_eq!(s.subscribe(), Err(CometdError::NoSession));
        assert_eq!(parse(&s.handshake())[0]["channel"], "/meta/handshake");
        let events = s
            .on_response(include_bytes!("../fixtures/cometd_handshake.json"))
            .unwrap();
        assert_eq!(events, [CometdEvent::Handshaken]);
        assert_eq!(s.client_id(), Some("b4cd6ad8"));
        assert_eq!(
            parse(&s.next_request().unwrap()).as_array().unwrap().len(),
            5
        );
        let connect = parse(&s.next_request().unwrap());
        assert_eq!(
            (
                connect[0]["channel"].as_str(),
                connect[0]["clientId"].as_str()
            ),
            (Some("/meta/connect"), Some("b4cd6ad8"))
        );
        s.handshake();
        assert_eq!(s.client_id(), None);
        s.on_response(include_bytes!("../fixtures/cometd_handshake.json"))
            .unwrap();
        assert_eq!(
            parse(&s.next_request().unwrap()).as_array().unwrap().len(),
            5,
            "new session subscribes again"
        );
    }

    fn alarm_of(s: &mut CometdSession, body: &[u8]) -> ServerAlarm {
        s.on_response(body)
            .unwrap()
            .into_iter()
            .find_map(|e| match e {
                CometdEvent::PlayerStatus(_, alarm) => Some(alarm),
                _ => None,
            })
            .expect("no player status")
    }

    #[test]
    fn each_status_tells_the_alarm_of_the_server() {
        use ServerAlarmState::{Idle, Ringing, Snoozed};
        let mut s = session();
        for (body, state, next, snooze) in [
            (
                &include_bytes!("../fixtures/cometd_alarm_none.json")[..],
                Idle,
                None,
                540,
            ),
            (
                include_bytes!("../fixtures/cometd_alarm_set.json"),
                Idle,
                Some(1_797_965_280),
                15,
            ),
            (
                include_bytes!("../fixtures/cometd_alarm_active.json"),
                Ringing,
                None,
                15,
            ),
            (
                include_bytes!("../fixtures/cometd_alarm_snooze.json"),
                Snoozed,
                None,
                15,
            ),
        ] {
            let want = ServerAlarm {
                state: Some(state),
                next,
                snooze: Some(Duration::from_secs(snooze)),
                playing: state == Ringing,
                volume: Some(50),
            };
            assert_eq!(alarm_of(&mut s, body), want);
        }
    }

    #[test]
    fn a_refused_snooze_is_remembered_until_it_changes() {
        let mut s = session();
        let mut refused = |snooze: Value| {
            let body = serde_json::json!([{
                "channel": "/b4cd6ad8/slim/playerstatus/02:00:00:00:00:01",
                "data": {"mode": "stop", "alarm_state": "set", "alarm_snooze_seconds": snooze},
            }]);
            let alarm = alarm_of(&mut s, body.to_string().as_bytes());
            assert_eq!(alarm.state, Some(ServerAlarmState::Idle));
            (alarm.snooze.map(|d| d.as_secs()), s.refused_snooze.clone())
        };
        assert_eq!(refused(0.into()), (None, Some("0".into())));
        assert_eq!(refused(259_200.into()), (None, Some("259200".into())));
        assert_eq!(refused(300.into()), (Some(300), None));
        assert_eq!(refused(Value::Null), (None, Some("not a number".into())));
        let long = refused("x".repeat(5000).into());
        assert_eq!(long, (None, Some("x".repeat(REFUSED_LEN))));
    }

    #[test]
    fn subscriptions_target_the_local_player() {
        let body = parse(&session().subscribe().unwrap());
        assert_eq!(body[0]["channel"], "/meta/connect");
        assert_eq!(body[1]["data"]["request"][0], "");
        let no_player = json!(["serverstatus", "0", "0", "subscribe:60"]);
        assert_eq!(body[1]["data"]["request"][1], no_player);
        assert_eq!(body[1]["data"]["response"], "/b4cd6ad8/slim/serverstatus");
        assert_eq!(body[2]["data"]["request"][0], "02:00:00:00:00:01");
        assert_eq!(body[2]["data"]["request"][1][4], "subscribe:0");
        assert_eq!(body[2]["data"]["request"][1][5], "alarmData:1");
        assert_eq!(
            body[2]["data"]["response"],
            "/b4cd6ad8/slim/playerstatus/02:00:00:00:00:01"
        );
        assert_eq!(body[3]["channel"], "/slim/request");
        assert_eq!(body[3]["data"]["request"][0], "");
        assert_eq!(body[3]["data"]["request"][1][0], "getstring");
        assert_eq!(body[3]["data"]["response"], "/b4cd6ad8/slim/strings");
        assert_eq!(body[4]["channel"], "/slim/subscribe");
        assert_eq!(body[4]["data"]["request"][0], "02:00:00:00:00:01");
        assert_eq!(
            body[4]["data"]["request"][1],
            json!(["displaystatus", "subscribe:showbriefly"])
        );
        assert_eq!(
            body[4]["data"]["response"],
            "/b4cd6ad8/slim/displaystatus/02:00:00:00:00:01"
        );
    }

    const SUBSCRIBED: &[u8] = include_bytes!("../fixtures/cometd_display_subscribe.json");
    const FRENCH: &[u8] = include_bytes!("../fixtures/cometd_strings_fr.json");
    const NEXT_FAILS: &[u8] = include_bytes!("../fixtures/cometd_display_next_fails.json");
    const FAILS_FR: &[u8] = include_bytes!("../fixtures/cometd_display_fails_fr.json");
    const SKIPPED: &[u8] = include_bytes!("../fixtures/cometd_display_skipped.json");
    const ALL_FAIL: &[u8] = include_bytes!("../fixtures/cometd_display_all_fail.json");
    const ABSENT: &[u8] = include_bytes!("../fixtures/cometd_display_absent.json");
    const OTHERS: &[u8] = include_bytes!("../fixtures/cometd_display_others.json");

    fn told(strings: &[u8]) -> CometdSession {
        let mut s = session();
        assert_eq!(s.on_response(strings).unwrap(), []);
        s
    }

    fn errors(titles: &[&str]) -> Vec<CometdEvent> {
        let title = |t: &&str| Some((*t).to_owned());
        let event = |t| CometdEvent::TrackError { title: title(t) };
        titles.iter().map(event).collect()
    }

    fn display(kind: &str, text: Value) -> Vec<u8> {
        json!([{
            "channel": "/b4cd6ad8/slim/displaystatus/02:00:00:00:00:01",
            "data": {"type": "showbriefly", "display": {"type": kind, "text": text}},
        }])
        .to_string()
        .into_bytes()
    }

    #[test]
    fn a_track_lms_cannot_open_is_told_in_either_language_of_the_server() {
        let mut english = told(SUBSCRIBED);
        assert_eq!(
            english.on_response(NEXT_FAILS).unwrap(),
            errors(&["Track 2"])
        );
        assert_eq!(
            english.on_response(SKIPPED).unwrap(),
            errors(&["Track 1", "Track 2"])
        );
        assert_eq!(
            english.on_response(ALL_FAIL).unwrap(),
            errors(&["Track 1", "Track 2", "Track 3"])
        );
        assert_eq!(english.on_response(FAILS_FR).unwrap(), []);

        let mut french = told(FRENCH);
        assert_eq!(french.on_response(FAILS_FR).unwrap(), errors(&["Track 2"]));
        assert_eq!(french.on_response(NEXT_FAILS).unwrap(), []);
    }

    #[test]
    fn what_else_lms_shows_is_not_an_error() {
        for strings in [SUBSCRIBED, FRENCH] {
            assert_eq!(told(strings).on_response(OTHERS).unwrap(), []);
        }
        let words = "Problem: Can't open file for:";
        let mut s = told(SUBSCRIBED);
        for (kind, text) in [
            ("popupplay", json!(["Adding to playlist", "Track 2"])),
            ("popupplay", json!(["", "Track 2"])),
            ("popupplay", json!(["PROBLEM_DRM", "Track 2"])),
            ("popupplay", json!([words.to_uppercase(), "Track 2"])),
            ("popupplay", json!(["Track 2", words])),
            ("popupplay", json!([])),
            ("popupplay", json!([null, "Track 2"])),
            ("popupplay", json!(words)),
            ("song", json!([words, "Track 2"])),
        ] {
            assert_eq!(s.on_response(&display(kind, text)).unwrap(), []);
        }
        // LMS puts no type on what its `show` command sends.
        let show = display("", json!([words, "Track 2"]));
        assert_eq!(s.on_response(&show).unwrap(), []);
    }

    #[test]
    fn the_title_of_a_track_error_may_be_missing() {
        let words = "Problem: Can't open file for:";
        let mut s = told(SUBSCRIBED);
        for (text, title) in [
            (json!([words]), None),
            (json!([words, ""]), None),
            (json!([words, null]), None),
            (json!([words, "file:///music/a/02.mp3"]), None),
            (
                json!([words, " \u{97f3}\u{697d} "]),
                Some("\u{97f3}\u{697d}"),
            ),
        ] {
            let title = title.map(str::to_owned);
            assert_eq!(
                s.on_response(&display("popupplay", text)).unwrap(),
                [CometdEvent::TrackError { title }]
            );
        }
    }

    #[test]
    fn an_error_lms_shows_twice_at_once_is_told_once() {
        use std::slice;
        let untitled = CometdEvent::TrackError { title: None };
        let mut s = told(SUBSCRIBED);
        assert_eq!(s.on_response(ABSENT).unwrap(), slice::from_ref(&untitled));
        // The next one is another failure, even of the same track.
        assert_eq!(s.on_response(ABSENT).unwrap(), slice::from_ref(&untitled));

        let words = "Problem: Can't open file for:";
        let two = ["file:///music/a/01.mp3", "file:///music/a/02.mp3"].map(|url| {
            let one = display("popupplay", json!([words, url]));
            let one: Value = serde_json::from_slice(&one).unwrap();
            one[0].clone()
        });
        let two = json!(two).to_string();
        assert_eq!(
            s.on_response(two.as_bytes()).unwrap(),
            [untitled.clone(), untitled]
        );
    }

    #[test]
    fn no_error_is_told_without_the_texts_of_the_session() {
        assert_eq!(session().on_response(NEXT_FAILS).unwrap(), []);
        let nothing = br#"[{"channel":"/b4cd6ad8/slim/strings"}]"#;
        let mut s = told(SUBSCRIBED);
        assert_eq!(s.on_response(nothing).unwrap(), []);
        assert_eq!(s.on_response(NEXT_FAILS).unwrap(), []);

        let mut s = told(SUBSCRIBED);
        s.handshake();
        s.on_response(include_bytes!("../fixtures/cometd_handshake.json"))
            .unwrap();
        assert_eq!(s.on_response(NEXT_FAILS).unwrap(), []);
    }

    #[test]
    fn a_server_that_refuses_the_messages_keeps_its_session() {
        for id in [json!(3), json!("3"), json!(4), json!("4")] {
            for refusal in [
                json!([{"channel": "/slim/subscribe", "id": id, "successful": false,
                    "error": "invalid request", "advice": {"reconnect": "retry"}}]),
                json!([{"channel": "/slim/request", "id": id, "error": "invalid request"}]),
            ] {
                let mut s = session();
                let refusal = refusal.to_string();
                assert_eq!(s.on_response(refusal.as_bytes()).unwrap(), []);
                assert_eq!(s.client_id(), Some("b4cd6ad8"));
            }
            let expired = json!([{"channel": "/slim/subscribe", "id": id, "successful": false,
                "error": "invalid clientId", "advice": {"reconnect": "handshake"}}]);
            let mut s = session();
            assert!(s.on_response(expired.to_string().as_bytes()).is_err());
            assert_eq!(s.client_id(), None);
        }
        let status = json!([{"channel": "/slim/subscribe", "id": 2, "successful": false,
            "error": "invalid request: Missing client!", "advice": {"reconnect": "retry"}}]);
        assert!(
            session()
                .on_response(status.to_string().as_bytes())
                .is_err()
        );
    }

    #[test]
    fn subscription_reply_carries_the_full_state() {
        let mut s = session();
        let events = s
            .on_response(include_bytes!("../fixtures/cometd_connect_subscribe.json"))
            .unwrap();
        let status = events.iter().find_map(|e| match e {
            CometdEvent::PlayerStatus(np, _) => Some(np),
            _ => None,
        });
        let status = status.unwrap();
        assert_eq!(
            (status.mode, status.volume, status.tracks),
            (PlayMode::Stop, Some(50), 3)
        );
    }

    #[test]
    fn volume_change_arrives_on_the_long_poll() {
        let mut s = session();
        let events = s
            .on_response(include_bytes!("../fixtures/cometd_longpoll_volume.json"))
            .unwrap();
        assert!(matches!(&events[..], [CometdEvent::PlayerStatus(np, _)] if np.volume == Some(37)));
    }

    #[test]
    fn server_status_gives_the_version() {
        let mut s = session();
        let body = br#"[{"channel":"/b4cd6ad8/slim/serverstatus","data":{"version":"9.1.2"}}]"#;
        assert_eq!(
            s.on_response(body).unwrap(),
            [CometdEvent::ServerStatus {
                version: Some("9.1.2".into())
            }]
        );
    }

    #[test]
    fn expired_session_is_refused_and_forgotten() {
        let mut s = session();
        let body = br#"[{"error":"invalid clientId","advice":{"reconnect":"handshake"},"successful":false,"clientId":null,"channel":"/meta/connect"}]"#;
        assert!(
            matches!(s.on_response(body), Err(CometdError::Refused(m)) if m.contains("invalid clientId"))
        );
        assert_eq!(s.client_id(), None);
    }

    #[test]
    fn foreign_and_malformed_messages_are_ignored() {
        let mut s = session();
        let body = br#"[
            {"channel":"/b4cd6ad8/slim/playerstatus/02:00:00:00:00:99","data":{"mode":"play"}},
            {"channel":"/ffffffff/slim/serverstatus","data":{}},
            {"channel":"/b4cd6ad8/slim/serverstatus"},
            {"channel":"/b4cd6ad8/slim/playerstatus/02:00:00:00:00:01","data":[]},
            {"data":{}},
            {"channel":"/b4cd6ad8/slim/other","data":{}}
        ]"#;
        assert_eq!(s.on_response(body).unwrap(), []);
        assert_eq!(s.client_id(), Some("b4cd6ad8"));
        assert!(matches!(
            s.on_response(b"{}"),
            Err(CometdError::Malformed(_))
        ));
        let no_cid = br#"[{"channel":"/meta/handshake","successful":true}]"#;
        assert!(matches!(
            s.on_response(no_cid),
            Err(CometdError::Malformed(_))
        ));
        let mut fresh = CometdSession::new(MAC);
        assert_eq!(
            fresh
                .on_response(br#"[{"channel":"/x/slim/serverstatus","data":{}}]"#)
                .unwrap(),
            []
        );
    }
}
