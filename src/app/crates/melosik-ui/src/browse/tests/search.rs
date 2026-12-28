use super::*;
use melosik_core::{Found, TAGGED_INPUT};

/// The page of the field, opened from the home.
fn at_search() -> Browse {
    let mut b = at_home(3);
    assert_eq!(b.open_home(HomeEntry::Search), None);
    b
}

fn found(count: u32, first: &str) -> Result<LmsReply, LmsFailure> {
    Ok(LmsReply::Found(Found {
        count,
        first: Some(first.to_owned()).filter(|f| !f.is_empty()),
    }))
}

fn counted(cmd: &UiCommand) -> (SearchCategory, &str) {
    match action_of(cmd) {
        LmsAction::Found { category, words } => (*category, words),
        other => panic!("not a count: {other:?}"),
    }
}

/// Answers the four counts in turn; what is asked is the category expected each time.
fn count_all(b: &mut Browse, words: &str, counts: [u32; 4]) {
    for (category, count) in SearchCategory::ALL.into_iter().zip(counts) {
        let cmd = b.next_command().unwrap();
        assert_eq!(counted(&cmd), (category, words));
        assert_eq!(b.next_command(), None, "one count at a time");
        assert!(answer(b, &cmd, found(count, "First")));
    }
    assert_eq!(b.next_command(), None);
}

fn words(b: &Browse) -> &str {
    b.search_field().unwrap().words
}

fn shown(b: &Browse) -> Vec<(SearchCategory, u32)> {
    b.found().iter().map(|(c, f)| (*c, f.count)).collect()
}

fn typed(cmd: &UiCommand) -> Option<&str> {
    match action_of(cmd) {
        LmsAction::Menu { input, .. } => input.as_deref(),
        other => panic!("not a menu: {other:?}"),
    }
}

/// "Search TuneIn" of the radios, `min_len` characters at least.
fn at_tunein(min_len: u32) -> Browse {
    let mut b = at_home(3);
    let cmd = b.open_home(HomeEntry::Radios).unwrap();
    let mut answered = page(0, 3);
    answered.items[1] = MenuItem {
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
    menu_answer(&mut b, &cmd, answered);
    let row = b.row(1).unwrap();
    assert!(row.opens && row.acts && row.search);
    assert!(!b.row(0).unwrap().search);
    assert_eq!(b.open(1), None);
    b
}

#[test]
fn the_page_of_the_field_asks_nothing() {
    let mut b = at_search();
    assert_eq!(b.depth(), 1);
    assert!(b.searches());
    assert_eq!(b.status(), Status::Ready);
    assert_eq!(b.next_command(), None);
    assert!(!b.can_toggle());
    let field = b.search_field().unwrap();
    assert_eq!((&**field.words, field.name), ("", None));
    assert!(!field.takes("  ") && field.takes(" a "));
    assert!(!b.search(&" ".into()));
    assert_eq!(b.depth(), 1);
}

#[test]
fn the_library_is_counted_one_category_after_the_other() {
    let mut b = at_search();
    assert!(b.search(&"daft".into()));
    assert_eq!(b.depth(), 2);
    assert!(!b.searches());
    assert_eq!(b.status(), Status::Loading);
    assert!(b.waits());
    let cmd = b.next_command().unwrap();
    assert_eq!(counted(&cmd), (SearchCategory::Artists, "daft"));
    assert!(answer(&mut b, &cmd, found(1, "Daft Punk")));
    assert_eq!(b.status(), Status::Ready, "shown as it comes");
    assert_eq!(b.found()[0].1.first.as_deref(), Some("Daft Punk"));
    for (category, count) in [
        (SearchCategory::Albums, 4),
        (SearchCategory::Tracks, 0),
        (SearchCategory::Playlists, 2),
    ] {
        let cmd = b.next_command().unwrap();
        assert_eq!(counted(&cmd).0, category);
        answer(&mut b, &cmd, found(count, ""));
    }
    assert_eq!(b.next_command(), None);
    assert_eq!(
        shown(&b),
        [
            (SearchCategory::Artists, 1),
            (SearchCategory::Albums, 4),
            (SearchCategory::Playlists, 2)
        ]
    );
}

#[test]
fn nothing_found_is_said_once_all_is_counted() {
    let mut b = at_search();
    b.search(&"zzz".into());
    count_all(&mut b, "zzz", [0; 4]);
    assert_eq!(b.status(), Status::Empty);
    assert_eq!(words(&b), "zzz");
}

#[test]
fn a_category_opens_the_list_that_was_counted() {
    let mut b = at_search();
    b.search(&"daft".into());
    count_all(&mut b, "daft", [1, 0, 3, 0]);
    assert_eq!(b.open_found(2), None);
    let cmd = b.open_found(1).unwrap();
    assert_eq!(b.title(), "Tracks");
    assert_eq!(typed(&cmd), Some("daft"));
    let LmsAction::Menu { command, .. } = action_of(&cmd) else {
        panic!("not a menu");
    };
    assert_eq!(command.cmd, ["browselibrary", "items"]);
    assert!(
        command
            .params
            .contains(&("mode".to_owned(), "tracks".to_owned()))
    );
    menu_answer(&mut b, &cmd, page(0, 3));
    assert_eq!((b.status(), b.total()), (Status::Ready, 3));
    assert!(b.can_toggle());
    assert_eq!(b.style(), Style::List);

    // Results, page of the field, home.
    assert!(b.back());
    assert_eq!(shown(&b).len(), 2);
    assert_eq!(b.next_command(), None, "counted once");
    assert!(b.back());
    assert!(b.searches());
    assert_eq!(words(&b), "daft");
    assert!(b.back());
    assert_eq!(b.depth(), 0);
}

#[test]
fn every_category_has_its_list() {
    for (at, mode) in ["artists", "albums", "tracks", "playlists"]
        .into_iter()
        .enumerate()
    {
        let mut b = at_search();
        b.search(&"a".into());
        count_all(&mut b, "a", [1; 4]);
        let cmd = b.open_found(at).unwrap();
        let LmsAction::Menu { command, .. } = action_of(&cmd) else {
            panic!("not a menu");
        };
        assert_eq!(command.params[0].1, mode);
    }
}

#[test]
fn the_second_of_two_searches_is_shown() {
    let mut b = at_search();
    b.search(&"first".into());
    let old = b.next_command().unwrap();
    assert!(b.search(&"second".into()));
    assert_eq!(
        b.depth(),
        2,
        "over the page of the field, not over the first"
    );
    assert_eq!(b.take_left(), Some(UiCommand::Drop(ticket(&old))));
    let new = b.next_command().unwrap();
    assert_eq!(counted(&new).1, "second");
    assert!(!answer(&mut b, &old, found(9, "Late")));
    assert!(b.found().is_empty());
    assert!(answer(&mut b, &new, found(2, "")));
    assert!(!answer(&mut b, &old, found(9, "Late")));
    assert_eq!(shown(&b), [(SearchCategory::Artists, 2)]);
}

#[test]
fn leaving_the_results_asks_no_more() {
    let mut b = at_search();
    b.search(&"daft".into());
    let cmd = b.next_command().unwrap();
    assert!(b.back());
    assert_eq!(b.take_left(), Some(UiCommand::Drop(ticket(&cmd))));
    assert_eq!(b.next_command(), None);
    assert!(!answer(&mut b, &cmd, found(1, "")));
}

#[test]
fn a_search_leaves_the_action_in_flight() {
    let mut b = at_search();
    b.search(&"daft".into());
    count_all(&mut b, "daft", [0, 0, 3, 0]);
    let cmd = b.open_found(0).unwrap();
    menu_answer(&mut b, &cmd, page(0, 3));
    let play = b.play(0).unwrap();
    b.set_typing(true);
    b.set_typing(false);
    b.search(&"other".into());
    assert_eq!(b.take_left(), None);
    assert!(answer(&mut b, &play, Ok(LmsReply::Done)));
}

#[test]
fn nothing_is_asked_while_the_text_is_typed() {
    let mut b = at_search();
    b.search(&"daft".into());
    let cmd = b.next_command().unwrap();
    b.set_typing(true);
    assert_eq!(b.take_left(), Some(UiCommand::Drop(ticket(&cmd))));
    assert_eq!(b.next_command(), None);
    b.set_typing(false);
    count_all(&mut b, "daft", [1, 1, 1, 1]);
}

#[test]
fn the_words_outlive_a_lost_server() {
    let mut b = at_search();
    b.search(&"daft".into());
    let cmd = b.next_command().unwrap();
    assert!(answer(&mut b, &cmd, Err(LmsFailure::NotConnected)));
    assert_eq!(b.status(), Status::Error(LmsFailure::NotConnected));
    assert_eq!(b.next_command(), None);
    assert_eq!(words(&b), "daft");
    b.retry();
    assert_eq!(b.status(), Status::Loading);
    count_all(&mut b, "daft", [2, 0, 0, 0]);
    assert_eq!(shown(&b), [(SearchCategory::Artists, 2)]);
}

#[test]
fn a_count_that_fails_keeps_those_that_came() {
    let mut b = at_search();
    b.search(&"daft".into());
    let cmd = b.next_command().unwrap();
    answer(&mut b, &cmd, found(1, "Daft Punk"));
    let cmd = b.next_command().unwrap();
    answer(&mut b, &cmd, Ok(LmsReply::Done));
    assert_eq!(b.status(), Status::Ready);
    assert!(b.failure().is_some());
    b.retry();
    let cmd = b.next_command().unwrap();
    assert_eq!(counted(&cmd).0, SearchCategory::Albums);
    assert!(menu_answer(&mut b, &cmd, page(0, 1)));
    assert!(b.failure().is_some(), "a menu is no count");
}

#[test]
fn a_slow_count_is_asked_again() {
    let mut b = at_search();
    b.search(&"daft".into());
    for _ in 0..3 {
        let cmd = b.next_command().unwrap();
        assert_eq!(counted(&cmd).0, SearchCategory::Artists);
        answer(&mut b, &cmd, Err(LmsFailure::TimedOut));
    }
    assert_eq!(b.status(), Status::Error(LmsFailure::TimedOut));
    assert_eq!(b.next_command(), None);
}

#[test]
fn a_search_of_a_menu_goes_to_its_own_results() {
    let mut b = at_tunein(3);
    assert_eq!(b.title(), "Search TuneIn");
    assert_eq!(b.search_field().unwrap().name, Some("Search TuneIn"));
    assert!(!b.search(&"ab".into()));
    assert!(b.search(&"jazz é".into()));
    let cmd = b.next_command().unwrap();
    assert_eq!(asked(&cmd), ("search".into(), 0, MENU_PAGE));
    assert_eq!(typed(&cmd), Some("jazz é"));
    menu_answer(&mut b, &cmd, page(0, 150));
    assert_eq!((b.status(), b.total()), (Status::Ready, 150));
    assert!(b.found().is_empty());
    b.set_window(120, 6);
    let cmd = b.next_command().unwrap();
    assert_eq!(typed(&cmd), Some("jazz é"), "on every page");
    assert_eq!(words(&b), "jazz é");

    // A level opened from the results is under no field.
    menu_answer(&mut b, &cmd, page(100, 150));
    assert!(b.back());
    assert!(b.searches());
    assert!(b.back());
    assert_eq!(b.search_field(), None);
}

/// What a search with this command shows once LMS has answered it with the page of an empty
/// list.
fn searched_in_vain(cmd: &str) -> Browse {
    let mut b = at_home(3);
    let open = b.open_home(HomeEntry::Radios).unwrap();
    let mut answered = page(0, 1);
    answered.items[0] = MenuItem {
        text: "Albums".into(),
        input: Some(MenuInput::default()),
        actions: vec![(
            ActionKind::Go,
            command(cmd, &[("search", TAGGED_INPUT)], true),
        )],
        ..MenuItem::default()
    };
    menu_answer(&mut b, &open, answered);
    assert_eq!(b.open(0), None);
    assert!(b.search(&"dfat".into()));
    let cmd = b.next_command().unwrap();
    let mut empty = page(0, 1);
    empty.items[0] = MenuItem {
        text: "Empty".into(),
        ..MenuItem::default()
    };
    menu_answer(&mut b, &cmd, empty);
    b
}

#[test]
fn the_row_lms_puts_in_an_empty_list_is_no_result() {
    let b = searched_in_vain("browselibrary items");
    assert_eq!((b.status(), b.total()), (Status::Empty, 0));
    assert_eq!(words(&b), "dfat");
}

#[test]
fn the_lone_row_of_a_service_is_shown() {
    let b = searched_in_vain("search items");
    assert_eq!((b.status(), b.total()), (Status::Ready, 1));
    assert_eq!(b.row(0).unwrap().title, "Empty");
}
