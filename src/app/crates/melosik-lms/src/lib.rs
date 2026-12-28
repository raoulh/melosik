//! LMS controller logic without input/output: JSON-RPC requests, the Cometd session, SlimBrowse
//! menus, status decoding, discovery packets and cover URLs. The network lives in melosik-net.

use std::future::Future;
use std::time::Duration;

pub mod backoff;
pub mod client;
pub mod cometd;
pub mod cover;
pub mod discovery;
pub mod durations;
mod found;
pub mod item_menu;
pub mod json;
pub mod slimbrowse;
pub mod stale;
pub mod status;

pub use backoff::Backoff;
pub use client::{Client, RpcError};
pub use cometd::{CONNECT_HOLD, CometdError, CometdEvent, CometdSession};
pub use cover::{cover_cache_key, cover_url};
pub use discovery::ServerInfo;
pub use item_menu::item_menu_from_slimbrowse;
pub use slimbrowse::{ModelError, menu_args, menu_from_slimbrowse};
pub use stale::{Latest, Ticket};
pub use status::{
    AlarmSounds, alarm_sounds_from_result, alarms_from_result, now_playing_from_status,
    queue_from_status, server_alarm_from_status,
};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("cannot connect to LMS: {0}")]
    Connect(String),
    /// The host has no route to the server: the network is down, not LMS.
    #[error("no network: {0}")]
    NoNetwork(String),
    #[error("LMS did not answer in time")]
    Timeout,
    #[error("LMS answered HTTP {0}")]
    Status(u16),
    /// LMS closes the connection without a body on an unknown command or player.
    #[error("LMS closed the connection without a reply")]
    Empty,
    #[error("HTTP error: {0}")]
    Http(String),
    /// The reply body passed the caller's limit; it was not read further.
    #[error("LMS reply over {0} bytes")]
    TooLarge(usize),
}

/// HTTP to the LMS server. Implemented by melosik-net; tests use a fake.
pub trait Transport {
    fn post(
        &self,
        path: &str,
        body: Vec<u8>,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>>;
    /// A post LMS may be long to answer: a transport that bounds its requests waits `wait` for
    /// this one.
    fn post_within(
        &self,
        path: &str,
        body: Vec<u8>,
        wait: Duration,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>> {
        let _ = wait;
        self.post(path, body)
    }
    /// A reply body over `limit` bytes is [`TransportError::TooLarge`].
    fn get(
        &self,
        path: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<u8>, TransportError>>;
}
