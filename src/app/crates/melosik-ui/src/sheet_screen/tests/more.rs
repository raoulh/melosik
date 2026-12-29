//! A sheet whose actions are known from the row, the rest of its menu asked by "More…".

use super::*;

/// An album that gives its three actions.
fn playable(i: u32) -> MenuItem {
    let run = |cmd| {
        let mut run = command("playlistcontrol", false);
        run.params = vec![("cmd".into(), cmd), ("album_id".into(), i.to_string())];
        run
    };
    let mut item = album(i);
    item.actions.extend([
        (ActionKind::Play, run("load".to_string())),
        (ActionKind::Insert, run("insert".to_string())),
        (ActionKind::Add, run("add".to_string())),
    ]);
    item
}

/// The menu of the second album, up, in a list of three that give their actions.
pub(super) fn opened(lang: Lang) -> Rig {
    let rig = Rig::new();
    rig.sheet.borrow_mut().lang = lang;
    rig.sheet.borrow_mut().sheet.set_lang(lang);
    rig.go(Page::Browse);
    rig.settle(0, &[]);
    let from = rig.sink.sent.borrow().len();
    rig.ui.invoke_browse_open_home(0);
    rig.settle(from, &[playable(0), playable(1), playable(2)]);
    let sent = rig.sink.sent.borrow().len();
    rig.ui.invoke_browse_item_menu(1);
    assert!(rig.ui.get_sheet_open());
    assert_eq!(rig.sink.sent.borrow().len(), sent, "nothing is asked");
    rig
}

#[test]
fn the_three_keys_are_there_at_once_and_each_one_runs() {
    for (key, cmd) in [(0, "load"), (1, "insert"), (2, "add")] {
        let rig = opened(Lang::En);
        let data = rig.ui.get_sheet();
        assert_eq!((&*data.title, data.state), ("Album 1", SheetState::Ready));
        assert_eq!(rig.keys(), ["Play", "Play Next", "Add to End"]);
        assert!(rig.rows().is_empty());
        assert_eq!((data.more, &*data.more_text), (SheetMore::Offered, "More…"));
        let sent = rig.sink.sent.borrow().len();
        rig.ui.invoke_sheet_key(key);
        assert_eq!(rig.sink.sent.borrow().len(), sent + 1);
        let LmsAction::Menu { command, .. } = rig.last().action else {
            panic!("not a menu command");
        };
        let params = [("cmd", cmd), ("album_id", "1")].map(|(k, v)| (k.into(), v.into()));
        assert_eq!(command.params, params);
    }
}

#[test]
fn a_key_works_while_the_rest_of_the_menu_is_awaited() {
    let rig = opened(Lang::En);
    rig.up();
    rig.ui.invoke_sheet_more();
    let asked = rig.last();
    let of = MenuOf::Row(command("albuminfo items", true));
    assert_eq!(asked.action, LmsAction::ItemMenu(of));
    let data = rig.ui.get_sheet();
    assert_eq!(
        (data.more, data.state),
        (SheetMore::Waiting, SheetState::Ready)
    );
    assert_eq!(rig.keys().len(), 3);
    rig.ui.invoke_sheet_more();
    assert_eq!(rig.menus(), 1, "asked once");

    rig.ui.invoke_sheet_key(2);
    let run = rig.last();
    assert_eq!(run.ticket.lane, Lane::ItemRun);
    assert_eq!(*rig.sink.dropped.borrow(), [asked.ticket]);
    rig.answer(&asked, Ok(LmsReply::ItemMenu(menu())));
    rig.finish(&run);
    assert_eq!(rig.ui.get_toast().title, "Added to end");
}

#[test]
fn the_entries_of_lms_come_under_the_keys_and_its_own_keys_are_not_repeated() {
    let rig = opened(Lang::En);
    rig.up();
    rig.gives_more(menu());
    assert_eq!(rig.keys(), ["Play", "Play Next", "Add to End"]);
    let rows = [
        ("On YouTube".into(), true),
        ("Save to Favorites".into(), false),
    ];
    assert_eq!(rig.rows(), rows);
}

#[test]
fn an_answer_after_the_sheet_is_closed_changes_nothing() {
    let rig = opened(Lang::En);
    rig.up();
    rig.ui.invoke_sheet_more();
    let asked = rig.last();
    rig.down();
    assert_eq!(*rig.sink.dropped.borrow(), [asked.ticket]);
    let sent = rig.sink.sent.borrow().len();
    rig.answer(&asked, Ok(LmsReply::ItemMenu(menu())));
    assert!(!rig.ui.get_sheet_open() && !rig.ui.get_toast().shown);

    rig.ui.invoke_browse_item_menu(2);
    rig.answer(&asked, Ok(LmsReply::ItemMenu(menu())));
    assert_eq!(rig.ui.get_sheet().title, "Album 2");
    assert_eq!(rig.ui.get_sheet().more, SheetMore::Offered);
    assert!(rig.rows().is_empty());
    assert_eq!(rig.sink.sent.borrow().len(), sent);
}

#[test]
fn a_menu_that_does_not_come_leaves_the_keys_and_is_asked_again_by_a_touch() {
    for (lang, more, failed) in [
        (Lang::En, "More…", "Couldn’t load · Retry"),
        (Lang::Fr, "Plus…", "Échec du chargement · Réessayer"),
    ] {
        let rig = opened(lang);
        assert_eq!(rig.ui.get_sheet().more_text, more);
        rig.up();
        rig.ui.invoke_sheet_more();
        rig.answer(&rig.last(), Err(LmsFailure::TimedOut));
        let data = rig.ui.get_sheet();
        assert_eq!(
            (data.more, data.state),
            (SheetMore::Failed, SheetState::Ready)
        );
        assert_eq!(data.more_text, failed);
        assert_eq!(rig.keys().len(), 3);
        rig.gives_more(menu());
        assert_eq!(rig.menus(), 2);
        assert_eq!(rig.rows().len(), 2);
    }
}

#[test]
fn a_slow_menu_says_so_in_its_row_until_it_comes() {
    for (lang, more, slow) in [
        (Lang::En, "Loading…", "The server is slow to answer"),
        (
            Lang::Fr,
            "Chargement…",
            "Le serveur met du temps à répondre",
        ),
    ] {
        let rig = opened(lang);
        rig.up();
        rig.wait(Duration::from_secs(4));
        assert_ne!(rig.ui.get_sheet().more_text, slow, "nothing is awaited");
        rig.ui.invoke_sheet_more();
        rig.wait(Duration::from_secs(2));
        assert_eq!(rig.ui.get_sheet().more_text, more);
        rig.wait(Duration::from_secs(2));
        let data = rig.ui.get_sheet();
        assert_eq!((data.more, &*data.more_text), (SheetMore::Waiting, slow));
        assert_eq!(rig.keys().len(), 3);
        rig.answer(&rig.last(), Err(LmsFailure::TimedOut));
        rig.ui.invoke_sheet_more();
        assert_eq!(rig.ui.get_sheet().more_text, more, "a wait of its own");
        rig.wait(Duration::from_secs(4));
        rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu())));
        assert_eq!(rig.rows().len(), 2);
    }
}

#[test]
fn a_slow_menu_left_leaves_nothing_to_the_next_one() {
    let rig = opened(Lang::En);
    rig.up();
    rig.ui.invoke_sheet_more();
    rig.wait(Duration::from_secs(2));
    rig.down();
    rig.ui.invoke_browse_item_menu(2);
    rig.up();
    rig.ui.invoke_sheet_more();
    rig.wait(Duration::from_secs(2));
    assert_eq!(rig.ui.get_sheet().more_text, "Loading…");
    rig.wait(Duration::from_secs(2));
    assert_eq!(rig.ui.get_sheet().more_text, "The server is slow to answer");
}

#[test]
fn a_sheet_that_awaits_its_whole_menu_says_it_is_slow() {
    let rig = Rig::new();
    rig.albums();
    rig.ui.invoke_browse_item_menu(1);
    rig.up();
    assert_eq!(rig.ui.get_sheet().state_title, "Loading…");
    rig.wait(Duration::from_secs(4));
    let data = rig.ui.get_sheet();
    assert_eq!(data.state, SheetState::Waiting);
    assert_eq!(data.state_title, "The server is slow to answer");
    rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu())));
    assert_eq!(rig.ui.get_sheet().state, SheetState::Ready);
}
