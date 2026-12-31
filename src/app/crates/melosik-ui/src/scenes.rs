//! Simulated states of the screens, for the screenshots and the UI tests.

pub mod about;
mod banner;
pub(crate) mod battery;
mod brightness;
pub mod browse;
pub(crate) mod date_time;
mod formats;
mod keyboard;
mod menu;
pub mod modes;
mod network;
mod night;
mod night_page;
mod off;
pub mod opened;
pub mod pick;
mod playlist;
mod power;
pub mod pressed;
pub mod queue;
pub mod search;
mod server;
pub(crate) mod settings;
pub mod sheet;
mod snooze;
pub(crate) mod strip;
mod track_error;
pub mod transition;
mod volume;
pub(crate) mod waveform;

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use melosik_core::{
    AlarmDay, AlarmSpec, AlarmsOwner, BUILT_IN_SOUND, ConnectionState, LmsAlarm, LmsAnswer,
    LmsFailure, NextAlarm, NowPlaying, PlayMode, Repeat, RingSound, Ringing, Shuffle, TimeFormat,
    Track, UiCommand, UiUpdate,
};
use slint::{ModelRc, VecModel};

use crate::art::{self, Derived, RgbImage};
use crate::browse_screen::ThumbPixels;
use crate::scale::{Layout, layout_for};
use crate::text::Lang;
use crate::view::{Model, TransportKey, WallClock};
use crate::written::clock_time;
use crate::{
    AlarmRow, AlarmsData, ConfirmData, DayPill, EditorData, IdleData, LanguageData, MenuData,
    NightPreviewData, NightThemeData, Page, RingingData, SettingsData, VolumeData, WrittenTime,
};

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

    /// The cover as the art thread hands it over.
    pub fn covers(self, sides: crate::CoverSides) -> Option<crate::CoverPixels> {
        static READY: Ready<(Art, crate::CoverSides), Option<Derived>> =
            Ready(Mutex::new(Vec::new()));
        let derived = READY.get((self, sides), || art::derive(&self.render(600), sides));
        Some(crate::CoverPixels::from(derived.get()?.as_ref()?))
    }

    /// The same picture in a row or a cell of a list.
    pub fn thumb(self, side: u32) -> Option<ThumbPixels> {
        static READY: Ready<(Art, u32), RgbImage> = Ready(Mutex::new(Vec::new()));
        let image = READY.get((self, side), || self.render(side));
        let image = image.get()?;
        Some(ThumbPixels::clone_from_slice(
            &image.pixels,
            image.width,
            image.height,
        ))
    }
}

/// Pictures computed once for the whole process: they cost more than the screens drawn with
/// them, and hundreds of scenes show the same three. Each caller still makes its own buffer:
/// Slint takes the same buffer for an image that did not change, and draws nothing again.
struct Ready<K, V>(Mutex<Vec<(K, Arc<OnceLock<V>>)>>);

impl<K: PartialEq, V> Ready<K, V> {
    fn get(&self, key: K, make: impl FnOnce() -> V) -> Arc<OnceLock<V>> {
        // Made with the list unlocked: a thread only waits for the picture it asks for.
        let picture = {
            let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, known)) = list.iter().find(|(k, _)| *k == key) {
                known.clone()
            } else {
                let new = Arc::default();
                list.push((key, Arc::clone(&new)));
                new
            }
        };
        picture.get_or_init(make);
        picture
    }
}

/// 720 is compared to the mockups; 480 and 1080 must not overflow; the last two are a strip and
/// a wide screen.
pub const SIZES: [(u32, u32); 5] = [
    (720, 720),
    (480, 480),
    (1080, 1080),
    (1280, 400),
    (800, 480),
];

/// Added for the pages that have a wide form. The last is the narrowest canvas they have.
pub const WIDE_SIZES: [(u32, u32); 3] = [(1280, 720), (1024, 600), (1280, 800)];

#[derive(Clone)]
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
    /// Drawn at the sizes of a strip only.
    pub strip: bool,
    /// Replaces the title and subtitle of the Now Playing banner, to check longer texts.
    pub now_banner: Option<(&'static str, &'static str)>,
    /// Replaces the title, text and key of a Now Playing without a track.
    pub now_state: Option<[&'static str; 3]>,
    /// Replaces the menu strings of the model, to check longer labels.
    /// With the subtitles of Queue and Alarms.
    pub menu_text: Option<(MenuData, [&'static str; 2])>,
    /// Replaces the ring screen strings of the model, to check longer texts.
    pub ring_text: Option<RingingData>,
    /// The Browse screen state, reached by driving the screen.
    pub browse: Option<browse::BrowseScene>,
    pub search: Option<search::SearchScene>,
    /// "Pick a source" over the editor the model has open.
    pub pick: Option<pick::PickScene>,
    /// The Queue screen state, reached by driving the screen.
    pub queue: Option<queue::QueueScene>,
    /// The menu of an item over the page, reached by opening it.
    pub sheet: Option<sheet::SheetScene>,
    /// An album, a playlist or a folder opened from its row.
    pub opened: Option<opened::OpenedScene>,
    /// Replaces the Alarms screen strings of the model, to check longer labels.
    pub alarms_text: Option<AlarmsData>,
    pub confirm_text: Option<ConfirmData>,
    /// Replaces the alarm editor strings of the model, to check longer labels.
    pub editor_text: Option<EditorData>,
    pub settings_text: Option<SettingsData>,
    /// The Settings list scrolled to its end.
    pub settings_end: bool,
    pub language_text: Option<LanguageData>,
    pub idle_text: Option<IdleData>,
    pub night_theme_text: Option<NightThemeData>,
    pub night_preview_text: Option<NightPreviewData>,
    pub volume_text: Option<VolumeData>,
    pub brightness_text: Option<crate::BrightnessData>,
    pub night_page_text: Option<crate::NightPageData>,
    pub keyboard: Option<keyboard::KeyboardScene>,
    /// The player name page with the widest words of +30 %.
    pub name_text: Option<crate::NameData>,
    pub server_text: Option<crate::ServerData>,
    pub network_text: Option<crate::NetworkData>,
    pub clock_text: Option<crate::ClockData>,
    pub date_time_text: Option<crate::DateTimeData>,
    /// A frame of a change of track, over the final state of the model.
    pub midway: Option<transition::Midway>,
    pub finger: Option<pressed::Finger>,
    /// The playback modes over Now Playing, beyond what the model tells of them.
    pub modes: Option<modes::ModesScene>,
    /// The list of the licences or the text of one, scrolled.
    pub about: Option<about::AboutScene>,
}

impl Scene {
    /// The screens it is drawn on.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        let wide = |size: &(u32, u32)| layout_for(size.0, size.1) == Layout::Wide;
        if self.strip {
            return strip::STRIP_SIZES.to_vec();
        }
        let every = SIZES.into_iter().chain(WIDE_SIZES);
        match self.midway {
            Some(transition::Midway::Slide(_)) => every.filter(wide).collect(),
            _ => every.collect(),
        }
    }
}

/// A wheel turn longer than any list here, in the middle of the window, `down` of its height
/// from the top.
pub(crate) fn scroll_to_end(ui: &crate::AppWindow, down: f32) {
    scroll_to_end_at(ui, 0.5, down);
}

/// The same, `across` of its width from the left.
pub(crate) fn scroll_to_end_at(ui: &crate::AppWindow, across: f32, down: f32) {
    use slint::ComponentHandle;

    let size = ui.window().size();
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(
                size.width as f32 * across,
                size.height as f32 * down,
            ),
            delta_x: 0.0,
            delta_y: -100_000.0,
        });
    crate::render::advance_clock(Duration::from_secs(1));
}

const HOST: &str = "lms.local";
/// The LMS id of the current track.
const SONG: i64 = 4021;
const URL: &str = "file:///music/Mezzanine/03.flac";
const LENGTH: Duration = Duration::from_secs(245);
const T: Duration = Duration::from_secs(100);

fn wall() -> WallClock {
    WallClock {
        weekday: 0,
        day: 30,
        month: 11,
        year: 2026,
        hour: 6,
        minute: 42,
    }
}

fn track(title: &str, artist: &str, album: &str) -> Track {
    Track {
        id: Some(SONG),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        duration: Some(LENGTH),
        url: Some(URL.into()),
        cover: None,
    }
}

fn now(track: Option<Track>, volume: u8) -> UiUpdate {
    UiUpdate::NowPlaying(now_playing(track, volume))
}

fn now_playing(track: Option<Track>, volume: u8) -> NowPlaying {
    NowPlaying {
        mode: PlayMode::Play,
        volume: Some(volume),
        elapsed: Duration::from_secs(80),
        tracks: if track.is_some() { 12 } else { 0 },
        index: track.as_ref().map(|_| 2),
        track,
        repeat: Some(Repeat::Off),
        shuffle: Some(Shuffle::Off),
        ..Default::default()
    }
}

fn alarm() -> UiUpdate {
    UiUpdate::NextAlarm(Some(NextAlarm {
        hour: 7,
        minute: 0,
        day: AlarmDay::Tomorrow,
        source: "Radio Nova".into(),
        built_in: false,
    }))
}

fn built_in_alarm() -> UiUpdate {
    UiUpdate::NextAlarm(Some(NextAlarm {
        hour: 7,
        minute: 0,
        day: AlarmDay::Tomorrow,
        source: "Radio Nova".into(),
        built_in: true,
    }))
}

fn retrying() -> UiUpdate {
    UiUpdate::Connection(ConnectionState::Retrying {
        attempt: 2,
        delay: Duration::from_secs(5),
    })
}

fn local_alarm(id: &str, hour: u64, minute: u64, days: &[u8], station: &str) -> LmsAlarm {
    LmsAlarm {
        id: id.into(),
        station: Some(station.into()),
        spec: AlarmSpec {
            time: Duration::from_secs(hour * 3600 + minute * 60),
            days: days.to_vec(),
            enabled: true,
            repeat: true,
            volume: Some(35),
            url: Some(format!("http://radio.example/{id}")),
            shuffle: None,
            picked: None,
        },
    }
}

/// The alarms of the mockup's list: a weekday radio, a weekend playlist and a one-shot
/// alarm switched off.
pub(crate) fn alarm_list(nova: &str, playlist: &str) -> Vec<LmsAlarm> {
    let mut once = local_alarm("3", 7, 15, &[], nova);
    once.spec.repeat = false;
    once.spec.enabled = false;
    vec![
        local_alarm("1", 6, 45, &[1, 2, 3, 4, 5], nova),
        local_alarm("2", 8, 30, &[6, 0], playlist),
        once,
    ]
}

fn connected() -> UiUpdate {
    UiUpdate::Connection(ConnectionState::Connected {
        version: "9.1.2".into(),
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
        strip: false,
        now_banner: None,
        now_state: None,
        menu_text: None,
        ring_text: None,
        browse: None,
        search: None,
        pick: None,
        queue: None,
        sheet: None,
        opened: None,
        alarms_text: None,
        editor_text: None,
        confirm_text: None,
        settings_text: None,
        settings_end: false,
        language_text: None,
        idle_text: None,
        night_theme_text: None,
        night_preview_text: None,
        volume_text: None,
        brightness_text: None,
        night_page_text: None,
        keyboard: None,
        name_text: None,
        server_text: None,
        network_text: None,
        clock_text: None,
        date_time_text: None,
        midway: None,
        finger: None,
        modes: None,
        about: None,
    }
}

fn long_track() -> Track {
    track(
        "Concerto pour piano et orchestre n° 2 en fa mineur, op. 21 : II. Larghetto",
        "Orchestre philharmonique de Varsovie, Krystian Zimerman",
        "Chopin : les deux concertos pour piano, édition du bicentenaire",
    )
}

pub fn all() -> Vec<Scene> {
    let mut scenes = at_rest();
    let banners = banner::all(&scenes);
    let batteries = battery::all(&scenes);
    let track_errors = track_error::all(&scenes);
    let pressed = pressed::all(&scenes);
    scenes.extend(banners);
    scenes.extend(batteries);
    scenes.extend(track_errors);
    let formats = formats::all(&scenes);
    scenes.extend(formats);
    scenes.extend(pressed);
    scenes.extend(menu::all());
    let strips = strip::all(&scenes);
    scenes.extend(strips);
    scenes
}

fn at_rest() -> Vec<Scene> {
    let song = || Some(track("Teardrop", "Massive Attack", "Mezzanine"));
    let long = || Some(long_track());
    let playing = |lang| model(lang, &[alarm(), now(song(), 35)], true);
    let volume = || {
        let mut m = playing(Lang::En);
        m.apply(&UiUpdate::Volume(42), T);
        m
    };
    let rung = |mut m: Model, sound| {
        let id = "1".into();
        m.apply(&UiUpdate::AlarmRinging(Some(Ringing { id, sound })), T);
        m
    };
    let ring = |m| rung(m, RingSound::Server);
    let mut error = playing(Lang::En);
    error.apply(&retrying(), T);
    let alarms = |lang, list: Vec<LmsAlarm>, state: UiUpdate| {
        let default = UiUpdate::AlarmDefaultVolume(Some(35));
        model(lang, &[state, default, UiUpdate::Alarms(list)], false)
    };
    let list = || alarm_list("Radio Nova", "Morning playlist");
    let absent = |lang, list| {
        let mut model = alarms(lang, list, connected());
        let owner = AlarmsOwner::Absent("Salon".into());
        model.apply(&UiUpdate::AlarmsOf(owner), T);
        model
    };
    let locked = |mut model: Model| {
        model.alarm_locked(T);
        model
    };
    let four = || {
        let mut all = list();
        all.push(local_alarm("4", 5, 50, &[1, 3, 5], "France Inter"));
        all
    };
    let six = || {
        let mut all = list();
        all.extend([
            local_alarm("4", 5, 50, &[1, 3, 5], "France Inter"),
            local_alarm("5", 9, 0, &[0], "FIP"),
            local_alarm("6", 22, 30, &[1, 2, 3, 4, 5, 6, 0], "Radio Nova"),
        ]);
        all
    };
    // The first alarm of the list, Mon–Fri at 06:45.
    let editing = |lang, state: UiUpdate| {
        let mut m = alarms(lang, list(), state);
        m.editor_open(0);
        m
    };
    // The row at 06:45, its key in full.
    let swiped = |lang, playlist, state: UiUpdate| {
        let mut m = alarms(lang, alarm_list("Radio Nova", playlist), state);
        m.row_moved(0, -1.0, 0.0);
        m.row_released();
        m
    };
    let asking = |lang, playlist, state: UiUpdate| {
        let mut m = swiped(lang, playlist, state);
        m.delete_ask(0);
        m
    };
    let not_deleted = |lang, playlist| {
        let mut m = asking(lang, playlist, connected());
        assert!(m.delete_confirm().is_some(), "a request to refuse");
        m.delete_refused();
        m
    };
    let built_in = |lang| {
        let mut m = editing(lang, connected());
        assert!(
            m.editor_source(Some(BUILT_IN_SOUND.into()), None),
            "the editor is open"
        );
        m
    };
    let no_day = |lang| {
        let mut m = alarms(lang, list(), connected());
        m.editor_new();
        for day in 0..5 {
            m.editor_day(day);
        }
        m
    };
    let failed = |lang| {
        let mut m = editing(lang, connected());
        assert!(m.editor_ok().is_some(), "a request to refuse");
        m.editor_refused();
        m
    };
    let saving = |lang| {
        let mut m = editing(lang, connected());
        assert!(m.editor_ok().is_some(), "a request left without answer");
        m
    };
    // An alarm that LMS saved without turning the player's switch on.
    let left_off = |lang, playlist| {
        let mut m = alarms(lang, alarm_list("Radio Nova", playlist), connected());
        m.apply(&UiUpdate::AlarmsOn(false), T);
        if let Some(UiCommand::Lms(request)) = m.alarm_toggle(0) {
            let answer = LmsAnswer {
                ticket: request.ticket,
                result: Err(LmsFailure::AlarmsLeftOff("refused".into())),
            };
            m.apply(&UiUpdate::Answer(answer), T);
        }
        m
    };
    // The play/pause key pressed, then the answer LMS or the io thread gave.
    let key_failed = |lang, failure| {
        let mut m = playing(lang);
        if let Some(UiCommand::Lms(request)) = m.transport(TransportKey::Toggle) {
            let answer = LmsAnswer {
                ticket: request.ticket,
                result: Err(failure),
            };
            m.apply(&UiUpdate::Answer(answer), T);
        }
        m
    };
    let key_refused = |lang| key_failed(lang, LmsFailure::Failed("not allowed".into()));
    use Page::{Alarms, Clock, NowPlaying as Now};
    let mut scenes = vec![
        scene("clock-day", Clock, playing(Lang::En), Some(Art::Warm)),
        scene(
            "clock-no-alarm",
            Clock,
            model(Lang::En, &[now(None, 35)], false),
            None,
        ),
        scene(
            "clock-alarm-built-in",
            Clock,
            model(Lang::En, &[built_in_alarm()], false),
            None,
        ),
        scene(
            "clock-alarm-built-in-fr",
            Clock,
            model(Lang::Fr, &[built_in_alarm()], false),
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
            "now-key-refused",
            Now,
            key_refused(Lang::En),
            Some(Art::Warm),
        ),
        scene(
            "now-key-refused-fr",
            Now,
            key_refused(Lang::Fr),
            Some(Art::Warm),
        ),
        Scene {
            now_banner: Some(("Couldn’t do that right now", "")),
            ..scene(
                "now-key-refused-long",
                Now,
                key_refused(Lang::En),
                Some(Art::Warm),
            )
        },
        scene(
            "now-key-unreachable",
            Now,
            key_failed(Lang::En, LmsFailure::NotConnected),
            Some(Art::Warm),
        ),
        scene(
            "now-key-unreachable-fr",
            Now,
            key_failed(Lang::Fr, LmsFailure::NotConnected),
            Some(Art::Warm),
        ),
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
            menu_text: Some((
                long_menu(),
                [
                    "12 tracks waiting",
                    "Tomorrow morning at a quarter to seven, 06:45",
                ],
            )),
            ..scene("menu-long", Now, playing(Lang::En), Some(Art::Warm))
        },
        scene("ringing", Clock, ring(playing(Lang::En)), Some(Art::Warm)),
        scene("ringing-fr", Now, ring(playing(Lang::Fr)), Some(Art::Warm)),
        Scene {
            menu: true,
            ..scene("ringing-over-menu", Now, ring(volume()), Some(Art::Warm))
        },
        Scene {
            ring_text: Some(long_ring("Morning alarm · Radio Nova")),
            ..scene("ringing-long", Clock, ring(playing(Lang::En)), None)
        },
        scene(
            "ringing-built-in",
            Clock,
            rung(playing(Lang::En), RingSound::BuiltIn),
            None,
        ),
        scene(
            "ringing-built-in-fr",
            Clock,
            rung(playing(Lang::Fr), RingSound::BuiltIn),
            None,
        ),
        Scene {
            ring_text: Some(long_ring("Morning alarm · Built-in sound")),
            ..scene("ringing-built-in-30", Clock, ring(playing(Lang::En)), None)
        },
        scene(
            "ringing-unreachable",
            Clock,
            rung(playing(Lang::En), RingSound::Unreachable),
            None,
        ),
        scene(
            "ringing-unreachable-fr",
            Clock,
            rung(playing(Lang::Fr), RingSound::Unreachable),
            None,
        ),
        Scene {
            ring_text: Some(long_ring(
                "The server is unreachable · built-in alarm sound",
            )),
            ..scene(
                "ringing-unreachable-30",
                Clock,
                ring(playing(Lang::En)),
                None,
            )
        },
        scene(
            "alarms",
            Alarms,
            alarms(Lang::En, list(), connected()),
            Some(Art::Warm),
        ),
        scene(
            "alarms-fr",
            Alarms,
            alarms(
                Lang::Fr,
                alarm_list("Radio Nova", "Playlist Matin"),
                connected(),
            ),
            Some(Art::Warm),
        ),
        scene(
            "alarms-swipe",
            Alarms,
            swiped(Lang::En, "Morning playlist", connected()),
            Some(Art::Warm),
        ),
        scene(
            "alarms-swipe-fr",
            Alarms,
            swiped(Lang::Fr, "Playlist Matin", connected()),
            Some(Art::Warm),
        ),
        Scene {
            alarms_text: Some(long_alarms(&[
                (h24(6, 45), "Mon–Fri · Radio Nova · volume 35%", true),
                (h24(7, 15), "Just once · Radio Nova", false),
            ])),
            ..scene(
                "alarms-swipe-30",
                Alarms,
                swiped(Lang::En, "Morning playlist", connected()),
                Some(Art::Warm),
            )
        },
        scene(
            "alarms-swipe-offline",
            Alarms,
            swiped(Lang::En, "Morning playlist", retrying()),
            Some(Art::Warm),
        ),
        scene(
            "alarms-left-off",
            Alarms,
            left_off(Lang::En, "Morning playlist"),
            Some(Art::Warm),
        ),
        scene(
            "alarms-left-off-fr",
            Alarms,
            left_off(Lang::Fr, "Playlist Matin"),
            Some(Art::Warm),
        ),
        scene(
            "delete",
            Alarms,
            asking(Lang::En, "Morning playlist", connected()),
            Some(Art::Warm),
        ),
        scene(
            "delete-fr",
            Alarms,
            asking(Lang::Fr, "Playlist Matin", connected()),
            Some(Art::Warm),
        ),
        Scene {
            confirm_text: Some(long_question()),
            ..scene(
                "delete-30",
                Alarms,
                asking(Lang::En, "Morning playlist", connected()),
                Some(Art::Warm),
            )
        },
        scene(
            "delete-refused",
            Alarms,
            not_deleted(Lang::En, "Morning playlist"),
            Some(Art::Warm),
        ),
        scene(
            "delete-refused-fr",
            Alarms,
            not_deleted(Lang::Fr, "Playlist Matin"),
            Some(Art::Warm),
        ),
        scene(
            "delete-offline",
            Alarms,
            asking(Lang::En, "Morning playlist", retrying()),
            Some(Art::Warm),
        ),
        Scene {
            alarms_text: Some(long_alarms(&[
                (h24(6, 45), "Mon–Fri · Radio Nova · volume 35%", true),
                (h24(7, 15), "Just once · Radio Nova", false),
                (h24(8, 30), "Sat–Sun · Weekend morning playlist", true),
            ])),
            ..scene(
                "alarms-30",
                Alarms,
                alarms(Lang::En, list(), connected()),
                None,
            )
        },
        scene(
            "alarms-long",
            Alarms,
            alarms(
                Lang::En,
                alarm_list(
                    "Radio Nova Bordeaux South-West",
                    "Morning playlist of the long winter weekends",
                ),
                connected(),
            ),
            None,
        ),
        scene(
            "alarms-long-fr",
            Alarms,
            alarms(
                Lang::Fr,
                alarm_list(
                    "Radio Nova Bordeaux Sud-Ouest",
                    "Playlist du matin des longs week-ends d'hiver",
                ),
                connected(),
            ),
            None,
        ),
        scene(
            "alarms-unreachable",
            Alarms,
            alarms(Lang::En, list(), retrying()),
            Some(Art::Warm),
        ),
        scene(
            "alarms-unreachable-fr",
            Alarms,
            alarms(Lang::Fr, list(), retrying()),
            Some(Art::Warm),
        ),
        Scene {
            alarms_text: Some(AlarmsData {
                banner: true,
                ..long_alarms(&[
                    (h24(6, 45), "Mon–Fri · Radio Nova", true),
                    (h24(7, 15), "Just once · Radio Nova", false),
                    (h24(8, 30), "Sat–Sun · Morning playlist", true),
                ])
            }),
            ..scene(
                "alarms-unreachable-30",
                Alarms,
                alarms(Lang::En, list(), retrying()),
                None,
            )
        },
        scene(
            "alarms-network-down",
            Alarms,
            alarms(Lang::En, list(), UiUpdate::Network(false)),
            None,
        ),
        scene(
            "alarms-network-down-fr",
            Alarms,
            alarms(Lang::Fr, list(), UiUpdate::Network(false)),
            None,
        ),
        Scene {
            alarms_text: Some(AlarmsData {
                banner: true,
                banner_title: "No network found".into(),
                banner_sub: "Wi-Fi connection lost · the list stays on display".into(),
                ..long_alarms(&[
                    (h24(6, 50), "Mon, Tue, Wed, Thu, Fri · FIP Radio", true),
                    (h24(8, 30), "Sat–Sun · Birdsong of the forest", false),
                ])
            }),
            ..scene(
                "alarms-network-down-long",
                Alarms,
                alarms(Lang::En, list(), UiUpdate::Network(false)),
                None,
            )
        },
        scene("alarms-absent", Alarms, absent(Lang::En, list()), None),
        scene("alarms-absent-fr", Alarms, absent(Lang::Fr, list()), None),
        scene(
            "alarms-absent-locked",
            Alarms,
            locked(absent(Lang::En, list())),
            None,
        ),
        scene(
            "alarms-absent-locked-fr",
            Alarms,
            locked(absent(Lang::Fr, list())),
            None,
        ),
        Scene {
            alarms_text: Some(AlarmsData {
                absent: true,
                banner_title: "The Salon server cannot be found".into(),
                banner_sub: "Its alarms will still ring, with the sound built into the device."
                    .into(),
                choose: "Choose another server".into(),
                ..long_alarms(&[
                    (h24(6, 45), "Monday to Friday · Radio Nova", true),
                    (h24(8, 30), "Weekend · Morning playlist", true),
                    (h24(9, 15), "One time · Radio Nova", false),
                ])
            }),
            ..scene("alarms-absent-30", Alarms, absent(Lang::En, list()), None)
        },
        scene(
            "alarms-absent-empty",
            Alarms,
            absent(Lang::En, Vec::new()),
            None,
        ),
        scene(
            "alarms-absent-empty-fr",
            Alarms,
            absent(Lang::Fr, Vec::new()),
            None,
        ),
        scene(
            "alarms-empty",
            Alarms,
            alarms(Lang::En, Vec::new(), connected()),
            None,
        ),
        scene(
            "alarms-empty-fr",
            Alarms,
            alarms(Lang::Fr, Vec::new(), connected()),
            None,
        ),
        scene(
            "alarms-empty-network-down",
            Alarms,
            alarms(Lang::En, Vec::new(), UiUpdate::Network(false)),
            None,
        ),
        scene(
            "alarms-empty-network-down-fr",
            Alarms,
            alarms(Lang::Fr, Vec::new(), UiUpdate::Network(false)),
            None,
        ),
        Scene {
            alarms_text: Some(long_alarms(&[])),
            ..scene(
                "alarms-empty-30",
                Alarms,
                alarms(Lang::En, Vec::new(), connected()),
                None,
            )
        },
        scene(
            "alarms-four-network-down",
            Alarms,
            alarms(Lang::En, four(), UiUpdate::Network(false)),
            Some(Art::Warm),
        ),
        scene(
            "alarms-six",
            Alarms,
            alarms(Lang::En, six(), connected()),
            Some(Art::Warm),
        ),
        scene(
            "alarm-edit",
            Alarms,
            editing(Lang::En, connected()),
            Some(Art::Warm),
        ),
        scene(
            "alarm-edit-fr",
            Alarms,
            editing(Lang::Fr, connected()),
            Some(Art::Warm),
        ),
        Scene {
            editor_text: Some(long_editor()),
            ..scene(
                "alarm-edit-30",
                Alarms,
                editing(Lang::En, connected()),
                None,
            )
        },
        scene(
            "alarm-edit-saving",
            Alarms,
            saving(Lang::En),
            Some(Art::Warm),
        ),
        scene(
            "alarm-edit-saving-fr",
            Alarms,
            saving(Lang::Fr),
            Some(Art::Warm),
        ),
        Scene {
            editor_text: Some(EditorData {
                ok_enabled: false,
                editable: false,
                ..long_editor()
            }),
            ..scene("alarm-edit-saving-30", Alarms, saving(Lang::En), None)
        },
        scene("alarm-edit-no-day", Alarms, no_day(Lang::En), None),
        scene("alarm-edit-no-day-fr", Alarms, no_day(Lang::Fr), None),
        scene("alarm-edit-built-in", Alarms, built_in(Lang::En), None),
        scene("alarm-edit-built-in-fr", Alarms, built_in(Lang::Fr), None),
        scene(
            "alarm-edit-error",
            Alarms,
            failed(Lang::En),
            Some(Art::Warm),
        ),
        scene("alarm-edit-error-fr", Alarms, failed(Lang::Fr), None),
        scene(
            "alarm-edit-network-down",
            Alarms,
            editing(Lang::En, UiUpdate::Network(false)),
            None,
        ),
        scene(
            "alarm-edit-network-down-fr",
            Alarms,
            editing(Lang::Fr, UiUpdate::Network(false)),
            None,
        ),
        scene(
            "ringing-over-editor",
            Alarms,
            ring(editing(Lang::En, connected())),
            Some(Art::Warm),
        ),
        scene(
            "ringing-over-editor-fr",
            Alarms,
            ring(editing(Lang::Fr, connected())),
            Some(Art::Warm),
        ),
    ];
    scenes.extend(waveform::all());
    scenes.extend(transition::all());
    scenes.extend(settings::all());
    scenes.extend(about::all());
    scenes.extend(night::all());
    scenes.extend(off::all());
    scenes.extend(power::all());
    scenes.extend(snooze::all(playing));
    scenes.extend(volume::all());
    scenes.extend(brightness::all());
    scenes.extend(night_page::all());
    scenes.extend(keyboard::all());
    scenes.extend(playlist::all());
    scenes.extend(server::all());
    scenes.extend(network::all());
    scenes.extend(date_time::all());
    scenes.extend(browse_scenes(playing(Lang::En)));
    scenes.extend(search::all(playing));
    scenes.extend(pick_scenes(&|lang| editing(lang, connected())));
    scenes.extend(queue_scenes(playing(Lang::En)));
    scenes.extend(queue_slides(playing));
    scenes.extend(opened_scenes(playing));
    scenes.extend(sheet_scenes(playing));
    scenes.extend(modes::all());
    scenes
}

/// Lists that can be played whole, under their header.
fn opened_scenes(playing: impl Fn(Lang) -> Model) -> Vec<Scene> {
    use opened::{Of, OpenedScene, State};
    let en = |of, state| OpenedScene::new(of, state);
    let fr = |of, state| OpenedScene {
        lang: Lang::Fr,
        ..OpenedScene::new(of, state)
    };
    let grid = |s: OpenedScene| OpenedScene { grid: true, ..s };
    [
        ("opened-album", en(Of::Album, State::Rest)),
        ("opened-album-fr", fr(Of::Album, State::Rest)),
        ("opened-bare-album", en(Of::BareAlbum, State::Rest)),
        ("opened-bare-album-fr", fr(Of::BareAlbum, State::Rest)),
        ("opened-playlist", en(Of::Playlist, State::Rest)),
        ("opened-playlist-fr", fr(Of::Playlist, State::Rest)),
        ("opened-playlist-grid", grid(en(Of::Playlist, State::Rest))),
        (
            "opened-playlist-grid-fr",
            grid(fr(Of::Playlist, State::Rest)),
        ),
        ("opened-folder", en(Of::Folder, State::Rest)),
        ("opened-folder-fr", fr(Of::Folder, State::Rest)),
        ("opened-folders", en(Of::Folders, State::Rest)),
        ("opened-folders-fr", fr(Of::Folders, State::Rest)),
        ("opened-long", en(Of::LongAlbum, State::Rest)),
        ("opened-long-fr", fr(Of::LongAlbum, State::Rest)),
        (
            "opened-long-30",
            OpenedScene {
                long_labels: true,
                ..en(Of::LongAlbum, State::Rest)
            },
        ),
        ("opened-counted", en(Of::Album, State::Counted)),
        ("opened-counted-fr", fr(Of::Album, State::Counted)),
        ("opened-scrolled", en(Of::Album, State::Scrolled)),
        ("opened-scrolled-fr", fr(Of::Album, State::Scrolled)),
        ("opened-long-scrolled", en(Of::LongAlbum, State::Scrolled)),
        ("opened-loading", en(Of::Album, State::Loading)),
        ("opened-loading-fr", fr(Of::Album, State::Loading)),
        ("opened-slow", en(Of::Album, State::Slow)),
        ("opened-slow-fr", fr(Of::Album, State::Slow)),
        ("opened-waiting", en(Of::Album, State::Waiting)),
        ("opened-waiting-fr", fr(Of::Album, State::Waiting)),
        ("opened-network-down", en(Of::Album, State::NetworkDown)),
        ("opened-network-down-fr", fr(Of::Album, State::NetworkDown)),
        ("opened-added", en(Of::Album, State::Added)),
        ("opened-added-fr", fr(Of::Album, State::Added)),
        ("opened-refused", en(Of::Playlist, State::Refused)),
        ("opened-refused-fr", fr(Of::Playlist, State::Refused)),
        ("opened-empty", en(Of::Playlist, State::Empty)),
        ("opened-empty-fr", fr(Of::Playlist, State::Empty)),
        ("opened-error", en(Of::Album, State::Error)),
        ("opened-error-fr", fr(Of::Album, State::Error)),
    ]
    .map(|(name, s)| Scene {
        opened: Some(s),
        ..scene(name, Page::Browse, playing(s.lang), Some(Art::Warm))
    })
    .into()
}

/// The Queue on its way in over Now Playing.
fn queue_slides(playing: impl Fn(Lang) -> Model) -> Vec<Scene> {
    use queue::{Kind, QueueScene};
    let sliding = |kind| QueueScene {
        sliding: true,
        ..QueueScene::new(kind)
    };
    [
        ("queue-sliding", sliding(Kind::Tracks)),
        (
            "queue-sliding-fr",
            QueueScene {
                lang: Lang::Fr,
                ..sliding(Kind::Tracks)
            },
        ),
        (
            "queue-sliding-long",
            QueueScene {
                long_labels: true,
                ..sliding(Kind::Tracks)
            },
        ),
        ("queue-loading-sliding", sliding(Kind::Loading)),
    ]
    .into_iter()
    .map(|(name, q)| Scene {
        queue: Some(q),
        ..scene(name, Page::NowPlaying, playing(q.lang), Some(Art::Warm))
    })
    .collect()
}

fn queue_scenes(model: Model) -> Vec<Scene> {
    use queue::{Kind, QueueScene};
    let fr_of = |kind| QueueScene {
        lang: Lang::Fr,
        ..QueueScene::new(kind)
    };
    let long = |kind| QueueScene {
        long_labels: true,
        ..QueueScene::new(kind)
    };
    let to_end = |scene| QueueScene {
        to_end: true,
        ..scene
    };
    let from_menu = QueueScene {
        from_menu: true,
        ..QueueScene::new(Kind::Tracks)
    };
    let modes = |scene, modes| QueueScene { modes, ..scene };
    let all = (Repeat::All, Shuffle::Tracks);
    let albums = (Repeat::One, Shuffle::Albums);
    [
        ("queue", QueueScene::new(Kind::Tracks)),
        ("queue-fr", fr_of(Kind::Tracks)),
        ("queue-modes", modes(QueueScene::new(Kind::Tracks), all)),
        ("queue-modes-fr", modes(fr_of(Kind::Tracks), all)),
        (
            "queue-modes-albums",
            modes(QueueScene::new(Kind::Tracks), albums),
        ),
        ("queue-modes-albums-fr", modes(fr_of(Kind::Tracks), albums)),
        (
            "queue-modes-waiting",
            modes(QueueScene::new(Kind::ModesWaiting), all),
        ),
        (
            "queue-modes-waiting-fr",
            modes(fr_of(Kind::ModesWaiting), all),
        ),
        ("queue-long", long(Kind::Tracks)),
        ("queue-long-text", QueueScene::new(Kind::LongText)),
        ("queue-long-text-fr", fr_of(Kind::LongText)),
        ("queue-empty", QueueScene::new(Kind::Empty)),
        ("queue-empty-fr", fr_of(Kind::Empty)),
        ("queue-empty-long", long(Kind::Empty)),
        ("queue-loading", QueueScene::new(Kind::Loading)),
        ("queue-loading-fr", fr_of(Kind::Loading)),
        ("queue-loading-long", long(Kind::Loading)),
        ("queue-slow", QueueScene::new(Kind::Slow)),
        ("queue-slow-fr", fr_of(Kind::Slow)),
        ("queue-refused", QueueScene::new(Kind::Refused)),
        ("queue-refused-fr", fr_of(Kind::Refused)),
        ("queue-error", QueueScene::new(Kind::ServerDown)),
        ("queue-error-fr", fr_of(Kind::ServerDown)),
        ("queue-from-menu", from_menu),
        ("queue-refused-long", long(Kind::Refused)),
        ("queue-error-long", long(Kind::ServerDown)),
        ("queue-network-down", QueueScene::new(Kind::NetworkDown)),
        ("queue-network-down-fr", fr_of(Kind::NetworkDown)),
        ("queue-network-down-long", long(Kind::NetworkDown)),
        (
            "queue-network-down-end",
            to_end(QueueScene::new(Kind::NetworkDown)),
        ),
        (
            "queue-network-down-end-fr",
            to_end(fr_of(Kind::NetworkDown)),
        ),
        (
            "queue-network-down-end-long",
            to_end(long(Kind::NetworkDown)),
        ),
        ("queue-play-refused", QueueScene::new(Kind::PlayRefused)),
        ("queue-play-refused-fr", fr_of(Kind::PlayRefused)),
        ("queue-play-refused-long", long(Kind::PlayRefused)),
        ("queue-track-menu", QueueScene::new(Kind::TrackMenu)),
        ("queue-track-menu-fr", fr_of(Kind::TrackMenu)),
        ("queue-track-menu-long", long(Kind::TrackMenu)),
        (
            "queue-track-menu-waiting",
            QueueScene::new(Kind::TrackMenuWaiting),
        ),
        ("queue-playing-menu", QueueScene::new(Kind::PlayingMenu)),
        ("queue-playing-menu-fr", fr_of(Kind::PlayingMenu)),
        ("queue-only-menu", QueueScene::new(Kind::OnlyMenu)),
        ("queue-only-menu-fr", fr_of(Kind::OnlyMenu)),
        ("queue-move", QueueScene::new(Kind::Moving)),
        ("queue-move-fr", fr_of(Kind::Moving)),
        ("queue-move-long", long(Kind::Moving)),
        ("queue-move-end", to_end(QueueScene::new(Kind::Moving))),
        ("queue-swiped", QueueScene::new(Kind::Swiped)),
        ("queue-swiped-fr", fr_of(Kind::Swiped)),
        ("queue-swiped-long", long(Kind::Swiped)),
        ("queue-menu", QueueScene::new(Kind::Menu)),
        ("queue-menu-fr", fr_of(Kind::Menu)),
        ("queue-menu-long", long(Kind::Menu)),
        ("queue-clear", QueueScene::new(Kind::Clearing)),
        ("queue-clear-fr", fr_of(Kind::Clearing)),
        ("queue-clear-long", long(Kind::Clearing)),
        (
            "queue-clear-waiting",
            QueueScene::new(Kind::ClearingWaiting),
        ),
        ("queue-saved", QueueScene::new(Kind::Saved)),
        ("queue-saved-fr", fr_of(Kind::Saved)),
        ("queue-saved-long", long(Kind::Saved)),
    ]
    .into_iter()
    .map(|(name, q)| Scene {
        queue: Some(q),
        ..scene(name, Page::NowPlaying, model.clone(), None)
    })
    .collect()
}

/// `editing` gives the model with the editor open.
fn pick_scenes(editing: &dyn Fn(Lang) -> Model) -> Vec<Scene> {
    use pick::{Level, PickScene, Plays};
    let plays = |plays, level, lang| PickScene {
        plays,
        ..PickScene::new(level, lang)
    };
    let long = |level| PickScene {
        long: true,
        ..PickScene::new(level, Lang::En)
    };
    [
        ("pick-source", PickScene::new(Level::Home, Lang::En)),
        ("pick-source-fr", PickScene::new(Level::Home, Lang::Fr)),
        ("pick-source-30", long(Level::Home)),
        (
            "pick-source-no-server",
            PickScene::new(Level::NoServer, Lang::En),
        ),
        (
            "pick-source-no-server-fr",
            PickScene::new(Level::NoServer, Lang::Fr),
        ),
        ("pick-source-no-server-30", long(Level::NoServer)),
        ("pick-favorites", PickScene::new(Level::Favorites, Lang::En)),
        (
            "pick-favorites-fr",
            PickScene::new(Level::Favorites, Lang::Fr),
        ),
        ("pick-favorites-30", long(Level::Favorites)),
        ("pick-loading", PickScene::new(Level::Loading, Lang::En)),
        ("pick-loading-fr", PickScene::new(Level::Loading, Lang::Fr)),
        ("pick-slow", PickScene::new(Level::Slow, Lang::En)),
        ("pick-slow-fr", PickScene::new(Level::Slow, Lang::Fr)),
        (
            "pick-favorites-network-down",
            PickScene {
                network_down: true,
                ..PickScene::new(Level::Favorites, Lang::En)
            },
        ),
        (
            "pick-source-playlist",
            plays(Plays::CurrentPlaylist, Level::Home, Lang::En),
        ),
        (
            "pick-source-favorite",
            plays(Plays::Favorite, Level::Home, Lang::En),
        ),
        (
            "pick-source-favorite-fr",
            plays(Plays::Favorite, Level::Home, Lang::Fr),
        ),
        (
            "pick-source-favorite-30",
            PickScene {
                plays: Plays::Favorite,
                ..long(Level::Home)
            },
        ),
        (
            "pick-source-favorite-network-down",
            PickScene {
                network_down: true,
                ..plays(Plays::Favorite, Level::Home, Lang::En)
            },
        ),
        (
            "pick-source-unknown",
            plays(Plays::Unknown, Level::Home, Lang::En),
        ),
        (
            "pick-source-unknown-fr",
            plays(Plays::Unknown, Level::Home, Lang::Fr),
        ),
        (
            "pick-source-unknown-30",
            PickScene {
                plays: Plays::Unknown,
                ..long(Level::Home)
            },
        ),
        (
            "pick-source-playlist-no-server",
            plays(Plays::CurrentPlaylist, Level::NoServer, Lang::En),
        ),
    ]
    .into_iter()
    .map(|(name, p)| Scene {
        pick: Some(p),
        ..scene(name, Page::Alarms, editing(p.lang), None)
    })
    .collect()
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
    let list_down = |lang, long_labels| BrowseScene {
        lang,
        long_labels,
        network_down: true,
        ..BrowseScene::new(Level::Albums)
    };
    let end = |lang, long_labels, grid| BrowseScene {
        grid,
        to_end: true,
        ..list_down(lang, long_labels)
    };
    let loading_long = BrowseScene {
        long_labels: true,
        ..BrowseScene::new(Level::Loading)
    };
    [
        ("browse-albums-list-down-end", end(Lang::En, false, false)),
        (
            "browse-albums-list-down-end-fr",
            end(Lang::Fr, false, false),
        ),
        (
            "browse-albums-list-down-end-long",
            end(Lang::En, true, false),
        ),
        ("browse-albums-grid-down-end", end(Lang::En, false, true)),
        ("browse-albums-grid-down-end-fr", end(Lang::Fr, false, true)),
        (
            "browse-albums-grid-down-end-long",
            end(Lang::En, true, true),
        ),
        ("browse-fr", fr_of(Level::Home)),
        ("browse", BrowseScene::new(Level::Home)),
        ("browse-long", BrowseScene::new(Level::HomeLong)),
        ("browse-albums-list", BrowseScene::new(Level::Albums)),
        ("browse-albums-list-fr", fr_of(Level::Albums)),
        (
            "browse-albums-list-long",
            BrowseScene::new(Level::AlbumsLong),
        ),
        ("browse-albums-grid", grid(Level::Albums)),
        (
            "browse-albums-grid-fr",
            BrowseScene {
                lang: Lang::Fr,
                ..grid(Level::Albums)
            },
        ),
        ("browse-grid-long", grid(Level::AlbumsLong)),
        ("browse-loading", BrowseScene::new(Level::Loading)),
        ("browse-loading-fr", fr_of(Level::Loading)),
        ("browse-loading-long", loading_long),
        ("browse-slow", BrowseScene::new(Level::Slow)),
        ("browse-slow-fr", fr_of(Level::Slow)),
        (
            "browse-empty-favorites",
            BrowseScene::new(Level::EmptyFavorites),
        ),
        ("browse-error", BrowseScene::new(Level::ServerError)),
        ("browse-error-fr", fr_of(Level::ServerError)),
        ("browse-refused", BrowseScene::new(Level::Refused)),
        ("browse-refused-fr", fr_of(Level::Refused)),
        ("browse-network-down", down),
        ("browse-network-down-list", list_down(Lang::En, false)),
        ("browse-network-down-fr", list_down(Lang::Fr, false)),
        ("browse-network-down-long", list_down(Lang::En, true)),
    ]
    .into_iter()
    .map(|(name, b)| Scene {
        browse: Some(b),
        ..scene(name, Page::Browse, model.clone(), None)
    })
    .collect()
}

/// The menu of an item, and the banner after one of its keys.
fn sheet_scenes(playing: impl Fn(Lang) -> Model) -> Vec<Scene> {
    use sheet::{Of, SheetScene, State};
    let of = |of, state| SheetScene {
        of,
        ..SheetScene::new(state)
    };
    let fr = |scene| SheetScene {
        lang: Lang::Fr,
        ..scene
    };
    let long = |state| SheetScene {
        long_labels: true,
        ..SheetScene::new(state)
    };
    [
        ("album-menu", of(Of::Row, State::Short)),
        ("album-menu-fr", fr(of(Of::Row, State::Short))),
        ("album-menu-long", long(State::Short)),
        ("album-menu-many", of(Of::Row, State::Many)),
        ("album-menu-many-fr", fr(of(Of::Row, State::Many))),
        ("album-menu-many-end", of(Of::Row, State::ManyEnd)),
        ("album-menu-many-end-fr", fr(of(Of::Row, State::ManyEnd))),
        ("tile-menu", of(Of::Tile, State::Short)),
        ("now-menu", of(Of::Playing, State::Many)),
        ("now-menu-fr", fr(of(Of::Playing, State::Many))),
        ("album-menu-more", of(Of::Known, State::Offered)),
        ("album-menu-more-fr", fr(of(Of::Known, State::Offered))),
        ("album-menu-more-waiting", of(Of::Known, State::MoreWaiting)),
        (
            "album-menu-more-waiting-fr",
            fr(of(Of::Known, State::MoreWaiting)),
        ),
        ("album-menu-more-slow", of(Of::Known, State::MoreSlow)),
        (
            "album-menu-more-slow-fr",
            fr(of(Of::Known, State::MoreSlow)),
        ),
        ("album-menu-more-failed", of(Of::Known, State::MoreFailed)),
        (
            "album-menu-more-failed-fr",
            fr(of(Of::Known, State::MoreFailed)),
        ),
        ("now-menu-more", of(Of::Playing, State::Offered)),
        ("now-menu-more-fr", fr(of(Of::Playing, State::Offered))),
        ("sheet-waiting", of(Of::Row, State::Waiting)),
        ("sheet-waiting-fr", fr(of(Of::Row, State::Waiting))),
        ("sheet-empty", of(Of::Row, State::Empty)),
        ("sheet-empty-fr", fr(of(Of::Row, State::Empty))),
        ("sheet-slow", of(Of::Row, State::Slow)),
        ("sheet-slow-fr", fr(of(Of::Row, State::Slow))),
        ("sheet-unreachable", of(Of::Row, State::NoServer)),
        ("sheet-unreachable-fr", fr(of(Of::Row, State::NoServer))),
        ("sheet-unreachable-long", long(State::NoServer)),
        ("added-to-end", of(Of::Row, State::Added)),
        ("added-to-end-fr", fr(of(Of::Row, State::Added))),
        ("added-to-end-long", long(State::Added)),
        ("action-refused", of(Of::Row, State::Refused)),
    ]
    .into_iter()
    .map(|(name, s)| {
        let page = match s.of {
            Of::Playing => Page::NowPlaying,
            Of::Row | Of::Tile | Of::Known => Page::Browse,
        };
        Scene {
            sheet: Some(s),
            ..scene(name, page, playing(s.lang), Some(Art::Warm))
        }
    })
    .collect()
}

/// The labels of the mockup's +30 % editor screen. The digits stay those of the subset.
fn long_editor() -> EditorData {
    let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| DayPill {
            name: name.into(),
            on: i < 5,
        })
        .collect::<Vec<_>>();
    EditorData {
        open: true,
        title: "Morning alarm".into(),
        ok: "Confirm".into(),
        ok_enabled: true,
        editable: true,
        time: h24(6, 45),
        days_label: "Repeat days".into(),
        days: ModelRc::new(VecModel::from(days)),
        source: "Alarm source".into(),
        source_sub: "Built-in sound, works without network".into(),
        volume: "Alarm volume level".into(),
        volume_sub: "Default volume · 35%".into(),
        alarm_volume: "Volume of this alarm".into(),
        once: "Only once".into(),
        once_on: false,
        delete: "Delete the alarm".into(),
        delete_enabled: true,
        banner: false,
        banner_title: "Music server unreachable".into(),
        banner_sub: "lms.local · trying again in 5 s".into(),
    }
}

/// A time as it is written without a choice.
pub(super) fn h24(hour: u8, minute: u8) -> WrittenTime {
    clock_time(TimeFormat::H24, hour, minute)
}

/// The labels of the mockup's +30 % Alarms screens. The times keep their digits: the 56 px
/// size carries only those.
fn long_alarms(rows: &[(WrittenTime, &str, bool)]) -> AlarmsData {
    let rows: Vec<AlarmRow> = rows
        .iter()
        .map(|(time, label, enabled)| AlarmRow {
            time: time.clone(),
            label: (*label).into(),
            enabled: *enabled,
        })
        .collect();
    AlarmsData {
        title: "Scheduled alarms".into(),
        rows: ModelRc::new(VecModel::from(rows)),
        empty_title: "No alarm set yet".into(),
        empty_text: "Add one to be woken up to music".into(),
        add: "Add a new alarm".into(),
        delete: "Delete now".into(),
        banner: false,
        banner_title: "Music server unreachable".into(),
        banner_sub: "lms.local · trying again in 5 s".into(),
        ..Default::default()
    }
}

/// The labels of the mockup's +30 % menu screen.
fn long_menu() -> MenuData {
    MenuData {
        title: "Main menu".into(),
        clock: "Clock and standby".into(),
        now: "Playing right now".into(),
        queue: "Playback queue".into(),
        browse: "Browse music".into(),
        alarms: "Scheduled alarms".into(),
        settings: "Alarm clock settings".into(),
        turn_off: "Turn the player off".into(),
    }
}

/// A question whose texts are 30 % longer.
fn long_question() -> ConfirmData {
    ConfirmData {
        open: true,
        title: "Delete this alarm for good?".into(),
        detail: "06:45 · Mon, Tue, Wed, Thu, Fri · Radio Nova Classics".into(),
        cancel: "Keep it".into(),
        ok: "Delete now".into(),
        ok_dim: false,
        banner: true,
        banner_title: "Couldn’t do that right now".into(),
        banner_sub: Default::default(),
    }
}

/// The texts of the mockup's +30 % ring screen at 28 px. The 48 px labels stay those of the
/// catalog: that size carries only their glyphs.
fn long_ring(header: &str) -> RingingData {
    RingingData {
        header: header.into(),
        time: h24(6, 42),
        date: "Wednesday, September 30".into(),
        snooze: "Snooze".into(),
        snooze_detail: "9 min · resumes at 06:51 on Radio Nova".into(),
        stop: "Stop".into(),
        stop_detail: "Turns this alarm off for today".into(),
    }
}
