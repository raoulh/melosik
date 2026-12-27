//! The clock turned by hand, one field at a time.

use jiff::civil::{Date, DateTime};
use jiff::tz::AmbiguousOffset;
use jiff::{Timestamp, ToSpan, Zoned};
use melosik_core::{ClockField, ClockStep};

/// What the device command takes.
const YEARS: std::ops::RangeInclusive<i16> = 2020..=2099;

/// The time `steps` lead to from `now`, one after the other. A field turns alone, except the day
/// past the end of a month, which becomes its last one.
pub fn stepped(now: &Zoned, steps: &[ClockStep]) -> Timestamp {
    let Some(last) = steps.last() else {
        return now.timestamp();
    };
    let to = steps.iter().fold(now.datetime(), |t, s| step(t, *s));
    let ambiguous = now.time_zone().to_ambiguous_timestamp(to);
    let at = match ambiguous.offset() {
        // The hour that comes twice: the one the clock is in goes on.
        AmbiguousOffset::Fold { after, .. } if after == now.offset() => ambiguous.later(),
        // The hour that does not exist: going down from it must not lead back above it.
        AmbiguousOffset::Gap { .. } if !last.up => ambiguous.earlier(),
        _ => ambiguous.compatible(),
    };
    // Out of reach within the years above, whatever the zone.
    let at = at.unwrap_or_else(|_| now.timestamp());
    at.clamp(
        year_start(*YEARS.start()),
        year_start(YEARS.end() + 1) - 1.second(),
    )
}

/// In UTC, as the system counts: near the ends, the local year may be another.
fn year_start(year: i16) -> Timestamp {
    let start = Date::constant(year, 1, 1).to_datetime(jiff::civil::Time::midnight());
    jiff::tz::Offset::UTC
        .to_timestamp(start)
        .unwrap_or(Timestamp::UNIX_EPOCH)
}

fn step(t: DateTime, step: ClockStep) -> DateTime {
    let turn = |value: i8, first: i8, count: i8| {
        let by = if step.up { 1 } else { count - 1 };
        // Widened: a day of the month plus a month is past an i8's comfort, not past an i16.
        let turned = (i16::from(value - first) + i16::from(by)) % i16::from(count);
        turned as i8 + first
    };
    let (mut year, mut month, mut day) = (t.year(), t.month(), t.day());
    let (mut hour, mut minute) = (t.hour(), t.minute());
    match step.field {
        ClockField::Hour => hour = turn(hour, 0, 24),
        ClockField::Minute => minute = turn(minute, 0, 60),
        ClockField::Day => day = turn(day, 1, t.date().days_in_month()),
        ClockField::Month => month = turn(month, 1, 12),
        ClockField::Year => year += if step.up { 1 } else { -1 },
    }
    year = year.clamp(*YEARS.start(), *YEARS.end());
    let length = Date::new(year, month, 1).map_or(28, Date::days_in_month);
    Date::new(year, month, day.min(length))
        .and_then(|date| {
            let time = t.time().with().hour(hour).minute(minute).build()?;
            Ok(date.to_datetime(time))
        })
        .unwrap_or(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ClockField::{Day, Hour, Minute, Month, Year};
    use jiff::tz::TimeZone;

    fn steps(field: ClockField, up: bool, n: usize) -> Vec<ClockStep> {
        vec![ClockStep { field, up }; n]
    }

    /// `from` stepped `n` times, in the zone of `from`.
    fn turned(from: &str, field: ClockField, up: bool, n: usize) -> String {
        let from: Zoned = from.parse().unwrap();
        let to = stepped(&from, &steps(field, up, n)).to_zoned(from.time_zone().clone());
        to.strftime("%F %T%:z").to_string()
    }

    fn utc(from: &str, field: ClockField, up: bool) -> String {
        let to = turned(&format!("{from}[UTC]"), field, up, 1);
        to.strip_suffix("+00:00").unwrap().to_owned()
    }

    #[test]
    fn a_field_turns_alone_at_its_ends() {
        for (low, high, field) in [
            ("2026-05-31 00:59:07", "2026-05-31 23:59:07", Hour),
            ("2026-05-31 23:00:07", "2026-05-31 23:59:07", Minute),
            ("2026-05-01 23:59:07", "2026-05-31 23:59:07", Day),
            ("2026-01-31 23:59:07", "2026-12-31 23:59:07", Month),
        ] {
            assert_eq!(utc(high, field, true), low, "{field:?} up");
            assert_eq!(utc(low, field, false), high, "{field:?} down");
        }
    }

    #[test]
    fn a_step_is_one_unit() {
        let from = "2026-05-15 12:30:07";
        for (field, down, up) in [
            (Hour, "2026-05-15 11:30:07", "2026-05-15 13:30:07"),
            (Minute, "2026-05-15 12:29:07", "2026-05-15 12:31:07"),
            (Day, "2026-05-14 12:30:07", "2026-05-16 12:30:07"),
            (Month, "2026-04-15 12:30:07", "2026-06-15 12:30:07"),
            (Year, "2025-05-15 12:30:07", "2027-05-15 12:30:07"),
        ] {
            assert_eq!(utc(from, field, false), down);
            assert_eq!(utc(from, field, true), up);
        }
    }

    #[test]
    fn a_day_past_the_end_of_the_month_becomes_its_last_one() {
        assert_eq!(
            utc("2026-01-31 12:00:00", Month, true),
            "2026-02-28 12:00:00"
        );
        assert_eq!(
            utc("2028-01-31 12:00:00", Month, true),
            "2028-02-29 12:00:00"
        );
        assert_eq!(
            utc("2028-02-29 12:00:00", Year, true),
            "2029-02-28 12:00:00"
        );
        assert_eq!(utc("2028-02-29 12:00:00", Day, true), "2028-02-01 12:00:00");
    }

    #[test]
    fn the_year_stays_within_what_the_device_takes() {
        assert_eq!(
            utc("2099-05-01 12:00:00", Year, true),
            "2099-05-01 12:00:00"
        );
        assert_eq!(
            utc("2020-05-01 12:00:00", Year, false),
            "2020-05-01 12:00:00"
        );
        // A clock that lost the time.
        assert_eq!(
            utc("1970-05-01 12:00:00", Year, true),
            "2020-05-01 12:00:00"
        );
        assert_eq!(
            utc("1970-05-01 12:00:00", Hour, true),
            "2020-05-01 13:00:00"
        );
        assert_eq!(
            utc("2150-05-01 12:00:00", Hour, true),
            "2099-05-01 13:00:00"
        );
    }

    /// Midnight of the first day is still the year before in UTC, and the other way at the end.
    #[test]
    fn the_ends_hold_in_utc_too() {
        let to = |from: &str, field, up| {
            let from: Zoned = from.parse().unwrap();
            stepped(&from, &steps(field, up, 1)).as_second()
        };
        let first = to("2020-01-01 01:30[Europe/Paris]", Hour, false);
        assert_eq!(first, 1_577_836_800);
        let last = to("2099-12-31 18:00[America/New_York]", Hour, true);
        assert_eq!(last, 4_102_444_799);
    }

    #[test]
    fn steps_add_up_in_their_order() {
        assert_eq!(
            turned("2026-05-15 22:30[UTC]", Hour, true, 5),
            "2026-05-15 03:30:00+00:00"
        );
        let from: Zoned = "2026-01-31 12:00[UTC]".parse().unwrap();
        let mut both = steps(Month, true, 1);
        both.extend(steps(Day, false, 1));
        assert_eq!(stepped(&from, &both).to_string(), "2026-02-27T12:00:00Z");
        assert_eq!(stepped(&from, &[]), from.timestamp());
    }

    #[test]
    fn the_hour_skipped_in_spring_is_crossed_both_ways() {
        let up = turned("2026-03-29 01:30[Europe/Paris]", Hour, true, 1);
        assert_eq!(up, "2026-03-29 03:30:00+02:00");
        let down = turned("2026-03-29 03:30[Europe/Paris]", Hour, false, 1);
        assert_eq!(down, "2026-03-29 01:30:00+01:00");
        let day = turned("2026-03-28 02:30[Europe/Paris]", Day, true, 1);
        assert_eq!(day, "2026-03-29 03:30:00+02:00");
    }

    #[test]
    fn the_hour_repeated_in_autumn_is_the_one_the_clock_is_in() {
        let first = turned("2026-10-25T02:30+02:00[Europe/Paris]", Minute, true, 1);
        assert_eq!(first, "2026-10-25 02:31:00+02:00");
        let second = turned("2026-10-25T02:30+01:00[Europe/Paris]", Minute, true, 1);
        assert_eq!(second, "2026-10-25 02:31:00+01:00");
        let into = turned("2026-10-25 01:30[Europe/Paris]", Hour, true, 1);
        assert_eq!(into, "2026-10-25 02:30:00+02:00");
        let back = turned("2026-10-25 03:30[Europe/Paris]", Hour, false, 1);
        assert_eq!(back, "2026-10-25 02:30:00+01:00");
        assert_eq!(
            TimeZone::get("Europe/Paris").unwrap().iana_name(),
            Some("Europe/Paris")
        );
    }
}
