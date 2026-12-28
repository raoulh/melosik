//! The last searches of the player, shown on the search page and kept across restarts.

use std::fmt;
use std::ops::Deref;

pub const MAX_SEARCHES: usize = 5;

/// Bytes of one search, kept or sent: what the keyboard accepts at most.
pub const MAX_SEARCH_WORDS: usize = 256;

/// What a person typed. `Debug` hides it: it must not reach the logs.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Words(String);

impl Words {
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl From<String> for Words {
    fn from(words: String) -> Self {
        Self(words)
    }
}

impl From<&str> for Words {
    fn from(words: &str) -> Self {
        Self(words.to_owned())
    }
}

impl Deref for Words {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Words({} bytes)", self.0.len())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentSearch {
    pub words: Words,
    /// Local day of the search, see [`day_number`].
    pub day: i64,
}

/// Puts a search at the head of the list, latest first. The same words are listed once,
/// whatever their case: LMS finds the same things.
pub fn remember(list: &mut Vec<RecentSearch>, words: &str, day: i64) {
    let words = words.trim();
    if words.is_empty() || words.len() > MAX_SEARCH_WORDS {
        return;
    }
    let folded = words.to_lowercase();
    list.retain(|kept| kept.words.to_lowercase() != folded);
    list.insert(
        0,
        RecentSearch {
            words: words.into(),
            day,
        },
    );
    list.truncate(MAX_SEARCHES);
}

/// How the day of a search is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchDay {
    Today,
    Yesterday,
    /// 0 is Monday.
    Weekday(u8),
    /// `month` 1 is January.
    Date {
        day: u8,
        month: u8,
    },
}

/// A search dated after today was made before the clock went back: only its date is sure.
pub fn search_day(day: i64, today: i64) -> SearchDay {
    match today.saturating_sub(day) {
        0 => SearchDay::Today,
        1 => SearchDay::Yesterday,
        2..=6 => SearchDay::Weekday(weekday(day)),
        _ => {
            let (_, month, day) = civil(day);
            SearchDay::Date { day, month }
        }
    }
}

/// 1970-01-01 was a Thursday.
fn weekday(day: i64) -> u8 {
    u8::try_from(day.rem_euclid(7) + 3).map_or(0, |d| d % 7)
}

const DAYS_PER_ERA: i64 = 146_097;

/// Days since 1970-01-01 of a date of the Gregorian calendar.
pub fn day_number(year: i16, month: u8, day: u8) -> i64 {
    // The year starts in March, so that the leap day is its last.
    let year = i64::from(year) - i64::from(month <= 2);
    let month = (i64::from(month) + 9) % 12;
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * month + 2) / 5 + i64::from(day) - 1;
    era * DAYS_PER_ERA + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// Year, month and day of [`day_number`].
fn civil(number: i64) -> (i64, u8, u8) {
    let days = number.saturating_add(719_468);
    let (era, day) = (days.div_euclid(DAYS_PER_ERA), days.rem_euclid(DAYS_PER_ERA));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = (shifted + 2) % 12 + 1;
    (
        year + era * 400 + i64::from(month <= 2),
        u8::try_from(month).unwrap_or(1),
        u8::try_from(day).unwrap_or(1),
    )
}

/// What a search of the library looks through, in the order of its results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchCategory {
    Artists,
    Albums,
    Tracks,
    Playlists,
}

impl SearchCategory {
    pub const ALL: [Self; 4] = [Self::Artists, Self::Albums, Self::Tracks, Self::Playlists];
}

/// What one category of the library holds for a search.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub count: u32,
    /// The name of the first entry.
    pub first: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[RecentSearch]) -> Vec<&str> {
        list.iter().map(|s| &*s.words).collect()
    }

    #[test]
    fn the_latest_search_comes_first_and_the_sixth_drops_the_oldest() {
        let mut list = Vec::new();
        for (day, text) in (0..).zip(["a", "b", "c", "d", "e", "f"]) {
            remember(&mut list, text, day);
        }
        assert_eq!(words(&list), ["f", "e", "d", "c", "b"]);
        assert_eq!(list[0].day, 5);
    }

    #[test]
    fn the_same_words_are_kept_once_as_last_typed() {
        let mut list = Vec::new();
        remember(&mut list, "Édith Piaf", 1);
        remember(&mut list, "jazz", 2);
        remember(&mut list, "  édith piaf ", 3);
        assert_eq!(words(&list), ["édith piaf", "jazz"]);
        assert_eq!(list[0].day, 3);
    }

    #[test]
    fn nothing_and_too_much_are_not_kept() {
        let mut list = Vec::new();
        remember(&mut list, "  ", 1);
        remember(&mut list, &"é".repeat(MAX_SEARCH_WORDS / 2 + 1), 1);
        assert!(list.is_empty());
        remember(&mut list, &"é".repeat(MAX_SEARCH_WORDS / 2), 1);
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn a_clock_that_went_back_keeps_the_order_of_the_searches() {
        let mut list = Vec::new();
        remember(&mut list, "first", 100);
        remember(&mut list, "second", 40);
        assert_eq!(words(&list), ["second", "first"]);
    }

    #[test]
    fn what_was_typed_does_not_show_in_debug() {
        let mut list = Vec::new();
        remember(&mut list, "secret", 1);
        assert!(!format!("{list:?}").contains("secret"));
        assert_eq!(list.remove(0).words.into_inner(), "secret");
        assert_eq!(&*Words::from("a".to_owned()), "a");
    }

    #[test]
    fn a_day_is_told_from_today_back() {
        // 2026-12-28 is a Monday.
        let today = day_number(2026, 12, 28);
        let told = |back: i64| search_day(today - back, today);
        assert_eq!(told(0), SearchDay::Today);
        assert_eq!(told(1), SearchDay::Yesterday);
        assert_eq!(told(2), SearchDay::Weekday(5));
        assert_eq!(told(6), SearchDay::Weekday(1));
        assert_eq!(told(7), SearchDay::Date { day: 21, month: 12 });
        assert_eq!(told(46), SearchDay::Date { day: 12, month: 11 });
        // Midnight passes.
        assert_eq!(search_day(today, today + 1), SearchDay::Yesterday);
    }

    #[test]
    fn a_search_after_today_shows_its_date() {
        let today = day_number(2026, 1, 1);
        let later = day_number(2026, 3, 1);
        assert_eq!(
            search_day(later, today),
            SearchDay::Date { day: 1, month: 3 }
        );
        for wild in [i64::MIN, i64::MAX] {
            assert!(matches!(search_day(wild, today), SearchDay::Date { .. }));
        }
    }

    #[test]
    fn dates_and_day_numbers_agree() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_number(2000, 3, 1), 11_017);
        for number in -800_000..800_000 {
            let (year, month, day) = civil(number);
            let year = i16::try_from(year).unwrap();
            assert_eq!(day_number(year, month, day), number);
        }
    }
}
