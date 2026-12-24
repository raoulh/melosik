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

/// Characters of a refused value that reach the log.
const REFUSED_LEN: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub enum CometdEvent {
    Handshaken,
    PlayerStatus(Box<NowPlaying>, ServerAlarm),
    ServerStatus { version: Option<String> },
}

#[derive(Debug)]
pub struct CometdSession {
    player: Mac,
    client_id: Option<String>,
    subscribed: bool,
    /// The last snooze duration refused: each status repeats it, the log does not.
    refused_snooze: Option<String>,
}

impl CometdSession {
    pub fn new(player: Mac) -> Self {
        Self {
            player,
            client_id: None,
            subscribed: false,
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

    /// The next long poll, `None` without a session. The first one of a session carries both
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
        let body = json!([
            Self::connect_message(cid),
            {
                "channel": "/slim/subscribe", "clientId": cid, "id": 1,
                "data": {
                    "request": ["", ["serverstatus", "0", "50", "subscribe:60"]],
                    "response": format!("/{cid}/slim/serverstatus"),
                },
            },
            {
                "channel": "/slim/subscribe", "clientId": cid, "id": 2,
                "data": {
                    "request": [mac, ["status", "-", "1", STATUS_TAGS, "subscribe:0", "alarmData:1"]],
                    "response": format!("/{cid}/slim/playerstatus/{mac}"),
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
        for msg in &msgs {
            let channel = msg
                .get("channel")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if channel.starts_with("/meta/") || channel.starts_with("/slim/") {
                if msg.get("successful").and_then(Value::as_bool) == Some(false) {
                    self.reset();
                    let why = msg
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("unsuccessful");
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
            match self.data_event(channel, msg.get("data")) {
                Some(ev) => events.push(ev),
                None => tracing::warn!(channel, "Cometd message ignored"),
            }
        }
        Ok(events)
    }

    fn data_event(&mut self, channel: &str, data: Option<&Value>) -> Option<CometdEvent> {
        let cid = self.client_id.as_deref()?;
        let rest = channel.strip_prefix('/')?.strip_prefix(cid)?;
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
            3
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
            3,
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
        assert_eq!(body[1]["data"]["response"], "/b4cd6ad8/slim/serverstatus");
        assert_eq!(body[2]["data"]["request"][0], "02:00:00:00:00:01");
        assert_eq!(body[2]["data"]["request"][1][4], "subscribe:0");
        assert_eq!(body[2]["data"]["request"][1][5], "alarmData:1");
        assert_eq!(
            body[2]["data"]["response"],
            "/b4cd6ad8/slim/playerstatus/02:00:00:00:00:01"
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
