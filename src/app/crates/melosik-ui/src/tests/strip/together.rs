//! The pages of a strip one over the other, and each of them when the window changes shape.

use super::super::wide::PAGES;
use super::*;
use crate::browse_screen::{BrowseScreen, wire_picker};
use crate::scenes::date_time::by_hand;
use crate::tests::delete::finger;
use crate::tests::keyboard::apply_nothing;
use crate::text::Lang;
use melosik_core::ServerView;

/// The key that goes back, on every page.
const BACK: (f32, f32) = (60.0, 44.0);

/// The editor is above the list and the choice of a source above the editor: both are found
/// again as they were left.
#[test]
fn the_editor_and_the_list_under_the_choice_of_a_source_keep_their_places() {
    const HOUR_UP: (f32, f32) = (230.0, 140.0);
    const SOURCE: (f32, f32) = (1100.0, 401.0);
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-alarms-many", size);
        let picker = BrowseScreen::picker(Lang::En, screen.sink.clone(), None);
        let model = screen.model.clone();
        wire_picker(&screen.ui, picker, model, || Duration::ZERO);
        let ui = &screen.ui;
        let top = screen.rest();
        let path = [(300.0, 480.0), (300.0, 430.0), (300.0, 430.0)];
        let path = path.map(|(x, y)| (x * screen.unit(), y * screen.unit()));
        finger(ui, 100, &path);
        render::advance_clock(Duration::from_secs(2));
        let list = screen.rest();
        assert!(list != top, "{size:?}: not scrolled");

        screen.tap((300.0, 300.0));
        assert!(ui.get_editor().open, "{size:?}");
        let opened = screen.rest();
        screen.tap(HOUR_UP);
        let edited = screen.rest();
        assert!(edited != opened, "{size:?}: same hour");

        screen.tap(SOURCE);
        assert!(ui.get_picking(), "{size:?}");
        assert!(screen.rest() != edited, "{size:?}");
        screen.tap(BACK);
        assert!(!ui.get_picking() && ui.get_editor().open, "{size:?}");
        assert!(screen.rest() == edited, "{size:?}: another editor");
        screen.tap(BACK);
        assert!(!ui.get_editor().open, "{size:?}");
        assert_eq!(ui.get_page(), Page::Alarms, "{size:?}");
        assert!(screen.rest() == list, "{size:?}: the list moved");
    }
}

/// Each page is drawn as if it had been opened in the shape the window has now.
#[test]
fn every_page_follows_the_window_from_the_strip_to_the_other_shapes_and_back() {
    const OTHERS: [(u32, u32); 2] = [(720, 720), (1280, 720)];
    let turn = |screen: &Screen, size: (u32, u32)| {
        let ui = &screen.ui;
        if STRIP_SIZES.contains(&size) {
            assert!(set_strip(ui, info(size)));
        } else {
            set_screen(ui, info(size), None);
        }
        // As the application does: a text on two lines is split for the width of its field.
        apply_nothing(ui, &screen.model);
        // Twice: a list places its rows from the height it had at the first.
        render_capture(ui, size.0, size.1).unwrap();
        render_capture(ui, size.0, size.1).unwrap().pixels
    };
    let mut wrong = Vec::new();
    for page in PAGES {
        let opened = |size: (u32, u32)| {
            let mut scene = scene_named("strip-clock");
            // Without it the pages of the clock give way to Settings.
            let clock = UiUpdate::Clock(Some(by_hand()));
            let at = scene.at;
            scene.model.apply(&clock, at);
            let screen = Screen::on(scene, STRIP_SIZES[0]);
            turn(&screen, size);
            screen.ui.invoke_open(page);
            screen.ui.invoke_end_slide();
            // The search starts with the first picture, and its mark turns with the time.
            turn(&screen, size);
            let ended = UiUpdate::Server(ServerView::default());
            screen.model.borrow_mut().apply(&ended, at);
            let shot = turn(&screen, size);
            (screen, shot)
        };
        let direct = OTHERS.map(|size| opened(size).1);
        for size in STRIP_SIZES {
            let (screen, first) = opened(size);
            for (other, direct) in OTHERS.into_iter().zip(&direct) {
                if turn(&screen, other) != *direct {
                    wrong.push(format!("{page:?} {size:?} then {other:?}"));
                }
            }
            if turn(&screen, size) != first {
                wrong.push(format!("{page:?} back to {size:?}"));
            }
            assert_eq!(screen.ui.get_page(), page, "{size:?}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
