//! Files LMS sends whole, handed on chunk by chunk with a bound on what is held.

use std::net::SocketAddr;
use std::time::Duration;

use http_body_util::{BodyExt, Empty};
use hyper::Request;
use hyper::body::{Body as _, Bytes, Incoming};
use hyper::client::conn::http1;
use hyper::header::{CONTENT_TYPE, HOST};
use hyper_util::rt::TokioIo;
use melosik_lms::TransportError;
use tokio::net::{TcpSocket, TcpStream};
use tokio::task::JoinSet;

use crate::transport::{HyperTransport, http_error};

/// hyper reads up to about 400 KiB ahead by default. A chunk may be twice this: a read lands
/// behind what is left of the one before.
const READ_AHEAD: usize = 8 << 10;

/// What the kernel may hold for a reader that waits; it reserves twice this. Left alone it
/// grows with the speed of the link, up to several MiB.
const RECEIVE_BUFFER: u32 = 32 << 10;

pub trait Download {
    type Body: Chunks;
    /// Returns once LMS has answered; the body comes from [`Chunks::chunk`], and dropping it
    /// closes the connection.
    fn download(&self, path: &str) -> impl Future<Output = Result<Self::Body, TransportError>>;
}

pub trait Chunks {
    type Chunk: AsRef<[u8]>;

    /// None at the end of a file received whole; one cut short is an error.
    fn chunk(&mut self) -> impl Future<Output = Result<Option<Self::Chunk>, TransportError>>;
}

pub struct FileBody {
    body: Incoming,
    /// Bounds each chunk and not the whole file: the reader may wait between two for as long
    /// as it wants.
    timeout: Duration,
    /// Aborts the connection when dropped.
    _conn: JoinSet<()>,
}

impl Download for HyperTransport {
    type Body = FileBody;

    async fn download(&self, path: &str) -> Result<FileBody, TransportError> {
        tokio::time::timeout(self.timeout(), open(self, path))
            .await
            .unwrap_or(Err(TransportError::Timeout))
    }
}

async fn open(http: &HyperTransport, path: &str) -> Result<FileBody, TransportError> {
    let stream = http.connect_with(small_buffer).await?;
    let (mut sender, conn) = http1::Builder::new()
        .read_buf_exact_size(Some(READ_AHEAD))
        .handshake(TokioIo::new(stream))
        .await
        .map_err(http_error)?;
    let mut task = JoinSet::new();
    task.spawn(async move {
        if let Err(e) = conn.await {
            tracing::debug!(error = %e, "LMS connection closed");
        }
    });
    let req = Request::get(path)
        .header(HOST, http.authority())
        .header(CONTENT_TYPE, "application/json")
        .body(Empty::<Bytes>::new())
        .map_err(|e| TransportError::Http(e.to_string()))?;
    let res = sender.send_request(req).await.map_err(http_error)?;
    if !res.status().is_success() {
        return Err(TransportError::Status(res.status().as_u16()));
    }
    let body = res.into_body();
    // Without a length, a file cut short looks like a whole one.
    if body.size_hint().exact().is_none() {
        return Err(TransportError::Http("a file without a length".into()));
    }
    Ok(FileBody {
        body,
        timeout: http.timeout(),
        _conn: task,
    })
}

async fn small_buffer(addr: SocketAddr) -> std::io::Result<TcpStream> {
    let socket = if addr.is_ipv4() {
        TcpSocket::new_v4()
    } else {
        TcpSocket::new_v6()
    }?;
    socket.set_recv_buffer_size(RECEIVE_BUFFER)?;
    socket.connect(addr).await
}

impl Chunks for FileBody {
    type Chunk = Bytes;

    async fn chunk(&mut self) -> Result<Option<Bytes>, TransportError> {
        loop {
            let frame = tokio::time::timeout(self.timeout, self.body.frame())
                .await
                .map_err(|_| TransportError::Timeout)?;
            match frame {
                None => return Ok(None),
                // Trailers carry no data.
                Some(frame) => {
                    if let Ok(data) = frame.map_err(http_error)?.into_data() {
                        return Ok(Some(data));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
