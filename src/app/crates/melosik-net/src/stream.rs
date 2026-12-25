//! Reads the HTTP stream that LMS asks for in `strm s` into the stream ring.
//!
//! Follows squeezelite stream.c (commit b02a9ac7): the request is sent as the server wrote it,
//! the response headers are read up to the empty line within `MAX_HEADER` bytes and go back to
//! the server in RESP, and the way the stream ends picks the DSCO reason. LMS reads those
//! reasons in Slim/Networking/Slimproto.pm (public/9.1, commit 8ef55482).
//!
//! One difference: sending the request and reading the headers must end within
//! `HEADER_TIMEOUT`, or the stream ends with `Dsco::Timeout`. squeezelite waits for ever, and
//! a server that accepts but never answers leaves LMS and the alarm without any signal. In the
//! same way, a direct stream reads no body before `cont` and waits for it at most
//! `CONT_TIMEOUT`, whether the headers carry the interval or not. A body read that gets no byte
//! for `BODY_SILENCE` ends the stream as if the server had closed it: by then the player has
//! usually run dry and LMS is usually rebuffering, where only a normal close leads it to stream
//! the radio again; an error reason makes it stop. A full ring is not read, so a pause may still
//! leave the body idle for hours.
//!
//! Shoutcast metadata is taken out of the body before the ring (see `icy`). The interval
//! comes from the response headers; failing that, from `cont` for a direct stream, as
//! squeezelite does, and a stream proxied by LMS has none.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use melosik_player::{Dsco, EngineStatus, StreamEvent, StreamProducer};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time;

use crate::icy::{self, Icy, Piece};

/// Longest response header block, terminator included, as in squeezelite.
pub const MAX_HEADER: usize = 4096;
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(15);
/// LMS sends `cont` as soon as it has read the RESP; nothing has played meanwhile.
pub const CONT_TIMEOUT: Duration = Duration::from_secs(10);
/// A radio that goes silent with its connection open would otherwise never end.
pub const BODY_SILENCE: Duration = Duration::from_secs(30);
/// How often a full ring is checked for room: the consumer has no way to wake the producer.
pub const FULL_RECHECK: Duration = Duration::from_millis(100);
const READ_CHUNK: usize = 16 * 1024;

#[derive(Debug)]
pub struct StreamRequest {
    pub addr: SocketAddr,
    /// HTTP request from `strm`, sent unchanged.
    pub request: Vec<u8>,
    /// For a direct stream, the metadata interval of `cont`. Dropping the sender before it
    /// sends ends the stream.
    pub cont: Option<oneshot::Receiver<u32>>,
}

/// Streams one track into `ring` and reports its progress on `events`, ending with
/// `StreamEvent::Closed` unless the engine discarded the stream. Dropping the future closes the
/// socket; the producer is dropped on return, which tells the engine that no more bytes will
/// come. Audio bytes are added to `status.bytes_received`, metadata bytes are not, as in
/// squeezelite. `status.stream_whole` is set when the server ends the body.
pub async fn run_stream(
    mut req: StreamRequest,
    mut ring: StreamProducer,
    status: Arc<EngineStatus>,
    events: mpsc::Sender<StreamEvent>,
) {
    let reason = stream(&mut req, &mut ring, &status, &events).await;
    tracing::debug!(addr = %req.addr, ?reason, "stream closed");
    if ring.discarded() {
        return;
    }
    // Nobody listens any more when the stream was replaced: nothing to report.
    let _ = events.send(StreamEvent::Closed(reason)).await;
}

async fn stream(
    req: &mut StreamRequest,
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
    let metaint = icy::header_metaint(&headers);
    if events.send(StreamEvent::Headers(headers)).await.is_err() {
        return Dsco::LocalReset;
    }
    // A direct stream reads no body before `cont`, even with the interval in the headers, as
    // squeezelite does: TCP flow control holds the server back meanwhile.
    let cont = match req.cont.take() {
        Some(cont) => match time::timeout(CONT_TIMEOUT, cont).await {
            Ok(Ok(m)) => Some(m),
            Ok(Err(_)) => return Dsco::LocalReset,
            Err(_) => {
                tracing::warn!(addr = %req.addr, "no cont in time");
                return Dsco::Timeout;
            }
        },
        None => None,
    };
    // The header wins over `cont`, which carries what LMS parsed from the same header.
    let metaint = match (metaint, cont) {
        (Some(m), _) => m,
        (None, Some(m)) => m,
        (None, None) => 0,
    };
    let mut icy = Icy::new(metaint);
    if !feed(&mut icy, &body, ring, status, events).await {
        return Dsco::LocalReset;
    }
    read_body(&mut sock, &mut icy, ring, status, events).await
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
/// An end of the body, even inside a metadata block, is reported as a normal end (DSCO 0),
/// where squeezelite stops without a DSCO and leaves LMS waiting for the track.
async fn read_body(
    sock: &mut TcpStream,
    icy: &mut Icy,
    ring: &mut StreamProducer,
    status: &EngineStatus,
    events: &mpsc::Sender<StreamEvent>,
) -> Dsco {
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        let Some(room) = wait_room(ring).await else {
            return Dsco::LocalReset;
        };
        let want = room.min(buf.len());
        let Ok(read) = time::timeout(BODY_SILENCE, sock.read(&mut buf[..want])).await else {
            tracing::warn!("stream silent, given up");
            return Dsco::Ok;
        };
        match read {
            Ok(0) => {
                status.stream_whole.store(true, Relaxed);
                return Dsco::Ok;
            }
            Ok(n) => {
                if !feed(icy, &buf[..n], ring, status, events).await {
                    return Dsco::LocalReset;
                }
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

/// Audio goes to the ring, metadata to `events`; false once either is gone.
async fn feed(
    icy: &mut Icy,
    mut data: &[u8],
    ring: &mut StreamProducer,
    status: &EngineStatus,
    events: &mpsc::Sender<StreamEvent>,
) -> bool {
    while let Some(piece) = icy.next(&mut data) {
        let alive = match piece {
            Piece::Audio(a) => {
                status.bytes_received.fetch_add(a.len() as u64, Relaxed);
                push_all(ring, a).await
            }
            Piece::Meta(m) => events.send(StreamEvent::Meta(m)).await.is_ok(),
        };
        if !alive {
            return false;
        }
    }
    true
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
