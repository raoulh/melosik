//! What the Cometd loop publishes, step by step: a transport that answers only when the test
//! pushes a reply, so every assertion happens at a known point of the conversation.

// The helpers outside #[test] functions are not covered by clippy.toml.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::future::Future;
use std::time::Duration;

use melosik_core::{ConnectionState, Mac};
use melosik_lms::{Backoff, Transport, TransportError};
use melosik_net::{LmsState, run_cometd};
use tokio::sync::{Mutex, mpsc, watch};
use tokio::task::LocalSet;

type Reply = Result<Vec<u8>, TransportError>;

const MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x01]);
const HANDSHAKE: &[u8] = include_bytes!("../../melosik-lms/fixtures/cometd_handshake.json");
const SUBSCRIBED: &[u8] =
    include_bytes!("../../melosik-lms/fixtures/cometd_connect_subscribe.json");
const VOLUME_37: &[u8] = include_bytes!("../../melosik-lms/fixtures/cometd_longpoll_volume.json");
const NOTHING_NEW: &[u8] = b"[]";

struct Gated {
    replies: Mutex<mpsc::UnboundedReceiver<Reply>>,
    posts: watch::Sender<usize>,
}

impl Transport for Gated {
    async fn post(&self, _path: &str, _body: Vec<u8>) -> Reply {
        self.posts.send_modify(|n| *n += 1);
        let next = self.replies.lock().await.recv().await;
        next.unwrap_or(Err(TransportError::Connect("script closed".into())))
    }

    async fn get(&self, _path: &str, _limit: usize) -> Reply {
        Err(TransportError::Status(404))
    }
}

/// Virtual time lets a missing event fail the test instead of hanging it.
async fn within<F: Future>(f: F) -> F::Output {
    tokio::time::timeout(Duration::from_secs(600), f)
        .await
        .expect("the expected event never happened")
}

struct Session {
    script: mpsc::UnboundedSender<Reply>,
    posts: watch::Receiver<usize>,
    state: watch::Receiver<LmsState>,
}

impl Session {
    fn push(&self, reply: &[u8]) {
        self.script.send(Ok(reply.to_vec())).unwrap();
    }

    fn fail(&self) {
        self.script.send(Err(TransportError::Timeout)).unwrap();
    }

    /// Returns once the loop has digested every reply pushed before the `n`th request.
    async fn after_post(&mut self, n: usize) {
        within(self.posts.wait_for(|p| *p >= n)).await.unwrap();
    }

    fn connection(&self) -> ConnectionState {
        self.state.borrow().connection.clone()
    }

    fn volume(&self) -> Option<u8> {
        self.state
            .borrow()
            .now_playing
            .as_ref()
            .and_then(|n| n.volume)
    }

    /// True when a receiver would be woken since the previous call.
    fn notified(&mut self) -> bool {
        let changed = self.state.has_changed().unwrap();
        self.state.mark_unchanged();
        changed
    }

    async fn until(&mut self, what: impl Fn(&LmsState) -> bool) -> LmsState {
        within(self.state.wait_for(|s| what(s)))
            .await
            .unwrap()
            .clone()
    }
}

async fn scenario<F, Fut>(body: F)
where
    F: FnOnce(Session) -> Fut,
    Fut: Future<Output = ()>,
{
    let (script, replies) = mpsc::unbounded_channel();
    let (posts, posts_rx) = watch::channel(0);
    let (state_tx, state) = watch::channel(LmsState::default());
    let backoff = Backoff::new(Duration::from_millis(500), Duration::from_secs(4));
    let transport = Gated {
        replies: Mutex::new(replies),
        posts,
    };
    let local = LocalSet::new();
    let task = local.spawn_local(run_cometd(transport, MAC, backoff, state_tx, |_| {}));
    local
        .run_until(body(Session {
            script,
            posts: posts_rx,
            state,
        }))
        .await;
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn connected_only_once_the_session_has_been_polled() {
    scenario(|mut s| async move {
        s.push(HANDSHAKE);
        s.after_post(2).await;
        assert_eq!(
            s.connection(),
            ConnectionState::Connecting,
            "a handshake alone is not a working session"
        );
        s.push(NOTHING_NEW);
        s.after_post(3).await;
        assert!(matches!(s.connection(), ConnectionState::Connected { .. }));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_connection_change_alone_wakes_the_listeners() {
    scenario(|mut s| async move {
        s.notified();
        s.push(HANDSHAKE);
        s.after_post(2).await;
        assert!(s.notified(), "Connecting follows Disconnected");
        s.push(NOTHING_NEW);
        s.after_post(3).await;
        assert!(s.notified(), "Connected follows Connecting");
        assert_eq!(s.volume(), None);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_unchanged_connection_wakes_nobody() {
    scenario(|mut s| async move {
        s.push(HANDSHAKE);
        s.push(NOTHING_NEW);
        s.after_post(3).await;
        s.notified();
        for n in 4..7 {
            s.push(NOTHING_NEW);
            s.after_post(n).await;
            assert!(!s.notified(), "poll {n} brought nothing new");
        }
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn only_a_real_change_of_the_player_wakes_the_listeners() {
    let louder = String::from_utf8(VOLUME_37.to_vec())
        .unwrap()
        .replace("\"mixer volume\":37", "\"mixer volume\":38");
    assert_ne!(
        louder.as_bytes(),
        VOLUME_37,
        "the fixture still has the volume"
    );
    scenario(|mut s| async move {
        s.push(HANDSHAKE);
        s.push(SUBSCRIBED);
        s.after_post(3).await;
        s.notified();
        s.push(VOLUME_37);
        s.after_post(4).await;
        assert_eq!(s.volume(), Some(37));
        assert!(s.notified(), "a new volume is news");
        s.push(VOLUME_37);
        s.after_post(5).await;
        assert!(!s.notified(), "the same state again is not");
        s.push(louder.as_bytes());
        s.after_post(6).await;
        assert_eq!(s.volume(), Some(38));
        assert!(s.notified());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_first_player_state_is_published() {
    scenario(|mut s| async move {
        s.push(HANDSHAKE);
        s.after_post(2).await;
        s.notified();
        s.push(VOLUME_37);
        s.after_post(3).await;
        assert!(s.notified());
        let state = s.until(|st| st.now_playing.is_some()).await;
        assert_eq!(state.now_playing.and_then(|n| n.volume), Some(37));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_handshake_alone_does_not_reset_the_retry_delays() {
    scenario(|mut s| async move {
        s.fail();
        s.push(HANDSHAKE);
        s.fail();
        let state = s
            .until(|st| matches!(st.connection, ConnectionState::Retrying { attempt: 2, .. }))
            .await;
        assert_eq!(
            state.connection,
            ConnectionState::Retrying {
                attempt: 2,
                delay: Duration::from_secs(1)
            }
        );
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_polled_session_resets_the_retry_delays() {
    scenario(|mut s| async move {
        s.fail();
        s.fail();
        s.push(HANDSHAKE);
        s.push(NOTHING_NEW);
        s.after_post(5).await;
        assert!(matches!(s.connection(), ConnectionState::Connected { .. }));
        s.fail();
        let state = s
            .until(|st| matches!(st.connection, ConnectionState::Retrying { .. }))
            .await;
        assert_eq!(
            state.connection,
            ConnectionState::Retrying {
                attempt: 1,
                delay: Duration::from_millis(500)
            }
        );
    })
    .await;
}
