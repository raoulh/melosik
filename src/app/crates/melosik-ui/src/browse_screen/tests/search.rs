//! The search with its keyboard, wired as in the binary.

use melosik_core::{Found, MenuInput, RecentSearch, SearchCategory, TAGGED_INPUT, day_number};

use super::*;
use crate::keyboard::keys::Key;

const SECOND: Duration = Duration::from_secs(1);

/// The row of the home and that of the radios used here.
const HOME_ROW: i32 = 3;
const RADIOS_ROW: i32 = 1;

struct Search {
    rig: Rig,
    model: Rc<RefCell<Model>>,
}

impl std::ops::Deref for Search {
    type Target = Rig;

    fn deref(&self) -> &Rig {
        &self.rig
    }
}

impl Search {
    /// On the page of the field, opened from the home.
    fn new() -> Self {
        let rig = Rig::new();
        let model = Rc::new(RefCell::new(Model::new(Lang::En, "")));
        crate::wire_commands(&rig.ui, model.clone(), rig.sink.clone(), || Duration::ZERO);
        let search = Self { rig, model };
        search.home();
        search.ui.invoke_browse_open_home(HOME_ROW);
        search
    }

    /// Opens the keyboard on the field; the text it starts with.
    fn field(&self) -> String {
        self.ui.invoke_browse_field();
        self.on_keyboard()
    }

    fn on_keyboard(&self) -> String {
        assert_eq!(self.ui.get_page(), Page::Search);
        self.ui.invoke_end_slide();
        let model = self.model.borrow();
        model.keyboard().unwrap().field().text().to_owned()
    }

    fn press(&self, key: Key) {
        let keys = self.model.borrow().keyboard().unwrap().keys(Lang::En);
        let index = keys.iter().position(|spot| spot.key == key).unwrap();
        self.ui.invoke_keyboard_typed(index.try_into().unwrap());
    }

    fn typed(&self, words: &str) {
        for c in words.chars() {
            self.press(Key::Char(c));
        }
        self.press(Key::Send);
        assert_eq!(self.ui.get_page(), Page::Browse);
        self.ui.invoke_end_slide();
    }

    fn close(&self) {
        self.ui.invoke_back();
        assert_eq!(self.ui.get_page(), Page::Browse);
        self.ui.invoke_end_slide();
    }

    fn sent(&self) -> usize {
        self.sink.sent.borrow().len()
    }

    /// The count awaited: what it counts and for which words.
    fn counting(&self) -> (SearchCategory, String) {
        match self.last() {
            UiCommand::Lms(request) => match request.action {
                LmsAction::Found { category, words } => (category, words.to_string()),
                other => panic!("not a count: {other:?}"),
            },
            other => panic!("not an LMS request: {other:?}"),
        }
    }

    fn count(&self, count: u32, first: &str) {
        let first = (count > 0).then(|| first.to_owned());
        self.reply(&self.last(), Ok(LmsReply::Found(Found { count, first })));
    }

    fn found(&self) -> Vec<(String, String)> {
        let rows = self.ui.get_browse_searches();
        rows.iter()
            .map(|row| (row.title.into(), row.detail.into()))
            .collect()
    }

    fn shown(&self) -> (String, String) {
        let data = self.data();
        assert!(data.field);
        (data.field_words.into(), data.state_title.into())
    }

    fn past(&self, searches: &[(&str, i64)]) {
        let searches = searches
            .iter()
            .map(|(words, day)| RecentSearch {
                words: (*words).into(),
                day: *day,
            })
            .collect();
        self.screens.apply(&self.ui, &UiUpdate::Searches(searches));
    }

    fn connected(&self) {
        let connected = UiUpdate::Connection(ConnectionState::Connected {
            version: "9".into(),
        });
        self.screens.apply(&self.ui, &connected);
    }
}

fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(a, b)| ((*a).into(), (*b).into()))
        .collect()
}

/// A radio menu whose second row asks for a text, `min_len` characters at least.
fn with_input(min_len: u32) -> MenuPage {
    let mut rows = page(0, 3);
    rows.items[1] = MenuItem {
        text: "Search TuneIn".into(),
        input: Some(MenuInput {
            min_len,
            ..MenuInput::default()
        }),
        actions: vec![(
            ActionKind::Go,
            command("search items", &[("search", TAGGED_INPUT)], true),
        )],
        ..MenuItem::default()
    };
    rows
}

#[test]
fn a_search_from_the_home_shows_each_count_as_it_comes() {
    let s = Search::new();
    let data = s.data();
    assert!(data.field && !data.can_toggle && !data.home);
    assert_eq!((&*data.field_words, &*data.field_hint), ("", "Search…"));
    assert_eq!(data.state, BrowseState::Ready);
    let before = s.sent();
    assert_eq!(s.field(), "");
    assert_eq!(s.sent(), before, "nothing is asked to type");
    s.typed("daft");
    assert_eq!(s.shown(), ("daft".into(), "Searching…".into()));
    assert_eq!(s.data().state, BrowseState::Loading);
    let sent = s.sink.sent.borrow()[before..].to_vec();
    assert_eq!(sent.len(), 2, "the search to keep, then one count");
    assert_eq!(sent[0], UiCommand::Searched("daft".into()));
    assert_eq!(s.counting(), (SearchCategory::Artists, "daft".into()));

    s.count(1, "Daft Punk");
    let mut rows = vec![("Artists", "1 result: Daft Punk")];
    assert_eq!(s.found(), pairs(&rows));
    assert_eq!(s.data().state, BrowseState::Ready);
    assert_eq!(s.counting().0, SearchCategory::Albums);
    s.count(4, "Discovery");
    rows.push(("Albums", "4 results"));
    assert_eq!(s.found(), pairs(&rows));
    s.count(0, "");
    assert_eq!(s.found(), pairs(&rows), "none found is not listed");
    assert_eq!(s.counting().0, SearchCategory::Playlists);
    let asked = s.sent();
    s.count(1, "Daft mix");
    rows.push(("Playlists", "1 result"));
    assert_eq!(s.found(), pairs(&rows));
    assert_eq!(s.sent(), asked, "all is counted");
}

#[test]
fn back_goes_from_a_list_to_the_results_the_field_then_the_home() {
    let s = Search::new();
    s.field();
    s.typed("daft");
    for _ in SearchCategory::ALL {
        s.count(300, "Daft");
    }
    s.ui.invoke_browse_open_search(1);
    s.settle(3, &|start| page(start, 300));
    let data = s.data();
    assert!(!data.field);
    assert_eq!((&*data.title, data.state), ("Albums", BrowseState::Ready));
    assert_eq!(data.total, 300);
    let sent = s.sent();
    s.ui.invoke_browse_back();
    assert_eq!(s.shown().0, "daft");
    assert_eq!(s.found().len(), 4);
    s.ui.invoke_browse_back();
    assert_eq!(s.shown().0, "daft", "the field keeps the last search");
    assert!(s.found().is_empty());
    assert_eq!(s.sent(), sent, "nothing is counted again");
    s.ui.invoke_browse_back();
    assert!(s.data().home);
}

#[test]
fn past_searches_stand_under_the_field_and_are_done_again() {
    let s = Search::new();
    let today = day_number(2026, 11, 19);
    s.screens.set_today(&s.ui, today);
    assert!(s.found().is_empty());
    s.past(&[
        ("nova", today),
        ("daft", today - 1),
        ("abbey road", today - 3),
        ("coltrane", today - 7),
    ]);
    let told = [
        ("nova", ""),
        ("daft", "Yesterday"),
        ("abbey road", "Monday"),
        ("coltrane", "12 November"),
    ];
    assert_eq!(s.found(), pairs(&told));

    // Midnight goes by, then the clock is set back.
    s.screens.set_today(&s.ui, today + 1);
    assert_eq!(s.found()[0].1, "Yesterday");
    s.screens.set_today(&s.ui, today - 1);
    assert_eq!(s.found()[1].1, "");
    assert_eq!(s.found()[0].1, "19 November", "a day still to come");

    s.ui.invoke_browse_open_search(1);
    assert_eq!(s.shown(), ("daft".into(), "Searching…".into()));
    assert_eq!(s.counting(), (SearchCategory::Artists, "daft".into()));
    assert!(s.found().is_empty(), "no past search under the results");
    s.ui.invoke_browse_open_search(7);
    s.ui.invoke_browse_open_search(-1);
    assert_eq!(s.shown().0, "daft");
}

#[test]
fn the_keyboard_closed_gives_the_results_back() {
    let s = Search::new();
    s.field();
    s.typed("daft");
    s.count(2, "Daft Punk");
    let left = s.last();
    assert_eq!(s.field(), "daft");
    let taken = UiCommand::Drop(ticket(&left));
    assert_eq!(s.last(), taken, "nothing is awaited while typing");
    s.press(Key::Char('x'));
    s.close();
    assert_eq!(s.shown().0, "daft", "what was typed is dropped");
    assert_eq!(s.found(), pairs(&[("Artists", "2 results")]));
    assert_eq!(s.counting(), (SearchCategory::Albums, "daft".into()));
}

#[test]
fn a_long_search_is_split_before_the_icon_of_its_field() {
    let s = Search::new();
    s.field();
    while s.ui.get_keyboard_field().lines == 1 {
        for key in [Key::Char('a'), Key::Char('b'), Key::Char(' ')] {
            s.press(key);
        }
    }
    let first = s.ui.get_keyboard_field().first;
    let drawn = s.ui.invoke_text_width(first.clone());
    let theme = s.ui.global::<Theme>();
    let room = theme.get_kb_field_eye_w() - 2.0 * theme.get_kb_field_pad();
    assert!(drawn <= room, "{first:?} is {drawn} wide in {room}");
}

#[test]
fn the_second_of_two_searches_is_the_one_shown() {
    let s = Search::new();
    s.field();
    s.typed("daft");
    let first = s.last();
    s.field();
    s.typed(" punk");
    assert_eq!(s.counting(), (SearchCategory::Artists, "daft punk".into()));
    let late = Found {
        count: 9,
        first: None,
    };
    s.reply(&first, Ok(LmsReply::Found(late)));
    assert_eq!(s.shown(), ("daft punk".into(), "Searching…".into()));
    assert!(s.found().is_empty());
    for _ in SearchCategory::ALL {
        s.count(0, "");
    }
    let data = s.data();
    assert_eq!(data.state, BrowseState::Empty);
    assert_eq!(&*data.state_title, "No result");
    assert_eq!(&*data.state_sub, "Touch the field to correct");
    s.ui.invoke_browse_back();
    s.ui.invoke_browse_back();
    assert!(s.data().home, "one page of results, not two");
}

#[test]
fn a_slow_search_says_so_and_left_asks_no_more() {
    let s = Search::new();
    s.field();
    s.typed("daft");
    let slow = s.last();
    crate::render::advance_clock(SECOND * 2);
    assert_eq!(&*s.data().state_sub, "");
    crate::render::advance_clock(SECOND * 2);
    let data = s.data();
    assert_eq!(&*data.state_title, "Searching…");
    assert_eq!(&*data.state_sub, "The server is slow to answer");
    s.ui.invoke_browse_back();
    assert_eq!(s.last(), UiCommand::Drop(ticket(&slow)));
    let sent = s.sent();
    let late = Found {
        count: 9,
        first: None,
    };
    s.reply(&slow, Ok(LmsReply::Found(late)));
    assert_eq!(s.sent(), sent, "no count follows");
    assert!(s.found().is_empty());
}

#[test]
fn a_server_lost_keeps_the_words_at_every_step() {
    let s = Search::new();
    // While the text is typed.
    s.field();
    s.press(Key::Char('d'));
    s.screens
        .apply(&s.ui, &UiUpdate::Connection(ConnectionState::Disconnected));
    s.typed("aft");
    // While it is searched.
    s.reply(&s.last(), Err(LmsFailure::NotConnected));
    let data = s.data();
    assert_eq!(data.state, BrowseState::Error);
    assert_eq!(&*data.state_title, "Server unreachable");
    assert_eq!((&*data.state_action, &*data.field_words), ("Retry", "daft"));
    assert_eq!(s.field(), "daft");
    s.close();
    assert_eq!(s.shown().1, "Server unreachable");
    s.ui.invoke_browse_retry();
    assert_eq!(s.counting(), (SearchCategory::Artists, "daft".into()));
    s.count(1, "Daft Punk");
    // Once a part is there.
    s.reply(&s.last(), Err(LmsFailure::NotConnected));
    assert_eq!(s.found(), pairs(&[("Artists", "1 result: Daft Punk")]));
    assert!(s.data().banner);
    s.connected();
    assert!(!s.data().banner);
    assert_eq!(s.counting(), (SearchCategory::Albums, "daft".into()));
}

#[test]
fn a_refused_search_is_told_with_its_words() {
    let s = Search::new();
    s.field();
    s.typed("daft");
    s.reply(&s.last(), Err(LmsFailure::Failed("no".into())));
    assert_eq!(s.shown(), ("daft".into(), "Couldn’t load this list".into()));
    assert_eq!(s.data().state, BrowseState::Error);
}

#[test]
fn a_row_with_an_input_leads_to_the_results_of_its_menu() {
    let s = Search::new();
    s.ui.invoke_browse_back();
    s.ui.invoke_browse_open_home(RADIOS_ROW);
    s.settle(3, &|_| with_input(2));
    assert!(s.rows()[1].available && s.rows()[1].opens);
    s.ui.invoke_browse_open(1);
    let data = s.data();
    assert!(data.field);
    assert_eq!(&*data.field_hint, "Search TuneIn");
    s.past(&[("a", 0), ("jazz é", 0)]);

    // A past search too short for this server is typed on.
    let sent = s.sent();
    s.ui.invoke_browse_open_search(0);
    assert_eq!(s.on_keyboard(), "a");
    assert_eq!(s.sent(), sent);
    s.press(Key::Send);
    assert_eq!(s.ui.get_page(), Page::Search, "still too short");
    s.close();

    s.ui.invoke_browse_open_search(1);
    let UiCommand::Lms(request) = s.last() else {
        panic!("not a menu: {:?}", s.last());
    };
    let LmsAction::Menu { input, .. } = request.action else {
        panic!("not a menu: {:?}", request.action);
    };
    assert_eq!(input, Some("jazz é".into()));
    assert_eq!(s.shown(), ("jazz é".into(), "Searching…".into()));
    s.reply(&s.last(), Ok(LmsReply::Menu(page(0, 3))));
    assert!(s.data().field, "the field stays above the results");
    assert_eq!(s.rows().len(), 3);
    s.ui.invoke_browse_back();
    assert_eq!(s.found().len(), 2, "the page of the field");
    s.ui.invoke_browse_back();
    assert_eq!(&*s.data().title, "Radios");
    assert_eq!(&*s.rows()[1].title, "Search TuneIn");
}

#[test]
fn the_field_stays_above_results_that_scroll_and_keep_their_place() {
    for (width, height) in SIZES {
        let at = format!("{width}x{height}");
        let screen = Sized::new(width, height);
        let rig = &screen.rig;
        let model = Rc::new(RefCell::new(Model::new(Lang::En, "")));
        crate::wire_commands(&rig.ui, model, rig.sink.clone(), || Duration::ZERO);
        rig.home();
        rig.ui.invoke_browse_open_home(RADIOS_ROW);
        rig.settle(3, &|_| with_input(0));
        rig.ui.invoke_browse_open(1);
        rig.ui.invoke_browse_field();
        rig.ui.invoke_end_slide();
        rig.ui.invoke_search_sent("jazz".into());
        rig.ui.invoke_end_slide();
        rig.settle(3, &|start| numbered(start, 30));
        screen.draw();
        screen.scroll(20_000.0);
        let last = || screen.station_at(300.0, BOTTOM - 3.0 - 2.0);
        assert_eq!(last(), Some(29), "{at}");

        screen.tap(400.0, 44.0);
        assert_eq!(rig.ui.get_page(), Page::Search, "{at}");
        rig.ui.invoke_end_slide();
        screen.draw();
        rig.ui.invoke_back();
        rig.ui.invoke_end_slide();
        screen.draw();
        assert_eq!(last(), Some(29), "{at}");

        screen.scroll(-150.0);
        crate::render::advance_clock(SECOND * 2);
        let left = screen.draw();
        screen.tap(400.0, 44.0);
        rig.ui.invoke_end_slide();
        rig.ui.invoke_keyboard_typed(0);
        assert!(screen.draw().pixels != left.pixels, "{at}");
        rig.ui.invoke_back();
        rig.ui.invoke_end_slide();
        assert!(screen.draw().pixels == left.pixels, "{at}: moved");
    }
}

#[test]
fn the_results_of_a_strip_keep_their_place_under_the_keyboard() {
    for size in crate::scenes::strip::STRIP_SIZES {
        let rig = Rig::new();
        let model = Rc::new(RefCell::new(Model::new(Lang::En, "")));
        crate::wire_commands(&rig.ui, model, rig.sink.clone(), || Duration::ZERO);
        let info = crate::ScreenInfo {
            width_px: size.0,
            height_px: size.1,
            diagonal_mm: None,
        };
        crate::set_screen(&rig.ui, info, None);
        rig.home();
        rig.ui.invoke_browse_open_home(RADIOS_ROW);
        rig.settle(3, &|_| with_input(0));
        rig.ui.invoke_browse_open(1);
        rig.ui.invoke_browse_field();
        rig.ui.invoke_end_slide();
        rig.ui.invoke_search_sent("jazz".into());
        rig.ui.invoke_end_slide();
        rig.settle(3, &|start| numbered(start, 30));
        let screen = Sized { rig, size };
        let ui = &screen.rig.ui;
        let unit = size.1 as f32 / 594.0;
        let finger = |path: &[(f32, f32)]| {
            let path: Vec<_> = path.iter().map(|(x, y)| (x * unit, y * unit)).collect();
            crate::tests::delete::finger(ui, 100, &path);
            crate::render::advance_clock(SECOND * 2);
        };
        let top = screen.draw();
        for column in [300.0, 594.0 * size.0 as f32 / size.1 as f32 - 300.0] {
            // Not on the edge of a row: it is its place that comes back, not its number.
            finger(&[(column, 500.0), (column, 337.0), (column, 337.0)]);
            let left = screen.draw();
            assert!(left.pixels != top.pixels, "{size:?}: not scrolled");
            finger(&[(400.0, 44.0)]);
            assert_eq!(ui.get_page(), Page::Search, "{size:?}");
            ui.invoke_end_slide();
            ui.invoke_keyboard_typed(0);
            assert!(screen.draw().pixels != left.pixels, "{size:?}");
            ui.invoke_back();
            ui.invoke_end_slide();
            assert!(screen.draw().pixels == left.pixels, "{size:?}: moved");
        }
    }
}

#[test]
fn a_list_of_a_strip_keeps_its_place_under_the_search_of_its_header() {
    for size in crate::scenes::strip::STRIP_SIZES {
        let rig = Rig::new();
        let model = Rc::new(RefCell::new(Model::new(Lang::En, "")));
        crate::wire_commands(&rig.ui, model, rig.sink.clone(), || Duration::ZERO);
        let info = crate::ScreenInfo {
            width_px: size.0,
            height_px: size.1,
            diagonal_mm: None,
        };
        crate::set_screen(&rig.ui, info, None);
        rig.home();
        rig.ui.invoke_browse_open_home(RADIOS_ROW);
        rig.settle(3, &|start| numbered(start, 30));
        rig.ui.invoke_end_slide();
        let screen = Sized { rig, size };
        let ui = &screen.rig.ui;
        let unit = size.1 as f32 / 594.0;
        let finger = |path: &[(f32, f32)]| {
            let path: Vec<_> = path.iter().map(|(x, y)| (x * unit, y * unit)).collect();
            crate::tests::delete::finger(ui, 100, &path);
            crate::render::advance_clock(SECOND * 2);
        };
        let top = screen.draw();
        // Not on the edge of a row: it is its place that comes back, not its number.
        finger(&[(300.0, 500.0), (300.0, 337.0), (300.0, 337.0)]);
        let left = screen.draw();
        assert!(left.pixels != top.pixels, "{size:?}: not scrolled");
        assert!(!screen.rig.data().field, "{size:?}");
        let canvas = size.0 as f32 / unit;
        finger(&[(canvas - 16.0 - 88.0 * 1.5, 44.0)]);
        ui.invoke_end_slide();
        assert!(screen.rig.data().field, "{size:?}: no search");
        assert!(screen.draw().pixels != left.pixels, "{size:?}");
        finger(&[(44.0, 44.0)]);
        assert!(!screen.rig.data().field, "{size:?}: still searching");
        assert!(screen.draw().pixels == left.pixels, "{size:?}: moved");
    }
}

#[test]
fn another_list_shown_while_one_is_slow_waits_from_its_own_start() {
    let rig = Rig::new();
    rig.home();
    rig.ui.invoke_browse_open_home(RADIOS_ROW);
    crate::render::advance_clock(SECOND * 4);
    assert_eq!(rig.data().state_sub, "The server is slow to answer");
    let other = command("albums", &[], true);
    rig.screen
        .borrow_mut()
        .open_list(&rig.ui, "Albums".into(), &other);
    assert_eq!(rig.data().state_sub, "Loading…");
    crate::render::advance_clock(SECOND * 2);
    assert_eq!(rig.data().state_sub, "Loading…");
    crate::render::advance_clock(SECOND * 2);
    assert_eq!(rig.data().state_sub, "The server is slow to answer");
}

#[test]
fn a_search_only_noted_is_dropped_without_a_word() {
    let s = Search::new();
    s.ui.invoke_browse_back();
    s.ui.invoke_end_slide();
    s.ui.invoke_browse_open_home(RADIOS_ROW);
    s.settle(3, &|_| with_input(0));
    s.ui.invoke_browse_open(0);
    let play = s.last();
    s.ui.invoke_browse_open(1);
    s.field();
    s.sink.no_room_for_notes.set(true);
    s.typed("daft");
    s.settle(3, &|_| with_input(0));
    assert_eq!(s.data().banner_title, "", "no word of the note dropped");
    s.reply(&play, Ok(LmsReply::Done));
    assert_eq!(
        s.ui.get_page(),
        Page::NowPlaying,
        "the play is still awaited"
    );
}

#[test]
fn a_search_that_cannot_be_asked_is_told() {
    let s = Search::new();
    s.field();
    s.sink.full.set(true);
    s.typed("daft");
    assert_eq!(s.data().state, BrowseState::Error);
}
