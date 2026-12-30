//! Every page of the application in the strip form.

use super::super::wide::PAGES;
use super::*;
use crate::scenes::date_time::by_hand;

#[test]
fn no_page_of_a_strip_stays_in_its_square() {
    let names = include_str!("../../../ui/page.slint").split(',').count();
    assert_eq!(PAGES.len(), names, "a page is missing from the list");
    let screen = Screen::named("clock-day", STRIP_SIZES[0]);
    let square: Vec<_> = PAGES
        .into_iter()
        .filter(|page| !screen.ui.invoke_has_strip(*page))
        .collect();
    assert_eq!(square, []);
}

/// Its form is really drawn: something is shown on each side of the square it would be in.
#[test]
fn every_page_of_a_strip_goes_past_the_sides_of_the_square() {
    let mut narrow = Vec::new();
    for (width, height) in STRIP_SIZES {
        let side = 720.0 * height as f32 / 594.0;
        let edge = ((width as f32 - side) / 2.0) as usize;
        for page in PAGES {
            // This page is only its keyboard, which the results open.
            let mut scene = scene_named(match page {
                Page::Search => "search-keyboard",
                _ => "clock-day",
            });
            // Without it the pages of the clock give way to Settings.
            let clock = UiUpdate::Clock(Some(by_hand()));
            scene.model.apply(&clock, scene.at);
            let screen = Screen::on(scene, (width, height));
            screen.ui.invoke_open(page);
            screen.ui.invoke_end_slide();
            assert_eq!(screen.ui.get_page(), page, "{width}x{height}");
            let shot = screen.rest();
            let ground = shot[0];
            let drawn = |from: usize, to: usize| {
                shot.chunks(width as usize)
                    .any(|row| row[from..to].iter().any(|pixel| *pixel != ground))
            };
            let right = drawn(width as usize - edge, width as usize);
            // The preview of a theme has its close key at the left, and all the rest centred.
            if !drawn(0, edge) || !right && page != Page::NightPreview {
                narrow.push(format!("{page:?} {width}x{height}"));
            }
        }
    }
    assert_eq!(narrow, [""; 0]);
}

/// Drawn after another shape, a page is the one drawn at once in this shape: same page, same
/// content, and nothing left of the places of the other form.
#[test]
fn a_window_that_changes_shape_keeps_its_page_and_what_it_shows() {
    let over = [
        "menu-clock",
        "track-error-menu",
        "alarm-edit",
        "delete",
        "ringing",
        "off-day",
        "pick-source",
        "password-masked",
    ];
    let pages = PAGES.into_iter().map(|page| match page {
        // Its scenes start from another page.
        Page::Queue => scene_named("queue"),
        // At rest, a list at its top and no caret: a spinner turns between two pictures, a list
        // scrolled in columns has no such place in one, and `present` puts the caret back.
        Page::Browse => scene_named("browse-albums-list"),
        Page::ZoneCities => scene_named("cities-other-region"),
        Page::Server => scene_named("server-list"),
        Page::Search => scene_named("search-keyboard-empty"),
        page => {
            let mut scenes = scenes::all().into_iter();
            let scene = scenes.find(|scene| scene.page == page);
            scene.unwrap_or_else(|| panic!("no scene of {page:?}"))
        }
    });
    let ui = offscreen_window().unwrap();
    let (mut seen, mut changed) = (Vec::new(), Vec::new());
    for scene in pages.chain(over.into_iter().map(scene_named)) {
        for (from, to) in [
            ((720, 720), STRIP_SIZES[0]),
            ((1280, 720), STRIP_SIZES[0]),
            (STRIP_SIZES[0], (720, 720)),
            (STRIP_SIZES[0], (1280, 720)),
        ] {
            show_scene(&ui, &scene, from.0, from.1).unwrap();
            render_capture(&ui, from.0, from.1).unwrap();
            let page = ui.get_page();
            seen.push(page);
            set_screen(&ui, info(to), None);
            ui.window().set_size(slint::PhysicalSize::new(to.0, to.1));
            let covers = scene
                .art
                .and_then(|a| a.covers(cover_sizes(&ui, to.0, to.1)));
            set_cover_pixels(&ui, covers.as_ref());
            let turned = render_capture(&ui, to.0, to.1).unwrap().pixels;
            assert_eq!(ui.get_page(), page, "{} {from:?} {to:?}", scene.name);
            show_scene(&ui, &scene, to.0, to.1).unwrap();
            if turned != render_capture(&ui, to.0, to.1).unwrap().pixels {
                changed.push(format!("{} {from:?} {to:?}", scene.name));
            }
        }
    }
    assert!(PAGES.iter().all(|page| seen.contains(page)), "{seen:?}");
    assert_eq!(changed, [""; 0]);
}
