//! Reads the HTTP stream that LMS asks for in `strm s` into the stream ring.
//!
//! Follows squeezelite stream.c (commit b02a9ac7): the request is sent as the server wrote it,
//! the response headers are read up to the empty line within `MAX_HEADER` bytes and go back to
//! the server in RESP, and the way the stream ends picks the DSCO reason. LMS reads those
//! reasons in Slim/Networking/Slimproto.pm (public/9.1, commit 8ef55482).
//!
//! One difference: sending the request and reading the headers must end within
//! `HEADER_TIMEOUT`, or the stream ends with `Dsco::Timeout`. squeezelite waits for ever, and
//! a server that accepts but never answers leaves LMS and the alarm without any signal. The
//! body has no such bound, as in squeezelite: a pause may leave it idle for hours.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use melosik_player::{Dsco, EngineStatus, StreamEvent, StreamProducer};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time;

/// Longest response header block, terminator included, as in squeezelite.
pub const MAX_HEADER: usize = 4096;
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(15);
/// How often a full ring is checked for room: the consumer has no way to wake the producer.
pub const FULL_RECHECK: Duration = Duration::from_millis(100);
const READ_CHUNK: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamRequest {
    pub addr: SocketAddr,
    /// HTTP request from `strm`, sent unchanged.
    pub request: Vec<u8>,
}

/// Streams one track into `ring` and reports its progress on `events`, ending with
/// `StreamEvent::Closed`. Dropping the future closes the socket; the producer is dropped on
/// return, which tells the engine that no more bytes will come. Body bytes are added to
/// `status.bytes_received`.
pub async fn run_stream(
    req: StreamRequest,
    mut ring: StreamProducer,
    status: Arc<EngineStatus>,
    events: mpsc::Sender<StreamEvent>,
) {
    let reason = stream(&req, &mut ring, &status, &events).await;
    tracing::debug!(addr = %req.addr, ?reason, "stream closed");
    // Nobody listens any more when the stream was replaced: nothing to report.
    let _ = events.send(StreamEvent::Closed(reason)).await;
}

async fn stream(
    req: &StreamRequest,
    ring: &mut StreamProducer,
    status: &EngineStatus,
    events: &mpsc::Sender<StreamEvent>,
) -> Dsco {
    let mut sock = match time::timeout(CONNECT_TIMEOUT, TcpStream::connect(req.addr)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            tracing::warn!(addr = %req.addr, error = %e, "stream connection failed");
            return Dsco::Unreachable;
        }
        Err(_) => {
            tracing::warn!(addr = %req.addr, "stream connection timed out");
            return Dsco::Unreachable;
        }
    };
    if events.send(StreamEvent::Connected).await.is_err() {
        return Dsco::LocalReset;
    }
    let exchange = async {
        if let Err(e) = sock.write_all(&req.request).await {
            tracing::warn!(error = %e, "stream request not sent");
            return Err(Dsco::LocalReset);
        }
        read_headers(&mut sock).await.map_err(|e| {
            tracing::warn!(error = %e, "stream headers unreadable");
            Dsco::LocalReset
        })
    };
    let (headers, body) = match time::timeout(HEADER_TIMEOUT, exchange).await {
        Ok(Ok(h)) => h,
        Ok(Err(reason)) => return reason,
        Err(_) => {
            tracing::warn!(addr = %req.addr, "no stream headers in time");
            return Dsco::Timeout;
        }
    };
    if events.send(StreamEvent::Headers(headers)).await.is_err() {
        return Dsco::LocalReset;
    }
    status.bytes_received.fetch_add(body.len() as u64, Relaxed);
    if !push_all(ring, &body).await {
        return Dsco::LocalReset;
    }
    read_body(&mut sock, ring, status).await
}

#[derive(Debug, thiserror::Error)]
enum HeaderError {
    #[error("no end of headers within {MAX_HEADER} bytes")]
    TooLong,
    #[error("connection closed before the end of headers")]
    Eof,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Returns the header block with its terminator, and the body bytes read past it. Every read
/// is capped by the room left under `MAX_HEADER`, so a server that never ends its headers
/// costs at most that much.
async fn read_headers<R: AsyncRead + Unpin>(
    sock: &mut R,
) -> Result<(Vec<u8>, Vec<u8>), HeaderError> {
    let mut buf = vec![0u8; MAX_HEADER];
    let mut have = 0;
    loop {
        if have == MAX_HEADER {
            return Err(HeaderError::TooLong);
        }
        let n = sock.read(&mut buf[have..]).await?;
        if n == 0 {
            return Err(HeaderError::Eof);
        }
        // The terminator may straddle two reads.
        let from = have.saturating_sub(3);
        have += n;
        if let Some(i) = buf[from..have].windows(4).position(|w| w == b"\r\n\r\n") {
            let end = from + i + 4;
            let body = buf[end..have].to_vec();
            buf.truncate(end);
            return Ok((buf, body));
        }
    }
}

/// Copies the body into the ring. The socket is only read for as many bytes as the ring has
/// room for; when it is full, nothing is read and TCP flow control holds the server back.
async fn read_body(sock: &mut TcpStream, ring: &mut StreamProducer, status: &EngineStatus) -> Dsco {
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        let Some(room) = wait_room(ring).await else {
            return Dsco::LocalReset;
        };
        let want = room.min(buf.len());
        match sock.read(&mut buf[..want]).await {
            Ok(0) => return Dsco::Ok,
            Ok(n) => {
                status.bytes_received.fetch_add(n as u64, Relaxed);
                // Cannot fall short: n is within the room and this is the only producer.
                let _ = ring.push_partial_slice(&buf[..n]);
            }
            Err(e) => {
                tracing::warn!(error = %e, "stream read failed");
                return Dsco::RemoteReset;
            }
        }
    }
}

/// Room in the ring; once it is full, waits until a good share is free, so that a draining
/// ring is refilled in large reads rather than a few bytes per recheck. Any room is taken
/// before that: the engine may wait for a full ring before it consumes anything. `None` once
/// the engine dropped it.
// `&mut`: a shared reference to the producer is not `Send`, so it cannot live across an await.
async fn wait_room(ring: &mut StreamProducer) -> Option<usize> {
    let enough = READ_CHUNK.min(ring.buffer().capacity() / 4).max(1);
    let mut full = false;
    loop {
        if ring.is_abandoned() {
            return None;
        }
        let room = ring.slots();
        if room >= enough || (room > 0 && !full) {
            return Some(room);
        }
        full = true;
        time::sleep(FULL_RECHECK).await;
    }
}

async fn push_all(ring: &mut StreamProducer, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        if wait_room(ring).await.is_none() {
            return false;
        }
        data = ring.push_partial_slice(data).1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn headers_split_across_reads_are_found() {
        let (mut a, mut b) = tokio::io::duplex(8);
        tokio::spawn(async move {
            let _ = b.write_all(b"HTTP/1.0 200 OK\r\nX: y\r\n\r\nbody").await;
        });
        let (h, body) = read_headers(&mut a).await.unwrap();
        assert_eq!(h, b"HTTP/1.0 200 OK\r\nX: y\r\n\r\n");
        // The rest of the body is still in the pipe or already read: only a prefix is here.
        assert!(b"body".starts_with(&body));
    }

    #[tokio::test]
    async fn header_block_of_exactly_the_limit_is_accepted() {
        let mut block = vec![b'a'; MAX_HEADER - 4];
        block.extend_from_slice(b"\r\n\r\n");
        let (mut a, mut b) = tokio::io::duplex(MAX_HEADER * 2);
        b.write_all(&block).await.unwrap();
        b.write_all(b"xyz").await.unwrap();
        let (h, body) = read_headers(&mut a).await.unwrap();
        assert_eq!((h.len(), body), (MAX_HEADER, Vec::new()));
    }

    #[tokio::test]
    async fn one_byte_over_the_limit_is_refused() {
        let mut block = vec![b'a'; MAX_HEADER - 3];
        block.extend_from_slice(b"\r\n\r\n");
        let (mut a, mut b) = tokio::io::duplex(MAX_HEADER * 2);
        b.write_all(&block).await.unwrap();
        assert!(matches!(
            read_headers(&mut a).await,
            Err(HeaderError::TooLong)
        ));
    }

    #[tokio::test]
    async fn eof_inside_headers_is_an_error() {
        let (mut a, mut b) = tokio::io::duplex(64);
        b.write_all(b"HTTP/1.0 200 OK\r\n").await.unwrap();
        drop(b);
        assert!(matches!(read_headers(&mut a).await, Err(HeaderError::Eof)));
    }
}
