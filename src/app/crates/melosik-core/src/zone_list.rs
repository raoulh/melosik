//! The time zones a screen offers, by region then by city.

use std::collections::HashSet;

/// In the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneArea {
    Africa,
    America,
    Asia,
    Atlantic,
    Australia,
    Europe,
    Indian,
    Pacific,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneCity {
    /// IANA name.
    pub zone: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneRegion {
    pub area: ZoneArea,
    pub cities: Vec<ZoneCity>,
}

/// Holds no region without a city.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ZoneList(pub Vec<ZoneRegion>);

/// The zone offered beside the regions.
pub const UTC_ZONE: &str = "UTC";

const AREAS: [(&str, ZoneArea); 8] = [
    ("Africa", ZoneArea::Africa),
    ("America", ZoneArea::America),
    ("Asia", ZoneArea::Asia),
    ("Atlantic", ZoneArea::Atlantic),
    ("Australia", ZoneArea::Australia),
    ("Europe", ZoneArea::Europe),
    ("Indian", ZoneArea::Indian),
    ("Pacific", ZoneArea::Pacific),
];

impl ZoneList {
    /// `names` are those of the zone files, in any order and possibly twice.
    pub fn new<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> Self {
        let mut regions = AREAS.map(|(_, area)| ZoneRegion {
            area,
            cities: Vec::new(),
        });
        for name in names {
            let name = name.as_ref();
            let Some((area, _)) = split(name) else {
                continue;
            };
            if let Some(region) = regions.iter_mut().find(|r| r.area == area) {
                region.cities.push(ZoneCity {
                    zone: name.to_owned(),
                    label: city_label(name),
                });
            }
        }
        for region in &mut regions {
            let read = |c: &ZoneCity| (c.label.to_lowercase(), c.zone.clone());
            region.cities.sort_by_cached_key(read);
            region.cities.dedup_by(|a, b| a.zone == b.zone);
        }
        Self(
            regions
                .into_iter()
                .filter(|r| !r.cities.is_empty())
                .collect(),
        )
    }

    /// The names that `table`, the text of `zone.tab`, holds too: the others are old names or
    /// doubles. Every name when that leaves none.
    pub fn current<S: AsRef<str>>(names: &[S], table: &str) -> Self {
        let current: HashSet<&str> = table
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split('\t').nth(2))
            .collect();
        let kept = Self::new(names.iter().filter(|n| current.contains(n.as_ref())));
        if kept.0.is_empty() {
            return Self::new(names);
        }
        kept
    }
}

/// The region of a zone the list may hold, and the rest of its name.
fn split(zone: &str) -> Option<(ZoneArea, &str)> {
    let (area, city) = zone.split_once('/')?;
    let (_, area) = AREAS.iter().find(|(name, _)| *name == area)?;
    (!city.is_empty()).then_some((*area, city))
}

/// `None` for a zone of no region of the list, like "Etc/UTC".
pub fn zone_area(zone: &str) -> Option<ZoneArea> {
    split(zone).map(|(area, _)| area)
}

/// What stands for a zone in a list, whether or not the list holds it: "America/New_York" gives
/// "New York", a name of one word gives itself.
pub fn city_label(zone: &str) -> String {
    let mut parts: Vec<&str> = zone.split('/').skip(1).collect();
    if parts.is_empty() {
        return zone.to_owned();
    }
    parts.reverse();
    parts.join(", ").replace('_', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(names: &[&str]) -> Vec<(ZoneArea, Vec<(String, String)>)> {
        let regions = ZoneList::new(names).0.into_iter();
        regions
            .map(|r| {
                let cities = r.cities.into_iter().map(|c| (c.zone, c.label));
                (r.area, cities.collect())
            })
            .collect()
    }

    fn labels(names: &[&str]) -> Vec<String> {
        let regions = ZoneList::new(names).0.into_iter();
        regions
            .flat_map(|r| r.cities.into_iter().map(|c| c.label))
            .collect()
    }

    #[test]
    fn the_eight_regions_come_in_their_order() {
        let names = [
            "Pacific/Fiji",
            "Indian/Maldives",
            "Europe/Paris",
            "Australia/Perth",
            "Atlantic/Azores",
            "Asia/Tokyo",
            "America/Lima",
            "Africa/Cairo",
        ];
        let areas: Vec<_> = listed(&names).into_iter().map(|(a, _)| a).collect();
        assert_eq!(
            areas,
            [
                ZoneArea::Africa,
                ZoneArea::America,
                ZoneArea::Asia,
                ZoneArea::Atlantic,
                ZoneArea::Australia,
                ZoneArea::Europe,
                ZoneArea::Indian,
                ZoneArea::Pacific,
            ]
        );
    }

    #[test]
    fn a_region_without_a_city_is_left_out() {
        let paris = ("Europe/Paris".to_owned(), "Paris".to_owned());
        assert_eq!(listed(&["Europe/Paris"]), [(ZoneArea::Europe, vec![paris])]);
        assert!(listed(&[]).is_empty(), "an empty base");
    }

    #[test]
    fn what_is_not_a_city_is_left_out() {
        for name in [
            "posix/Europe/Paris",
            "right/Europe/Paris",
            "Etc/UTC",
            "SystemV/EST5",
            "US/Pacific",
            "Canada/Atlantic",
            "Brazil/East",
            "Mexico/General",
            "Chile/Continental",
            "Arctic/Longyearbyen",
            "Antarctica/Troll",
            "Cuba",
            "GMT+0",
            "UTC",
            "Europe",
            "Europe/",
            "europe/paris",
            "",
        ] {
            assert!(listed(&[name]).is_empty(), "{name:?}");
        }
    }

    #[test]
    fn a_name_is_read_as_words_and_a_third_part_goes_first() {
        assert_eq!(
            labels(&[
                "America/New_York",
                "America/Argentina/Buenos_Aires",
                "America/Port-au-Prince",
            ]),
            ["Buenos Aires, Argentina", "New York", "Port-au-Prince"]
        );
        for (zone, label) in [
            ("America/North_Dakota/New_Salem", "New Salem, North Dakota"),
            ("Etc/GMT+1", "GMT+1"),
            ("UTC", "UTC"),
            ("CST6CDT", "CST6CDT"),
        ] {
            assert_eq!(city_label(zone), label);
        }
        assert_eq!(zone_area("Indian/Maldives"), Some(ZoneArea::Indian));
        assert_eq!(zone_area("Etc/GMT+1"), None);
    }

    #[test]
    fn the_cities_are_sorted_as_they_read() {
        assert_eq!(
            labels(&[
                "America/Indiana/Knox",
                "America/Bogota",
                "America/Kentucky/Louisville",
                "America/Jamaica",
                "America/Argentina/Ushuaia",
            ]),
            [
                "Bogota",
                "Jamaica",
                "Knox, Indiana",
                "Louisville, Kentucky",
                "Ushuaia, Argentina"
            ]
        );
        // Not in the order of the bytes, where every capital goes before any small letter.
        assert_eq!(
            labels(&["Africa/Dar_es_Salaam", "Africa/DaZ"]),
            ["Dar es Salaam", "DaZ"]
        );
    }

    #[test]
    fn a_name_given_twice_is_listed_once() {
        assert_eq!(
            labels(&["Asia/Tokyo", "Asia/Seoul", "Asia/Tokyo"]),
            ["Seoul", "Tokyo"]
        );
    }

    const TABLE: &str = "# tz zone descriptions\n\
        #XX\t+0000+00000\tAsia/Calcutta\n\
        IN\t+2232+08822\tAsia/Kolkata\n\
        FR\t+4852+00220\tEurope/Paris\n\
        NO\t+5955+01045\tEurope/Oslo\tmost areas\n\
        AQ\t-720041+0023206\tAntarctica/Troll\n";

    fn current(names: &[&str], table: &str) -> Vec<String> {
        let regions = ZoneList::current(names, table).0.into_iter();
        regions
            .flat_map(|r| r.cities.into_iter().map(|c| c.zone))
            .collect()
    }

    #[test]
    fn only_the_names_of_the_table_stay() {
        // Not Paris: the table alone does not make a zone known.
        let names = ["Asia/Calcutta", "Asia/Kolkata", "Europe/Oslo"];
        assert_eq!(current(&names, TABLE), ["Asia/Kolkata", "Europe/Oslo"]);
    }

    #[test]
    fn a_table_that_leaves_no_city_is_not_followed() {
        let names = ["Asia/Calcutta", "Antarctica/Troll"];
        for table in [
            "",
            "# only a comment\n",
            "IN +2232+08822 Asia/Calcutta\nIN\t+2232\n\t\t\n",
            "FR\t+4852+00220\tEurope/Paris\n",
            TABLE,
        ] {
            assert_eq!(current(&names, table), ["Asia/Calcutta"], "{table:?}");
        }
    }

    #[test]
    fn two_cities_with_one_label_both_stay() {
        assert_eq!(
            labels(&["America/Louisville", "America/Kentucky/Louisville"]),
            ["Louisville", "Louisville, Kentucky"]
        );
    }
}
