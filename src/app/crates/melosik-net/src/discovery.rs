//! LMS discovery: one request to `target`, a broadcast address or a server.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use melosik_lms::discovery::{ServerInfo, parse, request};
use tokio::net::UdpSocket;
use tokio::time::{Instant, timeout_at};

/// Anything on the network can answer: the list of servers is kept to what a screen can use.
pub const MAX_SERVERS: usize = 32;

/// First valid reply; `Ok(None)` when no server answered within `wait`. An empty announced
/// address is replaced by the sender's.
pub async fn discover(target: SocketAddr, wait: Duration) -> io::Result<Option<ServerInfo>> {
    let end = Instant::now() + wait;
    let sock = ask(target).await?;
    match timeout_at(end, reply(&sock)).await {
        Ok(found) => found.map(Some),
        Err(_) => Ok(None),
    }
}

/// Every server that answers within `wait`, in the order of their replies.
pub async fn discover_all(target: SocketAddr, wait: Duration) -> io::Result<Vec<ServerInfo>> {
    let end = Instant::now() + wait;
    let sock = ask(target).await?;
    let mut found: Vec<ServerInfo> = Vec::new();
    while found.len() < MAX_SERVERS {
        let Ok(info) = timeout_at(end, reply(&sock)).await else {
            break;
        };
        let info = info?;
        if !found
            .iter()
            .any(|s| (&s.ip, s.http_port) == (&info.ip, info.http_port))
        {
            found.push(info);
        }
    }
    Ok(found)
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

async fn reply(sock: &UdpSocket) -> io::Result<ServerInfo> {
    let mut buf = [0u8; 1500];
    loop {
        let (n, from) = sock.recv_from(&mut buf).await?;
        if let Some(mut info) = parse(&buf[..n]) {
            if info.ip.is_empty() {
                info.ip = from.ip().to_string();
            }
            return Ok(info);
        }
        tracing::debug!(%from, "not an LMS discovery reply");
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
    async fn the_list_of_servers_is_bounded() {
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = sock.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = [0u8; 64];
            let (_, from) = sock.recv_from(&mut buf).await.unwrap();
            for port in 10_000..10_100 {
                let reply = format!("EIPAD\x0810.0.0.2JSON\x05{port}");
                sock.send_to(reply.as_bytes(), from).await.unwrap();
            }
        });
        let found = discover_all(addr, Duration::from_secs(60)).await.unwrap();
        assert_eq!(found.len(), MAX_SERVERS);
    }

    #[tokio::test(start_paused = true)]
    async fn no_answer_is_an_empty_list() {
        let addr = fake_server(&[]).await;
        let found = discover_all(addr, Duration::from_secs(2)).await.unwrap();
        assert!(found.is_empty());
    }
}
