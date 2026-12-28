//! How a time and a date are written, one choice for the whole app.

use std::fmt;

use melosik_core::{DateFormat, TimeFormat};

use crate::WrittenTime;
use crate::text::Lang;
use crate::view::WallClock;

/// Every time the app shows is made here: "06:45", or "6:45" and its "AM".
pub fn clock_time(format: TimeFormat, hour: u8, minute: u8) -> WrittenTime {
    let (hour, suffix) = match format {
        TimeFormat::H24 => (format!("{hour:02}"), ""),
        TimeFormat::H12 => {
            let suffix = if hour < 12 { "AM" } else { "PM" };
            let hour = match hour % 12 {
                0 => 12,
                h => h,
            };
            (hour.to_string(), suffix)
        }
    };
    WrittenTime {
        hour: hour.into(),
        minute: minute.into(),
        suffix: suffix.into(),
    }
}

/// The parts joined, for a time inside a text. Nothing for the default value, which is no time.
impl fmt::Display for WrittenTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.hour.is_empty() {
            return Ok(());
        }
        write!(f, "{}:{:02}", self.hour, self.minute)?;
        if self.suffix.is_empty() {
            return Ok(());
        }
        // A line never ends between the digits and their suffix.
        write!(f, "\u{a0}{}", self.suffix)
    }
}

/// The long date of the language, for who has chosen none.
pub fn date_format(chosen: Option<DateFormat>, lang: Lang) -> DateFormat {
    chosen.unwrap_or(match lang {
        Lang::En => DateFormat::LongMonthFirst,
        Lang::Fr => DateFormat::LongDayFirst,
    })
}

pub fn date(format: DateFormat, lang: Lang, at: &WallClock) -> String {
    let weekday = lang.weekday(at.weekday);
    let (day, month, year) = (at.day, at.month, at.year);
    let name = match lang {
        Lang::En => lang.month(month).to_owned(),
        Lang::Fr => lang.month(month).to_lowercase(),
    };
    match format {
        DateFormat::LongMonthFirst => format!("{weekday}, {name} {day}"),
        DateFormat::LongDayFirst => format!("{weekday} {day} {name}"),
        DateFormat::DayMonthYear => format!("{day:02}/{month:02}/{year:04}"),
        DateFormat::Iso => format!("{year:04}-{month:02}-{day:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_and_noon_are_twelve_and_no_hour_has_a_leading_zero() {
        for (hour, minute, h24, h12) in [
            (0, 0, "00:00", "12:00\u{a0}AM"),
            (0, 59, "00:59", "12:59\u{a0}AM"),
            (6, 42, "06:42", "6:42\u{a0}AM"),
            (11, 59, "11:59", "11:59\u{a0}AM"),
            (12, 0, "12:00", "12:00\u{a0}PM"),
            (12, 59, "12:59", "12:59\u{a0}PM"),
            (13, 0, "13:00", "1:00\u{a0}PM"),
            (23, 59, "23:59", "11:59\u{a0}PM"),
        ] {
            assert_eq!(clock_time(TimeFormat::H24, hour, minute).to_string(), h24);
            assert_eq!(clock_time(TimeFormat::H12, hour, minute).to_string(), h12);
        }
    }

    #[test]
    fn no_two_times_of_a_day_are_written_alike() {
        for format in [TimeFormat::H24, TimeFormat::H12] {
            let all: std::collections::HashSet<String> = (0..24)
                .flat_map(|h| (0..60).map(move |m| clock_time(format, h, m).to_string()))
                .collect();
            assert_eq!(all.len(), 24 * 60, "{format:?}");
        }
    }

    #[test]
    fn no_time_is_written_as_nothing() {
        assert_eq!(WrittenTime::default().to_string(), "");
    }

    fn day(weekday: u8, day: u8, month: u8) -> WallClock {
        WallClock {
            weekday,
            day,
            month,
            year: 2026,
            ..WallClock::default()
        }
    }

    #[test]
    fn the_four_dates_in_both_languages() {
        let days = [day(3, 1, 1), day(3, 31, 12), day(0, 30, 11), day(6, 9, 8)];
        let expected = [
            (
                DateFormat::LongMonthFirst,
                [
                    ("Thursday, January 1", "Jeudi, janvier 1"),
                    ("Thursday, December 31", "Jeudi, décembre 31"),
                    ("Monday, November 30", "Lundi, novembre 30"),
                    ("Sunday, August 9", "Dimanche, août 9"),
                ],
            ),
            (
                DateFormat::LongDayFirst,
                [
                    ("Thursday 1 January", "Jeudi 1 janvier"),
                    ("Thursday 31 December", "Jeudi 31 décembre"),
                    ("Monday 30 November", "Lundi 30 novembre"),
                    ("Sunday 9 August", "Dimanche 9 août"),
                ],
            ),
            (
                DateFormat::DayMonthYear,
                [
                    ("01/01/2026", "01/01/2026"),
                    ("31/12/2026", "31/12/2026"),
                    ("30/11/2026", "30/11/2026"),
                    ("09/08/2026", "09/08/2026"),
                ],
            ),
            (
                DateFormat::Iso,
                [
                    ("2026-01-01", "2026-01-01"),
                    ("2026-12-31", "2026-12-31"),
                    ("2026-11-30", "2026-11-30"),
                    ("2026-08-09", "2026-08-09"),
                ],
            ),
        ];
        for (format, written) in expected {
            for (at, (en, fr)) in days.iter().zip(written) {
                assert_eq!(date(format, Lang::En, at), en);
                assert_eq!(date(format, Lang::Fr, at), fr);
            }
        }
    }

    #[test]
    fn without_a_choice_the_language_orders_the_date() {
        let at = day(0, 30, 11);
        for (lang, written) in [
            (Lang::En, "Monday, November 30"),
            (Lang::Fr, "Lundi 30 novembre"),
        ] {
            assert_eq!(date(date_format(None, lang), lang, &at), written);
            let iso = date_format(Some(DateFormat::Iso), lang);
            assert_eq!(date(iso, lang, &at), "2026-11-30");
        }
    }
}
