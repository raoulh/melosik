//! A minimal internet-radio server for the bench: HTTP 200 with an `icy-metaint` header, then
//! looped audio with a metadata block after every `metaint` bytes.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(20);
const WRITE_TIMEOUT: Duration = Duration::from_millis(500);

/// What the radio sends on each connection.
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub metaint: usize,
    /// Played in a loop; zeros when empty.
    pub audio: Vec<u8>,
    /// One per metadata block, in a loop; `None` is an empty block, as are all of them when
    /// the list is empty.
    pub titles: Vec<Option<String>>,
    /// Audio bytes a second once `burst` bytes are sent; as fast as the socket takes if `None`.
    pub rate: Option<u32>,
    pub burst: usize,
    /// Closes the connection once this many audio bytes are sent.
    pub cut_after: Option<u64>,
    /// At the cut, keeps the connection open this long without a byte before closing it.
    pub stall: Option<Duration>,
}

impl Program {
    pub fn silence(metaint: usize) -> Self {
        Self {
            metaint,
            ..Self::default()
        }
    }
}

/// The ICY metadata block for `title`: a length byte in units of 16, then the padded text.
pub fn meta_block(title: Option<&str>) -> Vec<u8> {
    let Some(t) = title else { return vec![0] };
    let text = format!("StreamTitle='{t}';");
    let units = text.len().div_ceil(16);
    let mut b = Vec::with_capacity(1 + units * 16);
    b.push(u8::try_from(units).unwrap_or(u8::MAX));
    b.extend_from_slice(text.as_bytes());
    b.resize(1 + units * 16, 0);
    b
}

#[derive(Debug)]
pub struct FakeRadio {
    port: u16,
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<(IpAddr, String)>>>,
    accept: Option<JoinHandle<()>>,
}

impl FakeRadio {
    /// Serves silence. Listens on every interface, on a free port.
    pub fn start(metaint: usize) -> io::Result<Self> {
        Self::serve(Program::silence(metaint))
    }

    pub fn serve(program: Program) -> io::Result<Self> {
        let program = Arc::new(program);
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
                        let (s, r, p) = (s.clone(), r.clone(), program.clone());
                        thread::spawn(move || {
                            let _ = serve(conn, peer.ip(), &p, &s, &r);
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
    program: &Program,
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
    let metaint = program.metaint;
    write!(
        out,
        "HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nicy-name: Bench radio\r\n\
         icy-metaint: {metaint}\r\n\r\n"
    )?;
    let zeros = vec![0u8; metaint.max(1)];
    let audio = if program.audio.is_empty() {
        &zeros
    } else {
        &program.audio
    };
    let blocks: Vec<Vec<u8>> = if program.titles.is_empty() {
        vec![meta_block(None)]
    } else {
        program
            .titles
            .iter()
            .map(|t| meta_block(t.as_deref()))
            .collect()
    };
    let started = Instant::now();
    let (mut sent, mut at, mut block) = (0u64, 0, 0);
    while !stop.load(Ordering::Relaxed) {
        let mut chunk = Vec::with_capacity(metaint);
        while chunk.len() < metaint {
            let n = (metaint - chunk.len()).min(audio.len() - at);
            chunk.extend_from_slice(&audio[at..at + n]);
            at = (at + n) % audio.len();
        }
        if let Some(cut) = program.cut_after {
            let left = usize::try_from(cut.saturating_sub(sent)).unwrap_or(usize::MAX);
            if left < chunk.len() {
                chunk.truncate(left);
                send(&mut out, &chunk, stop)?;
                let until = Instant::now() + program.stall.unwrap_or_default();
                while !stop.load(Ordering::Relaxed) && Instant::now() < until {
                    thread::sleep(POLL.min(until.saturating_duration_since(Instant::now())));
                }
                return Ok(());
            }
        }
        if let Some(rate) = program.rate {
            let early = sent.saturating_sub(program.burst as u64) as f64 / f64::from(rate.max(1));
            let due = started + Duration::from_secs_f64(early);
            while !stop.load(Ordering::Relaxed) && Instant::now() < due {
                thread::sleep(POLL.min(due.saturating_duration_since(Instant::now())));
            }
        }
        sent += chunk.len() as u64;
        chunk.extend_from_slice(&blocks[block % blocks.len()]);
        block += 1;
        send(&mut out, &chunk, stop)?;
    }
    Ok(())
}

/// A timed-out write keeps its offset: resending from the start would shift every later
/// metadata byte.
fn send(out: &mut TcpStream, mut bytes: &[u8], stop: &AtomicBool) -> io::Result<()> {
    while !bytes.is_empty() && !stop.load(Ordering::Relaxed) {
        match out.write(bytes) {
            Ok(n) => bytes = &bytes[n..],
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

    fn body(c: &mut TcpStream) -> Vec<u8> {
        let mut all = Vec::new();
        c.read_to_end(&mut all).unwrap();
        let at = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        all.split_off(at + 4)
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

    #[test]
    fn it_loops_the_audio_and_the_titles_and_cuts_where_asked() {
        let radio = FakeRadio::serve(Program {
            metaint: 4,
            audio: b"abc".to_vec(),
            titles: vec![Some("A".into()), None],
            cut_after: Some(10),
            ..Program::default()
        })
        .unwrap();
        let got = body(&mut get(radio.port()));
        let want = [&b"abca"[..], &meta_block(Some("A")), b"bcab", &[0], b"ca"].concat();
        assert_eq!(got, want);
    }

    #[test]
    fn a_stalled_radio_holds_the_connection_open_after_its_cut() {
        let stall = Duration::from_millis(200);
        let radio = FakeRadio::serve(Program {
            metaint: 4,
            cut_after: Some(6),
            stall: Some(stall),
            ..Program::default()
        })
        .unwrap();
        let t = Instant::now();
        let got = body(&mut get(radio.port()));
        assert_eq!(got, [&[0u8; 4][..], &[0], &[0, 0]].concat());
        assert!(t.elapsed() >= stall, "{:?}", t.elapsed());
    }

    #[test]
    fn a_title_block_is_padded_to_sixteen_bytes() {
        assert_eq!(meta_block(None), [0]);
        let b = meta_block(Some("A"));
        assert_eq!((b[0], &b[1..]), (1, &b"StreamTitle='A';"[..]));
        let b = meta_block(Some("Beta"));
        assert_eq!((b[0], b.len()), (2, 33));
        assert_eq!(&b[1..20], b"StreamTitle='Beta';");
        assert!(b[20..].iter().all(|x| *x == 0));
    }

    #[test]
    fn a_paced_radio_sends_its_burst_then_keeps_to_its_rate() {
        let radio = FakeRadio::serve(Program {
            metaint: 10,
            rate: Some(1000),
            burst: 10,
            cut_after: Some(60),
            ..Program::default()
        })
        .unwrap();
        let t = Instant::now();
        let got = body(&mut get(radio.port()));
        assert_eq!(got.len(), 60 + 6);
        // The last block is due 40 ms after the start: 50 bytes past the burst, less the cut.
        assert!(
            t.elapsed() >= Duration::from_millis(40),
            "{:?}",
            t.elapsed()
        );
    }
}
