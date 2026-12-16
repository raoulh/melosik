//! The fake radio as a player sees it: headers, stream layout, concurrent clients, hostile
//! clients and shutdown. Every read is bounded by a socket timeout that ends in a panic.

use melosik_testkit::FakeRadio;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const READ_LIMIT: Duration = Duration::from_secs(10);

fn connect(port: u16) -> TcpStream {
    let c = TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|e| panic!("connect: {e}"));
    c.set_read_timeout(Some(READ_LIMIT))
        .unwrap_or_else(|e| panic!("timeout: {e}"));
    c
}

fn request(port: u16, raw: &[u8]) -> TcpStream {
    let mut c = connect(port);
    c.write_all(raw).unwrap_or_else(|e| panic!("send: {e}"));
    c
}

fn get(port: u16) -> TcpStream {
    request(port, b"GET /stream HTTP/1.0\r\nIcy-MetaData: 1\r\n\r\n")
}

fn head(c: &mut TcpStream) -> String {
    let mut text = Vec::new();
    let mut byte = [0u8; 1];
    while !text.ends_with(b"\r\n\r\n") {
        assert!(text.len() < 1024, "no end of headers in 1 KiB");
        c.read_exact(&mut byte)
            .unwrap_or_else(|e| panic!("header: {e}"));
        text.push(byte[0]);
    }
    String::from_utf8(text).unwrap_or_else(|e| panic!("{e}"))
}

fn body(c: &mut TcpStream, n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    c.read_exact(&mut v)
        .unwrap_or_else(|e| panic!("body of {n}: {e}"));
    v
}

fn start(metaint: usize) -> FakeRadio {
    FakeRadio::start(metaint).unwrap_or_else(|e| panic!("start: {e}"))
}

#[test]
fn the_headers_are_exact_for_any_block_length() {
    for metaint in [0usize, 1, 16, 8192, 16000] {
        let radio = start(metaint);
        let mut c = get(radio.port());
        assert_eq!(
            head(&mut c),
            format!(
                "HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nicy-name: Bench radio\r\n\
                 icy-metaint: {metaint}\r\n\r\n"
            ),
            "metaint {metaint}"
        );
    }
}

#[test]
fn the_stream_is_silence_with_an_empty_metadata_byte_after_every_block() {
    for metaint in [0usize, 1, 5, 64] {
        let radio = start(metaint);
        let mut c = get(radio.port());
        head(&mut c);
        let blocks = 40;
        let data = body(&mut c, blocks * (metaint + 1));
        assert!(data.iter().all(|b| *b == 0), "metaint {metaint}");
    }
}

#[test]
fn a_client_that_does_not_ask_for_metadata_still_gets_the_header() {
    let radio = start(32);
    let mut c = request(radio.port(), b"GET /other HTTP/1.0\r\n\r\n");
    assert!(head(&mut c).contains("icy-metaint: 32\r\n"));
    assert_eq!(radio.requests(), ["GET /other HTTP/1.0"]);
}

#[test]
fn two_radios_listen_on_distinct_ports_with_their_own_block_length() {
    let (a, b) = (start(10), start(20));
    assert_ne!(a.port(), b.port());
    let (ha, hb) = (head(&mut get(a.port())), head(&mut get(b.port())));
    assert!(ha.contains("icy-metaint: 10\r\n"), "{ha}");
    assert!(hb.contains("icy-metaint: 20\r\n"), "{hb}");
    assert_eq!(a.requests().len(), 1);
    assert_eq!(b.requests().len(), 1);
}

#[test]
fn requests_are_recorded_in_the_order_they_were_served() {
    let radio = start(8);
    for path in ["/one", "/two", "/three"] {
        let mut c = request(
            radio.port(),
            format!("GET {path} HTTP/1.0\r\nIcy-MetaData: 1\r\n\r\n").as_bytes(),
        );
        head(&mut c);
    }
    assert_eq!(
        radio.requests(),
        [
            "GET /one HTTP/1.0",
            "GET /two HTTP/1.0",
            "GET /three HTTP/1.0"
        ]
    );
}

#[test]
fn several_clients_are_served_at_once() {
    let radio = start(4);
    let mut clients: Vec<TcpStream> = (0..5).map(|_| get(radio.port())).collect();
    for c in &mut clients {
        head(c);
        assert!(body(c, 50).iter().all(|b| *b == 0));
    }
    assert_eq!(radio.requests().len(), 5);
}

#[test]
fn a_client_that_leaves_without_a_word_does_not_stop_the_radio() {
    let radio = start(8);
    drop(connect(radio.port()));
    drop(request(radio.port(), b"GET /stream HTTP/1.0\r\n"));
    let mut c = get(radio.port());
    assert!(head(&mut c).starts_with("HTTP/1.0 200 OK\r\n"));
    assert!(body(&mut c, 18).iter().all(|b| *b == 0));
}

#[test]
fn a_client_that_hangs_up_mid_stream_does_not_stop_the_radio() {
    let radio = start(8);
    let mut c = get(radio.port());
    head(&mut c);
    body(&mut c, 100);
    drop(c);
    let mut d = get(radio.port());
    assert!(head(&mut d).contains("icy-metaint: 8\r\n"));
}

#[test]
fn dropping_the_radio_ends_every_stream_and_closes_the_port() {
    let radio = start(16);
    let port = radio.port();
    let mut clients: Vec<TcpStream> = (0..3).map(|_| get(port)).collect();
    for c in &mut clients {
        head(c);
        body(c, 8);
    }
    drop(radio);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    let mut chunk = [0u8; 4096];
    for c in &mut clients {
        // The server threads end the stream once they see the stop flag; a read that times out
        // instead of reaching the end is a failure.
        loop {
            match c.read(&mut chunk) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break,
                Err(e) => panic!("the stream did not end: {e}"),
            }
        }
    }
}

#[test]
fn the_peer_of_every_request_is_recorded_in_order() {
    let radio = start(8);
    for _ in 0..2 {
        head(&mut get(radio.port()));
    }
    let local = std::net::IpAddr::from(std::net::Ipv4Addr::LOCALHOST);
    assert_eq!(radio.peers(), [local, local]);
}

#[test]
fn a_client_that_closes_its_side_after_the_request_line_still_gets_the_stream() {
    let radio = start(8);
    let mut c = request(radio.port(), b"GET /stream HTTP/1.0\r\n");
    c.shutdown(std::net::Shutdown::Write)
        .unwrap_or_else(|e| panic!("shutdown: {e}"));
    assert!(head(&mut c).starts_with("HTTP/1.0 200 OK\r\n"));
}
