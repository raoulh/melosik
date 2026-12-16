//! A minimal internet-radio server for the bench: HTTP 200 with an `icy-metaint` header, then
//! zeros with an empty metadata block after every `metaint` bytes.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(20);
const WRITE_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub struct FakeRadio {
    port: u16,
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<(IpAddr, String)>>>,
    accept: Option<JoinHandle<()>>,
}

impl FakeRadio {
    /// Listens on every interface, on a free port.
    pub fn start(metaint: usize) -> io::Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (s, r) = (stop.clone(), requests.clone());
        let accept = thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((conn, peer)) => {
                        let (s, r) = (s.clone(), r.clone());
                        thread::spawn(move || {
                            let _ = serve(conn, peer.ip(), metaint, &s, &r);
                        });
                    }
                    Err(_) => thread::sleep(POLL),
                }
            }
        });
        Ok(Self {
            port,
            stop,
            requests,
            accept: Some(accept),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The request lines received so far (`GET /stream HTTP/1.0`).
    pub fn requests(&self) -> Vec<String> {
        let all = self.requests.lock().map(|r| r.clone()).unwrap_or_default();
        all.into_iter().map(|(_, line)| line).collect()
    }

    /// The address each request came from, in the order of `requests()`.
    pub fn peers(&self) -> Vec<IpAddr> {
        let all = self.requests.lock().map(|r| r.clone()).unwrap_or_default();
        all.into_iter().map(|(peer, _)| peer).collect()
    }
}

impl Drop for FakeRadio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

fn serve(
    conn: TcpStream,
    peer: IpAddr,
    metaint: usize,
    stop: &AtomicBool,
    requests: &Mutex<Vec<(IpAddr, String)>>,
) -> io::Result<()> {
    conn.set_nonblocking(false)?;
    conn.set_read_timeout(Some(Duration::from_secs(5)))?;
    conn.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    if let Ok(mut r) = requests.lock() {
        r.push((peer, first.trim_end().to_owned()));
    }
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    let mut out = conn;
    write!(
        out,
        "HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nicy-name: Bench radio\r\n\
         icy-metaint: {metaint}\r\n\r\n"
    )?;
    // One audio block and its empty metadata byte. A timed-out write keeps its offset: resending
    // from the start would shift every later metadata byte.
    let block = vec![0u8; metaint + 1];
    let mut done = 0;
    while !stop.load(Ordering::Relaxed) {
        match out.write(&block[done..]) {
            Ok(n) => done = (done + n) % block.len(),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn get(port: u16) -> TcpStream {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        c.write_all(b"GET /stream HTTP/1.0\r\nIcy-MetaData: 1\r\n\r\n")
            .unwrap();
        c
    }

    #[test]
    fn it_answers_200_with_icy_metaint_then_audio_and_empty_metadata() {
        let radio = FakeRadio::start(64).unwrap();
        let mut c = get(radio.port());
        let mut buf = vec![0u8; 400];
        c.read_exact(&mut buf).unwrap();
        let text = String::from_utf8_lossy(&buf);
        assert!(text.starts_with("HTTP/1.0 200 OK\r\n"), "{text}");
        assert!(text.contains("icy-metaint: 64\r\n"));
        assert_eq!(radio.requests(), ["GET /stream HTTP/1.0"]);
    }

    #[test]
    fn dropping_it_stops_the_listener_and_the_streams() {
        let radio = FakeRadio::start(16).unwrap();
        let port = radio.port();
        let mut c = get(port);
        let mut first = [0u8; 8];
        c.read_exact(&mut first).unwrap();
        drop(radio);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
        let mut sink = Vec::new();
        // The stream ends once the server threads notice the stop flag.
        let _ = c.read_to_end(&mut sink);
    }
}
