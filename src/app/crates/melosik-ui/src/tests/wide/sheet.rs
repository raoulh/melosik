//! The room the words of a wide sheet have, on the narrowest of the wide screens, and what a slide
//! beside its rows does.

use super::*;
use crate::tests::wide_menu::lines;

/// The widths `sheet.slint` gives its words, on a canvas 720 high.
struct Room {
    key: f32,
    row: f32,
    more: f32,
    head: f32,
    state: f32,
    retry: f32,
}

impl Room {
    fn of(ui: &AppWindow) -> Self {
        let theme = ui.global::<Theme>();
        let window = ui.window().size().width as f32;
        let margins =
            theme.get_sh_wide_list_x() + theme.get_sh_wide_list_r() + theme.get_sh_wide_row_lbl_x();
        let scale = theme.get_scale();
        let row = window - margins - theme.get_sh_wide_row_lbl_r();
        Self {
            key: theme.get_sh_key_w() / scale,
            row: row / scale,
            more: row.max(theme.get_sh_wide_more_lbl_w()) / scale,
            head: theme.get_sh_head_w() / scale,
            state: (window - 2.0 * theme.get_gap()) / scale,
            retry: (theme.get_sh_retry_w() - 2.0 * theme.get_press_grow()) / scale,
        }
    }
}

#[test]
fn no_text_of_a_wide_sheet_is_wider_than_its_box() {
    let mut seen = 0;
    for scene in scenes::all() {
        if scene.sheet.is_none() && scene.queue.is_none() {
            continue;
        }
        let name = scene.name;
        let long = name.ends_with("-long") || scene.sheet.is_some_and(|sheet| sheet.long_labels);
        let screen = Screen::on(scene, (1280, 800));
        let sheet = screen.ui.get_sheet();
        if !screen.ui.get_sheet_open() || sheet.modes {
            continue;
        }
        seen += 1;
        let room = Room::of(&screen.ui);
        let fits = |text: &str, size, weight, room, most| {
            let lines = lines(text, size, weight, room);
            assert!(
                lines.is_some_and(|n| n <= most),
                "{name} {text:?}: {lines:?}"
            );
        };
        for key in screen.ui.get_sheet_keys().iter() {
            fits(&key.text, 28.0, 300.0, room.key, 2);
        }
        // LMS sets no bound on the words of a row: the third line is cut.
        for row in screen.ui.get_sheet_rows().iter() {
            fits(&row.text, 28.0, 300.0, room.row, if long { 3 } else { 2 });
        }
        fits(&sheet.more_text, 28.0, 300.0, room.more, 2);
        fits(&sheet.state_title, 32.0, 300.0, room.state, 2);
        fits(&sheet.action, 28.0, 600.0, room.retry, 1);
        if !sheet.of_item {
            fits(&sheet.title, 36.0, 600.0, room.head, 1);
        }
    }
    assert!(seen > 20, "{seen}");
}

/// The left half of a wide sheet has nothing to scroll, and the list of the page is behind it.
#[test]
fn a_slide_beside_the_rows_of_a_wide_sheet_leaves_the_list_behind_where_it_is() {
    for size in WIDE {
        let screen = Screen::named("album-menu-many", size);
        let slide = |x: f32| {
            let path = [650.0, 300.0, 300.0].map(|y| (x * screen.unit(), y * screen.unit()));
            // Held at its end, or the list would run on.
            finger(&screen.ui, 100, &path);
            screen.rest()
        };
        let shown = screen.rest();
        // Over a key, between two, and at the edge of the rows.
        for x in [128.0, 244.0, 500.0, 716.0] {
            assert!(slide(x) == shown, "{size:?} {x}");
        }
        let rows = slide(900.0);
        assert!(rows != shown, "{size:?}: the rows");

        screen.ui.set_sheet_open(false);
        let page = screen.rest();
        assert!(slide(500.0) != page, "{size:?}: the page");
    }
}
