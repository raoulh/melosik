//! When to write to the bridge, and when to leave it alone.

use std::io;
use std::time::Duration;

use crate::device::{Bootloader, Bridge, Seen};
use crate::flash;
use crate::picoboot::{Client, Pipe};
use crate::tries::{self, Tries};
use crate::uf2::Firmware;

/// Time for all the writes. The board waits for them before it starts the app:
/// `docs/software/system.md`, "Bridge firmware", gives the total.
pub const LIMIT: Duration = Duration::from_secs(60);
/// A try that could not finish in what is left would leave the bridge in its bootloader.
const TRY: Duration = Duration::from_secs(20);
const PRESENT: Duration = Duration::from_secs(3);
/// The bridge stops the amp before it restarts.
const ENTER: Duration = Duration::from_secs(5);
/// Not taken from `LIMIT`: a write that ends just in time must still see its bridge come back.
const RETURN: Duration = Duration::from_secs(10);
/// Between two tries, for a USB port or a chip that is still settling.
const PAUSE: Duration = Duration::from_millis(1500);
const POLL: Duration = Duration::from_millis(100);

pub type Log<'a> = &'a mut dyn FnMut(&str);

pub trait Board {
    fn scan(&mut self) -> Seen;
    /// Asks the bridge, on its serial port, to restart in its bootloader.
    fn bootsel(&mut self, tty: &str) -> io::Result<()>;
    fn open(&mut self, bootloader: &Bootloader) -> io::Result<Box<dyn Pipe>>;
    /// Monotonic.
    fn now(&self) -> Duration;
    fn sleep(&mut self, time: Duration);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Bridge(Bridge),
    Bootloader(Bootloader),
}

/// The one device to write to. A bootloader does not say which board it is on, so any doubt
/// leaves everything alone.
pub fn target(seen: &Seen) -> Result<Target, String> {
    match (&seen.bridges[..], &seen.bootloaders[..]) {
        ([], []) => Err("no bridge on the USB bus".into()),
        ([bridge], []) => Ok(Target::Bridge(bridge.clone())),
        ([], [bootloader]) => Ok(Target::Bootloader(bootloader.clone())),
        (bridges, bootloaders) => Err(format!(
            "{} bridge(s) and {} RP2040 bootloader(s) on the USB bus: nothing is written while \
             there is more than one device",
            bridges.len(),
            bootloaders.len()
        )),
    }
}

fn wait(board: &mut dyn Board, end: Duration, done: impl Fn(&Seen) -> bool) -> Seen {
    loop {
        let seen = board.scan();
        if done(&seen) || board.now() >= end {
            return seen;
        }
        board.sleep(POLL);
    }
}

fn is_at(seen: &Seen, version: &str) -> bool {
    matches!(&seen.bridges[..], [bridge] if bridge.version.as_deref() == Some(version))
}

/// Brings the bridge to `version`, that of `firmware`. The error says why it stays as it is.
///
/// A bridge that runs still plays: past the counted tries it is left alone. In its bootloader it
/// is mute, and nobody can reach it in its enclosure, so one more try is made at each start,
/// counted or not.
pub fn update(
    board: &mut dyn Board,
    firmware: &Firmware,
    version: &str,
    tries: &Tries,
    log: Log<'_>,
) -> Result<(), String> {
    let start = board.now();
    let end = start + LIMIT;
    let mut seen = wait(board, start + PRESENT, |s| *s != Seen::default());
    let mut tried = false;
    loop {
        if is_at(&seen, version) {
            tries.clear();
            return Ok(());
        }
        let target = target(&seen)?;
        if board.now() + TRY > end {
            return Err("no time left for another try, the next start goes on".into());
        }
        let what = format!("bridge {}, image {version}", name(&target));
        match (count_try(tries, version), &target) {
            (Ok(count), _) => log(&format!("{what}: try {count} of {}", tries::MAX)),
            (Err(e), Target::Bridge(_)) => {
                return Err(format!("{e}: the bridge keeps its firmware"));
            }
            (Err(e), Target::Bootloader(_)) if tried => {
                return Err(format!(
                    "{e}: the bridge stays in its bootloader, the next start tries again"
                ));
            }
            (Err(e), Target::Bootloader(_)) => {
                log(&format!("{what}: {e}, one try at this start"));
            }
        }
        tried = true;
        if let Err(e) = attempt(board, target, firmware, end, log) {
            log(&format!("try failed: {e}"));
            board.sleep(PAUSE);
        }
        seen = board.scan();
    }
}

/// The number of the try about to be made, or why it cannot be a counted one.
fn count_try(tries: &Tries, version: &str) -> Result<u32, String> {
    let count = tries.count(version);
    if count >= tries::MAX {
        return Err(format!("{version} was tried {count} times without success"));
    }
    tries
        .record(version, count + 1)
        .map_err(|e| format!("cannot count the tries: {e}"))?;
    Ok(count + 1)
}

/// Writes `firmware` whatever the bridge runs.
pub fn flash(board: &mut dyn Board, firmware: &Firmware, log: Log<'_>) -> Result<(), String> {
    let start = board.now();
    let seen = wait(board, start + PRESENT, |s| *s != Seen::default());
    attempt(board, target(&seen)?, firmware, start + LIMIT, log)
}

pub fn name(target: &Target) -> &str {
    match target {
        Target::Bridge(bridge) => bridge.version.as_deref().unwrap_or("without version"),
        Target::Bootloader(_) => "in its bootloader",
    }
}

fn attempt(
    board: &mut dyn Board,
    target: Target,
    firmware: &Firmware,
    end: Duration,
    log: Log<'_>,
) -> Result<(), String> {
    let bootloader = match target {
        Target::Bridge(bridge) => enter(board, &bridge, end)?,
        Target::Bootloader(bootloader) => bootloader,
    };
    let pipe = board
        .open(&bootloader)
        .map_err(|e| format!("cannot open the bootloader: {e}"))?;
    let mut rom = Client::new(pipe).map_err(|e| e.to_string())?;
    let start = board.now();
    let whole = flash::write(&mut rom, &firmware.data, &mut || board.now() < end)
        .map_err(|e| e.to_string())?;
    if !whole {
        return Err("out of time, the bridge stays in its bootloader".into());
    }
    log(&format!(
        "{} bytes written and read back in {} ms",
        firmware.data.len(),
        (board.now() - start).as_millis()
    ));
    // The chip may restart before its answer is read: what counts is that the bridge comes back.
    let _ = rom.reboot();
    drop(rom);
    let back = board.now() + RETURN;
    let seen = wait(board, back, |s| !s.bridges.is_empty());
    match (&seen.bridges[..], &firmware.version) {
        ([], _) if seen.bootloaders.is_empty() => Err("the bridge did not come back".into()),
        ([], _) => Err("the bridge went back to its bootloader".into()),
        (_, Some(version)) if !is_at(&seen, version) => {
            Err(format!("the bridge came back without version {version}"))
        }
        _ => Ok(()),
    }
}

fn enter(board: &mut dyn Board, bridge: &Bridge, end: Duration) -> Result<Bootloader, String> {
    let tty = bridge
        .tty
        .as_deref()
        .ok_or("the bridge has no serial port")?;
    // The first line can be lost, joined to what a terminal left in the buffer of the bridge.
    for _ in 0..2 {
        board
            .bootsel(tty)
            .map_err(|e| format!("cannot write to {tty}: {e}"))?;
        let gone = end.min(board.now() + ENTER);
        let seen = wait(board, gone, |s| !s.bootloaders.is_empty());
        match &seen.bootloaders[..] {
            [] => {}
            [one] if one.port == bridge.port => return Ok(one.clone()),
            _ => return Err("a bootloader that is not the one of the bridge appeared".into()),
        }
    }
    Err("the bridge does not restart in its bootloader".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Cut, FakeBoard, Op, PORT, TempDir, firmware, old_firmware};
    use crate::uf2::tests::{sample, uf2};
    use crate::uf2::{PAGE, SECTOR};

    const NEW: &str = "0.2.0+bbb.grb";

    struct Bench {
        board: FakeBoard,
        dir: TempDir,
        log: Vec<String>,
    }

    impl Bench {
        fn new(flash: Vec<u8>) -> Self {
            Self {
                board: FakeBoard::new(flash, &[firmware(NEW)]),
                dir: TempDir::new("update"),
                log: Vec::new(),
            }
        }

        fn tries(&self) -> Tries {
            let dir = self.dir.path();
            Tries::new(dir.join("bridge-tries"), dir.join("lost"))
        }

        fn update(&mut self) -> Result<(), String> {
            let fw = Firmware::parse(&uf2(&firmware(NEW))).unwrap();
            let tries = self.tries();
            let log = &mut self.log;
            update(&mut self.board, &fw, NEW, &tries, &mut |line| {
                log.push(line.to_owned());
            })
        }

        fn is_new(&self) -> bool {
            self.board.runs().as_deref() == Some(NEW) && self.board.holds(&firmware(NEW))
        }
    }

    /// Writes started: each one erases the first sector first.
    fn writes(board: &FakeBoard) -> usize {
        let ops = board.ops();
        ops.iter().filter(|op| **op == Op::Erase(0)).count()
    }

    fn bootloader(port: &str) -> Bootloader {
        Bootloader {
            port: port.into(),
            bus: 1,
            address: 9,
        }
    }

    #[test]
    fn older_newer_and_unknown_versions_all_come_to_the_one_of_the_image() {
        for flash in [
            firmware("0.1.0+aaa.grb"),
            firmware("9.0.0+ccc.grb"),
            firmware("0.2.0+bbb.rgb"),
            old_firmware(),
        ] {
            let mut bench = Bench::new(flash);
            bench.update().unwrap();
            assert!(bench.is_new());
            assert_eq!(bench.tries().count(NEW), 0);
        }
    }

    #[test]
    fn the_same_version_writes_nothing() {
        let mut bench = Bench::new(firmware(NEW));
        bench.tries().record(NEW, 2).unwrap();
        bench.update().unwrap();
        assert!(bench.board.ops().is_empty());
        assert_eq!(bench.board.0.borrow().bootsels, 0);
        assert_eq!(bench.tries().count(NEW), 0);
    }

    #[test]
    fn the_first_page_goes_first_and_comes_back_last_after_all_was_read_back() {
        let mut bench = Bench::new(old_firmware());
        bench.update().unwrap();
        let ops = bench.board.ops();
        let writes: Vec<Op> = ops
            .iter()
            .copied()
            .filter(|op| matches!(op, Op::Erase(_) | Op::Program(_)))
            .collect();
        assert_eq!(writes[0], Op::Erase(0));
        assert_eq!(ops[1], Op::Read(0, SECTOR), "erased for sure");
        assert_eq!(*writes.last().unwrap(), Op::Program(0));
        assert_eq!(writes.iter().filter(|op| **op == Op::Program(0)).count(), 1);
        let last = ops.iter().position(|op| *op == Op::Program(0)).unwrap();
        let mut read = vec![false; firmware(NEW).len()];
        for (n, op) in ops[..last].iter().enumerate().skip(2) {
            match *op {
                Op::Program(page) => read[page * PAGE..(page + 1) * PAGE].fill(false),
                Op::Read(at, len) => read[at..at + len].fill(true),
                Op::Erase(sector) => assert!(n > 1 && sector > 0),
                Op::Reboot => panic!("restart before the end"),
            }
        }
        assert!(read[PAGE..].iter().all(|read| *read));
        assert_eq!(ops[last + 1..], [Op::Read(0, PAGE), Op::Reboot]);
    }

    /// The fake refuses to start a flash that is not one whole firmware.
    #[test]
    fn a_cut_at_any_moment_is_mended_at_the_next_start() {
        let mut whole = Bench::new(old_firmware());
        whole.update().unwrap();
        let count = whole.board.ops().len();
        assert!(count > 40);
        for at in 0..count {
            for cut in [Cut::Before, Cut::Half, Cut::After] {
                let mut bench = Bench::new(old_firmware());
                bench.board.0.borrow_mut().cut = Some((at, cut));
                assert!(bench.update().is_err() || at == count - 1);
                bench.board.power_on();
                bench.update().unwrap();
                assert!(bench.is_new(), "cut {cut:?} at operation {at}");
                assert_eq!(bench.tries().count(NEW), 0);
            }
        }
    }

    #[test]
    fn any_number_of_cuts_in_a_row_is_mended() {
        for cuts in 2..7 {
            let mut bench = Bench::new(old_firmware());
            for n in 0..cuts {
                bench.board.0.borrow_mut().cut = Some((10 + 5 * n, Cut::Half));
                assert!(bench.update().is_err());
                assert_eq!(writes(&bench.board), 1);
                assert_eq!(bench.tries().count(NEW), 3.min(n as u32 + 1));
                bench.board.power_on();
                assert_eq!(bench.board.scan().bootloaders.len(), 1);
            }
            bench.update().unwrap();
            assert!(bench.is_new(), "{cuts} cuts");
            assert_eq!(bench.tries().count(NEW), 0);
        }
    }

    #[test]
    fn no_bridge_gives_up_after_a_few_seconds() {
        let mut bench = Bench::new(old_firmware());
        bench.board.unplug();
        let start = bench.board.now();
        assert!(bench.update().unwrap_err().contains("no bridge"));
        assert!(bench.board.now() - start < Duration::from_secs(4));
        assert_eq!(bench.tries().count(NEW), 0);
    }

    #[test]
    fn more_than_one_device_writes_nothing() {
        let other = Bridge {
            port: "1-2".into(),
            version: None,
            tty: None,
        };
        let two = [
            Seen {
                bridges: vec![other],
                bootloaders: vec![],
            },
            Seen {
                bridges: vec![],
                bootloaders: vec![bootloader("1-2")],
            },
        ];
        for others in two {
            for flash in [old_firmware(), vec![0xff; SECTOR]] {
                let mut bench = Bench::new(flash.clone());
                bench.board.0.borrow_mut().others = others.clone();
                assert!(bench.update().unwrap_err().contains("more than one"));
                assert!(bench.board.ops().is_empty() && bench.board.holds(&flash));
                assert_eq!(bench.board.0.borrow().bootsels, 0);
            }
        }
    }

    #[test]
    fn a_foreign_bootloader_does_not_disturb_an_up_to_date_bridge() {
        let mut bench = Bench::new(firmware(NEW));
        bench.board.0.borrow_mut().others.bootloaders = vec![bootloader("1-2")];
        bench.update().unwrap();
        assert!(bench.board.ops().is_empty());
    }

    #[test]
    fn a_bootloader_on_another_port_is_not_the_bridge() {
        let mut bench = Bench::new(old_firmware());
        bench.board.0.borrow_mut().boot_port = "1-4";
        let fw = Firmware::parse(&uf2(&firmware(NEW))).unwrap();
        let error = flash(&mut bench.board, &fw, &mut |_| {}).unwrap_err();
        assert!(error.contains("not the one"), "{error}");
        assert!(bench.board.ops().is_empty());
        assert_ne!(PORT, "1-4");
    }

    #[test]
    fn a_firmware_that_does_not_start_gets_three_tries_then_one_per_start() {
        for silent in [false, true] {
            let mut bench = Bench::new(old_firmware());
            {
                let mut world = bench.board.0.borrow_mut();
                let list = if silent {
                    &mut world.silent
                } else {
                    &mut world.broken
                };
                list.push(NEW.to_owned());
            }
            let mut starts = Vec::new();
            for _ in 0..6 {
                assert!(bench.update().is_err());
                starts.push(writes(&bench.board));
                bench.board.power_on();
            }
            // One that never shows on the bus cannot be written again.
            let expected = if silent {
                [1, 0, 0, 0, 0, 0]
            } else {
                [3, 1, 1, 1, 1, 1]
            };
            assert_eq!(starts, expected);
            assert_eq!(bench.tries().count(NEW), if silent { 1 } else { 3 });
        }
    }

    #[test]
    fn the_last_try_that_leaves_the_bridge_in_its_bootloader_gets_one_more_at_the_next_start() {
        let mut bench = Bench::new(old_firmware());
        bench.tries().record(NEW, 2).unwrap();
        bench.board.0.borrow_mut().broken.push(NEW.to_owned());
        assert!(bench.update().unwrap_err().contains("next start"));
        assert_eq!(writes(&bench.board), 1, "no loop in the same start");
        bench.board.power_on();
        assert!(bench.update().unwrap_err().contains("next start"));
        assert_eq!(writes(&bench.board), 1);
        bench.board.0.borrow_mut().broken.clear();
        bench.board.power_on();
        assert_eq!(bench.board.runs().as_deref(), Some(NEW));
        bench.update().unwrap();
        assert!(bench.board.ops().is_empty());
        assert_eq!(bench.tries().count(NEW), 0);
    }

    #[test]
    fn another_version_gets_its_own_tries() {
        let mut bench = Bench::new(old_firmware());
        bench.tries().record(NEW, 3).unwrap();
        assert!(bench.update().unwrap_err().contains("3 times"));
        assert!(bench.board.ops().is_empty());
        assert_eq!(bench.board.0.borrow().bootsels, 0);
        bench.tries().record("0.1.9+eee.grb", 3).unwrap();
        bench.update().unwrap();
        assert!(bench.is_new());
    }

    #[test]
    fn tries_that_cannot_be_counted_are_only_made_on_a_bridge_in_its_bootloader() {
        let fw = Firmware::parse(&uf2(&firmware(NEW))).unwrap();
        let tries = Tries::new("/nonexistent/tries", "/nonexistent/lost");
        let mut board = FakeBoard::new(old_firmware(), &[firmware(NEW)]);
        let error = update(&mut board, &fw, NEW, &tries, &mut |_| {}).unwrap_err();
        assert!(error.contains("cannot count"), "{error}");
        assert_eq!(board.0.borrow().bootsels, 0);

        let mut board = FakeBoard::new(vec![0xff; SECTOR], &[firmware(NEW)]);
        board.0.borrow_mut().broken.push(NEW.to_owned());
        let error = update(&mut board, &fw, NEW, &tries, &mut |_| {}).unwrap_err();
        assert!(error.contains("cannot count"), "{error}");
        assert_eq!(writes(&board), 1);
        board.0.borrow_mut().broken.clear();
        board.0.borrow_mut().flash.fill(0xff);
        board.power_on();
        update(&mut board, &fw, NEW, &tries, &mut |_| {}).unwrap();
        assert!(board.holds(&firmware(NEW)));
    }

    #[test]
    fn a_page_that_reads_back_wrong_is_written_again() {
        for page in [0, 3, 20] {
            let mut bench = Bench::new(old_firmware());
            bench.board.0.borrow_mut().bad_pages.insert(page, 2);
            bench.update().unwrap();
            assert!(bench.is_new());
            assert_eq!(bench.log.iter().filter(|l| l.contains("wrong")).count(), 2);
        }
    }

    #[test]
    fn a_worn_flash_leaves_the_bridge_in_its_bootloader() {
        for page in [0, 20] {
            let mut bench = Bench::new(old_firmware());
            bench.board.0.borrow_mut().bad_pages.insert(page, 99);
            assert!(bench.update().is_err());
            bench.board.power_on();
            assert_eq!(bench.board.scan().bootloaders.len(), 1);
        }
    }

    #[test]
    fn a_lost_line_is_sent_again() {
        let mut bench = Bench::new(old_firmware());
        bench.board.0.borrow_mut().deaf = 1;
        bench.update().unwrap();
        assert_eq!(bench.board.0.borrow().bootsels, 2);
    }

    #[test]
    fn a_bridge_that_cannot_be_asked_keeps_its_firmware() {
        for case in 0..3 {
            let mut bench = Bench::new(old_firmware());
            {
                let mut world = bench.board.0.borrow_mut();
                match case {
                    0 => world.deaf = 99,
                    1 => world.tty_fails = true,
                    _ => world.tty = None,
                }
            }
            let start = bench.board.now();
            assert!(bench.update().is_err());
            assert!(bench.board.now() - start <= LIMIT);
            assert!(bench.board.ops().is_empty() && bench.board.holds(&old_firmware()));
        }
    }

    #[test]
    fn a_bootloader_that_cannot_be_opened_is_a_failed_try() {
        let mut bench = Bench::new(old_firmware());
        bench.board.0.borrow_mut().open_fails = true;
        for (opens, count) in [(3, 3), (4, 3), (5, 3)] {
            let start = bench.board.now();
            assert!(bench.update().is_err());
            assert!(bench.board.now() - start >= PAUSE);
            assert_eq!(bench.board.0.borrow().opens, opens);
            assert_eq!(bench.tries().count(NEW), count);
        }
        assert!(bench.board.holds(&old_firmware()));
        // The board restarted, the bridge did not: it is still in its bootloader.
        bench.board.0.borrow_mut().open_fails = false;
        bench.update().unwrap();
        assert!(bench.is_new());
        assert_eq!(bench.tries().count(NEW), 0);
    }

    #[test]
    fn a_command_that_fails_once_costs_one_try() {
        // Exclusive access, exit XIP, erase, write, read, reboot.
        for command in [0x01, 0x06, 0x03, 0x05, 0x84, 0x02] {
            for (status, message) in [
                (0, "broken pipe"),
                (3, "refused by the bootloader, status 3"),
            ] {
                let mut bench = Bench::new(old_firmware());
                bench.board.0.borrow_mut().refuse = Some((command, status));
                bench.update().unwrap();
                assert!(bench.is_new());
                let log = bench.log.join("\n");
                assert!(
                    log.contains("try 2 of 3") && !log.contains("try 3"),
                    "{log}"
                );
                // The answer to a restart is not looked at, the bridge that comes back is.
                let message = if command == 0x02 {
                    "went back"
                } else {
                    message
                };
                assert!(log.contains(message), "{command:#x}: {log}");
            }
        }
    }

    #[test]
    fn a_slow_flash_never_holds_the_board_past_the_limit() {
        for slow in [100, 400, 2000, 3000] {
            let mut bench = Bench::new(old_firmware());
            bench.board.0.borrow_mut().slow = Duration::from_millis(slow);
            let start = bench.board.now();
            let result = bench.update();
            let time = bench.board.now() - start;
            // One sector may be under way when the time is over.
            let sector = Duration::from_millis(slow) * 20;
            assert!(time < LIMIT + sector + RETURN + PAUSE, "{time:?}");
            assert_eq!(result.is_ok(), slow <= 2000, "{slow} ms");
            // Whatever was reached, the next start of a healthy flash ends the work.
            bench.board.0.borrow_mut().slow = Duration::from_millis(5);
            bench.board.power_on();
            bench.update().unwrap();
            assert!(bench.is_new());
        }
    }

    #[test]
    fn a_write_that_ends_just_in_time_still_sees_the_bridge_come_back() {
        let mut late = 0;
        for slow in (800..1600).step_by(10) {
            let mut bench = Bench::new(old_firmware());
            bench.board.0.borrow_mut().slow = Duration::from_millis(slow);
            let start = bench.board.now();
            let result = bench.update();
            let written = bench
                .log
                .iter()
                .any(|l| l.contains("written and read back"));
            assert_eq!(result.is_ok(), written, "{slow} ms: {result:?}");
            late += u32::from(written && bench.board.now() - start > LIMIT);
        }
        assert!(late > 0);
    }

    #[test]
    fn a_hand_flash_of_a_firmware_without_version_only_asks_for_a_bridge() {
        let old = sample(None, 40, 8);
        let mut board = FakeBoard::new(firmware(NEW), std::slice::from_ref(&old));
        let fw = Firmware::parse(&uf2(&old)).unwrap();
        flash(&mut board, &fw, &mut |_| {}).unwrap();
        assert!(board.holds(&old));
    }
}
