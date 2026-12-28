//! How the times and the dates are written, in the saved settings.

use melosik_core::{DateFormat, TimeFormat};
use toml::{Table, Value};

pub(super) const TIME_FORMAT: &str = "time_format";
pub(super) const DATE_FORMAT: &str = "date_format";

fn time_code(format: TimeFormat) -> &'static str {
    match format {
        TimeFormat::H24 => "24h",
        TimeFormat::H12 => "12h",
    }
}

fn date_code(format: DateFormat) -> &'static str {
    match format {
        DateFormat::LongMonthFirst => "long-month-first",
        DateFormat::LongDayFirst => "long-day-first",
        DateFormat::DayMonthYear => "day-month-year",
        DateFormat::Iso => "iso",
    }
}

pub(super) fn time_format(table: &Table) -> Option<TimeFormat> {
    let written = table.get(TIME_FORMAT)?.as_str()?;
    [TimeFormat::H24, TimeFormat::H12]
        .into_iter()
        .find(|f| time_code(*f) == written)
}

pub(super) fn date_format(table: &Table) -> Option<DateFormat> {
    let written = table.get(DATE_FORMAT)?.as_str()?;
    DateFormat::ALL
        .into_iter()
        .find(|f| date_code(*f) == written)
}

pub(super) fn set_time_format(format: TimeFormat) -> (&'static str, Value) {
    (TIME_FORMAT, Value::from(time_code(format)))
}

pub(super) fn set_date_format(format: DateFormat) -> (&'static str, Value) {
    (DATE_FORMAT, Value::from(date_code(format)))
}
