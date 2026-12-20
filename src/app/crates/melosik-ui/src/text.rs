//! On-screen strings, English by default with the complete French translation (D-29).

use std::time::Duration;

use melosik_core::AlarmDay;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Fr,
}

/// A label of the Clock, Now Playing and Menu screens (SPEC §9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    NextAlarm,
    Playing,
    NoAlarm,
    NothingPlaying,
    ServerUnreachable,
    NoNetwork,
    WifiLost,
    Loading,
    ChooseMusic,
    Browse,
    Retry,
    Menu,
    Clock,
    NowPlaying,
    Queue,
    Alarms,
    Settings,
    Library,
    LibraryHint,
    Radios,
    RadiosHint,
    Favorites,
    Services,
    ServicesHint,
    Search,
    SearchHint,
    NoFavorites,
    AddFavorites,
}

impl Lang {
    pub fn label(self, label: Label) -> &'static str {
        use Label::*;
        match (self, label) {
            (Lang::En, NextAlarm) => "Next alarm",
            (Lang::Fr, NextAlarm) => "Prochain réveil",
            (Lang::En, Playing) => "Playing",
            (Lang::Fr, Playing) => "En lecture",
            (Lang::En, NoAlarm) => "No alarm",
            (Lang::Fr, NoAlarm) => "Aucun réveil",
            (Lang::En, NothingPlaying) => "Nothing playing",
            (Lang::Fr, NothingPlaying) => "Rien en lecture",
            (Lang::En, ServerUnreachable) => "Server unreachable",
            (Lang::Fr, ServerUnreachable) => "Serveur injoignable",
            (Lang::En, NoNetwork) => "No network",
            (Lang::Fr, NoNetwork) => "Pas de réseau",
            (Lang::En, WifiLost) => "Wi-Fi lost · the time stays displayed",
            (Lang::Fr, WifiLost) => "Wi-Fi perdu · l’heure reste affichée",
            (Lang::En, Loading) => "Loading…",
            (Lang::Fr, Loading) => "Chargement…",
            (Lang::En, ChooseMusic) => "Choose music or a radio",
            (Lang::Fr, ChooseMusic) => "Choisissez une musique ou une radio",
            (Lang::En, Browse) => "Browse",
            (Lang::Fr, Browse) => "Parcourir",
            (Lang::En, Retry) => "Retry",
            (Lang::Fr, Retry) => "Réessayer",
            (Lang::En, Menu) => "Menu",
            (Lang::Fr, Menu) => "Menu",
            (Lang::En, Clock) => "Clock",
            (Lang::Fr, Clock) => "Horloge",
            (Lang::En, NowPlaying) => "Now playing",
            (Lang::Fr, NowPlaying) => "Lecture en cours",
            (Lang::En, Queue) => "Queue",
            (Lang::Fr, Queue) => "File d'attente",
            (Lang::En, Alarms) => "Alarms",
            (Lang::Fr, Alarms) => "Réveils",
            (Lang::En, Settings) => "Settings",
            (Lang::Fr, Settings) => "Réglages",
            (Lang::En, Library) => "Library",
            (Lang::Fr, Library) => "Bibliothèque",
            (Lang::En, LibraryHint) => "Albums, artists, genres",
            (Lang::Fr, LibraryHint) => "Albums, artistes, genres",
            (Lang::En, Radios) => "Radios",
            (Lang::Fr, Radios) => "Radios",
            (Lang::En, RadiosHint) => "Internet radios",
            (Lang::Fr, RadiosHint) => "Radios Internet",
            (Lang::En, Favorites) => "Favorites",
            (Lang::Fr, Favorites) => "Favoris",
            (Lang::En, Services) => "Services",
            (Lang::Fr, Services) => "Services",
            (Lang::En, ServicesHint) => "Qobuz, Deezer…",
            (Lang::Fr, ServicesHint) => "Qobuz, Deezer…",
            (Lang::En, Search) => "Search",
            (Lang::Fr, Search) => "Rechercher",
            (Lang::En, SearchHint) => "Tracks, albums, artists",
            (Lang::Fr, SearchHint) => "Titres, albums, artistes",
            (Lang::En, NoFavorites) => "No favorites",
            (Lang::Fr, NoFavorites) => "Aucun favori",
            (Lang::En, AddFavorites) => "Add some from the server",
            (Lang::Fr, AddFavorites) => "Ajoutez-en depuis le serveur",
        }
    }

    /// "{n} tracks", singular for one.
    pub fn tracks(self, n: u32) -> String {
        match (self, n) {
            (Lang::En, 1) => "1 track".to_owned(),
            (Lang::Fr, 1) => "1 titre".to_owned(),
            (Lang::En, _) => format!("{n} tracks"),
            (Lang::Fr, _) => format!("{n} titres"),
        }
    }

    /// "{n} items", the Favorites subtitle; singular for one.
    pub fn items(self, n: u32) -> String {
        match (self, n) {
            (Lang::En, 1) => "1 item".to_owned(),
            (Lang::Fr, 1) => "1 élément".to_owned(),
            (Lang::En, _) => format!("{n} items"),
            (Lang::Fr, _) => format!("{n} éléments"),
        }
    }

    /// "Tomorrow {time}": the day of an alarm and its time, without the source.
    pub fn alarm_when(self, day: AlarmDay, time: &str) -> String {
        format!("{} {time}", self.day(day))
    }

    /// "{host} · retrying in {n} s"
    pub fn unreachable_host(self, host: &str, secs: u64) -> String {
        match self {
            Lang::En => format!("{host} · retrying in {secs} s"),
            Lang::Fr => format!("{host} · nouvelle tentative dans {secs} s"),
        }
    }

    /// "Retrying in {n} s"
    pub fn retrying_in(self, secs: u64) -> String {
        match self {
            Lang::En => format!("Retrying in {secs} s"),
            Lang::Fr => format!("Nouvelle tentative dans {secs} s"),
        }
    }

    /// French puts a space before the percent sign: a no-break one, so that `%` never wraps
    /// alone. The font has no narrow no-break space (U+202F).
    pub fn percent(self, value: u8) -> String {
        match self {
            Lang::En => format!("{value}%"),
            Lang::Fr => format!("{value}\u{a0}%"),
        }
    }

    /// `weekday` 0 is Monday, `month` 1 is January.
    pub fn date(self, weekday: u8, day: u8, month: u8) -> String {
        let wd = self.weekday(weekday);
        let mo = self.month(month);
        match self {
            Lang::En => format!("{wd}, {mo} {day}"),
            Lang::Fr => format!("{wd} {day} {}", mo.to_lowercase()),
        }
    }

    fn weekday(self, weekday: u8) -> &'static str {
        const EN: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        const FR: [&str; 7] = [
            "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
        ];
        let i = usize::from(weekday % 7);
        match self {
            Lang::En => EN[i],
            Lang::Fr => FR[i],
        }
    }

    fn month(self, month: u8) -> &'static str {
        const EN: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const FR: [&str; 12] = [
            "Janvier",
            "Février",
            "Mars",
            "Avril",
            "Mai",
            "Juin",
            "Juillet",
            "Août",
            "Septembre",
            "Octobre",
            "Novembre",
            "Décembre",
        ];
        let i = usize::from(month.clamp(1, 12) - 1);
        match self {
            Lang::En => EN[i],
            Lang::Fr => FR[i],
        }
    }

    /// "Tomorrow · {source}", or the day alone for the local sound.
    pub fn alarm_label(self, day: AlarmDay, source: &str) -> String {
        let day = self.day(day);
        if source.is_empty() {
            day.to_owned()
        } else {
            format!("{day} · {source}")
        }
    }

    fn day(self, day: AlarmDay) -> &'static str {
        match (self, day) {
            (Lang::En, AlarmDay::Today) => "Today",
            (Lang::Fr, AlarmDay::Today) => "Aujourd’hui",
            (Lang::En, AlarmDay::Tomorrow) => "Tomorrow",
            (Lang::Fr, AlarmDay::Tomorrow) => "Demain",
            (_, AlarmDay::Weekday(d)) => self.weekday(d),
        }
    }
}

/// 24 h, zero-padded: the clock face of the SPEC.
pub fn clock_time(hour: u8, minute: u8) -> String {
    format!("{hour:02}:{minute:02}")
}

/// m:ss, or h:mm:ss from one hour on.
pub fn duration(d: Duration) -> String {
    let s = d.as_secs();
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABELS: [Label; 28] = [
        Label::NextAlarm,
        Label::Playing,
        Label::NoAlarm,
        Label::NothingPlaying,
        Label::ServerUnreachable,
        Label::NoNetwork,
        Label::WifiLost,
        Label::Loading,
        Label::ChooseMusic,
        Label::Browse,
        Label::Retry,
        Label::Menu,
        Label::Clock,
        Label::NowPlaying,
        Label::Queue,
        Label::Alarms,
        Label::Settings,
        Label::Library,
        Label::LibraryHint,
        Label::Radios,
        Label::RadiosHint,
        Label::Favorites,
        Label::Services,
        Label::ServicesHint,
        Label::Search,
        Label::SearchHint,
        Label::NoFavorites,
        Label::AddFavorites,
    ];

    #[test]
    fn every_label_is_translated() {
        for label in LABELS {
            let en = Lang::En.label(label);
            let fr = Lang::Fr.label(label);
            assert!(!en.is_empty() && !fr.is_empty());
            // The SPEC keeps these words in French.
            if ![
                Label::Menu,
                Label::Radios,
                Label::Services,
                Label::ServicesHint,
            ]
            .contains(&label)
            {
                assert_ne!(en, fr, "{label:?}");
            }
        }
        assert_eq!(Lang::default(), Lang::En);
        assert_eq!(
            Lang::Fr.label(Label::WifiLost),
            "Wi-Fi perdu · l’heure reste affichée"
        );
        assert_eq!(Lang::En.label(Label::Loading), "Loading…");
    }

    #[test]
    fn formatted_strings() {
        assert_eq!(
            Lang::En.unreachable_host("lms.local", 5),
            "lms.local · retrying in 5 s"
        );
        assert_eq!(
            Lang::Fr.unreachable_host("lms.local", 5),
            "lms.local · nouvelle tentative dans 5 s"
        );
        assert_eq!(Lang::En.retrying_in(12), "Retrying in 12 s");
        assert_eq!(Lang::Fr.retrying_in(12), "Nouvelle tentative dans 12 s");
        assert_eq!(Lang::En.percent(35), "35%");
        assert_eq!(Lang::Fr.percent(35), "35\u{a0}%");
    }

    #[test]
    fn dates() {
        assert_eq!(Lang::En.date(0, 30, 11), "Monday, November 30");
        assert_eq!(Lang::Fr.date(0, 30, 11), "Lundi 30 novembre");
        assert_eq!(Lang::En.date(6, 1, 1), "Sunday, January 1");
        assert_eq!(Lang::Fr.date(5, 15, 8), "Samedi 15 août");
        assert_eq!(Lang::En.date(7, 2, 12), "Monday, December 2");
        assert_eq!(Lang::Fr.date(2, 3, 2), "Mercredi 3 février");
        assert_eq!(Lang::En.date(3, 4, 0), "Thursday, January 4");
        assert_eq!(Lang::En.date(4, 5, 13), "Friday, December 5");
    }

    #[test]
    fn alarm_labels() {
        assert_eq!(
            Lang::En.alarm_label(AlarmDay::Tomorrow, "Radio Nova"),
            "Tomorrow · Radio Nova"
        );
        assert_eq!(
            Lang::Fr.alarm_label(AlarmDay::Tomorrow, "Radio Nova"),
            "Demain · Radio Nova"
        );
        assert_eq!(Lang::En.alarm_label(AlarmDay::Today, ""), "Today");
        assert_eq!(Lang::Fr.alarm_label(AlarmDay::Today, ""), "Aujourd’hui");
        assert_eq!(
            Lang::En.alarm_label(AlarmDay::Weekday(1), "FIP"),
            "Tuesday · FIP"
        );
        assert_eq!(
            Lang::Fr.alarm_label(AlarmDay::Weekday(4), "FIP"),
            "Vendredi · FIP"
        );
    }

    #[test]
    fn menu_subtitles() {
        assert_eq!(Lang::En.tracks(12), "12 tracks");
        assert_eq!(Lang::Fr.tracks(12), "12 titres");
        assert_eq!(Lang::En.tracks(1), "1 track");
        assert_eq!(Lang::Fr.tracks(1), "1 titre");
        assert_eq!(Lang::En.items(12), "12 items");
        assert_eq!(Lang::Fr.items(12), "12 éléments");
        assert_eq!(Lang::En.items(1), "1 item");
        assert_eq!(Lang::Fr.items(1), "1 élément");
        assert_eq!(
            Lang::En.alarm_when(AlarmDay::Tomorrow, "07:00"),
            "Tomorrow 07:00"
        );
        assert_eq!(
            Lang::Fr.alarm_when(AlarmDay::Today, "06:45"),
            "Aujourd’hui 06:45"
        );
        assert_eq!(
            Lang::Fr.alarm_when(AlarmDay::Weekday(2), "08:15"),
            "Mercredi 08:15"
        );
    }

    /// Glyphs are pre-rendered: a character missing from the glyph set is not drawn.
    #[test]
    fn every_string_has_its_glyphs() {
        let ui = crate::offscreen_window().unwrap();
        let set = ui.get_glyph_set();
        for lang in [Lang::En, Lang::Fr] {
            let mut all: Vec<String> = LABELS.iter().map(|l| lang.label(*l).into()).collect();
            all.push(lang.percent(35));
            all.push(lang.unreachable_host("lms", 5));
            all.push(lang.retrying_in(5));
            all.push(lang.tracks(1));
            all.push(lang.tracks(2));
            all.push(lang.items(1));
            all.push(lang.items(2));
            all.push(lang.alarm_when(AlarmDay::Today, "x"));
            for i in 0..12 {
                all.push(lang.date(i, 1, i + 1));
                all.push(lang.alarm_label(AlarmDay::Weekday(i), "x"));
            }
            all.push(lang.alarm_label(AlarmDay::Today, "x"));
            all.push(lang.alarm_label(AlarmDay::Tomorrow, "x"));
            for c in all.concat().chars() {
                assert!(c.is_ascii() || set.contains(c), "{c:?} ({:?})", lang);
            }
        }
    }

    #[test]
    fn scripts_are_in_the_glyph_set() {
        let ui = crate::offscreen_window().unwrap();
        let set = ui.get_glyph_set();
        let samples = [
            "Łódź Őrség Ğ ș ț Ž ű Ŋ Ǎ",
            "Μουσική Ελληνικά ΩΣ ά ώ ΐ",
            "Мультфильмы Ёлка Їжак Ђ Џ Ґ Ә Ө",
        ];
        for c in samples
            .concat()
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_ascii())
        {
            assert!(set.contains(c), "{c:?}");
        }
        // Per block: a character dropped from the set shows here, not only on a screenshot.
        for (range, count) in [
            (0x100..=0x17f, 124),
            (0x180..=0x24f, 78),
            (0x370..=0x3ff, 74),
            (0x400..=0x4ff, 178),
        ] {
            let distinct: std::collections::BTreeSet<char> = set.chars().collect();
            let n = distinct
                .iter()
                .filter(|c| range.contains(&(**c as u32)))
                .count();
            assert_eq!(n, count, "{range:?}");
        }
        // Still outside the set: CJK, Arabic, Hebrew, polytonic Greek.
        for c in ['日', 'ع', 'א', 'ἀ'] {
            assert!(!set.contains(c), "{c:?}");
        }
    }

    #[test]
    fn times() {
        assert_eq!(clock_time(6, 42), "06:42");
        assert_eq!(clock_time(23, 5), "23:05");
        assert_eq!(duration(Duration::from_secs(80)), "1:20");
        assert_eq!(duration(Duration::from_secs(245)), "4:05");
        assert_eq!(duration(Duration::from_millis(59_999)), "0:59");
        assert_eq!(duration(Duration::from_secs(3600 + 62)), "1:01:02");
    }
}
