//! The search page and what a search finds, reached through the Browse screen itself.

use std::rc::Rc;

use melosik_core::{
    ActionKind, Found, INPUT, LmsAction, LmsFailure, LmsReply, MenuInput, MenuItem, MenuPage,
    RecentSearch, SearchCategory, UiUpdate, Words, day_number,
};

use super::browse::{Covers, Sink, albums, command, entry, reply, root};
use super::{Model, Scene, scene};
use crate::browse_screen::{BrowseScreen, KEYBOARD_RECENTS, recent_row, wire_browse};
use crate::keyboard::keys::{Key, KeyPage};
use crate::keyboard::{FieldKind, Keyboard};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::text::Lang;
use crate::{AppWindow, Page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The field alone, before any search.
    FirstUse,
    Recent,
    Searching,
    Slow,
    Found,
    /// One of the categories found, opened.
    Category,
    NoResult,
    ServerLost,
    Refused,
    /// The rows of a menu of the server that each take a search.
    Menu,
    /// The page such a row opens.
    MenuField,
    MenuResults,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchScene {
    pub state: State,
    pub lang: Lang,
    /// Words longer than the field and the rows.
    pub long: bool,
}

const LONG: &str = "the dark side of the moon live at wembley 1974 remastered";

fn today() -> i64 {
    day_number(2026, 11, 19)
}

fn recent(long: bool) -> Vec<RecentSearch> {
    let day = |month, day| day_number(2026, month, day);
    [
        (if long { LONG } else { "daft" }, day(11, 18)),
        ("miles davis", day(11, 16)),
        ("nova", day(11, 16)),
        ("abbey road", day(11, 12)),
        ("coltrane", day(11, 2)),
    ]
    .map(|(words, day)| RecentSearch {
        words: Words::from(words),
        day,
    })
    .to_vec()
}

/// The menu of the server with the row "Search" in its library.
fn library(lang: Lang) -> MenuPage {
    let title = match lang {
        Lang::En => "Search",
        Lang::Fr => "Rechercher",
    };
    let mut menu = root();
    menu.items
        .push(entry("myMusicSearch", title, "myMusic", Some("mymusic")));
    menu.total += 1;
    menu
}

/// The rows of "Search" in the library of the server.
fn inputs(lang: Lang) -> MenuPage {
    let titles = match lang {
        Lang::En => ["Artists", "Albums", "Songs", "Playlists"],
        Lang::Fr => ["Artistes", "Albums", "Morceaux", "Listes de lecture"],
    };
    let mut go = command("browselibrary items", true);
    go.params.push(("search".to_owned(), INPUT.to_owned()));
    let items: Vec<MenuItem> = titles
        .into_iter()
        .map(|title| MenuItem {
            text: title.to_owned(),
            input: Some(MenuInput::default()),
            actions: vec![(ActionKind::Go, go.clone())],
            ..MenuItem::default()
        })
        .collect();
    MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    }
}

impl SearchScene {
    fn answer(self, action: &LmsAction) -> Option<Result<LmsReply, LmsFailure>> {
        match (action, self.state) {
            (LmsAction::RootMenu { .. }, _) => Some(Ok(LmsReply::Menu(library(self.lang)))),
            (LmsAction::Found { category, .. }, state) => match state {
                State::Searching | State::Slow => None,
                State::ServerLost => Some(Err(LmsFailure::NotConnected)),
                State::Refused => Some(Err(LmsFailure::Failed("table locked".into()))),
                state => {
                    let count = match category {
                        _ if state == State::NoResult => 0,
                        SearchCategory::Artists | SearchCategory::Playlists => 1,
                        SearchCategory::Albums => 4,
                        SearchCategory::Tracks => 31,
                    };
                    Some(Ok(LmsReply::Found(Found {
                        count,
                        first: (count > 0).then(|| "Daft Punk".to_owned()),
                    })))
                }
            },
            (
                LmsAction::Menu { input: None, .. },
                State::Menu | State::MenuField | State::MenuResults,
            ) => Some(Ok(LmsReply::Menu(inputs(self.lang)))),
            (LmsAction::Menu { start, .. }, _) => {
                Some(Ok(LmsReply::Menu(albums(*start, 4, false))))
            }
            _ => None,
        }
    }

    fn words(self) -> &'static str {
        match self.state {
            _ if self.long => LONG,
            State::NoResult => "dfat",
            _ => "daft",
        }
    }
}

/// Drives a fresh Browse screen to `scene` on a window already showing the Browse page.
pub fn show(ui: &AppWindow, scene: SearchScene) {
    let sink = Rc::new(Sink::default());
    let covers = Rc::new(Covers { missing: None });
    let screen = wire_browse(
        ui,
        BrowseScreen::new(scene.lang, sink.clone(), Some(covers)),
    );
    let queue = wire_queue(ui, QueueScreen::new(scene.lang, sink.clone(), None));
    let screens = crate::wire_pages(ui, screen.clone(), queue);
    let settle = || reply(&screens, ui, &sink, &|action| scene.answer(action));
    ui.invoke_page_shown(Page::Browse);
    screen
        .borrow_mut()
        .set_server(ui, scene.lang.unreachable_host("lms.local", 5));
    screens.set_today(ui, today());
    settle();
    // The menu that takes searches is the last row of the library, the field of the home at its last one.
    if matches!(
        scene.state,
        State::Menu | State::MenuField | State::MenuResults
    ) {
        ui.invoke_browse_open_home(0);
        ui.invoke_browse_open(1);
        settle();
        if scene.state != State::Menu {
            ui.invoke_browse_open(1);
        }
    } else {
        ui.invoke_browse_open_home(3);
    }
    if scene.state != State::FirstUse {
        let recent = UiUpdate::Searches(recent(scene.long));
        screen.borrow_mut().apply(ui, &recent);
    }
    if !matches!(
        scene.state,
        State::FirstUse | State::Recent | State::Menu | State::MenuField
    ) {
        // The keyboard hands its words over and leaves; here it never opened.
        ui.on_back(|| {});
        ui.invoke_search_sent(scene.words().into());
        settle();
    }
    if scene.state == State::Category {
        ui.invoke_browse_open_search(1);
        settle();
    }
    ui.invoke_browse_scrolled(0, 24);
    match scene.state {
        State::Slow => ui.invoke_browse_slow(),
        // A capture settles for longer than the wait before the server is said slow.
        State::Searching => ui.on_browse_slow(|| {}),
        _ => {}
    }
}

pub(super) fn all(playing: impl Fn(Lang) -> Model) -> Vec<Scene> {
    let of = |state| SearchScene {
        state,
        lang: Lang::En,
        long: false,
    };
    let fr = |state| SearchScene {
        lang: Lang::Fr,
        ..of(state)
    };
    let long = |state| SearchScene {
        long: true,
        ..of(state)
    };
    let mut scenes: Vec<Scene> = [
        ("search", of(State::Recent)),
        ("search-fr", fr(State::Recent)),
        ("search-long", long(State::Recent)),
        ("search-first", of(State::FirstUse)),
        ("search-first-fr", fr(State::FirstUse)),
        ("search-wait", of(State::Searching)),
        ("search-wait-fr", fr(State::Searching)),
        ("search-slow", of(State::Slow)),
        ("search-slow-fr", fr(State::Slow)),
        ("search-found", of(State::Found)),
        ("search-found-fr", fr(State::Found)),
        ("search-found-long", long(State::Found)),
        ("search-category", of(State::Category)),
        ("search-category-fr", fr(State::Category)),
        ("search-none", of(State::NoResult)),
        ("search-none-fr", fr(State::NoResult)),
        ("search-lost", of(State::ServerLost)),
        ("search-lost-fr", fr(State::ServerLost)),
        ("search-refused", of(State::Refused)),
        ("search-refused-fr", fr(State::Refused)),
        ("search-menu", of(State::Menu)),
        ("search-menu-fr", fr(State::Menu)),
        ("search-menu-field", of(State::MenuField)),
        ("search-menu-field-fr", fr(State::MenuField)),
        ("search-menu-found", of(State::MenuResults)),
        ("search-menu-found-fr", fr(State::MenuResults)),
    ]
    .into_iter()
    .map(|(name, search)| Scene {
        search: Some(search),
        ..scene(name, Page::Browse, playing(search.lang), None)
    })
    .collect();
    scenes.extend(typing());
    scenes
}

fn typing() -> Vec<Scene> {
    use Lang::{En, Fr};
    let words = |text: &str| Keyboard::new(FieldKind::Search { min_len: 0 }, text);
    let mut digits = words("blink");
    digits.press(Key::Page(KeyPage::Digits));
    [
        ("search-keyboard", En, words("daft"), recent(false)),
        ("search-keyboard-fr", Fr, words("daft"), recent(false)),
        ("search-keyboard-empty", En, words(""), recent(false)),
        ("search-keyboard-empty-fr", Fr, words(""), recent(false)),
        // The first search of all.
        ("search-keyboard-digits", En, digits, Vec::new()),
        ("search-keyboard-long", En, words(LONG), recent(true)),
    ]
    .into_iter()
    .map(|(name, lang, keyboard, recent)| {
        let recents = recent.iter().take(KEYBOARD_RECENTS);
        let recents = recents.map(|s| recent_row(lang, s, today())).collect();
        let scene = super::keyboard::field(name, lang, keyboard);
        Scene {
            page: Page::Search,
            ..super::keyboard::with_recents(scene, recents)
        }
    })
    .collect()
}
