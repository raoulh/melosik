//! Fingers on the menu of an item in the wide layout: its keys at the left, its rows at the right.

use super::*;

const KEYS: [&str; 3] = ["key play", "key next", "key add"];
const ROW: f32 = 100.0;
/// The first row, under the top of the sheet.
const LIST_Y: f32 = 16.0;
const KEY_Y: f32 = 120.0;
/// Near the left and the right end of a row.
const ROW_ENDS: [f32; 2] = [724.0, -20.0];

/// The menu of an album, up, with `rows` entries.
fn opened(size: (u32, u32), keys: bool, rows: usize) -> Queue {
    let rig = Rig::new();
    rig.albums();
    rig.ui.invoke_browse_item_menu(1);
    rig.up();
    let actions = [
        KnownAction::Play,
        KnownAction::PlayNext,
        KnownAction::AddToEnd,
    ];
    let known = actions.into_iter().zip(KEYS.map(|key| command(key, false)));
    let menu = ItemMenu {
        title: None,
        known: if keys { known.collect() } else { Vec::new() },
        entries: (0..rows)
            .map(|i| ItemEntry {
                text: format!("Row {i}"),
                command: command(&format!("row {i}"), false),
            })
            .collect(),
    };
    rig.answer(&rig.last(), Ok(LmsReply::ItemMenu(menu)));
    let queue = Queue {
        rig,
        size: Cell::new(size),
    };
    queue.turn_to(size);
    queue
}

/// The three keys of an album, `rows` entries, then "More…".
fn with_more(size: (u32, u32), rows: usize) -> Queue {
    let rig = more::opened(Lang::En);
    rig.up();
    let row = |i| crate::SheetChoice {
        text: format!("Row {i}").into(),
        ..Default::default()
    };
    let rows: Vec<_> = (0..rows).map(row).collect();
    rig.ui.set_sheet_rows(slint::ModelRc::from(rows.as_slice()));
    let queue = Queue {
        rig,
        size: Cell::new(size),
    };
    queue.turn_to(size);
    queue
}

/// Where the top of the sheet has to be.
fn top(keys: bool, rows: usize) -> f32 {
    if rows > 6 {
        return 146.0;
    }
    let height = match (keys, rows) {
        (false, 0) => 360.0,
        (true, _) => (24.0 + ROW * rows as f32).max(280.0),
        (false, _) => (24.0 + ROW * rows as f32).max(120.0),
    };
    720.0 - height
}

/// The command sent since `sent`, in words.
fn ran(queue: &Queue, sent: usize) -> Option<String> {
    match queue.since(sent)? {
        LmsAction::Menu { command, .. } => Some(command.cmd.join(" ")),
        other => panic!("{other:?}"),
    }
}

/// What a tap runs on a menu just opened.
fn tapped(size: (u32, u32), (keys, rows): (bool, usize), at: (f32, f32)) -> Option<String> {
    let queue = opened(size, keys, rows);
    let sent = queue.rig.sent();
    queue.tap(at);
    ran(&queue, sent)
}

#[test]
fn each_key_answers_over_its_whole_width_and_nothing_between_two() {
    for size in WIDE {
        for rows in [1, 6] {
            let y = top(true, rows) + KEY_Y;
            for (i, key) in KEYS.into_iter().enumerate() {
                let left = 24.0 + 232.0 * i as f32;
                for at in [(left + 4.0, y + 4.0), (left + 204.0, y + 132.0)] {
                    let ran = tapped(size, (true, rows), at);
                    assert_eq!(ran.as_deref(), Some(key), "{size:?} {rows} {at:?}");
                }
            }
            for at in [
                (12.0, y + 68.0),
                (244.0, y + 68.0),
                (476.0, y + 68.0),
                (708.0, y + 68.0),
                (128.0, y - 6.0),
                (128.0, y + 142.0),
            ] {
                assert_eq!(tapped(size, (true, rows), at), None, "{size:?} {at:?}");
            }
        }
    }
}

#[test]
fn each_row_answers_at_both_ends_of_the_right_half() {
    for size in WIDE {
        for (keys, rows) in [(true, 1), (false, 1), (false, 3), (true, 6), (false, 6)] {
            let first = top(keys, rows) + LIST_Y;
            for i in 0..rows {
                let y = first + ROW * i as f32;
                for (x, dy) in [(ROW_ENDS[0], 4.0), (ROW_ENDS[1], 96.0)] {
                    let ran = tapped(size, (keys, rows), (x, y + dy));
                    let row = Some(format!("row {i}"));
                    assert_eq!(ran, row, "{size:?} {keys} {rows} {x}");
                }
            }
            for x in [716.0, -8.0] {
                let ran = tapped(size, (keys, rows), (x, first + 50.0));
                assert_eq!(ran, None, "{size:?} {keys} {rows} {x}");
            }
        }
    }
}

#[test]
fn the_sheet_is_as_high_as_its_rows_and_never_less_than_its_left_half() {
    for size in WIDE {
        for keys in [true, false] {
            for rows in [0, 1, 3, 6, 7, 12] {
                let top = top(keys, rows);
                let what = format!("{size:?} {keys} {rows}");
                for (y, open) in [(top + 3.0, true), (top - 3.0, false)] {
                    let queue = opened(size, keys, rows);
                    let sent = queue.rig.sent();
                    queue.tap((400.0, y));
                    assert_eq!(queue.rig.ui.get_sheet_open(), open, "{what} {y}");
                    assert_eq!(queue.since(sent), None, "{what} {y}");
                }
            }
        }
    }
}

#[test]
fn past_six_rows_the_right_half_scrolls_alone_to_the_last() {
    for size in WIDE {
        for (keys, rows) in [(true, 7), (false, 7), (true, 12), (false, 12)] {
            let what = format!("{size:?} {keys} {rows}");
            let scrolled = || {
                let queue = opened(size, keys, rows);
                for _ in 0..4 {
                    queue.slide((-200.0, 600.0), (0.0, -400.0));
                    queue.rig.wait(Duration::from_secs(2));
                    queue.draw();
                }
                queue
            };
            for x in ROW_ENDS {
                let queue = scrolled();
                let sent = queue.rig.sent();
                queue.tap((x, 662.0));
                let last = Some(format!("row {}", rows - 1));
                assert_eq!(ran(&queue, sent), last, "{what} {x}");
            }
            if keys {
                let queue = scrolled();
                let sent = queue.rig.sent();
                queue.tap((128.0, top(keys, rows) + KEY_Y + 68.0));
                assert_eq!(ran(&queue, sent).as_deref(), Some(KEYS[0]), "{what}");
            }
        }
    }
}

#[test]
fn more_answers_at_both_ends_and_counts_as_a_row() {
    for size in WIDE {
        for rows in [0, 5, 6] {
            let top = top(true, rows + 1);
            for x in ROW_ENDS {
                let queue = with_more(size, rows);
                let sent = queue.rig.sent();
                let y = if rows < 6 {
                    top + LIST_Y + ROW * rows as f32 + 50.0
                } else {
                    queue.slide((-200.0, 600.0), (0.0, -400.0));
                    queue.rig.wait(Duration::from_secs(2));
                    queue.draw();
                    662.0
                };
                queue.tap((x, y));
                let asked = queue.since(sent);
                let what = format!("{size:?} {rows} {x}: {asked:?}");
                assert!(matches!(asked, Some(LmsAction::ItemMenu(_))), "{what}");
            }
            for (y, open) in [(top + 3.0, true), (top - 3.0, false)] {
                let queue = with_more(size, rows);
                queue.tap((400.0, y));
                let shown = queue.rig.ui.get_sheet_open();
                assert_eq!(shown, open, "{size:?} {rows} {y}");
            }
        }
    }
}

#[test]
fn a_drag_that_starts_on_the_left_half_moves_no_row_and_runs_nothing() {
    for size in WIDE {
        let top = top(true, 12);
        let on_key = (128.0, top + KEY_Y + 68.0);
        for (from, by) in [
            ((400.0, 600.0), (0.0, -300.0)),
            (on_key, (0.0, 300.0)),
            (on_key, (0.0, -100.0)),
            ((700.0, 600.0), (100.0, -300.0)),
            ((700.0, 600.0), (0.0, -300.0)),
        ] {
            let queue = opened(size, true, 12);
            let sent = queue.rig.sent();
            queue.slide(from, by);
            queue.rig.wait(Duration::from_secs(2));
            queue.draw();
            let what = format!("{size:?} {from:?} {by:?}");
            assert_eq!(queue.since(sent), None, "{what}");
            assert!(queue.rig.ui.get_sheet_open(), "{what}");
            queue.tap((-200.0, top + LIST_Y + 50.0));
            assert_eq!(ran(&queue, sent).as_deref(), Some("row 0"), "{what}");
        }
    }
}

#[test]
fn only_the_cross_of_the_left_half_closes() {
    for size in WIDE {
        for (keys, rows) in [(true, 1), (false, 1), (true, 6)] {
            let top = top(keys, rows);
            for (at, open) in [
                ((620.0, top + 20.0), false),
                ((700.0, top + 100.0), false),
                ((608.0, top + 60.0), true),
                ((712.0, top + 60.0), true),
                ((400.0, top + 60.0), true),
            ] {
                let queue = opened(size, keys, rows);
                let sent = queue.rig.sent();
                queue.tap(at);
                let what = format!("{size:?} {keys} {rows} {at:?}");
                assert_eq!(queue.rig.ui.get_sheet_open(), open, "{what}");
                assert_eq!(queue.since(sent), None, "{what}");
            }
        }
    }
}

#[test]
fn a_touch_beside_the_menu_on_its_way_up_runs_nothing() {
    const ON_A_ROW: (f32, f32) = (300.0, 200.0);
    for size in WIDE {
        let touched = |menu: bool, at| {
            let rig = Rig::new();
            rig.go(Page::Browse);
            rig.settle(0, &[]);
            let from = rig.sent();
            rig.ui.invoke_browse_open_home(0);
            rig.settle(from, &(0..12).map(album).collect::<Vec<_>>());
            let queue = Queue {
                rig,
                size: Cell::new(size),
            };
            queue.turn_to(size);
            if menu {
                queue.rig.ui.invoke_browse_item_menu(1);
                render_after(&queue.rig.ui, size.0, size.1, Duration::ZERO).unwrap();
            }
            let sent = queue.rig.sent();
            finger(&queue.rig.ui, 16, &[queue.at(at)]);
            (queue, sent)
        };
        let (bare, sent) = touched(false, ON_A_ROW);
        assert!(bare.since(sent).is_some(), "{size:?}: no row there");
        // The last two are where the sheet will be, and is not yet.
        for at in [
            (4.0, 4.0),
            (-4.0, 4.0),
            ON_A_ROW,
            (300.0, 500.0),
            (-300.0, 500.0),
        ] {
            let what = format!("{size:?} {at:?}");
            let (queue, sent) = touched(true, at);
            let risen = queue.rig.ui.get_sheet_rise();
            assert!((0.0..0.6).contains(&risen), "{what}: {risen}");
            queue.rig.wait(Duration::from_secs(1));
            queue.draw();
            assert_eq!(queue.since(sent), None, "{what}");
            assert!(!queue.rig.ui.get_menu_open(), "{what}");
            assert_eq!(queue.rig.ui.get_page(), Page::Browse, "{what}");
        }
    }
}

#[test]
fn the_veil_closes_the_menu_at_the_four_corners_of_the_page() {
    for size in WIDE {
        for x in [4.0, -4.0] {
            for y in [4.0, top(true, 3) - 4.0] {
                let queue = opened(size, true, 3);
                let sent = queue.rig.sent();
                let what = format!("{size:?} {x},{y}");
                let at = [queue.at((x, y))];
                finger(&queue.rig.ui, 16, &at);
                assert!(!queue.rig.ui.get_sheet_open(), "{what}");
                render_after(&queue.rig.ui, size.0, size.1, Duration::ZERO).unwrap();
                // On its way down, it still covers the page.
                finger(&queue.rig.ui, 16, &at);
                let risen = queue.rig.ui.get_sheet_rise();
                assert!((0.1..1.0).contains(&risen), "{what}: {risen}");
                queue.draw();
                assert_eq!(queue.since(sent), None, "{what}");
                assert!(!queue.rig.ui.get_menu_open(), "{what}");
                assert_eq!(queue.rig.ui.get_page(), Page::Browse, "{what}");
            }
        }
    }
}
