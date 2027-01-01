use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

use melosik_testkit::fake::FakeGauge;
use melosik_ui::{Lang, Model, WallClock};
use tokio::time::{advance, sleep};

use super::*;
use crate::tests::{config, logged};
use crate::{Roots, hardware};

/// As the gauge tells it: on battery when the current leaves it, unknown without a current.
fn reading(percent: u8, current_ma: Option<i32>) -> BatteryReading {
    BatteryReading {
        voltage_mv: 11_000,
        current_ma,
        source: match current_ma {
            None => PowerSource::Unknown,
            Some(ma) if ma < -50 => PowerSource::Battery,
            Some(_) => PowerSource::Mains,
        },
        percent,
    }
}

fn view(state: BatteryState, percent: Option<u8>, low: bool) -> BatteryView {
    BatteryView {
        state,
        percent,
        low,
    }
}

fn on_battery(percent: u8) -> BatteryView {
    view(BatteryState::OnBattery, Some(percent), false)
}

const LOST: BatteryView = BatteryView {
    state: BatteryState::NotResponding,
    percent: None,
    low: false,
};

const LOST_WHILE_LOW: BatteryView = BatteryView { low: true, ..LOST };

/// Feeds readings at an even load and returns the view after the last. The very first one is
/// repeated, which confirms the first state.
fn feed(tracker: &mut Tracker, percents: &[u8], current_ma: Option<i32>) -> BatteryView {
    for percent in percents {
        if tracker.view().is_none() {
            tracker.answered(&reading(*percent, current_ma));
        }
        tracker.answered(&reading(*percent, current_ma));
    }
    tracker.view().unwrap()
}

mod state {
    use super::*;

    #[test]
    fn nothing_is_known_before_the_first_reading() {
        assert_eq!(Tracker::new(20).view(), None);
    }

    #[test]
    fn the_current_decides_and_only_a_battery_in_use_has_a_percent() {
        let cases = [
            (Some(1600), BatteryState::Charging, None),
            (Some(51), BatteryState::Charging, None),
            (Some(50), BatteryState::Mains, None),
            (Some(0), BatteryState::Mains, None),
            (Some(-50), BatteryState::Mains, None),
            (Some(-51), BatteryState::OnBattery, Some(42)),
            (Some(-178), BatteryState::OnBattery, Some(42)),
            (None, BatteryState::Unknown, Some(42)),
        ];
        for (current, state, percent) in cases {
            let seen = feed(&mut Tracker::new(20), &[42], current);
            assert_eq!(seen, view(state, percent, false), "{current:?}");
        }
    }

    #[test]
    fn a_gauge_that_cannot_tell_the_source_is_unknown_whatever_its_current() {
        let mut tracker = Tracker::new(20);
        for _ in 0..2 {
            tracker.answered(&BatteryReading {
                source: PowerSource::Unknown,
                ..reading(42, Some(1600))
            });
        }
        assert_eq!(
            tracker.view(),
            Some(view(BatteryState::Unknown, Some(42), false))
        );
    }

    #[test]
    fn unplugging_the_charger_starts_a_new_mean() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[80; WINDOW], Some(-178));
        feed(&mut tracker, &[81; WINDOW], Some(1600));
        assert_eq!(feed(&mut tracker, &[60, 60], Some(-178)), on_battery(60));
        assert_eq!(feed(&mut tracker, &[58], Some(-178)), on_battery(59));
    }

    #[test]
    fn a_percent_above_a_full_battery_is_bounded() {
        assert_eq!(
            feed(&mut Tracker::new(20), &[150], Some(-178)),
            on_battery(100)
        );
    }
}

mod confirmed {
    use super::*;

    const CHARGING: BatteryView = BatteryView {
        state: BatteryState::Charging,
        percent: None,
        low: false,
    };

    #[test]
    fn a_stray_current_changes_nothing() {
        for second in [Some(-178), Some(0), None] {
            let mut tracker = Tracker::new(20);
            feed(&mut tracker, &[15; 2], Some(-178));
            let before = feed(&mut tracker, &[15], Some(-178));
            assert!(before.low);

            assert_eq!(feed(&mut tracker, &[90], Some(1600)), before);
            assert!(tracker.in_doubt());
            assert_eq!(feed(&mut tracker, &[90], second), before, "{second:?}");
            assert!(!tracker.in_doubt());
            // One more reading at 15 %: either 90 kept in the mean would show here.
            assert_eq!(feed(&mut tracker, &[15], Some(-178)), before);
        }
    }

    #[test]
    fn two_readings_that_agree_change_the_state_and_the_first_gives_the_percent() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[81], Some(1600));
        assert_eq!(feed(&mut tracker, &[60], Some(-178)), CHARGING);
        assert_eq!(feed(&mut tracker, &[50], Some(-900)), on_battery(60));
        assert!(!tracker.in_doubt());
        // The pair counts for one reading.
        assert_eq!(feed(&mut tracker, &[58], Some(-178)), on_battery(59));
    }

    #[test]
    fn a_second_reading_that_fails_is_an_ordinary_failure() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[81], Some(1600));
        for _ in 1..LOST_AFTER {
            feed(&mut tracker, &[60], Some(-178));
            tracker.failed();
            assert!(!tracker.in_doubt());
            assert_eq!(tracker.view(), Some(CHARGING));
        }
        feed(&mut tracker, &[60], Some(-178));
        tracker.failed();
        assert_eq!(tracker.view(), Some(LOST));
    }

    #[test]
    fn only_an_accepted_reading_ends_a_run_of_failures() {
        let two_failures = || {
            let mut tracker = Tracker::new(20);
            feed(&mut tracker, &[81], Some(1600));
            tracker.failed();
            tracker.failed();
            tracker
        };
        let mut tracker = two_failures();
        feed(&mut tracker, &[60], Some(-178));
        feed(&mut tracker, &[81], Some(1600));
        tracker.failed();
        assert_eq!(tracker.view(), Some(LOST), "after two that disagree");

        let mut tracker = two_failures();
        feed(&mut tracker, &[60; 2], Some(-178));
        tracker.failed();
        tracker.failed();
        assert_eq!(
            tracker.view(),
            Some(on_battery(60)),
            "after a confirmed one"
        );
    }

    #[test]
    fn after_a_failure_the_doubt_starts_again() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[81], Some(1600));
        feed(&mut tracker, &[60], Some(-178));
        tracker.failed();
        assert_eq!(feed(&mut tracker, &[59], Some(-178)), CHARGING);
        assert_eq!(feed(&mut tracker, &[58], Some(-178)), on_battery(59));
    }

    #[test]
    fn nothing_is_known_at_the_start_before_a_second_reading_that_agrees() {
        for (current, first) in [
            (Some(-178), on_battery(60)),
            (Some(1600), CHARGING),
            (Some(0), view(BatteryState::Mains, None, false)),
            (None, view(BatteryState::Unknown, Some(60), false)),
        ] {
            let mut tracker = Tracker::new(20);
            tracker.answered(&reading(60, current));
            assert_eq!(tracker.view(), None, "{current:?}");
            assert!(tracker.in_doubt());
            tracker.answered(&reading(50, current));
            assert_eq!(tracker.view(), Some(first), "{current:?}");
            assert!(!tracker.in_doubt());
        }
    }

    #[test]
    fn two_readings_that_disagree_at_the_start_give_nothing() {
        let mut tracker = Tracker::new(20);
        tracker.answered(&reading(60, Some(-178)));
        tracker.answered(&reading(60, Some(0)));
        assert_eq!(tracker.view(), None);
        assert!(!tracker.in_doubt());
        tracker.answered(&reading(60, Some(0)));
        assert_eq!(tracker.view(), None);
        assert!(tracker.in_doubt());
    }

    #[test]
    fn a_gauge_that_never_answers_twice_at_the_start_is_lost() {
        let mut tracker = Tracker::new(20);
        for _ in 0..LOST_AFTER {
            assert_eq!(tracker.view(), None);
            tracker.answered(&reading(60, Some(-178)));
            tracker.failed();
        }
        assert_eq!(tracker.view(), Some(LOST));
    }

    #[test]
    fn the_first_reading_is_enough_after_a_lost_gauge() {
        let mut tracker = Tracker::new(20);
        for (percent, current, back) in [(60, -178, on_battery(60)), (81, 1600, CHARGING)] {
            for _ in 0..LOST_AFTER {
                tracker.failed();
            }
            assert_eq!(tracker.view(), Some(LOST));
            tracker.answered(&reading(percent, Some(current)));
            assert_eq!(tracker.view(), Some(back));
            assert!(!tracker.in_doubt());
        }
    }
}

mod mean {
    use super::*;

    #[test]
    fn a_short_dip_under_an_amp_peak_is_ignored() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[80; 4], Some(-300));
        // The peak: the current jumps and the voltage, hence the percent, sags.
        assert_eq!(feed(&mut tracker, &[55], Some(-1500)), on_battery(80));
        // Back to the idle load: a step again, still skipped.
        assert_eq!(feed(&mut tracker, &[70], Some(-300)), on_battery(80));
        assert_eq!(feed(&mut tracker, &[70], Some(-310)), on_battery(78));
    }

    #[test]
    fn isolated_peaks_are_all_ignored() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[80], Some(-300));
        for _ in 0..WINDOW {
            assert_eq!(feed(&mut tracker, &[0], Some(-1500)), on_battery(80));
            assert_eq!(feed(&mut tracker, &[0], Some(-300)), on_battery(80));
            assert_eq!(feed(&mut tracker, &[80], Some(-300)), on_battery(80));
        }
    }

    /// The current of loud music, a step away from the previous one at every reading.
    fn swinging(nth: usize) -> Option<i32> {
        Some(if nth % 2 == 1 { -1500 } else { -300 })
    }

    #[test]
    fn a_load_that_never_settles_still_moves_the_percent_and_low() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[40; WINDOW], Some(-300));
        let mut low_at = None;
        for nth in 1..=90 {
            let percent = 40 - u8::try_from(nth / 3).unwrap();
            let seen = feed(&mut tracker, &[percent], swinging(nth));
            let shown = seen.percent.unwrap();
            assert!(shown.abs_diff(percent) <= 4, "{shown} for {percent}");
            if seen.low {
                low_at = low_at.or(Some((nth, percent)));
            }
        }
        assert_eq!(low_at, Some((72, 16)));
    }

    #[test]
    fn unplugged_under_a_load_that_never_settles_low_comes_at_the_seventh_reading() {
        let mut tracker = Tracker::new(20);
        let low_at = (1..=20).find(|nth| feed(&mut tracker, &[15], swinging(*nth)).low);
        assert_eq!(low_at, Some(7));
    }

    #[test]
    fn a_new_state_counts_the_readings_left_out_from_nothing() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[80], Some(-300));
        feed(&mut tracker, &[0], Some(-1500));
        feed(&mut tracker, &[0], Some(-300));
        feed(&mut tracker, &[81; 2], Some(1600));
        assert_eq!(feed(&mut tracker, &[60; 2], Some(-300)), on_battery(60));
        for current in [-1500, -300] {
            assert_eq!(feed(&mut tracker, &[0], Some(current)), on_battery(60));
        }
        assert_eq!(feed(&mut tracker, &[0], Some(-1500)), on_battery(30));
    }

    #[test]
    fn a_steady_load_is_averaged_over_the_window() {
        let mut tracker = Tracker::new(20);
        assert_eq!(feed(&mut tracker, &[80, 71], Some(-1500)), on_battery(76));
        assert_eq!(
            feed(&mut tracker, &[60; WINDOW - 1], Some(-1450)),
            on_battery(61)
        );
        assert_eq!(feed(&mut tracker, &[60], Some(-1450)), on_battery(60));
    }

    #[test]
    fn a_step_of_exactly_the_bound_counts_as_stable() {
        let mut tracker = Tracker::new(20);
        feed(&mut tracker, &[80], Some(-100));
        let then = -100 - STABLE_MA;
        assert_eq!(feed(&mut tracker, &[40], Some(then)), on_battery(60));
        let too_far = then - STABLE_MA - 1;
        assert_eq!(feed(&mut tracker, &[0], Some(too_far)), on_battery(60));
    }
}

mod low {
    use super::*;

    fn low(percents: &[u8], current_ma: Option<i32>) -> (Tracker, bool) {
        let mut tracker = Tracker::new(20);
        let low = feed(&mut tracker, percents, current_ma).low;
        (tracker, low)
    }

    #[test]
    fn it_takes_three_readings_at_the_bound() {
        for current in [Some(-178), None] {
            assert!(!low(&[20, 20], current).1);
            assert!(low(&[20, 20, 20], current).1);
            assert!(!low(&[21, 21, 21], current).1);
        }
        assert!(!low(&[20; WINDOW], Some(0)).1, "on mains");
        assert!(!low(&[20; WINDOW], Some(1600)).1, "charging");
    }

    #[test]
    fn the_bound_is_the_configured_one() {
        let mut tracker = Tracker::new(35);
        assert!(!feed(&mut tracker, &[36; 3], Some(-178)).low);
        assert!(feed(&mut tracker, &[35; WINDOW], Some(-178)).low);
    }

    #[test]
    fn one_bad_reading_never_starts_it() {
        for current in [Some(-178), None] {
            for at in 0..3 {
                let mut percents = [21; 3];
                percents[at] = 0;
                assert!(!low(&percents, current).1, "{percents:?} {current:?}");
            }
        }
        // Without a current step to leave it out by, the dip enters the mean.
        let (mut tracker, _) = low(&[25; 4], None);
        assert!(!feed(&mut tracker, &[0], None).low);
        // Under a peak of the amplifier it does not even move the percent.
        let (mut tracker, _) = low(&[22; 4], Some(-178));
        tracker.answered(&reading(0, Some(-1500)));
        assert_eq!(tracker.view(), Some(on_battery(22)));
    }

    #[test]
    fn it_ends_above_the_margin_only() {
        let (mut tracker, _) = low(&[20; 3], Some(-178));
        assert!(feed(&mut tracker, &[22; WINDOW], Some(-178)).low);
        assert!(feed(&mut tracker, &[23; WINDOW], Some(-178)).low);
        let ended = feed(&mut tracker, &[24; WINDOW], Some(-178));
        assert_eq!(ended, on_battery(24));
        assert!(!feed(&mut tracker, &[22; WINDOW], Some(-178)).low);
    }

    #[test]
    fn one_bad_reading_never_ends_it() {
        let (mut tracker, _) = low(&[20; 3], None);
        let seen = feed(&mut tracker, &[100], None);
        assert_eq!(seen, view(BatteryState::Unknown, Some(40), true));
    }

    #[test]
    fn plugging_the_charger_ends_it_and_the_next_discharge_judges_again() {
        let (mut tracker, was) = low(&[15; WINDOW], Some(-178));
        assert!(was);
        assert_eq!(
            feed(&mut tracker, &[40; 2], Some(1600)),
            view(BatteryState::Charging, None, false)
        );
        assert_eq!(feed(&mut tracker, &[15; 3], Some(-178)), on_battery(15));
        assert!(feed(&mut tracker, &[15], Some(-178)).low);
    }

    /// Low, then silent for longer than it takes to count as lost.
    fn low_then_lost() -> Tracker {
        let (mut tracker, was) = low(&[15; WINDOW], Some(-178));
        assert!(was);
        for _ in 0..LOST_AFTER + 2 {
            tracker.failed();
        }
        tracker
    }

    #[test]
    fn a_lost_gauge_does_not_end_it_nor_do_its_first_readings() {
        let mut tracker = low_then_lost();
        assert_eq!(tracker.view(), Some(LOST_WHILE_LOW));
        for _ in 0..WINDOW {
            let seen = feed(&mut tracker, &[15], Some(-178));
            assert_eq!(seen, view(BatteryState::OnBattery, Some(15), true));
        }
    }

    #[test]
    fn after_a_lost_gauge_only_a_measure_ends_it() {
        let mut tracker = low_then_lost();
        let risen = view(BatteryState::OnBattery, Some(24), true);
        assert_eq!(feed(&mut tracker, &[24; 2], Some(-178)), risen);
        assert_eq!(feed(&mut tracker, &[24], Some(-178)), on_battery(24));

        for (current, state) in [(0, BatteryState::Mains), (1600, BatteryState::Charging)] {
            let mut tracker = low_then_lost();
            let seen = feed(&mut tracker, &[15], Some(current));
            assert_eq!(seen, view(state, None, false));
        }
    }

    #[test]
    fn a_gauge_that_stops_giving_the_current_does_not_end_it() {
        let (mut tracker, _) = low(&[15; WINDOW], Some(-178));
        for (current, state) in [
            (None, BatteryState::Unknown),
            (Some(-178), BatteryState::OnBattery),
        ] {
            let seen = feed(&mut tracker, &[15; 2], current);
            assert_eq!(seen, view(state, Some(15), true));
        }
    }

    #[test]
    fn a_banner_closed_stays_closed_when_the_gauge_is_lost_and_back() {
        let wall = WallClock {
            weekday: 0,
            day: 30,
            month: 11,
            year: 2026,
            hour: 6,
            minute: 42,
        };
        let at = Duration::from_secs(1);
        let mut model = Model::new(Lang::En, "lms");
        let mut open = |tracker: &Tracker, close: bool| {
            model.apply(&UiUpdate::Battery(tracker.view()), at);
            let open = model.battery_banner(&wall).open;
            if close {
                model.battery_banner_close();
            }
            open
        };
        let (mut tracker, _) = low(&[15; WINDOW], Some(-178));
        assert!(open(&tracker, true));
        for _ in 0..LOST_AFTER {
            tracker.failed();
            assert!(!open(&tracker, false));
        }
        for _ in 0..WINDOW {
            feed(&mut tracker, &[15], Some(-178));
            assert!(!open(&tracker, false));
        }
    }
}

#[test]
fn a_gauge_is_lost_after_three_failures_in_a_row() {
    let mut tracker = Tracker::new(20);
    tracker.failed();
    tracker.failed();
    assert_eq!(tracker.view(), None);
    tracker.failed();
    assert_eq!(tracker.view(), Some(LOST));

    assert!(feed(&mut tracker, &[15; 3], Some(-178)).low);
    let before = tracker.view();
    for _ in 0..2 {
        tracker.failed();
        tracker.failed();
        assert_eq!(tracker.view(), before, "two failures change nothing");
        tracker.answered(&reading(15, Some(-178)));
    }
    for _ in 0..4 {
        tracker.failed();
    }
    assert_eq!(tracker.view(), Some(LOST_WHILE_LOW));
    assert_eq!(feed(&mut tracker, &[50; 3], Some(-178)), on_battery(50));
}

/// The clock of the tests below is paused: readings fall on multiples of the period, and the
/// tests act half a period away from them.
const PERIOD: Duration = Duration::from_secs(10);

struct Followed {
    told: Arc<Mutex<Vec<BatteryView>>>,
    latest: watch::Receiver<Option<BatteryView>>,
    tasks: JoinSet<()>,
}

impl Followed {
    fn new(battery: Option<Battery>) -> Self {
        let told = Arc::new(Mutex::new(Vec::new()));
        let to = told.clone();
        let mut tasks = JoinSet::new();
        let latest = start(&mut tasks, battery, move |update| match update {
            UiUpdate::Battery(Some(view)) => to.lock().unwrap().push(view),
            other => panic!("told {other:?}"),
        });
        Self {
            told,
            latest,
            tasks,
        }
    }

    /// What was told since the last call; the channel must hold the last of it.
    fn take(&self) -> Vec<BatteryView> {
        let told = std::mem::take(&mut *self.told.lock().unwrap());
        if let Some(last) = told.last() {
            assert_eq!(*self.latest.borrow(), Some(*last));
        }
        told
    }
}

fn battery(gauge: impl Gauge + 'static) -> Battery {
    Battery {
        gauge: Box::new(gauge),
        setting: r#"battery.hwmon_name = "ina219""#.into(),
        period: PERIOD,
        low_percent: 20,
    }
}

fn paused<T>(run: impl Future<Output = T>) -> (T, String) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    logged(|| rt.block_on(run))
}

/// Everything told for these readings. The first good one is given twice, which confirms the
/// first state, and the last good one is repeated afterwards.
fn told_for(
    readings: impl IntoIterator<Item = Result<BatteryReading, io::ErrorKind>>,
) -> (Vec<BatteryView>, String) {
    let mut readings: Vec<_> = readings.into_iter().collect();
    let first = readings.iter().position(Result::is_ok).unwrap();
    readings.insert(first, readings[first]);
    let gauge = FakeGauge::new(readings);
    paused(async {
        let f = Followed::new(Some(battery(gauge)));
        sleep(PERIOD * 30).await;
        f.take()
    })
}

mod told {
    use super::*;

    #[test]
    fn without_a_battery_nothing_runs_and_nothing_is_told() {
        let (_, log) = paused(async {
            let f = Followed::new(None);
            sleep(PERIOD * 5).await;
            assert!(f.tasks.is_empty());
            assert_eq!(f.take(), []);
            assert_eq!(*f.latest.borrow(), None);
        });
        assert_eq!(log, "");
    }

    #[test]
    fn each_change_is_told_once() {
        let (told, log) = told_for(
            [
                (80, 1600),
                (81, 1610),
                (60, -178),
                (60, -178),
                (60, -180),
                (10, -1500),
                (60, -178),
                (51, -178),
                (90, 0),
                (90, 0),
            ]
            .map(|(percent, ma)| Ok(reading(percent, Some(ma)))),
        );
        assert_eq!(
            told,
            [
                view(BatteryState::Charging, None, false),
                on_battery(60),
                on_battery(57),
                view(BatteryState::Mains, None, false),
            ]
        );
        assert_eq!(log.matches(" INFO ").count(), 3, "{log}");
    }

    #[test]
    fn a_stray_current_tells_nothing() {
        let kept = Ok(reading(15, Some(-178)));
        let stray = Ok(reading(90, Some(1600)));
        let (told, log) = told_for([kept, kept, kept, stray, kept, stray, kept]);
        let low = view(BatteryState::OnBattery, Some(15), true);
        assert_eq!(told, [on_battery(15), low]);
        assert_eq!(log.matches(" INFO ").count(), 2, "{log}");
    }

    #[test]
    fn a_change_of_state_is_told_a_second_after_the_reading_that_shows_it() {
        let gauge = FakeGauge::new(
            [(81, 1600), (81, 1600), (60, -178), (58, -178)]
                .map(|(percent, ma)| Ok(reading(percent, Some(ma)))),
        );
        paused(async {
            let f = Followed::new(Some(battery(gauge)));
            sleep(PERIOD + CONFIRM_AFTER / 2).await;
            assert_eq!(f.take(), [view(BatteryState::Charging, None, false)]);
            sleep(CONFIRM_AFTER).await;
            assert_eq!(f.take(), [on_battery(60)]);
        });
    }

    #[test]
    fn a_start_on_battery_is_told_a_second_after_the_first_reading() {
        let gauge = FakeGauge::new([Ok(reading(60, Some(-178)))]);
        paused(async {
            let f = Followed::new(Some(battery(gauge)));
            sleep(CONFIRM_AFTER / 2).await;
            assert_eq!(f.take(), []);
            assert_eq!(*f.latest.borrow(), None);
            sleep(CONFIRM_AFTER).await;
            assert_eq!(f.take(), [on_battery(60)]);
        });
    }

    #[test]
    fn a_battery_low_at_the_start_is_told_at_the_third_period() {
        let gauge = FakeGauge::new([Ok(reading(15, Some(-178)))]);
        paused(async {
            let f = Followed::new(Some(battery(gauge)));
            sleep(PERIOD * 3 / 2).await;
            assert_eq!(f.take(), [on_battery(15)]);
            sleep(PERIOD).await;
            assert_eq!(f.take(), [view(BatteryState::OnBattery, Some(15), true)]);
        });
    }

    #[test]
    fn a_start_on_mains_with_a_stray_first_reading_never_tells_the_battery() {
        let gauge = FakeGauge::new([-178, 0].map(|ma| Ok(reading(97, Some(ma)))));
        paused(async {
            let f = Followed::new(Some(battery(gauge)));
            sleep(PERIOD / 2).await;
            assert_eq!(f.take(), []);
            sleep(PERIOD * 10).await;
            assert_eq!(f.take(), [view(BatteryState::Mains, None, false)]);
        });
    }

    #[test]
    fn a_second_reading_that_fails_waits_for_the_next_period() {
        let (told, log) = told_for([
            Ok(reading(81, Some(1600))),
            Ok(reading(60, Some(-178))),
            Err(io::ErrorKind::TimedOut),
            Ok(reading(81, Some(1600))),
        ]);
        assert_eq!(told, [view(BatteryState::Charging, None, false)]);
        assert_eq!(log.matches(" WARN ").count(), 0, "{log}");
    }

    #[test]
    fn a_gauge_that_fails_each_time_it_is_read_again_is_lost() {
        let doubt = [Ok(reading(60, Some(-178))), Err(io::ErrorKind::TimedOut)];
        let charging = Ok(reading(81, Some(1600)));
        let (told, log) = told_for(
            [charging]
                .into_iter()
                .chain([doubt; 3].into_iter().flatten()),
        );
        let charging = view(BatteryState::Charging, None, false);
        assert_eq!(told, [charging, LOST, on_battery(60)]);
        assert_eq!(log.matches(" WARN ").count(), 1, "{log}");
    }

    #[test]
    fn low_alone_writes_a_line() {
        let falling = [20; 3].into_iter().chain([24; 2 * WINDOW]);
        let (_, log) = told_for(falling.map(|p| Ok(reading(p, Some(-178)))));
        let lows: Vec<_> = log
            .lines()
            .filter_map(|line| line.split_once("low=").map(|(_, rest)| rest))
            .map(|rest| rest.starts_with("true"))
            .collect();
        assert_eq!(lows, [false, true, false], "{log}");
    }

    #[test]
    fn nobody_reading_the_channel_does_not_stop_the_updates() {
        let gauge = FakeGauge::new([60, 60, 40].map(|p| Ok(reading(p, None))));
        paused(async {
            let Followed {
                told,
                latest,
                tasks: _tasks,
            } = Followed::new(Some(battery(gauge)));
            drop(latest);
            sleep(PERIOD * 3 / 2).await;
            assert_eq!(told.lock().unwrap().len(), 2);
        });
    }

    #[test]
    fn the_log_follows_the_percent_by_steps_of_ten() {
        let falling = [80; WINDOW].into_iter().chain([60; WINDOW]);
        let (told, log) = told_for(falling.map(|p| Ok(reading(p, Some(-178)))));
        assert_eq!(told.len(), 1 + WINDOW, "{told:?}");
        assert_eq!(log.matches("percent=").count(), 3, "{log}");
        for percent in ["percent=80", "percent=70", "percent=60"] {
            assert!(log.contains(percent), "{log}");
        }
    }

    #[test]
    fn two_failures_then_an_answer_tell_nothing() {
        let good = Ok(reading(60, Some(-178)));
        let failed = Err(io::ErrorKind::TimedOut);
        let (told, log) = told_for([
            failed, failed, good, failed, failed, good, failed, failed, good,
        ]);
        assert_eq!(told, [on_battery(60)]);
        assert_eq!(log.matches(" WARN ").count(), 0, "{log}");
    }
}

/// The folders the kernel shows while the driver of the gauge is bound.
struct Sysfs(tempfile::TempDir);

impl Sysfs {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn root(&self) -> PathBuf {
        self.0.path().join("hwmon")
    }

    fn bind(&self, number: u32, mv: u32, ma: i32) {
        let gauge = self.root().join(format!("hwmon{number}"));
        fs::create_dir_all(&gauge).unwrap();
        let set = |file: &str, value: String| fs::write(gauge.join(file), value).unwrap();
        set("in1_input", format!("{mv}\n"));
        set("curr1_input", format!("{ma}\n"));
        set("name", "ina219\n".into());
    }

    fn unbind(&self, number: u32) {
        fs::remove_dir_all(self.root().join(format!("hwmon{number}"))).unwrap();
    }

    fn follow(&self, current: &str) -> Followed {
        self.follow_on(current, "empty_mv = 9000\nfull_mv = 12600")
    }

    fn follow_on(&self, current: &str, scale: &str) -> Followed {
        let text = format!("version = 1\n[battery]\nhwmon_name = \"ina219\"\n{current}\n{scale}\n");
        let roots = Roots {
            hwmon: self.root(),
            rtc: "/none/rtc".into(),
        };
        let mut hw = hardware::open(&config(&text), &roots);
        assert!(!hw.disabled.iter().any(|d| d.starts_with("battery")));
        Followed::new(hw.gauge.take())
    }
}

const CURRENT: &str = "current = \"curr1_input\"";
const CURVE: &str = "curve_mv = \
    [9000, 10000, 10300, 10500, 10700, 11000, 11300, 11600, 11800, 12000, 12200]";

mod on_sysfs {
    use super::*;

    #[test]
    fn the_charger_unplugged_then_plugged_with_the_values_of_the_board() {
        let (told, _) = paused(async {
            let sysfs = Sysfs::new();
            sysfs.bind(0, 11_708, 1600);
            let f = sysfs.follow(CURRENT);
            sleep(PERIOD / 2).await;
            let mut told = f.take();
            for (mv, ma) in [
                (11_728, 1600),
                (11_164, -178),
                (11_176, -178),
                (11_708, 1600),
            ] {
                sysfs.bind(0, mv, ma);
                sleep(PERIOD * 3).await;
                told.extend(f.take());
            }
            told
        });
        let charging = view(BatteryState::Charging, None, false);
        assert_eq!(told, [charging, on_battery(60), charging]);
    }

    #[test]
    fn a_start_on_mains_with_a_full_battery_never_tells_the_battery() {
        paused(async {
            let sysfs = Sysfs::new();
            sysfs.bind(0, 12_512, -12);
            let f = sysfs.follow_on(CURRENT, CURVE);
            for ma in [-12, 18, -50] {
                sysfs.bind(0, 12_512, ma);
                sleep(PERIOD * 5).await;
            }
            assert_eq!(f.take(), [view(BatteryState::Mains, None, false)]);
        });
    }

    #[test]
    fn low_starts_at_twenty_percent_and_ends_above_twenty_three_on_a_curve() {
        paused(async {
            let sysfs = Sysfs::new();
            sysfs.bind(0, 10_320, -178);
            let f = sysfs.follow_on(CURRENT, CURVE);
            for (mv, percent, low) in [
                (10_320, 21, false),
                (10_300, 20, true),
                (10_360, 23, true),
                (10_380, 24, false),
            ] {
                sysfs.bind(0, mv, -178);
                sleep(PERIOD * 10).await;
                let told = f.take();
                let last = view(BatteryState::OnBattery, Some(percent), low);
                assert_eq!(told.last(), Some(&last), "{told:?}");
            }
        });
    }

    #[test]
    fn without_a_current_the_percent_and_low_still_come() {
        let (told, _) = paused(async {
            let sysfs = Sysfs::new();
            sysfs.bind(0, 9_720, -178);
            let f = sysfs.follow("");
            sleep(PERIOD * 5).await;
            f.take()
        });
        let unknown = |low| view(BatteryState::Unknown, Some(20), low);
        assert_eq!(told, [unknown(false), unknown(true)]);
    }

    #[test]
    fn a_gauge_absent_at_the_start_is_taken_up_when_it_appears() {
        let (_, log) = paused(async {
            let sysfs = Sysfs::new();
            let f = sysfs.follow(CURRENT);
            sleep(PERIOD * 43 / 2).await;
            assert_eq!(f.take(), [], "a radio without a battery shows none");
            assert_eq!(*f.latest.borrow(), None);
            sysfs.bind(0, 11_164, -178);
            sleep(PERIOD).await;
            assert_eq!(f.take(), [on_battery(60)]);
            sysfs.unbind(0);
            sleep(PERIOD * 4).await;
            assert_eq!(f.take(), [LOST], "a battery once seen is not forgotten");
        });
        let absent = log.matches("battery: none found").count();
        assert_eq!(absent, 1, "{log}");
        assert_eq!(log.matches("does not answer").count(), 1, "{log}");
        assert_eq!(log.matches(" WARN ").count(), 2, "{log}");
        assert!(log.contains(r#"battery.hwmon_name = "ina219""#), "{log}");
        assert_eq!(log.matches("state=OnBattery").count(), 1, "{log}");
    }

    #[test]
    fn a_gauge_found_without_one_of_its_files_is_lost_and_not_taken_for_absent() {
        for file in ["in1_input", "curr1_input"] {
            let (_, log) = paused(async {
                let sysfs = Sysfs::new();
                sysfs.bind(0, 11_164, -178);
                fs::remove_file(sysfs.root().join("hwmon0").join(file)).unwrap();
                let f = sysfs.follow(CURRENT);
                sleep(PERIOD * 5).await;
                assert_eq!(f.take(), [LOST], "without {file}");
            });
            assert_eq!(log.matches("battery: none found").count(), 0, "{log}");
            assert_eq!(log.matches("does not answer").count(), 1, "{log}");
            assert!(log.contains(file), "the log names the file: {log}");
        }
    }

    #[test]
    fn a_gauge_removed_is_taken_up_again_under_another_number() {
        let (_, log) = paused(async {
            let sysfs = Sysfs::new();
            sysfs.bind(0, 11_164, -178);
            let f = sysfs.follow(CURRENT);
            sleep(PERIOD / 2).await;
            assert_eq!(f.take(), [on_battery(60)]);
            sysfs.unbind(0);
            sleep(PERIOD * 2).await;
            assert_eq!(f.take(), []);
            sleep(PERIOD * 10).await;
            assert_eq!(f.take(), [LOST]);
            sysfs.bind(4, 11_708, 1600);
            sleep(PERIOD).await;
            assert_eq!(f.take(), [view(BatteryState::Charging, None, false)]);
        });
        assert_eq!(log.matches(" WARN ").count(), 1, "{log}");
        assert_eq!(log.matches("state=Charging").count(), 1, "{log}");
    }
}

#[test]
fn a_gauge_that_is_there_but_never_answers_is_lost() {
    let (_, log) = paused(async {
        let gauge = FakeGauge::new([Err(io::ErrorKind::TimedOut); 10]);
        let f = Followed::new(Some(battery(gauge)));
        sleep(PERIOD * 5).await;
        assert_eq!(f.take(), [LOST]);
    });
    assert_eq!(log.matches(" WARN ").count(), 1, "{log}");
}

/// Hangs in its driver until released, then answers.
struct Hung(mpsc::Receiver<()>);

impl Gauge for Hung {
    fn read(&mut self) -> io::Result<BatteryReading> {
        let _ = self.0.recv();
        Ok(reading(60, Some(-178)))
    }
}

#[test]
fn a_reading_that_blocks_counts_as_failed_and_holds_nothing_else() {
    let (release, hung) = mpsc::channel();
    let (_, log) = paused(async {
        let mut f = Followed::new(Some(battery(Hung(hung))));
        let beats = Arc::new(Mutex::new(0));
        let count = beats.clone();
        f.tasks.spawn(async move {
            loop {
                sleep(Duration::from_secs(1)).await;
                *count.lock().unwrap() += 1;
            }
        });
        // A paused clock does not advance by itself while a blocking call is out.
        for _ in 0..60 {
            advance(Duration::from_secs(1)).await;
            tokio::task::yield_now().await;
        }
        assert_eq!(f.take(), [LOST]);
        let beats = *beats.lock().unwrap();
        assert!(beats >= 50, "{beats} beats of another task in 60 s");
        drop(release);
        sleep(PERIOD * 3).await;
        assert_eq!(f.take(), [on_battery(60)]);
    });
    assert_eq!(log.matches(" WARN ").count(), 1, "{log}");
}
