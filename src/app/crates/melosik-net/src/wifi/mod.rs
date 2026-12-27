//! Wi-Fi through the control socket of `wpa_supplicant`: the networks in range, the one in
//! use, and joining or forgetting one.

mod client;
#[cfg(test)]
mod fake;
mod protocol;
mod service;
mod socket;
#[cfg(test)]
mod tests;

use std::io;

pub use client::{Client, Wake};
pub use protocol::Event;
pub use service::{COMMAND_QUEUE, follow_host, run};
pub use socket::ControlSocket;

/// The Wi-Fi service. It starts after the app and may restart at any time.
pub trait Daemon: Send {
    type Link: Link;

    fn connect(&mut self) -> impl Future<Output = io::Result<Self::Link>> + Send;
}

/// A conversation with the service. After an error it is of no use anymore: a late reply would
/// pass for the one of the next request.
pub trait Link: Send {
    fn request(&mut self, command: &[u8]) -> impl Future<Output = io::Result<Vec<u8>>> + Send;

    /// The next event. Nothing is lost when this future is dropped.
    fn event(&mut self) -> impl Future<Output = io::Result<Event>> + Send;

    /// Forgets the events already received.
    fn clear(&mut self);
}
