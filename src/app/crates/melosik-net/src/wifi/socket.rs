use std::collections::VecDeque;
use std::io;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram as StdDatagram};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tokio::net::UnixDatagram;
use tokio::time::timeout;

use super::protocol::{Event, MAX_REPLY, is_event, is_ok, parse_event};
use super::{Daemon, Link};

/// The delay the client library of the service itself gives.
const REPLY_TIME: Duration = Duration::from_secs(10);

/// Events kept while a request waits. The oldest go first: the state is read again anyway.
const EVENT_QUEUE: usize = 32;

/// More than a socket queues with the usual limits of the kernel.
const MAX_STRAY: usize = 1024;

/// The control socket the config names, one per interface.
pub struct ControlSocket {
    path: PathBuf,
}

impl ControlSocket {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Daemon for ControlSocket {
    type Link = SocketLink;

    async fn connect(&mut self) -> io::Result<SocketLink> {
        self.connect_after(|_| {}).await
    }
}

impl ControlSocket {
    /// `bound` runs while the socket has a name and no peer yet.
    async fn connect_after(&mut self, bound: impl FnOnce(&SocketAddr)) -> io::Result<SocketLink> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        // The service replies to the address of the sender. An abstract one leaves no file
        // behind after a crash.
        let name = format!(
            "melosik-wifi-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let address = SocketAddr::from_abstract_name(name)?;
        let socket = StdDatagram::bind_addr(&address)?;
        bound(&address);
        connect_empty(&socket, &self.path)?;
        let mut link = SocketLink {
            socket: UnixDatagram::from_std(socket)?,
            events: VecDeque::new(),
            buffer: vec![0; MAX_REPLY].into_boxed_slice(),
        };
        if is_ok(&link.request(b"ATTACH").await?) {
            Ok(link)
        } else {
            Err(io::Error::other("the Wi-Fi service sends no event"))
        }
    }
}

/// Until it is connected, any process can write to the socket, and what it wrote would pass for
/// a reply. This has to be read before tokio takes the socket: its `try_recv` reads nothing as
/// long as the runtime has not seen the socket ready.
fn connect_empty(socket: &StdDatagram, path: &Path) -> io::Result<()> {
    socket.set_nonblocking(true)?;
    socket.connect(path)?;
    drain(|| socket.recv(&mut [0]))
}

fn drain(mut read: impl FnMut() -> io::Result<usize>) -> io::Result<()> {
    for _ in 0..MAX_STRAY {
        match read() {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("the socket does not empty"))
}

pub struct SocketLink {
    socket: UnixDatagram,
    events: VecDeque<Event>,
    buffer: Box<[u8]>,
}

impl SocketLink {
    /// The next datagram if it is a reply; an event is put aside.
    async fn receive(&mut self) -> io::Result<Option<&[u8]>> {
        let length = self.socket.recv(&mut self.buffer).await?;
        let datagram = self.buffer.get(..length).unwrap_or_default();
        if !is_event(datagram) {
            return Ok(Some(datagram));
        }
        if let Some(event) = parse_event(datagram) {
            if self.events.len() == EVENT_QUEUE {
                self.events.pop_front();
            }
            self.events.push_back(event);
        }
        Ok(None)
    }
}

impl Link for SocketLink {
    async fn request(&mut self, command: &[u8]) -> io::Result<Vec<u8>> {
        timeout(REPLY_TIME, async {
            self.socket.send(command).await?;
            loop {
                if let Some(reply) = self.receive().await? {
                    return Ok(reply.to_vec());
                }
            }
        })
        .await?
    }

    async fn event(&mut self) -> io::Result<Event> {
        loop {
            if let Some(event) = self.events.pop_front() {
                return Ok(event);
            }
            self.receive().await?;
        }
    }

    fn clear(&mut self) {
        // What the socket still holds was sent before the last reply too.
        while self.socket.try_recv(&mut self.buffer).is_ok() {}
        self.events.clear();
    }
}

impl Drop for SocketLink {
    fn drop(&mut self) {
        // Otherwise the service tries this address for each event until it gives up.
        let _ = self.socket.try_send(b"DETACH");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The other end of the socket, as a plain file.
    struct Peer {
        socket: StdDatagram,
        path: PathBuf,
        client: Option<SocketAddr>,
    }

    impl Peer {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("melosik-wifi-{name}-{}", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let socket = StdDatagram::bind(&path).unwrap();
            socket.set_nonblocking(true).unwrap();
            Self {
                socket,
                path,
                client: None,
            }
        }

        /// Lets the other side run: a new socket sends nothing before the runtime has seen
        /// that it can.
        async fn take(&mut self) -> Vec<u8> {
            let mut buffer = [0; 256];
            loop {
                match self.socket.recv_from(&mut buffer) {
                    Ok((length, from)) => {
                        self.client = Some(from);
                        return buffer[..length].to_vec();
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        tokio::task::yield_now().await;
                    }
                    Err(error) => panic!("{error}"),
                }
            }
        }

        fn send(&self, text: &[u8]) {
            let client = self.client.as_ref().unwrap();
            self.socket.send_to_addr(text, client).unwrap();
        }

        async fn link(&mut self, reply: &'static [u8]) -> io::Result<SocketLink> {
            let mut daemon = ControlSocket::new(self.path.clone());
            let (link, ()) = tokio::join!(daemon.connect(), async {
                assert_eq!(self.take().await, b"ATTACH");
                self.send(reply);
            });
            link
        }
    }

    impl Drop for Peer {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[test]
    fn what_another_process_wrote_before_the_connection_is_dropped() {
        let peer = Peer::new("stray");
        let name = format!("melosik-wifi-test-stray-{}", std::process::id());
        let address = SocketAddr::from_abstract_name(name).unwrap();
        let socket = StdDatagram::bind_addr(&address).unwrap();
        let stranger = StdDatagram::unbound().unwrap();
        for _ in 0..3 {
            stranger.send_to_addr(b"OK\n", &address).unwrap();
        }

        connect_empty(&socket, &peer.path).unwrap();
        assert!(stranger.send_to_addr(b"OK\n", &address).is_err());
        peer.socket.send_to_addr(b"FAIL\n", &address).unwrap();
        let mut buffer = [0; 16];
        let length = socket.recv(&mut buffer).unwrap();
        assert_eq!(&buffer[..length], b"FAIL\n");
        assert!(socket.recv(&mut buffer).is_err());
    }

    #[tokio::test]
    async fn a_connection_drops_what_was_written_to_it_before() {
        let mut peer = Peer::new("early");
        let mut daemon = ControlSocket::new(peer.path.clone());
        let stranger = StdDatagram::unbound().unwrap();
        let connected = daemon.connect_after(|address| {
            for _ in 0..3 {
                stranger.send_to_addr(b"FAIL\n", address).unwrap();
            }
        });
        let (link, ()) = tokio::join!(connected, async {
            assert_eq!(peer.take().await, b"ATTACH");
            peer.send(b"OK\n");
        });
        assert!(link.is_ok());
    }

    #[test]
    fn a_socket_that_does_not_empty_is_given_up() {
        for (queued, emptied) in [(MAX_STRAY - 1, true), (MAX_STRAY, false)] {
            let mut read = 0;
            let result = drain(|| {
                read += 1;
                if read <= queued {
                    Ok(1)
                } else {
                    Err(io::ErrorKind::WouldBlock.into())
                }
            });
            assert_eq!(result.is_ok(), emptied);
            assert_eq!(read, MAX_STRAY);
        }
    }

    #[tokio::test]
    async fn events_between_a_request_and_its_reply_are_kept() {
        let mut peer = Peer::new("order");
        let mut link = peer.link(b"OK\n").await.unwrap();
        let (reply, ()) = tokio::join!(link.request(b"STATUS"), async {
            assert_eq!(peer.take().await, b"STATUS");
            peer.send(b"<3>CTRL-EVENT-SCAN-RESULTS ");
            peer.send(b"<3>CTRL-EVENT-BSS-ADDED 1 02:00:00:00:00:01");
            peer.send(b"wpa_state=SCANNING\n");
        });
        assert_eq!(reply.unwrap(), b"wpa_state=SCANNING\n");
        assert_eq!(link.event().await.unwrap(), Event::ScanDone);

        // A reply nobody waits for anymore is not an event.
        peer.send(b"OK\n");
        peer.send(b"<3>CTRL-EVENT-TERMINATING ");
        assert_eq!(link.event().await.unwrap(), Event::Terminating);
    }

    #[tokio::test]
    async fn cleared_events_do_not_come_back_and_their_number_is_bounded() {
        let mut peer = Peer::new("clear");
        let mut link = peer.link(b"OK\n").await.unwrap();
        peer.send(b"<3>CTRL-EVENT-SCAN-RESULTS ");
        link.events.push_back(Event::ScanFailed);
        link.socket.readable().await.unwrap();
        link.clear();
        peer.send(b"<3>CTRL-EVENT-DISCONNECTED bssid=x");
        assert_eq!(link.event().await.unwrap(), Event::Disconnected);

        link.events = vec![Event::ScanFailed; EVENT_QUEUE].into();
        peer.send(b"<3>CTRL-EVENT-SCAN-RESULTS ");
        assert_eq!(link.receive().await.unwrap(), None);
        assert_eq!(link.events.len(), EVENT_QUEUE);
        assert_eq!(link.events.back(), Some(&Event::ScanDone));
    }

    #[tokio::test]
    async fn the_link_says_goodbye() {
        let mut peer = Peer::new("bye");
        drop(peer.link(b"OK\n").await.unwrap());
        assert_eq!(peer.take().await, b"DETACH");
    }

    #[tokio::test]
    async fn a_service_absent_gone_or_unwilling_is_an_error() {
        let mut nobody = ControlSocket::new("/nonexistent/wifi".into());
        assert!(nobody.connect().await.is_err());

        let mut peer = Peer::new("gone");
        assert!(peer.link(b"FAIL\n").await.is_err());
        assert_eq!(peer.take().await, b"DETACH");
        let mut link = peer.link(b"OK\n").await.unwrap();
        drop(peer);
        assert!(link.request(b"STATUS").await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_service_is_given_up() {
        let mut peer = Peer::new("silent");
        let mut link = peer.link(b"OK\n").await.unwrap();
        let start = tokio::time::Instant::now();
        let error = link.request(b"STATUS").await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(start.elapsed(), REPLY_TIME);
    }
}
