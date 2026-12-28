//! Commands of `melosik-bridge`.

use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::path::PathBuf;

use crate::image::{self, Image};
use crate::tries::{self, Tries};
use crate::uf2::Firmware;
use crate::update::{self, Board};

pub const USAGE: &str = "usage: melosik-bridge status | update | flash <file.uf2> [--force]";

pub struct Paths {
    /// Directory of the firmware in the image.
    pub firmware: PathBuf,
    pub conf: PathBuf,
    pub tries: PathBuf,
    /// Exists when the data partition does not: the tries cannot be counted.
    pub data_lost: PathBuf,
    /// Held by a run that writes to the bridge.
    pub lock: PathBuf,
}

/// Exit code: 0 done, 1 the bridge is not at what was asked, 2 wrong command line.
pub fn run(args: &[&str], paths: &Paths, board: &mut dyn Board, out: &mut dyn Write) -> u8 {
    let result = match args {
        ["status"] => status(paths, board, out),
        ["update"] => update(paths, board, out),
        ["flash", file] if !file.starts_with('-') => flash(paths, board, out, file, false),
        ["flash", file, "--force"] | ["flash", "--force", file] => {
            flash(paths, board, out, file, true)
        }
        _ => {
            say(out, USAGE);
            return 2;
        }
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            say(out, &e);
            1
        }
    }
}

/// A closed terminal must not stop a write to the flash half way.
fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{line}");
}

/// Two runs would each take the bootloader the other one opened for a bridge to write to. The
/// kernel drops the lock with the process, even killed. A lock that cannot be taken at all is no
/// reason to leave a bridge mute.
fn lock(paths: &Paths, out: &mut dyn Write) -> Result<Option<File>, String> {
    let locked = File::create(&paths.lock)
        .map_err(TryLockError::Error)
        .and_then(|file| file.try_lock().map(|()| file));
    match locked {
        Ok(file) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => {
            Err("another melosik-bridge is under way, nothing is written".into())
        }
        Err(TryLockError::Error(e)) => {
            say(out, &format!("no lock, {}: {e}", paths.lock.display()));
            Ok(None)
        }
    }
}

fn tries(paths: &Paths) -> Tries {
    Tries::new(&paths.tries, &paths.data_lost)
}

fn load(paths: &Paths) -> Result<Image, String> {
    image::load(&paths.firmware, &image::led(&paths.conf)?)
}

fn status(paths: &Paths, board: &mut dyn Board, out: &mut dyn Write) -> Result<(), String> {
    let seen = board.scan();
    let bridge = match update::target(&seen) {
        Ok(target) => update::name(&target).to_owned(),
        Err(e) => e,
    };
    say(out, &format!("bridge: {bridge}"));
    let image = load(paths)?;
    say(out, &format!("image: {}", image.version));
    let count = tries(paths).count(&image.version);
    say(out, &format!("tries: {count} of {}", tries::MAX));
    Ok(())
}

fn update(paths: &Paths, board: &mut dyn Board, out: &mut dyn Write) -> Result<(), String> {
    let Image { firmware, version } = load(paths)?;
    let _lock = lock(paths, out)?;
    update::update(board, &firmware, &version, &tries(paths), &mut |line| {
        say(out, line);
    })?;
    say(out, &format!("the bridge runs {version}"));
    Ok(())
}

fn flash(
    paths: &Paths,
    board: &mut dyn Board,
    out: &mut dyn Write,
    file: &str,
    force: bool,
) -> Result<(), String> {
    let bytes = fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let firmware = Firmware::parse(&bytes).map_err(|e| format!("{file}: {e}"))?;
    if !force {
        let led = image::led(&paths.conf)?;
        match &firmware.version {
            None => {
                return Err(format!(
                    "{file}: not a Melosik bridge firmware; with --force, only its BOOT button \
                     may bring the bridge back"
                ));
            }
            Some(version) if !version.ends_with(&format!(".{led}")) => {
                return Err(format!(
                    "{file}: {version} is not a {led} build; --force writes it all the same"
                ));
            }
            Some(_) => {}
        }
    }
    let _lock = lock(paths, out)?;
    update::flash(board, &firmware, &mut |line| say(out, line))?;
    let version = firmware.version.as_deref().unwrap_or("without version");
    say(out, &format!("the bridge runs {file}, {version}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::fake::{FakeBoard, TempDir, firmware, old_firmware};
    use crate::uf2::tests::{sample, uf2};

    const VERSION: &str = "0.2.0+bbb";

    /// The files of an image whose bridge is a grb.
    struct Files {
        dir: TempDir,
        paths: Paths,
    }

    impl Files {
        fn new() -> Self {
            let dir = TempDir::new("cli");
            let mut sums = String::new();
            for led in image::LEDS {
                let bytes = uf2(&firmware(&format!("{VERSION}.{led}")));
                let name = format!("melosik-bridge-{led}.uf2");
                for byte in Sha256::digest(&bytes) {
                    sums += &format!("{byte:02x}");
                }
                sums += &format!("  {name}\n");
                fs::write(dir.path().join(name), bytes).unwrap();
            }
            fs::write(dir.path().join("SHA256SUMS"), sums).unwrap();
            fs::write(dir.path().join("version"), format!("{VERSION}\n")).unwrap();
            fs::write(dir.path().join("bridge.conf"), "# LED\nled=grb\n").unwrap();
            let paths = Paths {
                firmware: dir.path().into(),
                conf: dir.path().join("bridge.conf"),
                tries: dir.path().join("tries"),
                data_lost: dir.path().join("data-lost"),
                lock: dir.path().join("lock"),
            };
            Self { dir, paths }
        }

        fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> String {
            let path = self.dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            path.to_str().unwrap().to_owned()
        }

        fn run(&self, board: &mut FakeBoard, args: &[&str]) -> (u8, String) {
            let mut out = Vec::new();
            let code = run(args, &self.paths, board, &mut out);
            (code, String::from_utf8(out).unwrap())
        }
    }

    fn board() -> FakeBoard {
        let known = [
            firmware("0.2.0+bbb.grb"),
            firmware("0.2.0+bbb.rgb"),
            firmware("0.3.0+ccc.grb"),
            sample(None, 40, 8),
        ];
        FakeBoard::new(old_firmware(), &known)
    }

    #[test]
    fn update_takes_the_build_the_board_asks_for() {
        for led in image::LEDS {
            let files = Files::new();
            files.write("bridge.conf", format!("led={led}"));
            let mut board = board();
            let (code, out) = files.run(&mut board, &["update"]);
            assert_eq!(code, 0, "{out}");
            assert_eq!(board.runs(), Some(format!("{VERSION}.{led}")));
            assert!(out.contains("try 1 of 3") && out.contains("written and read back"));
            let (code, out) = files.run(&mut board, &["update"]);
            assert_eq!(
                (code, out),
                (0, format!("the bridge runs {VERSION}.{led}\n"))
            );
        }
    }

    #[test]
    fn a_firmware_or_a_config_in_doubt_writes_nothing() {
        let grb = "melosik-bridge-grb.uf2";
        let rgb = uf2(&firmware("0.2.0+bbb.rgb"));
        let cases: [(&str, &[u8], &str); 6] = [
            (grb, &rgb, "wrong checksum"),
            (grb, b"", "wrong checksum"),
            ("version", b"0.3.0", "is version 0.3.0.grb"),
            ("bridge.conf", b"led=bgr", "grb or rgb"),
            ("bridge.conf", b"", "grb or rgb"),
            ("SHA256SUMS", b"", "wrong checksum"),
        ];
        for (name, bytes, message) in cases {
            let files = Files::new();
            files.write(name, bytes);
            let mut board = board();
            let (code, out) = files.run(&mut board, &["update"]);
            assert_eq!(code, 1);
            assert!(out.contains(message), "{out}");
            assert!(board.ops().is_empty() && board.0.borrow().bootsels == 0);
        }
        for name in [grb, "version", "SHA256SUMS", "bridge.conf"] {
            let files = Files::new();
            fs::remove_file(files.dir.path().join(name)).unwrap();
            let (code, out) = files.run(&mut board(), &["update"]);
            assert!(code == 1 && out.contains(name), "{out}");
        }
    }

    #[test]
    fn a_file_of_the_image_that_is_no_firmware_is_named() {
        let files = Files::new();
        let sum: String = Sha256::digest(b"junk")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        files.write("melosik-bridge-grb.uf2", "junk");
        files.write("SHA256SUMS", format!("{sum}  melosik-bridge-grb.uf2\n"));
        let (code, out) = files.run(&mut board(), &["update"]);
        assert!(code == 1 && out.contains("not a UF2 file"), "{out}");
    }

    #[test]
    fn status_says_what_the_bridge_and_the_image_have() {
        let files = Files::new();
        let mut board = board();
        let image = "image: 0.2.0+bbb.grb\ntries: 0 of 3\n";
        let (code, out) = files.run(&mut board, &["status"]);
        assert_eq!(
            (code, out),
            (0, format!("bridge: without version\n{image}"))
        );
        files.run(&mut board, &["update"]);
        let (_, out) = files.run(&mut board, &["status"]);
        assert_eq!(out, format!("bridge: 0.2.0+bbb.grb\n{image}"));
        board.0.borrow_mut().flash[0] ^= 1;
        board.power_on();
        let (_, out) = files.run(&mut board, &["status"]);
        assert_eq!(out, format!("bridge: in its bootloader\n{image}"));
        board.unplug();
        let (code, out) = files.run(&mut board, &["status"]);
        assert_eq!(
            (code, out),
            (0, format!("bridge: no bridge on the USB bus\n{image}"))
        );
    }

    #[test]
    fn flash_writes_a_file_given_by_hand() {
        let files = Files::new();
        let mut board = board();
        let file = files.write("new.uf2", uf2(&firmware("0.3.0+ccc.grb")));
        let (code, out) = files.run(&mut board, &["flash", &file]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(board.runs().as_deref(), Some("0.3.0+ccc.grb"));
        let writes = board.ops().len();
        files.run(&mut board, &["flash", &file]);
        assert!(board.ops().len() > writes, "the same version again");
        assert!(!files.paths.tries.exists());
    }

    #[test]
    fn flash_wants_force_for_a_file_that_is_not_for_this_bridge() {
        let files = Files::new();
        let old = files.write("old.uf2", uf2(&sample(None, 40, 8)));
        let rgb = files.write("rgb.uf2", uf2(&firmware("0.2.0+bbb.rgb")));
        for file in [&old, &rgb] {
            let mut board = board();
            let (code, out) = files.run(&mut board, &["flash", file]);
            assert!(code == 1 && out.contains("--force"), "{out}");
            assert_eq!(out.contains("only its BOOT button"), file == &old, "{out}");
            assert!(board.ops().is_empty() && board.0.borrow().bootsels == 0);
            assert_eq!(files.run(&mut board, &["flash", file, "--force"]).0, 0);
            assert_eq!(files.run(&mut board, &["flash", "--force", file]).0, 0);
        }
        let junk = files.write("junk.uf2", "junk");
        for file in [junk.as_str(), "/nonexistent"] {
            let mut board = board();
            assert_eq!(files.run(&mut board, &["flash", file, "--force"]).0, 1);
            assert!(board.ops().is_empty());
        }
    }

    #[test]
    fn a_second_run_leaves_the_bridge_to_the_first() {
        let files = Files::new();
        let mut board = board();
        let file = files.write("new.uf2", uf2(&firmware("0.3.0+ccc.grb")));
        let first = File::create(&files.paths.lock).unwrap();
        first.try_lock().unwrap();
        for args in [&["update"][..], &["flash", &file]] {
            let (code, out) = files.run(&mut board, args);
            assert!(code == 1 && out.contains("another melosik-bridge"), "{out}");
        }
        assert!(board.ops().is_empty() && board.0.borrow().bootsels == 0);
        assert!(!files.paths.tries.exists());
        assert_eq!(files.run(&mut board, &["status"]).0, 0);
        drop(first);
        assert_eq!(files.run(&mut board, &["update"]).0, 0);
        assert_eq!(files.run(&mut board, &["flash", &file]).0, 0);
    }

    #[test]
    fn a_lock_that_cannot_be_made_does_not_leave_the_bridge_mute() {
        let mut files = Files::new();
        files.paths.lock = "/nonexistent/lock".into();
        let mut board = board();
        let (code, out) = files.run(&mut board, &["update"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("no lock, /nonexistent/lock"), "{out}");
    }

    #[test]
    fn without_the_data_partition_only_a_bridge_in_its_bootloader_is_written() {
        let files = Files::new();
        files.write("data-lost", "");
        let mut board = board();
        let (code, out) = files.run(&mut board, &["update"]);
        assert!(code == 1 && out.contains("no data partition"), "{out}");
        assert_eq!(board.0.borrow().bootsels, 0);
        board.0.borrow_mut().flash[0] ^= 1;
        board.power_on();
        let (code, out) = files.run(&mut board, &["update"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(board.runs().as_deref(), Some("0.2.0+bbb.grb"));
    }

    #[test]
    fn a_wrong_command_line_does_nothing() {
        let files = Files::new();
        let mut board = board();
        let wrong: [&[&str]; 6] = [
            &[],
            &["flash"],
            &["flash", "--force"],
            &["update", "now"],
            &["--help"],
            &["flash", "a", "b"],
        ];
        for args in wrong {
            assert_eq!(files.run(&mut board, args), (2, format!("{USAGE}\n")));
        }
        assert!(board.ops().is_empty());
    }
}
