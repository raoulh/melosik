//! Simulated states of the screens, for the screenshots and the UI tests.

pub mod browse;

use std::time::Duration;

use melosik_core::{AlarmDay, ConnectionState, NextAlarm, NowPlaying, PlayMode, Track, UiUpdate};

use crate::art::RgbImage;
use crate::text::Lang;
use crate::view::{Model, WallClock};
use crate::{MenuData, Page, RingingData};

/// Generated cover art: no picture file in the repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    /// Mid-tone, like `.art-a` of the mockups.
    Warm,
    /// Light, `.art-w`.
    Light,
    /// Dark, `.art-k`.
    Dark,
}

impl Art {
    /// A diagonal gradient with a disc: enough structure to see the blur and the vignette.
    pub fn render(self, side: u32) -> RgbImage {
        let (a, b, disc): ([f32; 3], [f32; 3], [f32; 3]) = match self {
            Art::Warm => (
                [214.0, 92.0, 58.0],
                [92.0, 34.0, 88.0],
                [246.0, 196.0, 92.0],
            ),
            Art::Light => (
                [244.0, 236.0, 220.0],
                [196.0, 214.0, 226.0],
                [255.0, 255.0, 255.0],
            ),
            Art::Dark => ([24.0, 22.0, 30.0], [6.0, 6.0, 10.0], [52.0, 48.0, 64.0]),
        };
        let side = side.max(1);
        let s = side as f32;
        let mut pixels = Vec::with_capacity(side as usize * side as usize * 3);
        for y in 0..side {
            for x in 0..side {
                let t = (x + y) as f32 / (2.0 * s);
                let in_disc = (x as f32 - 0.62 * s).hypot(y as f32 - 0.4 * s) < 0.22 * s;
                for c in 0..3 {
                    let v = if in_disc {
                        disc[c]
                    } else {
                        a[c] + (b[c] - a[c]) * t
                    };
                    pixels.push(v as u8);
                }
            }
        }
        RgbImage {
            width: side,
            height: side,
            pixels,
        }
    }
}

pub struct Scene {
    /// Named after the screen of `current.html` it reproduces.
    pub name: &'static str,
    pub page: Page,
    pub model: Model,
    pub wall: WallClock,
    pub at: Duration,
    pub art: Option<Art>,
    /// The menu screen over the page.
    pub menu: bool,
    /// Replaces the menu strings of the model, to check longer labels.
    pub menu_text: Option<MenuData>,
    /// Replaces the ring screen strings of the model, to check longer texts.
    pub ring_text: Option<RingingData>,
    /// The Browse screen state, reached by driving the screen.
    pub browse: Option<browse::BrowseScene>,
}

const HOST: &str = "lms.local";
const T: Duration = Duration::from_secs(100);

fn wall() -> WallClock {
    WallClock {
        weekday: 0,
        day: 30,
        month: 11,
        hour: 6,
        minute: 42,
    }
}

fn track(title: &str, artist: &str, album: &str) -> Track {
    Track {
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        duration: Some(Duration::from_secs(245)),
        cover: None,
    }
}

fn now(track: Option<Track>, volume: u8) -> UiUpdate {
    UiUpdate::NowPlaying(NowPlaying {
        mode: PlayMode::Play,
        volume,
        elapsed: Duration::from_secs(80),
        tracks: if track.is_some() { 12 } else { 0 },
        track,
        ..Default::default()
    })
}

fn alarm() -> UiUpdate {
    UiUpdate::NextAlarm(Some(NextAlarm {
        hour: 7,
        minute: 0,
        day: AlarmDay::Tomorrow,
        source: "Radio Nova".into(),
    }))
}

fn retrying() -> UiUpdate {
    UiUpdate::Connection(ConnectionState::Retrying {
        attempt: 2,
        delay: Duration::from_secs(5),
    })
}

fn model(lang: Lang, updates: &[UiUpdate], has_cover: bool) -> Model {
    let mut m = Model::new(lang, HOST);
    for u in updates {
        m.apply(u, T);
    }
    m.set_has_cover(has_cover);
    m
}

fn scene(name: &'static str, page: Page, model: Model, art: Option<Art>) -> Scene {
    Scene {
        name,
        page,
        model,
        wall: wall(),
        at: T,
        art,
        menu: false,
        menu_text: None,
        ring_text: None,
        browse: None,
    }
}

pub fn all() -> Vec<Scene> {
    let song = || Some(track("Teardrop", "Massive Attack", "Mezzanine"));
    let long = || {
        Some(track(
            "Concerto pour piano et orchestre n° 2 en fa mineur, op. 21 : II. Larghetto",
            "Orchestre philharmonique de Varsovie, Krystian Zimerman",
            "Chopin : les deux concertos pour piano, édition du bicentenaire",
        ))
    };
    let playing = |lang| model(lang, &[alarm(), now(song(), 35)], true);
    let volume = || {
        let mut m = playing(Lang::En);
        m.apply(&UiUpdate::Volume(42), T);
        m
    };
    let ring = |mut m: Model| {
        m.apply(&UiUpdate::AlarmRinging(true), T);
        m
    };
    let mut error = playing(Lang::En);
    error.apply(&retrying(), T);
    use Page::{Clock, NowPlaying as Now};
    let mut scenes = vec![
        scene("clock-day", Clock, playing(Lang::En), Some(Art::Warm)),
        scene(
            "clock-no-alarm",
            Clock,
            model(Lang::En, &[now(None, 35)], false),
            None,
        ),
        scene(
            "clock-unreachable",
            Clock,
            model(Lang::En, &[alarm(), retrying()], false),
            None,
        ),
        scene(
            "clock-network-down",
            Clock,
            model(Lang::En, &[alarm(), UiUpdate::Network(false)], false),
            None,
        ),
        scene("clock-fr", Clock, playing(Lang::Fr), Some(Art::Warm)),
        scene("clock-volume", Clock, volume(), Some(Art::Warm)),
        scene("now-playing", Now, playing(Lang::En), Some(Art::Warm)),
        scene("now-playing-volume", Now, volume(), Some(Art::Warm)),
        scene(
            "now-playing-light",
            Now,
            playing(Lang::En),
            Some(Art::Light),
        ),
        scene("now-playing-dark", Now, playing(Lang::En), Some(Art::Dark)),
        scene(
            "now-playing-long",
            Now,
            model(Lang::En, &[now(long(), 35)], true),
            Some(Art::Warm),
        ),
        scene(
            "now-playing-greek",
            Now,
            model(
                Lang::En,
                &[now(
                    Some(track("Ελληνική μουσική", "Μίκης Θεοδωράκης", "Επιλογή")),
                    35,
                )],
                true,
            ),
            Some(Art::Warm),
        ),
        scene(
            "now-playing-cyrillic",
            Now,
            model(
                Lang::En,
                &[now(
                    Some(track("Лебединое озеро", "Пётр Чайковский", "Балеты")),
                    35,
                )],
                true,
            ),
            Some(Art::Warm),
        ),
        scene(
            "now-playing-latin-ext",
            Now,
            model(
                Lang::En,
                &[now(
                    Some(track(
                        "Żółć, ő, ğ, ș, ț",
                        "Łukasz Gołębiowski",
                        "Café Crème",
                    )),
                    35,
                )],
                true,
            ),
            Some(Art::Warm),
        ),
        scene(
            "now-playing-no-cover",
            Now,
            model(Lang::En, &[now(song(), 35)], false),
            None,
        ),
        scene("now-loading", Now, model(Lang::En, &[], false), None),
        scene(
            "now-nothing",
            Now,
            model(Lang::En, &[now(None, 35)], false),
            None,
        ),
        scene(
            "now-unreachable",
            Now,
            model(Lang::En, &[retrying()], false),
            None,
        ),
        scene(
            "now-network-down",
            Now,
            model(Lang::En, &[now(song(), 35), UiUpdate::Network(false)], true),
            Some(Art::Warm),
        ),
        scene(
            "now-network-down-loading",
            Now,
            model(Lang::En, &[UiUpdate::Network(false)], false),
            None,
        ),
        scene(
            "now-network-down-unreachable",
            Now,
            model(Lang::En, &[retrying(), UiUpdate::Network(false)], false),
            None,
        ),
        scene(
            "now-network-down-unreachable-fr",
            Now,
            model(Lang::Fr, &[retrying(), UiUpdate::Network(false)], false),
            None,
        ),
        scene("now-error-banner", Now, error, Some(Art::Warm)),
        scene("now-playing-fr", Now, playing(Lang::Fr), Some(Art::Warm)),
        Scene {
            menu: true,
            ..scene("menu", Now, playing(Lang::En), Some(Art::Warm))
        },
        Scene {
            menu: true,
            ..scene("menu-fr", Clock, playing(Lang::Fr), Some(Art::Warm))
        },
        Scene {
            menu: true,
            ..scene("menu-volume", Now, volume(), Some(Art::Warm))
        },
        Scene {
            menu: true,
            ..scene("menu-clock", Clock, playing(Lang::En), Some(Art::Warm))
        },
        Scene {
            menu: true,
            ..scene(
                "menu-no-alarm",
                Clock,
                model(Lang::En, &[now(None, 35)], false),
                None,
            )
        },
        Scene {
            menu: true,
            menu_text: Some(long_menu()),
            ..scene("menu-long", Now, playing(Lang::En), Some(Art::Warm))
        },
        scene("ringing", Clock, ring(playing(Lang::En)), Some(Art::Warm)),
        scene("ringing-fr", Now, ring(playing(Lang::Fr)), Some(Art::Warm)),
        Scene {
            menu: true,
            ..scene("ringing-over-menu", Now, ring(volume()), Some(Art::Warm))
        },
        Scene {
            ring_text: Some(long_ring()),
            ..scene("ringing-long", Clock, ring(playing(Lang::En)), None)
        },
    ];
    scenes.extend(browse_scenes(playing(Lang::En)));
    scenes
}

fn browse_scenes(model: Model) -> Vec<Scene> {
    use browse::{BrowseScene, Level};
    let fr_of = |level| BrowseScene {
        lang: Lang::Fr,
        ..BrowseScene::new(level)
    };
    let grid = |level| BrowseScene {
        grid: true,
        ..BrowseScene::new(level)
    };
    let down = BrowseScene {
        network_down: true,
        ..grid(Level::Albums)
    };
    [
        ("browse-fr", fr_of(Level::Home)),
        ("browse", BrowseScene::new(Level::Home)),
        ("browse-long", BrowseScene::new(Level::HomeLong)),
        ("browse-albums-list", BrowseScene::new(Level::Albums)),
        (
            "browse-albums-list-long",
            BrowseScene::new(Level::AlbumsLong),
        ),
        ("browse-albums-grid", grid(Level::Albums)),
        ("browse-grid-long", grid(Level::AlbumsLong)),
        ("browse-loading", BrowseScene::new(Level::Loading)),
        (
            "browse-empty-favorites",
            BrowseScene::new(Level::EmptyFavorites),
        ),
        ("browse-error", BrowseScene::new(Level::ServerError)),
        ("browse-error-fr", fr_of(Level::ServerError)),
        ("browse-refused", BrowseScene::new(Level::Refused)),
        ("browse-refused-fr", fr_of(Level::Refused)),
        ("browse-network-down", down),
    ]
    .into_iter()
    .map(|(name, b)| Scene {
        browse: Some(b),
        ..scene(name, Page::Browse, model.clone(), None)
    })
    .collect()
}

/// The labels of the mockup's +30 % menu screen.
fn long_menu() -> MenuData {
    MenuData {
        title: "Main menu".into(),
        clock: "Clock and standby".into(),
        now: "Playing right now".into(),
        now_sub: "Teardrop".into(),
        queue: "Playback queue".into(),
        queue_sub: "12 tracks waiting".into(),
        browse: "Browse music".into(),
        alarms: "Scheduled alarms".into(),
        alarms_sub: "Tomorrow morning 06:45".into(),
        settings: "Alarm clock settings".into(),
    }
}

/// The texts of the mockup's +30 % ring screen at 28 px. The 48 px labels stay those of the
/// catalog: that size carries only their glyphs.
fn long_ring() -> RingingData {
    RingingData {
        header: "Morning alarm · Radio Nova".into(),
        time: "06:42".into(),
        snooze: "Snooze".into(),
        snooze_detail: "9 min · resumes at 06:51 on Radio Nova".into(),
        stop: "Stop".into(),
        stop_detail: "Turns this alarm off for today".into(),
    }
}
