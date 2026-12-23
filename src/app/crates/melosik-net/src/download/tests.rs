use melosik_lms::Transport;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::*;

const PATH: &str = "/music/12/download";
const PATIENCE: Duration = Duration::from_secs(10);

struct Server {
    port: u16,
    /// The request head, once the client has closed.
    task: JoinHandle<String>,
}

/// Answers one request, then keeps the socket open until the client leaves, or closes it.
async fn serve(head: &str, body: Vec<u8>, close: bool) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let head = format!("HTTP/1.1 {head}\r\n\r\n");
    let task = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.windows(4).any(|end| end == b"\r\n\r\n") {
            request.push(sock.read_u8().await.unwrap());
        }
        sock.write_all(head.as_bytes()).await.unwrap();
        let _ = sock.write_all(&body).await;
        if close {
            sock.shutdown().await.ok();
        }
        // A client that leaves with bytes unread resets the connection.
        let _ = sock.read(&mut [0; 16]).await;
        String::from_utf8(request).unwrap()
    });
    Server { port, task }
}

fn sent(len: usize) -> String {
    format!("200 OK\r\nContent-Type: audio/x-flac\r\nContent-Length: {len}")
}

fn http(server: &Server, timeout: Duration) -> HyperTransport {
    HyperTransport::new("127.0.0.1", server.port, timeout)
}

#[tokio::test]
async fn a_file_arrives_whole_in_small_chunks() {
    let file: Vec<u8> = (0..1_000_000_u32).map(|i| (i / 7) as u8).collect();
    let server = serve(&sent(file.len()), file.clone(), false).await;
    let mut body = http(&server, PATIENCE).download(PATH).await.unwrap();
    let mut got = Vec::new();
    while let Some(chunk) = body.chunk().await.unwrap() {
        assert!(
            chunk.len() <= 2 * READ_AHEAD,
            "{} bytes at once",
            chunk.len()
        );
        got.extend_from_slice(&chunk);
    }
    assert!(got == file, "{} bytes of {}", got.len(), file.len());
}

#[tokio::test]
async fn a_download_sends_what_every_other_request_sends() {
    let server = serve(&sent(2), b"ab".to_vec(), true).await;
    let transport = http(&server, PATIENCE);
    drop(transport.download(PATH).await.unwrap());
    let download = server.task.await.unwrap();

    let other = serve(&sent(2), b"ab".to_vec(), true).await;
    http(&other, PATIENCE).get(PATH, 2).await.unwrap();
    let get = other.task.await.unwrap();
    let port = |text: String, port: u16| text.replace(&port.to_string(), "PORT");
    assert_eq!(port(download, server.port), port(get, other.port));
}

#[tokio::test]
async fn a_refused_file_gives_its_status() {
    let server = serve("404 Not Found\r\nContent-Length: 0", Vec::new(), true).await;
    let refused = http(&server, PATIENCE).download(PATH).await;
    assert_eq!(refused.err(), Some(TransportError::Status(404)));
}

#[tokio::test]
async fn a_file_cut_short_is_an_error() {
    let server = serve(&sent(100), vec![1; 40], true).await;
    let mut body = http(&server, PATIENCE).download(PATH).await.unwrap();
    let mut got = 0;
    let end = loop {
        match body.chunk().await {
            Ok(Some(chunk)) => got += chunk.len(),
            end => break end,
        }
    };
    assert_eq!(got, 40);
    assert!(matches!(end, Err(TransportError::Http(_))), "{end:?}");
}

#[tokio::test]
async fn a_file_without_a_length_is_refused() {
    let server = serve("200 OK", vec![1; 40], true).await;
    let refused = http(&server, PATIENCE).download(PATH).await;
    assert!(matches!(refused.err(), Some(TransportError::Http(_))));
}

#[tokio::test]
async fn a_server_silent_in_the_middle_of_a_file_times_out() {
    let server = serve(&sent(100), vec![1; 40], false).await;
    let transport = http(&server, Duration::from_millis(100));
    let mut body = transport.download(PATH).await.unwrap();
    let end = loop {
        match body.chunk().await {
            Ok(Some(_)) => {}
            end => break end,
        }
    };
    assert_eq!(end, Err(TransportError::Timeout));
}

#[tokio::test]
async fn leaving_a_file_closes_its_connection() {
    let server = serve(&sent(8 << 20), vec![1; 8 << 20], false).await;
    let mut body = http(&server, PATIENCE).download(PATH).await.unwrap();
    body.chunk().await.unwrap();
    drop(body);
    tokio::time::timeout(PATIENCE, server.task)
        .await
        .expect("the server still waits for its client")
        .unwrap();
}

#[tokio::test]
async fn the_kernel_holds_little_for_a_reader_that_waits() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket = small_buffer(listener.local_addr().unwrap()).await.unwrap();
    let held = rustix::net::sockopt::socket_recv_buffer_size(&socket).unwrap();
    assert!(held <= 2 * RECEIVE_BUFFER as usize, "{held}");
}

#[tokio::test]
async fn a_path_that_is_not_one_is_an_error() {
    let server = serve(&sent(0), Vec::new(), true).await;
    let got = http(&server, PATIENCE)
        .download("/music/1 2/download")
        .await;
    assert!(matches!(got, Err(TransportError::Http(_))));
}

#[tokio::test]
async fn an_ipv6_server_gets_a_socket_of_its_family() {
    const EAFNOSUPPORT: i32 = 97;
    // Nobody listens on port 1, and the address may be missing: only the family matters.
    let e = small_buffer("[::1]:1".parse().unwrap()).await.unwrap_err();
    assert_ne!(e.raw_os_error(), Some(EAFNOSUPPORT), "{e}");
}
