//! What stands over the rows of an opened album, playlist or folder.

use melosik_core::{ConnectionState, Durations, Lane, Language, OpenedKind, SettingsView};

use super::*;
use crate::{ListAct, ListHead};

mod strip;

/// SPEC heights in the square: the header and the row of keys over the first line.
const COVERED: f32 = 278.0;
const LIST_TOP: f32 = 96.0;

impl Sized {
    /// Where the list starts, and how much of it scrolls over the first line.
    fn list_top(&self) -> (f32, f32) {
        if self.beside() {
            (self.rows_top(), 0.0)
        } else {
            (LIST_TOP, COVERED)
        }
    }
}

fn cover() -> CoverRef {
    CoverRef::Artwork("head".into())
}

/// The row of a list that plays as a whole.
fn row(kind: OpenedKind, covered: bool) -> MenuItem {
    let (text, mode, id) = match kind {
        OpenedKind::Album => ("Glass Harbour\nNils Vagen", "tracks", "album_id"),
        OpenedKind::Playlist => ("Sunday", "playlistTracks", "playlist_id"),
        OpenedKind::Folder => ("Live 1998", "bmf", "folder_id"),
    };
    let whole = |cmd| command("playlistcontrol", &[("cmd", cmd), (id, "7")], false);
    MenuItem {
        text: text.into(),
        icon: covered.then(cover),
        actions: vec![
            (
                ActionKind::Go,
                command("browselibrary items", &[("mode", mode), (id, "7")], true),
            ),
            (ActionKind::Play, whole("load")),
            (ActionKind::Add, whole("add")),
        ],
        ..MenuItem::default()
    }
}

/// The tracks of an opened list, told apart by their play command.
fn tracks(start: u32, total: u32) -> MenuPage {
    let mut level = numbered(start, total);
    for item in &mut level.items {
        item.track = true;
    }
    level
}

fn param<'a>(cmd: &'a UiCommand, key: &str) -> Option<&'a str> {
    match cmd {
        UiCommand::Lms(request) => match &request.action {
            LmsAction::Menu { command, .. } => command
                .params
                .iter()
                .find(|p| p.0 == key)
                .map(|p| p.1.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn head(rig: &Rig) -> ListHead {
    rig.ui.get_browse_head()
}

impl Rig {
    /// Taps the row of the list, which is not read yet.
    fn opening(&self, row: MenuItem) -> UiCommand {
        self.home();
        self.ui.invoke_browse_open_home(1);
        self.settle(3, &|_| MenuPage {
            items: vec![row.clone()],
            ..page(0, 1)
        });
        self.ui.invoke_browse_open(0);
        self.last()
    }

    fn opened(&self, row: MenuItem, level: MenuPage) {
        let asked = self.opening(row);
        self.reply(&asked, Ok(LmsReply::Menu(level)));
    }
}

impl Sized {
    /// Answers the pages asked: the row, the list it opens, and what a row of it opens.
    fn serve_opened(&self, row: &MenuItem, list: &dyn Fn(u32) -> MenuPage) {
        let mut done = 0;
        loop {
            self.draw();
            let sent = self.rig.sink.sent.borrow()[done..].to_vec();
            if sent.is_empty() {
                return;
            }
            done += sent.len();
            for cmd in sent {
                let UiCommand::Lms(request) = &cmd else {
                    continue;
                };
                let LmsAction::Menu { start, count, .. } = request.action else {
                    continue;
                };
                if count == 0 {
                    continue;
                }
                let level = if param(&cmd, "mode").is_some() {
                    list(start)
                } else if param(&cmd, "item").is_some() {
                    folders(start, 30)
                } else {
                    MenuPage {
                        items: vec![row.clone()],
                        ..page(0, 1)
                    }
                };
                self.rig.reply(&cmd, Ok(LmsReply::Menu(level)));
            }
        }
    }

    fn open_list(&self, row: &MenuItem, grid: bool, list: &dyn Fn(u32) -> MenuPage) {
        self.rig.home();
        self.rig.ui.invoke_browse_open_home(1);
        self.serve_opened(row, list);
        self.rig.ui.invoke_browse_open(0);
        self.serve_opened(row, list);
        if self.rig.data().grid != grid {
            self.rig.ui.invoke_browse_toggle();
        }
        self.serve_opened(row, list);
        assert_eq!(self.rig.data().grid, grid);
        assert!(head(&self.rig).shown);
    }

    /// An album with its cover, of `total` tracks.
    fn album(&self, total: u32, grid: bool) {
        self.open_list(&row(OpenedKind::Album, true), grid, &|start| {
            tracks(start, total)
        });
    }

    /// The pixels of the word in the header of the page.
    fn title(&self) -> Vec<slint::Rgb8Pixel> {
        let (from, to) = (self.at(120.0, 0.0), self.at(600.0, 88.0));
        let cap = self.draw();
        (from.y.ceil() as u32..to.y as u32)
            .flat_map(|y| (from.x.ceil() as u32..to.x as u32).map(move |x| (x, y)))
            .map(|(x, y)| cap.pixel(x, y))
            .collect()
    }
}

#[test]
fn each_list_says_what_it_is_in_both_languages() {
    use OpenedKind::{Album, Folder, Playlist};
    let said = [
        (Album, "Album", "Glass Harbour", "Nils Vagen"),
        (Playlist, "Playlist", "Sunday", ""),
        (Folder, "Folder", "Live 1998", ""),
    ];
    let french = ["Album", "Liste de lecture", "Dossier"];
    for ((kind, word, name, artist), french) in said.into_iter().zip(french) {
        for covered in [false, true] {
            let rig = Rig::new();
            rig.opened(row(kind, covered), tracks(0, 13));
            let english = head(&rig);
            assert!(english.shown && english.available, "{kind:?}");
            assert_eq!(english.kind, word);
            assert_eq!(english.name, name);
            assert_eq!(english.artist, artist);
            assert_eq!(
                (english.counted, english.count.as_str()),
                (true, "13 tracks")
            );
            assert_eq!(english.play, "Play all");
            assert_eq!(english.folder, kind == Folder);
            assert_eq!(english.covered, covered && kind != Folder);
            assert!(!english.has_cover, "nothing prepared it");
            assert!(english.can_play && english.can_shuffle && english.can_add);

            let settings = SettingsView {
                language: Language::French,
                ..Default::default()
            };
            rig.screens.apply(&rig.ui, &UiUpdate::Settings(settings));
            let shown = head(&rig);
            assert_eq!(shown.kind, french);
            assert_eq!(shown.count, "13 titres");
            assert_eq!(shown.play, "Tout lire");
        }
    }
}

#[test]
fn a_folder_counts_its_tracks_only_when_it_holds_nothing_else() {
    let count = |level: MenuPage| {
        let rig = Rig::new();
        rig.opened(row(OpenedKind::Folder, false), level);
        let head = head(&rig);
        (head.counted, head.count.to_string())
    };
    assert_eq!(count(tracks(0, 1)), (true, "1 track".into()));
    assert_eq!(count(tracks(0, MENU_PAGE)), (true, "100 tracks".into()));
    // The rows not read yet may be folders.
    assert_eq!(count(tracks(0, MENU_PAGE + 1)), (true, String::new()));
    assert_eq!(count(folders(0, 13)), (false, String::new()));
    let mut mixed = tracks(0, 13);
    mixed.items[12].track = false;
    assert_eq!(count(mixed), (false, String::new()));
}

#[test]
fn no_other_page_has_a_header() {
    let rig = Rig::new();
    rig.home();
    assert!(!head(&rig).shown);
    rig.opened(row(OpenedKind::Album, true), tracks(0, 13));
    assert!(head(&rig).shown);
    // The list the album was in, then the home.
    for home in [false, true] {
        rig.ui.invoke_browse_back();
        assert_eq!(rig.data().home, home);
        assert!(!head(&rig).shown);
    }
    rig.radios(30);
    assert!(!head(&rig).shown);
}

#[test]
fn the_page_comes_before_its_tracks_and_its_cover() {
    let rig = Rig::new();
    let asked = rig.opening(row(OpenedKind::Album, true));
    let before = head(&rig);
    assert_eq!(rig.data().state, BrowseState::Loading);
    assert!(before.shown && before.covered && before.counted);
    assert_eq!((before.count.as_str(), before.has_cover), ("", false));
    assert_eq!(*rig.thumbs.last.borrow(), [(cover(), 160)]);

    rig.reply(&asked, Ok(LmsReply::Menu(tracks(0, 13))));
    rig.ui.invoke_browse_scrolled(0, 8);
    {
        let last = rig.thumbs.last.borrow();
        assert_eq!(last[0], (cover(), 160));
        assert_eq!(last.len(), 9);
        assert!(last[1..].iter().all(|(_, side)| *side == 72));
    }
    let arrive = |side| {
        let pixels = Some(ThumbPixels::new(side, side));
        let arrived = vec![(cover(), side, pixels)];
        rig.screen.borrow_mut().thumbs(&rig.ui, arrived);
        head(&rig).has_cover
    };
    assert!(!arrive(72), "a cover at the side of a row");
    assert!(arrive(160));
    // The rows scrolled into view ask for theirs, and leave the header its own.
    rig.ui.invoke_browse_scrolled(4, 8);
    assert!(head(&rig).has_cover);
}

#[test]
fn a_slow_list_says_so_under_its_header() {
    let rig = Rig::new();
    let first = rig.opening(row(OpenedKind::Album, false));
    let second = std::time::Duration::from_secs(1);
    crate::render::advance_clock(second * 2);
    assert!(!rig.data().slow);
    rig.reply(&first, Err(LmsFailure::TimedOut));
    assert_ne!(ticket(&rig.last()), ticket(&first), "asked again");
    crate::render::advance_clock(second * 2);
    let data = rig.data();
    assert!(data.slow && head(&rig).shown);
    assert_eq!(data.state_sub, "The server is slow to answer");

    rig.reply(&rig.last(), Ok(LmsReply::Menu(tracks(0, 13))));
    let data = rig.data();
    assert_eq!((data.state, data.slow), (BrowseState::Ready, false));
}

#[test]
fn a_cover_already_prepared_comes_with_the_page_and_a_late_one_is_dropped() {
    let rig = Rig::new();
    rig.thumbs.ready.borrow_mut().push(cover());
    rig.opening(row(OpenedKind::Album, true));
    assert!(head(&rig).has_cover);

    let rig = Rig::new();
    rig.opened(row(OpenedKind::Album, true), tracks(0, 13));
    rig.ui.invoke_browse_back();
    rig.ui.invoke_browse_back();
    let pixels = Some(ThumbPixels::new(160, 160));
    let late = vec![(cover(), 160, pixels)];
    rig.screen.borrow_mut().thumbs(&rig.ui, late);
    rig.opened(row(OpenedKind::Playlist, false), tracks(0, 13));
    let shown = head(&rig);
    assert!(!shown.covered && !shown.has_cover);
}

#[test]
fn a_list_not_read_has_no_header_and_an_empty_one_only_its_name() {
    let rig = Rig::new();
    let asked = rig.opening(row(OpenedKind::Album, false));
    rig.reply(&asked, Err(LmsFailure::Failed("no".into())));
    assert_eq!(rig.data().state, BrowseState::Error);
    assert!(!head(&rig).shown);
    rig.ui.invoke_browse_retry();
    assert!(head(&rig).shown);

    let empty = MenuPage {
        items: vec![],
        ..page(0, 0)
    };
    rig.reply(&rig.last(), Ok(LmsReply::Menu(empty)));
    let shown = head(&rig);
    assert_eq!(rig.data().state, BrowseState::Empty);
    assert_eq!(shown.name, "Glass Harbour");
    assert!(!shown.can_play && !shown.can_shuffle && !shown.can_add);
}

#[test]
fn an_opened_list_that_cannot_be_read_asks_for_no_cover_until_it_is_read_again() {
    for size in [(720, 720), (1280, 800)] {
        let mut screen = Sized::new(size.0, size.1);
        let asked = screen.rig.opening(row(OpenedKind::Album, true));
        assert_eq!(screen.rig.thumbs.last.borrow().len(), 1, "{size:?}");
        let failure = Err(LmsFailure::Failed("no".into()));
        screen.rig.reply(&asked, failure);
        assert!(screen.rig.thumbs.last.borrow().is_empty(), "{size:?}");

        let before = screen.rig.thumbs.asked.borrow().len();
        for other in [(480, 480), (1024, 600), size] {
            screen.resize(other);
        }
        screen.rig.ui.invoke_browse_scrolled(0, 8);
        let since = screen.rig.thumbs.asked.borrow()[before..].to_vec();
        assert!(
            since.iter().all(|(covers, _)| covers.is_empty()),
            "{size:?}"
        );

        screen.rig.ui.invoke_browse_retry();
        screen.draw();
        let last = screen.rig.thumbs.last.borrow().clone();
        let covers: Vec<_> = last.into_iter().map(|(cover, _)| cover).collect();
        assert_eq!(covers, [cover()], "{size:?}");
    }
}

/// The cover was on screen before the list was asked again and refused.
#[test]
fn the_cover_of_a_wide_column_stays_over_an_error() {
    let screen = Sized::new(1280, 800);
    let side = {
        let asked = screen.rig.opening(row(OpenedKind::Album, true));
        let side = screen.rig.thumbs.last.borrow()[0].1;
        let image = ThumbPixels::new(side, side);
        let arrived = vec![(cover(), side, Some(image))];
        screen
            .rig
            .screen
            .borrow_mut()
            .thumbs(&screen.rig.ui, arrived);
        assert!(head(&screen.rig).has_cover);
        let failure = Err(LmsFailure::Failed("no".into()));
        screen.rig.reply(&asked, failure);
        side
    };
    screen.draw();
    assert!(head(&screen.rig).has_cover);
    assert!(screen.rig.thumbs.last.borrow().is_empty());

    screen.rig.ui.invoke_browse_retry();
    screen.draw();
    assert!(head(&screen.rig).has_cover);
    assert_eq!(*screen.rig.thumbs.last.borrow(), [(cover(), side)]);
}

/// Only a wide page has a place for the header of a list it could not read.
#[test]
fn the_error_of_an_opened_list_stands_alone_in_the_square() {
    for (width, height) in SIZES {
        let screen = Sized::new(width, height);
        if screen.rig.ui.get_wide() {
            continue;
        }
        let asked = screen.rig.opening(row(OpenedKind::Album, true));
        let failure = Err(LmsFailure::Failed("no".into()));
        screen.rig.reply(&asked, failure);
        let failed = screen.draw();
        screen.rig.ui.set_browse_head(ListHead::default());
        let what = format!("{width}x{height}");
        assert!(screen.draw().pixels == failed.pixels, "{what}");
    }
}

/// Between the skeletons, the error and the list read again, only the keys and what is under them
/// change.
#[test]
fn the_column_of_a_wide_page_stays_when_the_list_cannot_be_read() {
    for size in crate::scenes::WIDE_SIZES {
        for kind in [OpenedKind::Album, OpenedKind::Playlist, OpenedKind::Folder] {
            let what = format!("{size:?} {kind:?}");
            let screen = Sized::new(size.0, size.1);
            let asked = screen.rig.opening(row(kind, true));
            let width = 720.0 + 2.0 * margin(size);
            let at = |x: f32, y: f32| screen.at(x - margin(size), y);
            // The rows of pixels above the keys, and the columns at their left.
            let (left, top) = (at(346.0, 0.0).x as u32, at(0.0, 95.0).y as u32);
            let around = |shot: &crate::Capture| -> Vec<slint::Rgb8Pixel> {
                (0..size.1)
                    .flat_map(|y| (0..size.0).map(move |x| (x, y)))
                    .filter(|(x, y)| *x < left || *y < top)
                    .map(|(x, y)| shot.pixel(x, y))
                    .collect()
            };
            let keys = |shot: &crate::Capture| -> Vec<slint::Rgb8Pixel> {
                (top..at(0.0, 198.0).y as u32)
                    .flat_map(|y| (left..size.0).map(move |x| (x, y)))
                    .map(|(x, y)| shot.pixel(x, y))
                    .collect()
            };
            let loading = screen.draw();

            screen
                .rig
                .reply(&asked, Err(LmsFailure::Failed("no".into())));
            let failed = screen.draw();
            assert_eq!(screen.rig.data().state, BrowseState::Error, "{what}");
            assert!(around(&failed) == around(&loading), "{what}: moved");
            assert!(keys(&failed) != keys(&loading), "{what}: not greyed");
            let sent = screen.sent();
            for x in [400.0, width - 180.0, width - 82.0] {
                screen.tap(x - margin(size), 146.0);
            }
            assert_eq!(screen.sent(), sent, "{what}: a greyed key");
            assert!(
                screen.draw().pixels == failed.pixels,
                "{what}: a greyed key"
            );

            let middle = (348.0 + width - 24.0) / 2.0 - margin(size);
            let retry = (210..700_u16).step_by(20).find(|y| {
                screen.tap(middle, f32::from(*y));
                screen.sent() > sent
            });
            assert!(retry.is_some(), "{what}: no key to try again");
            assert_eq!(screen.rig.data().state, BrowseState::Loading, "{what}");
            let again = screen.draw();
            assert!(around(&again) == around(&loading), "{what}: read again");
            assert!(keys(&again) == keys(&loading), "{what}: read again");
        }
    }
}

/// The column comes and goes with the wide form, the error stays.
#[test]
fn a_list_that_cannot_be_read_follows_the_shape_of_the_window() {
    const SQUARE: (u32, u32) = (720, 720);
    let failed = |size: (u32, u32), kind| {
        let screen = Sized::new(size.0, size.1);
        let asked = screen.rig.opening(row(kind, true));
        let failure = Err(LmsFailure::Failed("no".into()));
        screen.rig.reply(&asked, failure);
        screen.draw();
        screen
    };
    for wide in crate::scenes::WIDE_SIZES {
        for kind in [OpenedKind::Album, OpenedKind::Playlist, OpenedKind::Folder] {
            for turns in [[SQUARE, wide], [wide, SQUARE]] {
                let mut screen = failed(turns[1], kind);
                let shown = turns.map(|size| {
                    screen.resize(size);
                    screen.draw().pixels
                });
                assert_eq!(screen.rig.data().state, BrowseState::Error);
                for (size, shown) in turns.into_iter().zip(shown) {
                    let fresh = failed(size, kind).draw().pixels;
                    assert!(shown == fresh, "{turns:?} {kind:?}: {size:?}");
                }
            }
        }
    }
}

#[test]
fn the_header_greys_without_the_server_and_its_keys_while_one_acts() {
    let keys = |rig: &Rig| {
        let head = head(rig);
        assert!(head.can_play == head.can_shuffle && head.can_play == head.can_add);
        (head.available, head.can_play)
    };
    let rig = Rig::new();
    rig.opened(row(OpenedKind::Album, false), tracks(0, 13));
    assert_eq!(keys(&rig), (true, true));
    for lost in [
        UiUpdate::Network(false),
        UiUpdate::Connection(ConnectionState::Disconnected),
    ] {
        let rig = Rig::new();
        rig.opened(row(OpenedKind::Album, false), tracks(0, 13));
        rig.screens.apply(&rig.ui, &lost);
        assert_eq!(keys(&rig), (false, false), "{lost:?}");
    }
    for act in [ListAct::Play, ListAct::Shuffle, ListAct::Add] {
        rig.screen.borrow_mut().whole(&rig.ui, whole_of(act));
        assert_eq!(keys(&rig), (true, false), "{act:?}");
        let failed = Err(LmsFailure::Busy);
        rig.reply(&rig.last(), failed);
        assert_eq!(keys(&rig), (true, true), "{act:?}");
    }
    // A row that plays holds the keys as well.
    rig.ui.invoke_browse_open(0);
    assert_eq!(keys(&rig), (true, false));
}

fn whole_of(act: ListAct) -> Whole {
    match act {
        ListAct::Play => Whole::Play,
        ListAct::Shuffle => Whole::Shuffle,
        ListAct::Add => Whole::Add,
    }
}

/// Wherever the header stands, a tap opens the row under it.
#[test]
fn a_tap_opens_the_row_drawn_under_it() {
    for (width, height) in SIZES {
        for grid in [false, true] {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.album(300, grid);
            let (pitch, line) = (screen.pitch(grid), screen.per_line(grid));
            let (top, covered) = screen.list_top();
            let mut above = 0.0;
            // Whole, half scrolled, scrolled away with a third of the first line.
            for to in [0.0, covered / 2.0, covered * 0.86, covered + 0.3 * pitch] {
                screen.scroll(to - above);
                above = to;
                let first = top + covered - above;
                for i in 0..2_u8 {
                    let y = first + (0.5 + f32::from(i)) * pitch;
                    // Under the header of the page.
                    if y < top {
                        continue;
                    }
                    if y < 700.0 {
                        let hit = screen.station_at(screen.x_of(0, grid), y);
                        assert_eq!(hit, Some(u32::from(i) * line), "{at}, {to} up");
                    }
                }
                let sent = screen.sent();
                if first > 140.0 {
                    screen.tap(300.0, first - 130.0);
                    assert_eq!(
                        screen.sent(),
                        sent,
                        "the header opened a row, {at}, {to} up"
                    );
                }
            }
        }
    }
}

#[test]
fn the_pages_asked_are_those_of_the_rows_in_view() {
    for (width, height) in SIZES {
        for grid in [false, true] {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.album(1000, grid);
            let per_line = screen.per_line(grid);
            let line = (99 / per_line) as f32 - 0.7;
            let (top, covered) = screen.list_top();
            let (sent, pitch) = (screen.sent(), screen.pitch(grid));
            // The second page is asked half a page ahead of the last row in view.
            let in_view = screen.rig.screen.borrow().visible.1;
            let ahead = (MENU_PAGE / 2 - in_view).div_ceil(per_line) as f32;
            screen.scroll(covered + (ahead - 0.5) * pitch);
            assert_eq!(screen.starts(sent), [] as [u32; 0], "{at}");
            screen.scroll(pitch);
            assert_eq!(screen.starts(sent), [100], "{at}");
            screen.scroll((line - ahead - 0.5) * pitch);
            let list = |start| tracks(start, 1000);
            screen.serve_opened(&row(OpenedKind::Album, true), &list);
            let hit = screen.station_at(screen.x_of(99, grid), top + 0.8 * pitch);
            assert_eq!(hit, Some(99), "{at}");
        }
    }
}

#[test]
fn back_puts_the_header_and_the_rows_where_they_were() {
    let folder = row(OpenedKind::Folder, false);
    let list = |start| folders(start, 400);
    for (width, height) in SIZES {
        for grid in [false, true] {
            for lines in [0.5, 50.3] {
                let at = format!("{width}x{height} grid {grid} {lines} lines");
                let screen = Sized::new(width, height);
                screen.open_list(&folder, grid, &list);
                let depth = screen.depth();
                let header = if lines > 1.0 && !screen.beside() {
                    190.0
                } else {
                    0.0
                };
                screen.scroll(header + lines * screen.pitch(grid));
                screen.serve_opened(&folder, &list);
                let (left, title) = (screen.above_banner(), screen.title());
                screen.tap(screen.x_of(0, grid), 500.0);
                assert_eq!(screen.depth(), depth + 1, "{at}");
                assert!(!head(&screen.rig).shown, "{at}");
                assert!(screen.above_banner() != left, "{at}");
                screen.rig.ui.invoke_browse_back();
                assert!(screen.above_banner() == left, "{at}");
                assert!(screen.title() == title, "{at}");
            }
        }
    }
}

#[test]
fn the_name_goes_in_the_header_of_the_page_once_off_screen() {
    // The text stands in the middle of the cover: its first line ends 62 px down.
    const NAME_END: f32 = 62.0;
    for (width, height) in SIZES {
        let at = format!("{width}x{height}");
        let screen = Sized::new(width, height);
        screen.album(30, false);
        let word = screen.title();
        if screen.beside() {
            screen.scroll(1000.0);
            assert!(screen.title() == word, "the name is still beside, {at}");
            continue;
        }
        screen.scroll(NAME_END - 4.0);
        assert!(screen.title() == word, "too early, {at}");
        screen.scroll(-1000.0);
        screen.scroll(NAME_END + 4.0);
        let name = screen.title();
        assert!(name != word, "not there, {at}");
        screen.scroll(1000.0);
        assert!(screen.title() == name, "{at}");
        screen.scroll(-2000.0);
        assert!(screen.title() == word, "still there, {at}");
        // Drawn as the word of a page whose word is the name.
        let mut shown = head(&screen.rig);
        shown.kind = shown.name.clone();
        screen.rig.ui.set_browse_head(shown);
        assert!(screen.title() == name, "{at}");
    }
}

#[test]
fn a_short_list_scrolls_its_header_away_only_as_far_as_it_must() {
    for (width, height) in SIZES {
        let screen = Sized::new(width, height);
        screen.album(2, false);
        let still = screen.above_banner();
        screen.scroll(300.0);
        assert!(screen.above_banner() == still, "{width}x{height}");
    }
}

/// The requests for durations sent so far.
fn timings(rig: &Rig) -> Vec<UiCommand> {
    let sent = rig.sink.sent.borrow();
    let timing = |cmd: &&UiCommand| ticket(cmd).lane == Lane::Durations;
    sent.iter().filter(timing).cloned().collect()
}

fn minutes(total: u32, read: u32) -> Result<LmsReply, LmsFailure> {
    Ok(LmsReply::Durations(Durations {
        total,
        read,
        sum: Some(Duration::from_secs(60) * read),
    }))
}

#[test]
fn how_long_a_list_plays_comes_after_its_rows() {
    let rig = Rig::new();
    let asked = rig.opening(row(OpenedKind::Album, false));
    assert_eq!(timings(&rig), []);
    rig.reply(&asked, Ok(LmsReply::Menu(tracks(0, 164))));
    assert_eq!(head(&rig).count, "164 tracks");
    for read in [100, 64] {
        assert_eq!(head(&rig).count, "164 tracks");
        let last = timings(&rig).pop().unwrap();
        rig.reply(&last, minutes(164, read));
    }
    assert_eq!(timings(&rig).len(), 2);
    assert_eq!(head(&rig).count, "164 tracks · 2 h 44");
    let settings = SettingsView {
        language: Language::French,
        ..Default::default()
    };
    rig.screens.apply(&rig.ui, &UiUpdate::Settings(settings));
    assert_eq!(head(&rig).count, "164 titres · 2 h 44");
}

#[test]
fn durations_refused_or_late_show_nothing() {
    let rig = Rig::new();
    rig.opened(row(OpenedKind::Album, false), tracks(0, 13));
    let refused = Err(LmsFailure::Failed("no".into()));
    rig.reply(&timings(&rig)[0], refused);
    assert_eq!(head(&rig).count, "13 tracks");
    assert_eq!(rig.data().banner_title, "");
    assert_eq!(timings(&rig).len(), 1);

    let rig = Rig::new();
    rig.opened(row(OpenedKind::Album, false), tracks(0, 13));
    let late = timings(&rig).pop().unwrap();
    rig.ui.invoke_browse_back();
    rig.ui.invoke_browse_open(0);
    rig.reply(&rig.last(), Ok(LmsReply::Menu(tracks(0, 13))));
    rig.reply(&late, minutes(13, 13));
    assert_eq!(head(&rig).count, "13 tracks");
    rig.reply(&timings(&rig)[1], minutes(13, 13));
    assert_eq!(head(&rig).count, "13 tracks · 13 min");
}

#[test]
fn a_full_queue_shows_the_list_without_how_long_it_plays() {
    let rig = Rig::new();
    let asked = rig.opening(row(OpenedKind::Album, false));
    rig.sink.full.set(true);
    rig.reply(&asked, Ok(LmsReply::Menu(tracks(0, 13))));
    assert_eq!(rig.data().state, BrowseState::Ready);
    assert_eq!(head(&rig).count, "13 tracks");
    assert_eq!(rig.data().banner_title, "");
    assert_eq!(timings(&rig), []);
}

#[test]
fn nothing_moves_when_it_says_how_long_it_plays() {
    for (width, height) in SIZES {
        let at = format!("{width}x{height}");
        let screen = Sized::new(width, height);
        screen.album(30, false);
        let before = screen.draw();
        let last = timings(&screen.rig).pop().unwrap();
        screen.rig.reply(&last, minutes(30, 30));
        let after = screen.draw();
        // The line of the number of tracks, beside a cover or under it.
        let (from, to, right) = if screen.beside() {
            (556.0, 592.0, 324.0 - margin(screen.size))
        } else {
            (200.0, 240.0, 720.0 + margin(screen.size))
        };
        let (from, end) = (screen.at(0.0, from).y, screen.at(right, to));
        let mut changed = 0;
        for y in 0..height {
            for x in 0..width {
                if before.pixel(x, y) != after.pixel(x, y) {
                    changed += 1;
                    let (x, y) = (x as f32, y as f32);
                    let inside = y >= from.floor() && y <= end.y.ceil() && x <= end.x.ceil();
                    assert!(inside, "{at}, {x} {y}");
                }
            }
        }
        assert!(changed > 0, "{at}");
    }
}
