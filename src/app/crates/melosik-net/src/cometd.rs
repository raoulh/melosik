//! Keeps a Cometd session alive and publishes the server's state. After any failure the
//! session is dropped and rebuilt (handshake then subscriptions) after a growing delay.

use melosik_core::{ConnectionState, Mac, NowPlaying, ServerAlarm};
use melosik_lms::cometd::COMETD_PATH;
use melosik_lms::{Backoff, CometdError, CometdEvent, CometdSession, Transport, TransportError};
use tokio::sync::watch;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LmsState {
    pub connection: ConnectionState,
    pub now_playing: Option<NowPlaying>,
    /// The last failure was a missing route, not LMS: the UI shows the network banner.
    pub no_network: bool,
    pub track_error: Option<TrackError>,
}

/// The last track LMS could not play.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackError {
    /// Tells two errors of the same track apart.
    pub count: u64,
    pub title: Option<String>,
}

#[derive(Debug, thiserror::Error)]
enum RoundError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error(transparent)]
    Cometd(#[from] CometdError),
}

/// Runs until every receiver of `state` is dropped.
///
/// `alarm` gets the server's alarm at every status, equal ones included: the server sends one
/// after any alarm change. It gets `None` when a session starts or is lost, since what happened
/// between two sessions was not seen. It must not block.
pub async fn run_cometd<T: Transport>(
    transport: T,
    player: Mac,
    mut backoff: Backoff,
    state: watch::Sender<LmsState>,
    alarm: impl Fn(Option<ServerAlarm>),
) {
    let mut session = CometdSession::new(player);
    alarm(None);
    while !state.is_closed() {
        set_connection(&state, ConnectionState::Connecting);
        let err = keep_session(&transport, &mut session, &mut backoff, &state, &alarm).await;
        alarm(None);
        if state.is_closed() {
            break;
        }
        session.reset();
        set_no_network(
            &state,
            matches!(err, RoundError::Transport(TransportError::NoNetwork(_))),
        );
        let delay = backoff.failure();
        tracing::warn!(error = %err, ?delay, "LMS Cometd session lost");
        set_connection(
            &state,
            ConnectionState::Retrying {
                attempt: backoff.failures(),
                delay,
            },
        );
        tokio::time::sleep(delay).await;
    }
}

fn set_no_network(state: &watch::Sender<LmsState>, no_network: bool) {
    state.send_if_modified(|s| {
        let changed = s.no_network != no_network;
        s.no_network = no_network;
        changed
    });
}

fn set_connection(state: &watch::Sender<LmsState>, c: ConnectionState) {
    state.send_if_modified(|s| {
        let changed = s.connection != c;
        s.connection = c;
        changed
    });
}

/// Returns on failure, or when nobody listens any more.
async fn keep_session<T: Transport>(
    transport: &T,
    session: &mut CometdSession,
    backoff: &mut Backoff,
    state: &watch::Sender<LmsState>,
    alarm: &impl Fn(Option<ServerAlarm>),
) -> RoundError {
    let mut version = String::new();
    let mut body = session.handshake();
    let mut rounds = 0u32;
    loop {
        let reply = match transport.post(COMETD_PATH, body).await {
            Ok(reply) => reply,
            Err(e) => return e.into(),
        };
        set_no_network(state, false);
        let events = match session.on_response(&reply) {
            Ok(events) => events,
            Err(e) => return e.into(),
        };
        for ev in events {
            match ev {
                CometdEvent::Handshaken | CometdEvent::ServerStatus { version: None } => {}
                CometdEvent::ServerStatus { version: Some(v) } => version = v,
                CometdEvent::PlayerStatus(np, server_alarm) => {
                    alarm(Some(server_alarm));
                    // The subscription pushes the full state on every change: publish only diffs.
                    state.send_if_modified(|s| {
                        let changed = s.now_playing.as_ref() != Some(&*np);
                        s.now_playing = Some(*np);
                        changed
                    });
                }
                CometdEvent::TrackError { title } => state.send_modify(|s| {
                    let count = s.track_error.as_ref().map_or(0, |e| e.count) + 1;
                    s.track_error = Some(TrackError { count, title });
                }),
            }
        }
        rounds += 1;
        if rounds >= 2 {
            backoff.success();
            set_connection(
                state,
                ConnectionState::Connected {
                    version: version.clone(),
                },
            );
        }
        if state.is_closed() {
            return CometdError::NoSession.into();
        }
        body = match session.next_request() {
            Some(b) => b,
            None => return CometdError::NoSession.into(),
        };
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::time::Duration;

    use melosik_core::ServerAlarmState;
    use serde_json::Value;

    use super::*;

    type Reply = Result<Vec<u8>, TransportError>;

    /// Answers from a script, then times out after an hour; records each request body.
    #[derive(Clone, Default)]
    struct Scripted {
        replies: Rc<RefCell<VecDeque<Reply>>>,
        sent: Rc<RefCell<Vec<Value>>>,
    }

    impl Transport for Scripted {
        fn post(&self, _path: &str, body: Vec<u8>) -> impl Future<Output = Reply> {
            self.sent
                .borrow_mut()
                .push(serde_json::from_slice(&body).unwrap());
            let next = self.replies.borrow_mut().pop_front();
            let fut: Pin<Box<dyn Future<Output = Reply>>> = match next {
                Some(r) => Box::pin(std::future::ready(r)),
                None => Box::pin(async {
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                    Err(TransportError::Timeout)
                }),
            };
            fut
        }

        fn get(&self, _path: &str, _limit: usize) -> impl Future<Output = Reply> {
            std::future::ready(Err(TransportError::Status(404)))
        }
    }

    const MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x01]);
    const HANDSHAKE: &[u8] = include_bytes!("../../melosik-lms/fixtures/cometd_handshake.json");
    const SUBSCRIBED: &[u8] =
        include_bytes!("../../melosik-lms/fixtures/cometd_connect_subscribe.json");
    const VOLUME_37: &[u8] =
        include_bytes!("../../melosik-lms/fixtures/cometd_longpoll_volume.json");
    const ALARM_IDLE: &[u8] = include_bytes!("../../melosik-lms/fixtures/cometd_alarm_none.json");

    const DISPLAYED: &[u8] =
        include_bytes!("../../melosik-lms/fixtures/cometd_display_subscribe.json");
    const NEXT_FAILS: &[u8] =
        include_bytes!("../../melosik-lms/fixtures/cometd_display_next_fails.json");
    const ALL_FAIL: &[u8] =
        include_bytes!("../../melosik-lms/fixtures/cometd_display_all_fail.json");
    const FIRST_POLL: &str =
        "/meta/connect+/slim/subscribe+/slim/subscribe+/slim/request+/slim/subscribe";

    fn ok(b: &[u8]) -> Reply {
        Ok(b.to_vec())
    }

    fn channels(sent: &[Value]) -> Vec<String> {
        sent.iter()
            .map(|batch| {
                let names: Vec<&str> = batch
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|m| m["channel"].as_str().unwrap())
                    .collect();
                names.join("+")
            })
            .collect()
    }

    async fn run(script: Vec<Reply>, until: impl Fn(&LmsState) -> bool) -> (Scripted, LmsState) {
        let (t, state, _) = run_alarm(script, until).await;
        (t, state)
    }

    /// Also returns what the alarm was told.
    async fn run_alarm(
        script: Vec<Reply>,
        until: impl Fn(&LmsState) -> bool,
    ) -> (Scripted, LmsState, Vec<Option<ServerAlarm>>) {
        let told = Rc::new(RefCell::new(Vec::new()));
        let seen = told.clone();
        let alarm = move |a| seen.borrow_mut().push(a);
        let t = Scripted::default();
        t.replies.borrow_mut().extend(script);
        let (tx, mut rx) = watch::channel(LmsState::default());
        let backoff = Backoff::new(Duration::from_millis(500), Duration::from_secs(4));
        let local = tokio::task::LocalSet::new();
        let task = local.spawn_local(run_cometd(t.clone(), MAC, backoff, tx, alarm));
        let state = local
            .run_until(async { rx.wait_for(|s| until(s)).await.unwrap().clone() })
            .await;
        task.abort();
        let told = told.borrow().clone();
        (t, state, told)
    }

    #[tokio::test(start_paused = true)]
    async fn the_alarm_is_told_every_status_and_each_loss_of_the_session() {
        let idle = |next| {
            Some(ServerAlarm {
                state: Some(ServerAlarmState::Idle),
                next,
                snooze: Some(Duration::from_secs(540)),
                playing: false,
                volume: Some(50),
            })
        };
        let only = |volume| {
            Some(ServerAlarm {
                volume: Some(volume),
                ..ServerAlarm::default()
            })
        };
        let script = vec![
            ok(HANDSHAKE),
            ok(SUBSCRIBED),
            ok(ALARM_IDLE),
            ok(ALARM_IDLE),
            Err(TransportError::Connect("reset".into())),
            ok(HANDSHAKE),
            ok(VOLUME_37),
        ];
        let (_, _, told) = run_alarm(script, |s| {
            s.now_playing.as_ref().is_some_and(|n| n.volume == Some(37))
        })
        .await;
        assert_eq!(
            told,
            [None, only(50), idle(None), idle(None), None, only(37),],
            "equal statuses are all told; no state crosses a cut"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn session_is_handshaken_then_subscribed() {
        let (t, state) = run(vec![ok(HANDSHAKE), ok(SUBSCRIBED)], |s| {
            matches!(s.connection, ConnectionState::Connected { .. })
        })
        .await;
        assert_eq!(state.now_playing.unwrap().volume, Some(50));
        let sent = t.sent.borrow();
        assert_eq!(
            channels(&sent)[..3],
            ["/meta/handshake", FIRST_POLL, "/meta/connect"]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn state_follows_the_server_after_a_cut() {
        let script = vec![
            ok(HANDSHAKE),
            ok(SUBSCRIBED),
            Err(TransportError::Connect("reset".into())),
            ok(HANDSHAKE),
            ok(VOLUME_37),
        ];
        let (t, state) = run(script, |s| {
            s.now_playing.as_ref().is_some_and(|n| n.volume == Some(37))
        })
        .await;
        assert!(matches!(
            state.connection,
            ConnectionState::Connected { .. }
        ));
        let sent = channels(&t.sent.borrow());
        assert_eq!(sent[3], "/meta/handshake");
        assert_eq!(sent[4], FIRST_POLL, "resubscribed without the caller");
    }

    #[tokio::test(start_paused = true)]
    async fn every_track_error_is_counted_and_the_last_title_kept() {
        let script = vec![
            ok(HANDSHAKE),
            ok(DISPLAYED),
            ok(NEXT_FAILS),
            ok(NEXT_FAILS),
            ok(ALL_FAIL),
        ];
        let (_, state) = run(script, |s| {
            s.track_error.as_ref().is_some_and(|e| e.count >= 3)
        })
        .await;
        let error = state.track_error.unwrap();
        assert_eq!((error.count, error.title.as_deref()), (5, Some("Track 3")));
    }

    #[tokio::test(start_paused = true)]
    async fn the_errors_are_asked_once_per_session_and_the_last_one_outlives_a_cut() {
        let script = vec![
            ok(HANDSHAKE),
            ok(DISPLAYED),
            ok(NEXT_FAILS),
            Err(TransportError::Connect("reset".into())),
            ok(HANDSHAKE),
            ok(DISPLAYED),
            ok(VOLUME_37),
        ];
        let (t, state) = run(script, |s| {
            s.now_playing.as_ref().is_some_and(|n| n.volume == Some(37))
        })
        .await;
        assert_eq!(state.track_error.map(|e| e.count), Some(1));
        let sent = channels(&t.sent.borrow());
        let asked = sent.iter().filter(|s| *s == FIRST_POLL).count();
        assert_eq!((asked, sent[5].as_str()), (2, FIRST_POLL), "{sent:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_missing_route_is_told_from_a_missing_server() {
        let script = vec![Err(TransportError::NoNetwork("unreachable".into()))];
        let (_, state) = run(script, |s| s.no_network).await;
        assert!(matches!(state.connection, ConnectionState::Retrying { .. }));

        let script = vec![
            Err(TransportError::NoNetwork("unreachable".into())),
            ok(HANDSHAKE),
            Err(TransportError::Connect("refused".into())),
        ];
        let (_, state) = run(script, |s| {
            matches!(s.connection, ConnectionState::Retrying { attempt: 2, .. })
        })
        .await;
        assert!(!state.no_network, "the network came back, LMS did not");
    }

    #[tokio::test(start_paused = true)]
    async fn expired_client_is_handshaken_again() {
        let expired = br#"[{"error":"invalid clientId","advice":{"reconnect":"handshake"},"successful":false,"clientId":null,"channel":"/meta/connect"}]"#;
        let script = vec![
            ok(HANDSHAKE),
            ok(SUBSCRIBED),
            ok(expired),
            ok(HANDSHAKE),
            ok(VOLUME_37),
        ];
        let (t, _) = run(script, |s| {
            s.now_playing.as_ref().is_some_and(|n| n.volume == Some(37))
        })
        .await;
        assert_eq!(channels(&t.sent.borrow())[3], "/meta/handshake");
    }

    #[tokio::test(start_paused = true)]
    async fn retries_wait_longer_each_time() {
        let script = vec![
            Err(TransportError::Timeout),
            ok(b"not json"),
            ok(br#"[{"channel":"/meta/handshake","successful":true}]"#),
        ];
        let t0 = tokio::time::Instant::now();
        let (_, state) = run(script, |s| {
            matches!(s.connection, ConnectionState::Retrying { attempt: 3, .. })
        })
        .await;
        assert_eq!(
            state.connection,
            ConnectionState::Retrying {
                attempt: 3,
                delay: Duration::from_secs(2)
            }
        );
        assert_eq!(t0.elapsed(), Duration::from_millis(1500));
    }

    #[tokio::test(start_paused = true)]
    async fn stops_when_nobody_listens() {
        let t = Scripted::default();
        let (tx, rx) = watch::channel(LmsState::default());
        drop(rx);
        run_cometd(t.clone(), MAC, Backoff::default(), tx, |_| {}).await;
        assert!(t.sent.borrow().is_empty());

        t.replies
            .borrow_mut()
            .extend([ok(HANDSHAKE), ok(SUBSCRIBED)]);
        let (tx, mut rx) = watch::channel(LmsState::default());
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async move {
                let task = tokio::task::spawn_local(run_cometd(
                    t.clone(),
                    MAC,
                    Backoff::default(),
                    tx,
                    |_| {},
                ));
                rx.wait_for(|s| s.now_playing.is_some()).await.unwrap();
                drop(rx);
                let done = tokio::time::timeout(Duration::from_secs(7200), task).await;
                assert!(matches!(done, Ok(Ok(()))));
            })
            .await;
    }
}
