//! LMS discovery: one request to `target`, a broadcast address or a server.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use melosik_lms::discovery::{ServerInfo, parse, request};
use tokio::net::UdpSocket;
use tokio::time::{Instant, timeout_at};

/// Anything on the network can answer: the list of servers is kept to what a screen can use.
pub const MAX_SERVERS: usize = 32;

/// One host may run several servers, but does not fill the list alone.
const MAX_PER_SENDER: usize = 4;

/// First valid reply; `Ok(None)` when no server answered within `wait`.
pub async fn discover(target: SocketAddr, wait: Duration) -> io::Result<Option<ServerInfo>> {
    let end = Instant::now() + wait;
    let sock = ask(target).await?;
    match timeout_at(end, reply(&sock)).await {
        Ok(found) => found.map(|(_, info)| Some(info)),
        Err(_) => Ok(None),
    }
}

/// Every server that answers within `wait`, in the order of their replies.
pub async fn discover_all(target: SocketAddr, wait: Duration) -> io::Result<Vec<ServerInfo>> {
    let end = Instant::now() + wait;
    let sock = ask(target).await?;
    collect(end, || reply(&sock)).await
}

/// The servers of `replies` until `end`; an error ends the list, and is one only without any
/// server.
async fn collect<R>(end: Instant, mut replies: impl FnMut() -> R) -> io::Result<Vec<ServerInfo>>
where
    R: Future<Output = io::Result<(IpAddr, ServerInfo)>>,
{
    let mut found: Vec<(IpAddr, ServerInfo)> = Vec::new();
    while found.len() < MAX_SERVERS {
        let (from, info) = match timeout_at(end, replies()).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(e)) if found.is_empty() => return Err(e),
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "LMS discovery cut short");
                break;
            }
            Err(_) => break,
        };
        let known = found
            .iter()
            .any(|(_, s)| (&s.ip, s.http_port) == (&info.ip, info.http_port));
        let of_sender = found.iter().filter(|(f, _)| *f == from).count();
        if !known && of_sender < MAX_PER_SENDER {
            found.push((from, info));
        }
    }
    Ok(found.into_iter().map(|(_, info)| info).collect())
}

async fn ask(target: SocketAddr) -> io::Result<UdpSocket> {
    let bind: IpAddr = if target.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)
    };
    let sock = UdpSocket::bind((bind, 0)).await?;
    sock.set_broadcast(true)?;
    sock.send_to(&request(), target).await?;
    Ok(sock)
}

/// The next server that can be joined, and who sent it. An empty announced address is replaced
/// by the sender's.
async fn reply(sock: &UdpSocket) -> io::Result<(IpAddr, ServerInfo)> {
    let mut buf = [0u8; 1500];
    loop {
        let (n, from) = sock.recv_from(&mut buf).await?;
        let Some(mut info) = parse(&buf[..n]) else {
            tracing::debug!(%from, "not an LMS discovery reply");
            continue;
        };
        if info.ip.is_empty() {
            info.ip = from.ip().to_string();
        }
        if info.ip.parse::<Ipv4Addr>().is_err() {
            tracing::debug!(%from, ip = ?info.ip, "LMS announced an address that is not IPv4");
            continue;
        }
        info.name = info.name.replace(char::is_control, " ");
        return Ok((from.ip(), info));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fake_server(replies: &'static [&'static [u8]]) -> SocketAddr {
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = sock.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = [0u8; 64];
            let (n, from) = sock.recv_from(&mut buf).await.unwrap();
            assert_eq!(&buf[..n], request());
            for r in replies {
                sock.send_to(r, from).await.unwrap();
            }
        });
        addr
    }

    #[tokio::test]
    async fn finds_a_server_and_uses_the_sender_address() {
        let addr = fake_server(&[b"garbage", b"ENAME\x05SalonJSON\x049000"]).await;
        let info = discover(addr, Duration::from_secs(5))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (info.name.as_str(), info.ip.as_str(), info.http_port),
            ("Salon", "127.0.0.1", 9000)
        );
    }

    #[tokio::test]
    async fn announced_address_is_kept() {
        let addr = fake_server(&[b"EIPAD\x0810.0.0.2JSON\x049002"]).await;
        let info = discover(addr, Duration::from_secs(5))
            .await
            .unwrap()
            .unwrap();
        assert_eq!((info.ip.as_str(), info.http_port), ("10.0.0.2", 9002));
    }

    #[tokio::test(start_paused = true)]
    async fn no_answer_is_none() {
        let addr = fake_server(&[]).await;
        assert_eq!(discover(addr, Duration::from_secs(2)).await.unwrap(), None);
    }

    #[tokio::test]
    async fn every_server_is_listed_once() {
        let addr = fake_server(&[
            b"ENAME\x05SalonIPAD\x0810.0.0.2JSON\x049000",
            b"garbage",
            b"ENAME\x06BureauIPAD\x0810.0.0.3JSON\x049000",
            b"ENAME\x05SalonIPAD\x0810.0.0.2JSON\x049000",
        ])
        .await;
        let found = discover_all(addr, Duration::from_millis(300))
            .await
            .unwrap();
        let names: Vec<_> = found.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Salon", "Bureau"]);
    }

    #[tokio::test]
    async fn an_address_that_is_not_ipv4_is_skipped() {
        let replies: &[&[u8]] = &[
            b"EIPAD\x03nasJSON\x049000",
            b"EIPAD\x03::1JSON\x049000",
            b"EIPAD\x0810.0.0.2JSON\x049000",
        ];
        let first = discover(fake_server(replies).await, Duration::from_secs(5)).await;
        assert_eq!(first.unwrap().unwrap().ip, "10.0.0.2");
        let all = discover_all(fake_server(replies).await, Duration::from_millis(300)).await;
        assert_eq!(all.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn control_characters_of_a_name_are_spaces() {
        const REPLY: &[u8] = "ENAME\x0bSal\u{1b}on\n\u{85}\u{e9}JSON\x049000".as_bytes();
        let info = discover(fake_server(&[REPLY]).await, Duration::from_secs(5)).await;
        assert_eq!(info.unwrap().unwrap().name, "Sal on  \u{e9}");
    }

    fn server(ip: &str, port: u16) -> ServerInfo {
        ServerInfo {
            ip: ip.into(),
            http_port: port,
            ..ServerInfo::default()
        }
    }

    /// What `replies` give, one per call.
    async fn collected(
        replies: impl IntoIterator<Item = io::Result<(IpAddr, ServerInfo)>>,
    ) -> io::Result<Vec<ServerInfo>> {
        let mut replies = replies.into_iter();
        let end = Instant::now() + Duration::from_secs(2);
        collect(end, || {
            let reply = replies.next();
            async {
                match reply {
                    Some(reply) => reply,
                    None => std::future::pending().await,
                }
            }
        })
        .await
    }

    fn sender(last: u8) -> IpAddr {
        Ipv4Addr::new(10, 0, 0, last).into()
    }

    #[tokio::test(start_paused = true)]
    async fn the_list_of_servers_is_bounded() {
        let replies = (0..100).map(|i| Ok((sender(i), server("10.0.1.1", 9000 + u16::from(i)))));
        assert_eq!(collected(replies).await.unwrap().len(), MAX_SERVERS);
    }

    #[tokio::test(start_paused = true)]
    async fn one_sender_does_not_fill_the_list() {
        let many = (0..100).map(|i| Ok((sender(1), server("10.0.1.1", 9000 + i))));
        let other = Ok((sender(2), server("10.0.0.2", 9000)));
        let found = collected(many.chain([other])).await.unwrap();
        assert_eq!(found.len(), MAX_PER_SENDER + 1);
        assert_eq!(found[MAX_PER_SENDER].ip, "10.0.0.2");
    }

    #[tokio::test(start_paused = true)]
    async fn an_error_keeps_the_servers_found() {
        let down = || Err(io::ErrorKind::NetworkDown.into());
        let found = collected([Ok((sender(1), server("10.0.0.1", 9000))), down()]).await;
        assert_eq!(found.unwrap().len(), 1);
        let none = collected([down()]).await;
        assert_eq!(none.unwrap_err().kind(), io::ErrorKind::NetworkDown);
    }

    #[tokio::test(start_paused = true)]
    async fn no_answer_is_an_empty_list() {
        let addr = fake_server(&[]).await;
        let found = discover_all(addr, Duration::from_secs(2)).await.unwrap();
        assert!(found.is_empty());
    }
}
