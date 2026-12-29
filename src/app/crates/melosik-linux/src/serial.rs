//! A serial port that is only listened to.

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use futures_util::{future, stream};
use melosik_hal::{ChunkStream, StatusPort};
use rustix::fs::OFlags;
use rustix::termios::{OptionalActions, SpecialCodeIndex, tcgetattr, tcsetattr};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;

/// A few status lines: one read takes what a second brings.
const CHUNK: usize = 1024;

pub struct SerialPort {
    file: File,
}

impl SerialPort {
    /// May block for seconds on a USB device that does not answer the settings of the port.
    ///
    /// The port is not taken for this process alone: the updater of the firmware must be able to
    /// open it too.
    pub fn open(path: &Path) -> io::Result<Self> {
        // Without NOCTTY the port would become the terminal of a service that has none, and its
        // unplugging would send SIGHUP to the app.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags((OFlags::NOCTTY | OFlags::NONBLOCK).bits().cast_signed())
            .open(path)?;
        let mut settings = tcgetattr(&file)?;
        // Raw also turns the echo off: the kernel would send each line back to the device.
        settings.make_raw();
        // With 0, a read without data gives 0 bytes, as a port that has gone.
        settings.special_codes[SpecialCodeIndex::VMIN] = 1;
        settings.special_codes[SpecialCodeIndex::VTIME] = 0;
        tcsetattr(&file, OptionalActions::Now, &settings)?;
        Ok(Self { file })
    }
}

impl StatusPort for SerialPort {
    /// Must be called from a tokio runtime with its io driver on.
    fn chunks(self: Box<Self>) -> ChunkStream {
        let port = match watched(self.file) {
            Ok(port) => port,
            Err(e) => return Box::pin(stream::once(future::ready(Err(e)))),
        };
        // The port is closed as soon as it fails: a USB port still held when its device comes
        // back gives it another number.
        Box::pin(stream::unfold(Some(port), |port| async move {
            let port = port?;
            match read(&port).await {
                Ok(chunk) if chunk.is_empty() => None,
                Ok(chunk) => Some((Ok(chunk), Some(port))),
                Err(e) => Some((Err(e), None)),
            }
        }))
    }
}

#[allow(unsafe_code)]
fn watched(file: File) -> io::Result<AsyncFd<File>> {
    // SAFETY: the file owns its descriptor, and is neither closed nor replaced inside AsyncFd.
    unsafe { AsyncFd::register_with_interest(file, Interest::READABLE) }.map_err(io::Error::from)
}

async fn read(port: &AsyncFd<File>) -> io::Result<Vec<u8>> {
    let mut chunk = vec![0; CHUNK];
    loop {
        let mut ready = port.readable().await?;
        if let Ok(read) = ready.try_io(|port| port.get_ref().read(&mut chunk)) {
            chunk.truncate(read?);
            return Ok(chunk);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::io::Write;
    use std::os::fd::OwnedFd;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::time::Duration;

    use futures_util::StreamExt;
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use rustix::termios::LocalModes;

    use super::*;

    /// The device side of a pseudo terminal, and the path of its port.
    fn device() -> (File, PathBuf) {
        let master: OwnedFd = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let path = PathBuf::from(OsStr::from_bytes(name.as_bytes()));
        (File::from(master), path)
    }

    fn listen(path: &Path) -> ChunkStream {
        Box::new(SerialPort::open(path).unwrap()).chunks()
    }

    async fn next(chunks: &mut ChunkStream) -> Option<io::Result<Vec<u8>>> {
        tokio::time::timeout(Duration::from_secs(5), chunks.next())
            .await
            .expect("nothing within 5 s")
    }

    /// Whether the kernel holds bytes sent to the device.
    fn sent_back(device: &mut File) -> bool {
        rustix::fs::fcntl_setfl(&*device, OFlags::NONBLOCK).unwrap();
        match device.read(&mut [0; 64]) {
            Ok(n) => n > 0,
            Err(e) => {
                assert_eq!(e.kind(), io::ErrorKind::WouldBlock);
                false
            }
        }
    }

    #[test]
    fn the_port_is_raw_and_without_echo() {
        let (_device, path) = device();
        let echo = LocalModes::ECHO | LocalModes::ICANON | LocalModes::ISIG;
        let before = OpenOptions::new().read(true).open(&path).unwrap();
        assert!(tcgetattr(&before).unwrap().local_modes.contains(echo));
        let port = SerialPort::open(&path).unwrap();
        let settings = tcgetattr(&port.file).unwrap();
        assert!(!settings.local_modes.intersects(echo));
        assert_eq!(settings.special_codes[SpecialCodeIndex::VMIN], 1);
        assert_eq!(settings.special_codes[SpecialCodeIndex::VTIME], 0);
    }

    #[test]
    fn the_port_cannot_be_written_to() {
        let (_device, path) = device();
        let mut port = SerialPort::open(&path).unwrap();
        assert!(port.file.write_all(b"d\n").is_err());
    }

    #[tokio::test]
    async fn bytes_come_as_they_are_and_nothing_is_sent_back() {
        let (mut device, path) = device();
        let mut chunks = listen(&path);
        // No newline, and the bytes a terminal acts on: interrupt, end of file, return.
        for sent in [&b"t=1"[..], b"\x03\x04\r", b"\n"] {
            device.write_all(sent).unwrap();
            assert_eq!(next(&mut chunks).await.unwrap().unwrap(), sent);
        }
        assert!(!sent_back(&mut device));
    }

    #[tokio::test]
    async fn a_silent_port_is_waited_for_and_not_taken_for_a_lost_one() {
        let (mut device, path) = device();
        let mut chunks = listen(&path);
        let silent = tokio::time::timeout(Duration::from_millis(50), chunks.next()).await;
        assert!(silent.is_err(), "{silent:?}");
        device.write_all(b"t=1\n").unwrap();
        assert_eq!(next(&mut chunks).await.unwrap().unwrap(), b"t=1\n");
    }

    #[tokio::test]
    async fn a_port_that_goes_ends_the_stream_and_can_be_opened_again() {
        let folder = tempfile::tempdir().unwrap();
        let port = folder.path().join("port");
        let (first, path) = device();
        symlink(&path, &port).unwrap();
        let mut chunks = listen(&port);
        drop(first);
        // Linux gives either an error or an end, depending on when the read meets the loss.
        while let Some(chunk) = next(&mut chunks).await {
            chunk.unwrap_err();
        }

        std::fs::remove_file(&port).unwrap();
        let missing = SerialPort::open(&port).err().unwrap();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);

        let (mut second, path) = device();
        symlink(&path, &port).unwrap();
        let mut chunks = listen(&port);
        second.write_all(b"t=2\n").unwrap();
        assert_eq!(next(&mut chunks).await.unwrap().unwrap(), b"t=2\n");
    }

    #[test]
    fn a_path_that_is_not_a_serial_port_is_refused() {
        assert!(SerialPort::open(Path::new("/dev/null")).is_err());
    }
}
