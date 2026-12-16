//! LMS discovery: one request to `target` (a broadcast address or a configured server),
//! first valid reply wins.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use melosik_lms::discovery::{ServerInfo, parse, request};
use tokio::net::UdpSocket;

/// `Ok(None)` when no server answered within `wait`. An empty announced address is
/// replaced by the sender's.
pub async fn discover(target: SocketAddr, wait: Duration) -> io::Result<Option<ServerInfo>> {
    let bind: IpAddr = if target.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)
    };
    let sock = UdpSocket::bind((bind, 0)).await?;
    sock.set_broadcast(true)?;
    sock.send_to(&request(), target).await?;
    let mut buf = [0u8; 1500];
    let found = tokio::time::timeout(wait, async {
        loop {
            let (n, from) = sock.recv_from(&mut buf).await?;
            if let Some(mut info) = parse(&buf[..n]) {
                if info.ip.is_empty() {
                    info.ip = from.ip().to_string();
                }
                return Ok::<_, io::Error>(info);
            }
            tracing::debug!(%from, "not an LMS discovery reply");
        }
    })
    .await;
    match found {
        Ok(Ok(info)) => Ok(Some(info)),
        Ok(Err(e)) => Err(e),
        Err(_) => Ok(None),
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
}
