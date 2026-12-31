//! A failed write of the alarm file is tried again by itself.

use super::*;

/// When each write began, and the `last_fired` it was given.
type Tries = Arc<Mutex<Vec<(u64, Option<u64>)>>>;

fn state(n: u64) -> Option<Saved> {
    Some(Saved {
        last_fired: Some(n),
        ..Saved::default()
    })
}

/// Fails `failures` times after `takes`, then succeeds.
fn failing(failures: usize, takes: Duration) -> (Saver, Tries) {
    let tries = Tries::default();
    let t = tries.clone();
    let start = tokio::time::Instant::now();
    let save: Saver = Arc::new(move |_, saved: Saved| {
        let t = t.clone();
        Box::pin(async move {
            let nth = {
                let mut t = t.lock().unwrap();
                t.push((start.elapsed().as_secs(), saved.last_fired));
                t.len()
            };
            tokio::time::sleep(takes).await;
            if nth <= failures {
                return Err(io::Error::other("full"));
            }
            Ok(())
        })
    });
    (save, tries)
}

/// The log of `f`, run on a paused clock.
fn log_of(f: impl Future<Output = ()>) -> String {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    crate::tests::logged(|| rt.block_on(f)).1
}

fn count(log: &str, what: &str) -> usize {
    log.lines().filter(|l| l.contains(what)).count()
}

#[test]
fn a_failed_save_is_tried_again_until_it_succeeds() {
    let log = log_of(async {
        let (save, tries) = failing(3, Duration::ZERO);
        let (wanted, rx) = watch::channel(None);
        let task = tokio::spawn(writer(rx, PathBuf::from("alarms"), save));
        wanted.send_replace(state(1));
        tokio::time::sleep(Duration::from_secs(3600)).await;
        let one = Some(1);
        assert_eq!(
            *tries.lock().unwrap(),
            [(0, one), (5, one), (15, one), (35, one)]
        );
        // The next failure starts again from the short wait.
        wanted.send_replace(state(2));
        tokio::time::sleep(TICK).await;
        assert_eq!(tries.lock().unwrap().last(), Some(&(3600, Some(2))));
        task.abort();
    });
    assert_eq!(count(&log, "WARN"), 1, "{log}");
    assert_eq!(count(&log, "cannot save alarms, trying again: full"), 1);
    assert_eq!(count(&log, "INFO"), 1, "{log}");
    assert_eq!(count(&log, "alarms is saved again"), 1);
}

#[tokio::test(start_paused = true)]
async fn a_new_state_during_the_failed_saves_wins() {
    let (save, tries) = failing(2, Duration::ZERO);
    let (wanted, rx) = watch::channel(None);
    let task = tokio::spawn(writer(rx, PathBuf::from("alarms"), save));
    wanted.send_replace(state(1));
    for n in 2..=4 {
        tokio::time::sleep(TICK).await;
        wanted.send_replace(state(n));
    }
    tokio::time::sleep(Duration::from_secs(4)).await;
    wanted.send_replace(state(5));
    tokio::time::sleep(Duration::from_secs(3600)).await;
    assert_eq!(
        *tries.lock().unwrap(),
        [(0, Some(1)), (5, Some(4)), (15, Some(5))]
    );
    task.abort();
}

#[test]
fn the_wait_between_two_saves_never_goes_over_a_minute() {
    let log = log_of(async {
        let (save, tries) = failing(usize::MAX, SAVE_TIMEOUT + TICK);
        let (wanted, rx) = watch::channel(None);
        let task = tokio::spawn(writer(rx, PathBuf::from("alarms"), save));
        wanted.send_replace(state(1));
        tokio::time::sleep(Duration::from_secs(3600)).await;
        let waits: Vec<u64> = {
            let tries = tries.lock().unwrap();
            tries.windows(2).map(|w| w[1].0 - w[0].0 - 6).collect()
        };
        assert_eq!(waits[..5], [5, 10, 20, 40, 60]);
        assert!(waits[5..].iter().all(|w| *w == 60), "{waits:?}");
        // The alarm is gone: nobody wants the file any more.
        drop(wanted);
        tokio::time::timeout(Duration::from_secs(7), task)
            .await
            .expect("the writer ends with the alarm")
            .unwrap();
    });
    assert_eq!(count(&log, "takes over"), 1, "{log}");
    assert_eq!(count(&log, "cannot save"), 1, "{log}");
    assert_eq!(count(&log, "alarm:"), 2, "{log}");
}

#[tokio::test(start_paused = true)]
async fn failed_saves_do_not_hold_the_alarm_back() {
    let left = Arc::new(Mutex::new(3));
    let save: Saver = Arc::new(move |path, saved| {
        let fails = {
            let mut left = left.lock().unwrap();
            let fails = *left > 0;
            *left -= i32::from(fails);
            fails
        };
        if fails {
            return Box::pin(async { Err(io::Error::other("full")) });
        }
        Box::pin(save_file(path, saved))
    });
    let once = LocalAlarm {
        repeat: false,
        ..seven(None)
    };
    let r = rig_with(Some(&toml_of(&saved(vec![once]))), None, 8, save).await;
    r.until("ringing", |r| r.ringing.borrow().is_some()).await;
    let before = r.beats.load(Relaxed);
    tokio::time::sleep(TICK * 10).await;
    assert!(r.beats.load(Relaxed) >= before + 9);
    let file = || toml::from_str::<Saved>(&std::fs::read_to_string(r.path()).unwrap()).unwrap();
    assert!(file().alarms[0].enabled, "not written yet");
    r.until("saved", |_| !file().alarms[0].enabled).await;
    r.task.abort();
}
