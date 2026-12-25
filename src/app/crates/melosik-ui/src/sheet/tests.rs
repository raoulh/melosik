use melosik_core::{Lane, LmsAction, LmsReply};

use super::*;

const NOW: Duration = Duration::from_secs(60);

fn command(cmd: &[&str], params: &[(&str, &str)]) -> MenuCommand {
    MenuCommand {
        cmd: cmd.iter().map(ToString::to_string).collect(),
        params: params
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..MenuCommand::default()
    }
}

fn load(how: &str) -> MenuCommand {
    command(&["playlistcontrol"], &[("cmd", how)])
}

fn item() -> MenuOf {
    MenuOf::Row(command(&["albuminfo", "items"], &[("album_id", "7")]))
}

fn entry_of(text: &str, command: MenuCommand) -> ItemEntry {
    ItemEntry {
        text: text.into(),
        command,
    }
}

fn paged(command: MenuCommand) -> MenuCommand {
    MenuCommand {
        paged: true,
        ..command
    }
}

fn album_menu() -> ItemMenu {
    ItemMenu {
        title: None,
        known: vec![
            (KnownAction::PlayNext, load("insert")),
            (KnownAction::AddToEnd, load("add")),
            (
                KnownAction::Play,
                MenuCommand {
                    next_window: Some("nowPlaying".into()),
                    ..load("load")
                },
            ),
        ],
        entries: vec![
            entry_of("Save to Favorites", command(&["favorites", "add"], &[])),
            entry_of("On YouTube", paged(command(&["youtube", "items"], &[]))),
        ],
    }
}

fn answer_to(request: &LmsRequest, result: Result<LmsReply, LmsFailure>) -> LmsAnswer {
    LmsAnswer {
        ticket: request.ticket,
        result,
    }
}

fn menu_answer(request: &LmsRequest, menu: ItemMenu) -> LmsAnswer {
    answer_to(request, Ok(LmsReply::ItemMenu(menu)))
}

/// Open on the menu of an album.
fn opened() -> Sheet {
    let mut sheet = Sheet::new(Lang::En);
    let request = sheet.open(item(), LIBRARY);
    let answer = menu_answer(&request, album_menu());
    assert_eq!(sheet.answer(&answer, NOW), Answered::Sheet);
    sheet
}

fn run(pressed: Option<Pressed>) -> LmsRequest {
    match pressed {
        Some(Pressed::Run(request)) => request,
        other => panic!("not a command: {other:?}"),
    }
}

fn texts(sheet: &Sheet) -> (Vec<String>, Vec<String>) {
    let Content::Ready { keys, rows } = sheet.content() else {
        panic!("not ready: {:?}", sheet.content());
    };
    let texts = |c: &[Choice]| c.iter().map(|c| c.text.clone()).collect();
    (texts(keys), texts(rows))
}

#[test]
fn the_sheet_waits_then_shows_the_keys_in_our_order_and_the_entries_in_that_of_lms() {
    let mut sheet = Sheet::new(Lang::En);
    let request = sheet.open(item(), LIBRARY);
    assert_eq!(request.ticket.lane, Lane::ItemMenu);
    assert_eq!(request.action, LmsAction::ItemMenu(item()));
    assert!(sheet.is_open());
    assert_eq!(*sheet.content(), Content::Waiting);
    assert_eq!(sheet.key(0), None, "nothing to press yet");
    assert_eq!(sheet.row(0), None);

    let answer = menu_answer(&request, album_menu());
    assert_eq!(sheet.answer(&answer, NOW), Answered::Sheet);
    let (keys, rows) = texts(&sheet);
    assert_eq!(keys, ["Play", "Play Next", "Add to End"]);
    assert_eq!(rows, ["Save to Favorites", "On YouTube"]);
    let Content::Ready { rows, .. } = sheet.content() else {
        panic!("not ready");
    };
    assert!(!rows[0].opens());
    assert!(rows[1].opens());
}

#[test]
fn an_action_left_out_by_lms_is_not_drawn() {
    let mut sheet = Sheet::new(Lang::Fr);
    let request = sheet.open(MenuOf::Queued { track: 3, index: 1 }, QUEUED);
    let menu = ItemMenu {
        known: vec![(KnownAction::Remove, command(&["playlist", "delete"], &[]))],
        ..ItemMenu::default()
    };
    sheet.answer(&menu_answer(&request, menu), NOW);
    let (keys, rows) = texts(&sheet);
    assert!(keys.is_empty());
    assert_eq!(rows, [Lang::Fr.label(Label::Remove)]);
}

#[test]
fn labels_follow_the_language() {
    let mut sheet = Sheet::new(Lang::En);
    sheet.set_lang(Lang::Fr);
    let request = sheet.open(item(), LIBRARY);
    sheet.answer(&menu_answer(&request, album_menu()), NOW);
    assert_eq!(texts(&sheet).0[0], Lang::Fr.label(Label::PlayNow));
}

#[test]
fn a_closed_sheet_ignores_the_answer_and_every_press() {
    let mut sheet = Sheet::new(Lang::En);
    let request = sheet.open(item(), LIBRARY);
    assert_eq!(sheet.close(), Some(request.ticket));
    assert_eq!(sheet.close(), None, "already closed");
    assert_eq!(
        sheet.answer(&menu_answer(&request, album_menu()), NOW),
        Answered::Nothing
    );
    assert_eq!(*sheet.content(), Content::Waiting);

    let mut sheet = opened();
    assert_eq!(sheet.close(), None, "answered: nothing to drop");
    assert_eq!(sheet.key(0), None);
    assert_eq!(sheet.row(1), None);
}

#[test]
fn a_key_closes_the_sheet_and_runs_its_command() {
    let mut sheet = opened();
    let request = run(sheet.key(1));
    assert!(!sheet.is_open());
    assert_eq!(request.ticket.lane, Lane::ItemRun);
    let LmsAction::Menu { command, .. } = &request.action else {
        panic!("{:?}", request.action);
    };
    assert_eq!(*command, load("insert"));
    assert_eq!(sheet.key(1), None, "a second press on the way out");

    let done = answer_to(&request, Ok(LmsReply::Done));
    assert_eq!(sheet.answer(&done, NOW), Answered::Banner);
    let banner = sheet.banner(NOW).unwrap();
    assert_eq!(banner.title, Label::PlaysNext);
    assert!(!banner.error && !banner.server);
    assert_eq!(sheet.banner_left(NOW), Some(DONE_FOR));
    assert_eq!(sheet.banner(NOW + DONE_FOR), None);
    assert_eq!(sheet.banner_left(NOW + DONE_FOR), None);
}

#[test]
fn each_action_has_its_banner_and_play_has_none() {
    let banner = |press: fn(&mut Sheet) -> Option<Pressed>| {
        let mut sheet = opened();
        let request = run(press(&mut sheet));
        let answered = sheet.answer(&answer_to(&request, Ok(LmsReply::Done)), NOW);
        (answered, sheet.banner(NOW).map(|b| b.title))
    };
    assert_eq!(banner(|s| s.key(0)), (Answered::Plays { from: None }, None));
    assert_eq!(
        banner(|s| s.key(2)),
        (Answered::Banner, Some(Label::AddedToEnd))
    );
    assert_eq!(banner(|s| s.row(0)), (Answered::Banner, Some(Label::Saved)));

    let mut sheet = Sheet::new(Lang::En);
    let request = sheet.open(item(), LIBRARY);
    let menu = ItemMenu {
        entries: vec![entry_of("Scan", command(&["rescan"], &[]))],
        ..ItemMenu::default()
    };
    sheet.answer(&menu_answer(&request, menu), NOW);
    let request = run(sheet.row(0));
    assert_eq!(
        sheet.answer(&answer_to(&request, Ok(LmsReply::Done)), NOW),
        Answered::Nothing
    );
}

#[test]
fn an_entry_that_opens_a_list_gives_it_with_its_title() {
    let mut sheet = opened();
    assert_eq!(
        sheet.row(1),
        Some(Pressed::List {
            title: "On YouTube".into(),
            command: paged(command(&["youtube", "items"], &[])),
        })
    );
    assert!(!sheet.is_open());
    assert_eq!(opened().row(2), None, "past the last row");
    assert_eq!(opened().key(3), None);
}

#[test]
fn a_command_that_fails_says_why() {
    let cases = [
        (LmsFailure::NotConnected, Label::ServerUnreachable, true),
        (LmsFailure::Expired, Label::NoResponse, false),
        (LmsFailure::Failed("no".into()), Label::CouldntAct, false),
    ];
    for (why, title, server) in cases {
        let mut sheet = opened();
        let request = run(sheet.key(0));
        // Another menu opened meanwhile keeps the answer.
        sheet.open(item(), LIBRARY);
        assert_eq!(
            sheet.answer(&answer_to(&request, Err(why.clone())), NOW),
            Answered::Banner
        );
        let banner = sheet.banner(NOW).unwrap();
        assert_eq!((banner.title, banner.server), (title, server), "{why:?}");
        assert!(banner.error);
        assert_eq!(sheet.banner_left(NOW), Some(FAILED_FOR));
        assert_eq!(*sheet.content(), Content::Waiting, "the menu still waits");
    }
}

#[test]
fn a_menu_that_fails_can_be_asked_again() {
    let mut sheet = Sheet::new(Lang::En);
    let first = sheet.open(item(), LIBRARY);
    assert_eq!(sheet.retry(), None, "still waiting");
    sheet.answer(&answer_to(&first, Err(LmsFailure::NotConnected)), NOW);
    assert_eq!(*sheet.content(), Content::Failed(LmsFailure::NotConnected));
    assert_eq!(sheet.key(0), None);

    let again = sheet.retry().unwrap();
    assert_eq!(again.action, first.action);
    assert_ne!(again.ticket, first.ticket);
    assert_eq!(*sheet.content(), Content::Waiting);
    assert_eq!(
        sheet.answer(&menu_answer(&first, album_menu()), NOW),
        Answered::Nothing
    );
    sheet.answer(&answer_to(&again, Err(LmsFailure::Expired)), NOW);
    assert_eq!(sheet.close(), None);
    assert_eq!(sheet.retry(), None, "closed");
}

#[test]
fn a_full_queue_shows_at_once() {
    let mut sheet = Sheet::new(Lang::En);
    let request = sheet.open(item(), LIBRARY);
    sheet.refused(&request, NOW);
    assert_eq!(*sheet.content(), Content::Failed(LmsFailure::Busy));
    assert_eq!(sheet.banner(NOW), None);
    assert!(sheet.retry().is_some());

    let mut sheet = opened();
    let request = run(sheet.key(0));
    sheet.refused(&request, NOW);
    assert_eq!(sheet.banner(NOW).unwrap().title, Label::CouldntAct);
    let late = answer_to(&request, Ok(LmsReply::Done));
    assert_eq!(sheet.answer(&late, NOW), Answered::Nothing);
}

#[test]
fn only_the_last_runs_are_awaited() {
    let mut sheet = opened();
    let first = run(sheet.key(1));
    for _ in 0..MAX_RUNS {
        let request = sheet.open(item(), LIBRARY);
        sheet.answer(&menu_answer(&request, album_menu()), NOW);
        run(sheet.key(1));
    }
    assert_eq!(sheet.runs.len(), MAX_RUNS);
    let answer = answer_to(&first, Ok(LmsReply::Done));
    assert_eq!(sheet.answer(&answer, NOW), Answered::Nothing);
}

#[test]
fn entries_have_the_icon_of_what_they_lead_to() {
    let library =
        |params: &[(&str, &str)]| icon(&entry_of("", command(&["browselibrary", "items"], params)));
    let other = |cmd: &[&str]| icon(&entry_of("", command(cmd, &[])));
    let cases = [
        (other(&["favorites", "add"]), SheetIcon::Star),
        (other(&["jivefavorites", "delete"]), SheetIcon::Trash),
        (other(&["jiveplaylists", "delete"]), SheetIcon::Trash),
        (other(&["youtube", "items"]), SheetIcon::None),
        (
            library(&[("mode", "albums"), ("artist_id", "2")]),
            SheetIcon::Note,
        ),
        (
            library(&[("mode", "albums"), ("year", "1977")]),
            SheetIcon::Clock,
        ),
        (
            library(&[("mode", "tracks"), ("album_id", "4")]),
            SheetIcon::Disc,
        ),
        (
            library(&[("mode", "artists"), ("genre_id", "9")]),
            SheetIcon::Folder,
        ),
        (
            library(&[("mode", "albums"), ("artist_id", "2"), ("genre_id", "9")]),
            SheetIcon::Note,
        ),
        (other(&["trackinfo", "items"]), SheetIcon::Search),
        (library(&[("mode", "albums")]), SheetIcon::None),
        (library(&[]), SheetIcon::None),
    ];
    for (n, (got, wanted)) in cases.into_iter().enumerate() {
        assert_eq!(got, wanted, "case {n}");
    }
}
