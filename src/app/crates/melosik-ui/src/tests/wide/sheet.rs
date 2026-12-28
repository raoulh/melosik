//! The room the words of a wide sheet have, on the narrowest of the wide screens.

use super::*;
use crate::tests::wide_menu::lines;

const KEY: f32 = 208.0;
const ROW: f32 = 300.0;
const HEAD: f32 = 560.0;
const STATE: f32 = 1152.0;
const RETRY: f32 = 240.0;

#[test]
fn no_text_of_a_wide_sheet_is_wider_than_its_box() {
    let mut seen = 0;
    for scene in scenes::all() {
        if scene.sheet.is_none() && scene.queue.is_none() {
            continue;
        }
        let name = scene.name;
        let long = scene.sheet.is_some_and(|sheet| sheet.long_labels);
        let screen = Screen::on(scene, (800, 480));
        let sheet = screen.ui.get_sheet();
        if !screen.ui.get_sheet_open() || sheet.modes {
            continue;
        }
        seen += 1;
        let fits = |text: &str, size, weight, room, most| {
            let lines = lines(text, size, weight, room);
            assert!(
                lines.is_some_and(|n| n <= most),
                "{name} {text:?}: {lines:?}"
            );
        };
        for key in screen.ui.get_sheet_keys().iter() {
            fits(&key.text, 28.0, 300.0, KEY, 2);
        }
        // LMS sets no bound on the words of a row: the third line is cut.
        for row in screen.ui.get_sheet_rows().iter() {
            fits(&row.text, 28.0, 300.0, ROW, if long { 3 } else { 2 });
        }
        fits(&sheet.more_text, 28.0, 300.0, ROW, 2);
        fits(&sheet.state_title, 32.0, 300.0, STATE, 2);
        fits(&sheet.action, 28.0, 600.0, RETRY, 1);
        if !sheet.of_item {
            fits(&sheet.title, 36.0, 600.0, HEAD, 1);
        }
    }
    assert!(seen > 20, "{seen}");
}
