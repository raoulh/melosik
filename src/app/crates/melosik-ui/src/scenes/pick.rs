//! "Pick a source" states over the alarm editor, reached through the screen itself.

use std::rc::Rc;

use melosik_core::{
    ActionKind, BUILT_IN_SOUND, CoverRef, LmsAction, LmsAnswer, LmsFailure, LmsReply, MenuItem,
    MenuPage, UiCommand, UiUpdate,
};
use slint::{Model as _, ModelRc, VecModel};

use super::browse::{Covers, Sink, command, entry};
use crate::browse_screen::BrowseScreen;
use crate::text::Lang;
use crate::{AppWindow, BrowseHome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Home,
    /// Nothing answers: only the built-in sound can be picked.
    NoServer,
    /// The alarm plays one of the favorites.
    Favorites,
    /// The list of the favorites has not answered yet.
    Loading,
    /// Nor when the server is said slow.
    Slow,
}

/// What the alarm plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plays {
    BuiltIn,
    CurrentPlaylist,
    /// A favorite seen in the list since the start.
    Favorite,
    /// A favorite of which only the URL and the name are known.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickScene {
    pub level: Level,
    pub plays: Plays,
    pub lang: Lang,
    pub network_down: bool,
    /// The labels 30 % longer, in English.
    pub long: bool,
}

impl PickScene {
    pub fn new(level: Level, lang: Lang) -> Self {
        Self {
            level,
            plays: Plays::BuiltIn,
            lang,
            network_down: false,
            long: false,
        }
    }
}

fn root() -> MenuPage {
    let go = Some("browselibrary items");
    page(vec![
        entry("favorites", "Favorites", "home", Some("favorites items")),
        entry("radios", "Radios", "home", Some("radios")),
        entry("myMusicPlaylists", "Playlists", "myMusic", go),
        entry("myMusicAlbums", "Albums", "myMusic", go),
        entry("myMusicMusicFolder", "Music Folder", "myMusic", go),
    ])
}

fn page(items: Vec<MenuItem>) -> MenuPage {
    MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    }
}

const FAVORITES: [&str; 7] = [
    "FIP",
    "Radio Nova",
    "Sunday Soul",
    "TSF Jazz",
    "Mezzanine",
    "France Musique",
    "Radio Paradise",
];
const LONG_FAVORITES: [&str; 3] = [
    "Radio Nova, the morning show without any interruption",
    "Sunday Soul and rare groove, the complete selection",
    "TSF Jazz",
];

fn url(i: usize) -> String {
    format!("http://radio.example/{i}")
}

/// Favorites that play, after a folder of them and an entry an alarm cannot play.
fn favorites(names: &[&str]) -> MenuPage {
    let folder = MenuItem {
        text: "Morning radios".into(),
        icon: Some(CoverRef::Artwork("folder".into())),
        actions: vec![(ActionKind::Go, command("favorites items", true))],
        ..MenuItem::default()
    };
    let inert = MenuItem {
        text: "Unavailable service".into(),
        icon: Some(CoverRef::Artwork("inert".into())),
        ..MenuItem::default()
    };
    let radios = names.iter().enumerate().map(|(i, name)| MenuItem {
        text: (*name).to_owned(),
        icon: Some(CoverRef::Artwork(i.to_string())),
        actions: vec![(ActionKind::Play, command("favorites playlist play", false))],
        url: Some(url(i)),
        ..MenuItem::default()
    });
    page([folder, inert].into_iter().chain(radios).collect())
}

/// The +30 % labels of the mockup.
fn long_labels(ui: &AppWindow) {
    let long = [
        (
            "Built-in alarm sound",
            "Works without any network or server",
        ),
        (
            "Current playlist of the player",
            "Whatever happens to be queued when it rings",
        ),
        ("My saved favorites", ""),
        ("Internet radio stations", ""),
        ("Music playlists of the server", ""),
        ("Albums of the whole library", ""),
        ("Folders of the music library", ""),
    ];
    let home: Vec<BrowseHome> = ui
        .get_pick_home()
        .iter()
        .zip(long)
        .map(|(h, (title, subtitle))| BrowseHome {
            title: title.into(),
            subtitle: if h.picked && !h.picks {
                "FIP Radio France, the long name".into()
            } else {
                subtitle.into()
            },
            ..h
        })
        .collect();
    ui.set_pick_home(ModelRc::new(VecModel::from(home)));
    let mut data = ui.get_pick_data();
    if data.home {
        data.title = "Pick a source for this alarm".into();
    } else {
        data.title = "My saved favorites".into();
    }
    data.banner_title = "Music server unreachable".into();
    if !data.current.is_empty() {
        data.current = "Selected now: FIP Radio France".into();
    }
    ui.set_pick_data(data);
}

/// Opens the picker over the editor already on screen and drives it to `scene`.
pub fn show(ui: &AppWindow, scene: PickScene) {
    let sink = Rc::new(Sink::default());
    let covers = Rc::new(Covers {
        missing: Some(CoverRef::Artwork("inert".into())),
    });
    let mut screen = BrowseScreen::picker(scene.lang, sink.clone(), Some(covers));
    screen.attach(ui);
    let radio = |i: usize| Some((url(i), FAVORITES[i].to_owned()));
    let current = match (scene.level, scene.plays) {
        (Level::Favorites, _) => radio(1),
        (_, Plays::BuiltIn) => Some((BUILT_IN_SOUND.to_owned(), "Built-in sound".to_owned())),
        (_, Plays::CurrentPlaylist) => None,
        (_, Plays::Favorite | Plays::Unknown) => radio(0),
    };
    screen.pick_for(ui, current);
    ui.set_picking(true);
    let names: &[&str] = if scene.long {
        &LONG_FAVORITES
    } else {
        &FAVORITES
    };
    let mut done = 0;
    let mut settle = |screen: &mut BrowseScreen| {
        while sink.sent.borrow().len() > done {
            let sent = sink.sent.borrow()[done].clone();
            done += 1;
            let UiCommand::Lms(request) = &sent else {
                continue;
            };
            let menu = match &request.action {
                LmsAction::RootMenu { .. } => root(),
                _ => favorites(names),
            };
            if matches!(scene.level, Level::Loading | Level::Slow)
                && !matches!(request.action, LmsAction::RootMenu { .. })
            {
                continue;
            }
            let answer = LmsAnswer {
                ticket: request.ticket,
                result: match scene.level {
                    Level::NoServer => Err(LmsFailure::NotConnected),
                    Level::Home | Level::Favorites | Level::Loading | Level::Slow => {
                        Ok(LmsReply::Menu(menu))
                    }
                },
            };
            // A picker plays nothing, so no page follows its answers.
            let _ = screen.answer(ui, answer);
        }
    };
    screen.set_server(ui, scene.lang.unreachable_host("lms.local", 5));
    settle(&mut screen);
    let list = matches!(scene.level, Level::Favorites | Level::Loading | Level::Slow);
    if list || scene.plays == Plays::Favorite {
        screen.open_home(ui, 2);
        settle(&mut screen);
        screen.scrolled(ui, 0, 24);
    }
    if scene.level != Level::Favorites && scene.plays == Plays::Favorite {
        screen.back(ui);
    }
    if scene.level == Level::Slow {
        screen.slow(ui);
    }
    if scene.network_down {
        screen.apply(ui, &UiUpdate::Network(false));
    }
    if scene.long {
        long_labels(ui);
    }
}
