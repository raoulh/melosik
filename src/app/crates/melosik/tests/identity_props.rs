//! The identity rules checked against a small model, over every combination of inputs and over
//! seeded sequences of launches, rather than on a few hand-picked cases.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use melosik::identity::{self, FALLBACK_NAME, FILE, Sources, Stored};
use melosik_config::store;
use melosik_core::Mac;
use tokio::sync::watch;

const DRAWN: Mac = Mac([0x02, 9, 9, 9, 9, 9]);
const CONFIG_MAC: &str = "02:cc:cc:cc:cc:cc";
const STORED_MAC: &str = "02:5a:5a:5a:5a:5a";

/// A name source: absent, blank or set.
#[derive(Clone, Copy, Debug)]
enum Slot {
    Absent,
    Blank,
    Set,
}

const SLOTS: [Slot; 3] = [Slot::Absent, Slot::Blank, Slot::Set];

fn slot(slot: Slot, value: &str) -> Option<String> {
    match slot {
        Slot::Absent => None,
        Slot::Blank => Some(" \t ".into()),
        Slot::Set => Some(value.into()),
    }
}

/// Seeded generator, so that a failure replays.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
}

#[test]
fn the_name_follows_its_precedence_for_every_combination_of_sources() {
    for (n, combo) in (0..81_u32).enumerate() {
        let pick = |i: u32| SLOTS[(combo / 3_u32.pow(i) % 3) as usize];
        let (cli, from_lms, config, host) = (pick(0), pick(1), pick(2), pick(3));
        let mut stored = Stored {
            mac: Some(STORED_MAC.into()),
            name: slot(from_lms, "lms"),
        };
        let sources = Sources {
            config_mac: None,
            cli_name: slot(cli, "cli"),
            config_name: slot(config, "config"),
            hostname: slot(host, "host"),
        };
        let expected = [
            (cli, "cli"),
            (from_lms, "lms"),
            (config, "config"),
            (host, "host"),
        ]
        .into_iter()
        .find_map(|(s, name)| matches!(s, Slot::Set).then_some(name))
        .unwrap_or(FALLBACK_NAME);
        let (who, dirty) = identity::resolve(&mut stored, &sources, || panic!("a MAC is stored"));
        assert_eq!(
            who.name, expected,
            "#{n}: {cli:?} {from_lms:?} {config:?} {host:?}"
        );
        assert!(!dirty, "#{n}: a name alone never makes the file dirty");
    }
}

#[test]
fn the_mac_follows_its_precedence_for_every_combination() {
    let kinds = [None, Some("02:aa:bb:cc:dd:ee"), Some("not a mac")];
    for config_mac in kinds {
        for stored_mac in kinds {
            let config_mac = config_mac.map(|m| m.replace("02:aa:bb:cc:dd:ee", CONFIG_MAC));
            let stored_mac = stored_mac.map(|m| m.replace("02:aa:bb:cc:dd:ee", STORED_MAC));
            let mut stored = Stored {
                mac: stored_mac.clone(),
                name: None,
            };
            let sources = Sources {
                config_mac: config_mac.clone(),
                ..Sources::default()
            };
            let mut draws = 0;
            let (who, dirty) = identity::resolve(&mut stored, &sources, || {
                draws += 1;
                DRAWN
            });
            let case = format!("config {config_mac:?}, stored {stored_mac:?}");
            if config_mac.as_deref() == Some(CONFIG_MAC) {
                assert_eq!(who.mac.to_string(), CONFIG_MAC, "{case}");
                assert_eq!((draws, dirty), (0, false), "{case}");
                assert_eq!(
                    stored.mac, stored_mac,
                    "{case}: the config MAC is not stored"
                );
            } else if stored_mac.as_deref() == Some(STORED_MAC) {
                assert_eq!(who.mac.to_string(), STORED_MAC, "{case}");
                assert_eq!((draws, dirty), (0, false), "{case}");
            } else {
                assert_eq!(who.mac, DRAWN, "{case}");
                assert_eq!((draws, dirty), (1, true), "{case}");
                assert_eq!(stored.mac, Some(DRAWN.to_string()), "{case}");
            }
        }
    }
}

#[test]
fn a_drawn_mac_is_always_unicast_and_locally_administered() {
    for _ in 0..512 {
        let first = identity::random_mac().0[0];
        assert_eq!(first & 0x03, 0x02, "{first:#04x}");
    }
}

fn on_disk(data: &Path) -> Stored {
    let loaded = store::load::<Stored>(&data.join(FILE));
    assert_eq!(loaded.problem, None);
    loaded.value
}

/// One session of the player: the LMS side sends names, the last one is what `keep_name` sees
/// (a watch coalesces), then the session ends.
async fn session(data: &Path, stored: Stored, current: &str, names: &[String]) {
    let (tx, rx) = watch::channel(current.to_owned());
    let (_screen, asked) = watch::channel(current.to_owned());
    let task = tokio::spawn(identity::keep_name(
        data.to_path_buf(),
        stored,
        current.to_owned(),
        rx,
        asked,
        watch::channel(false).0,
    ));
    for name in names {
        tx.send(name.clone()).unwrap();
    }
    drop(tx);
    task.await.unwrap();
}

#[tokio::test]
async fn the_identity_follows_the_model_over_seeded_restarts() {
    const NAMES: [&str; 6] = [
        "Kitchen",
        "Bedroom",
        "",
        "   ",
        "Salle à manger",
        "a \"q\"\nb",
    ];
    for seed in 1..=8_u64 {
        let mut rng = Lcg(seed);
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let mut first_mac: Option<Mac> = None;
        let mut model_name: Option<String> = None;
        for launch in 0..14 {
            let sources = Sources {
                config_mac: None,
                cli_name: (rng.next(4) == 0).then(|| "cli".to_owned()),
                config_name: (rng.next(2) == 0).then(|| "config".to_owned()),
                hostname: (rng.next(3) != 0).then(|| "host".to_owned()),
            };
            let (who, stored) = identity::load(&data, &sources);
            let case = format!("seed {seed}, launch {launch}");
            assert_eq!(*first_mac.get_or_insert(who.mac), who.mac, "{case}: MAC");
            let expected = [
                &sources.cli_name,
                &model_name,
                &sources.config_name,
                &sources.hostname,
            ]
            .into_iter()
            .flatten()
            .find(|n| !n.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| FALLBACK_NAME.to_owned());
            assert_eq!(who.name, expected, "{case}: name");

            let count = rng.next(4);
            let mut sent: Vec<String> = (0..count)
                .map(|_| NAMES[rng.next(NAMES.len() as u64) as usize].to_owned())
                .collect();
            if rng.next(3) == 0 {
                sent.push(who.name.clone());
            }
            session(&data, stored, &who.name, &sent).await;
            if let Some(last) = sent.last()
                && !last.trim().is_empty()
                && *last != who.name
            {
                model_name = Some(last.clone());
            }
            let saved = on_disk(&data);
            assert_eq!(saved.name, model_name, "{case}: saved name");
            assert_eq!(saved.mac, Some(who.mac.to_string()), "{case}: saved MAC");
        }
    }
}

#[test]
fn a_hostile_identity_file_gives_a_valid_identity_and_is_replaced() {
    let big = format!("name = \"{}\"\n", "x".repeat(1 << 20));
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("binary", vec![0xff, 0xfe, 0x00, 0x80, b'=', 0xc3]),
        ("mac is a number", b"mac = 5\n".to_vec()),
        ("name is a list", b"name = [\"x\"]\n".to_vec()),
        ("mac is a table", b"[mac]\na = 1\n".to_vec()),
        ("a name only", b"name = \"Attic\"\n".to_vec()),
        (
            "unknown keys",
            b"mac = \"02:01:02:03:04:05\"\nother = 1\n".to_vec(),
        ),
        ("mac too short", b"mac = \"02:01:02\"\n".to_vec()),
        ("truncated", b"mac = \"02:01:02:03".to_vec()),
        ("huge", big.into_bytes()),
    ];
    for (what, bytes) in cases {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join(FILE), &bytes).unwrap();
        let sources = Sources {
            hostname: Some("host".into()),
            ..Sources::default()
        };
        let (first, _) = identity::load(&data, &sources);
        assert!(!first.name.trim().is_empty(), "{what}");
        assert_eq!(first.mac.0[0] & 0x01, 0, "{what}: unicast");
        let saved = on_disk(&data);
        assert_eq!(saved.mac, Some(first.mac.to_string()), "{what}");
        let (second, _) = identity::load(&data, &sources);
        assert_eq!(
            second.mac, first.mac,
            "{what}: the MAC is stable once replaced"
        );
    }
}

#[test]
fn an_identity_file_that_is_a_directory_still_gives_an_identity() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(data.join(FILE)).unwrap();
    let sources = Sources {
        hostname: Some("host".into()),
        ..Sources::default()
    };
    let (who, _) = identity::load(&data, &sources);
    assert_eq!(who.name, "host");
}
