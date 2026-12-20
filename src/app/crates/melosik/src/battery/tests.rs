use melosik_core::{BatteryReading, PowerSource};

use super::*;

fn reading(percent: u8, current_ma: Option<i32>) -> BatteryReading {
    BatteryReading {
        voltage_mv: 11_000,
        current_ma,
        source: PowerSource::Battery,
        percent,
    }
}

#[test]
fn nothing_before_the_first_reading() {
    assert_eq!(Smoothed::default().percent(), None);
}

#[test]
fn a_short_dip_under_an_amp_peak_is_ignored() {
    let mut s = Smoothed::default();
    for _ in 0..4 {
        assert_eq!(s.push(&reading(80, Some(-300))), Some(80));
    }
    // The peak: the current jumps and the voltage, hence the percent, sags.
    assert_eq!(s.push(&reading(55, Some(-1500))), Some(80));
    // Back to the idle load: a step again, still skipped.
    assert_eq!(s.push(&reading(79, Some(-300))), Some(80));
    assert_eq!(s.push(&reading(79, Some(-310))), Some(80));
}

#[test]
fn a_steady_load_is_averaged_over_the_window() {
    let mut s = Smoothed::default();
    s.push(&reading(80, Some(-1500)));
    s.push(&reading(70, Some(-1450)));
    assert_eq!(s.percent(), Some(75));
    for _ in 0..WINDOW {
        s.push(&reading(60, Some(-1450)));
    }
    assert_eq!(s.percent(), Some(60));
}

#[test]
fn a_step_of_exactly_the_bound_counts_as_stable() {
    let mut s = Smoothed::default();
    s.push(&reading(80, Some(0)));
    assert_eq!(s.push(&reading(40, Some(STABLE_MA))), Some(60));
    assert_eq!(s.push(&reading(0, Some(2 * STABLE_MA + 1))), Some(60));
}

#[test]
fn without_a_current_every_reading_counts() {
    let mut s = Smoothed::default();
    s.push(&reading(90, None));
    s.push(&reading(91, Some(-2000)));
    assert_eq!(s.push(&reading(150, None)), Some(94));
}
