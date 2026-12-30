//! The pages of a strip one over the other, and each of them when the window changes shape.

use super::super::wide::{PAGES, rings};
use super::settings::{cell, drag, full, middle, scroll, setting, to_the_end};
use super::*;
use crate::browse_screen::{BrowseScreen, wire_picker};
use crate::scenes::battery::LOW;
use crate::scenes::date_time::by_hand;
use crate::scenes::settings::Setting;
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

fn low(scene: &mut scenes::Scene) {
    let banner = UiUpdate::Battery(Some(LOW));
    scene.model.apply(&banner, scene.at);
}

#[test]
fn the_night_themes_and_the_volume_go_back_to_the_same_place_of_settings() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for banner in [false, true] {
            let case = format!("{size:?}, low battery {banner}");
            let mut scene = full(None);
            if banner {
                low(&mut scene);
            }
            let screen = Screen::on(scene, size);
            let ui = &screen.ui;
            assert_eq!(ui.get_battery_banner().open, banner, "{case}");
            let row = |row| {
                let [x, y, w, h] = setting(canvas, row, &[]);
                middle([x, y + scroll(&screen), w, h])
            };

            drag(&screen, &[(300.0, 480.0), (300.0, 410.0), (300.0, 410.0)]);
            let (place, settings) = (scroll(&screen), screen.rest());
            assert!(place < 0.0, "{case}: not scrolled");
            screen.tap(row(Setting::Night));
            assert_eq!(ui.get_page(), Page::Night, "{case}");
            let night = screen.rest();
            let rows = if ui.get_night_page().room.is_empty() {
                4
            } else {
                5
            };
            // Under the state of the night, which is above the rows.
            let [x, y, w, h] = cell(canvas, rows - 1, rows);
            screen.tap(middle([x, y + 104.0, w, h]));
            assert_eq!(ui.get_page(), Page::NightTheme, "{case}");
            let themes = screen.rest();
            screen.tap((canvas / 2.0, 270.0));
            assert_eq!(ui.get_page(), Page::NightPreview, "{case}");

            screen.tap(BACK);
            assert_eq!(ui.get_page(), Page::NightTheme, "{case}");
            assert!(screen.rest() == themes, "{case}: other themes");
            screen.tap(BACK);
            assert_eq!(ui.get_page(), Page::Night, "{case}");
            assert!(screen.rest() == night, "{case}: another night");
            screen.tap(BACK);
            assert_eq!(ui.get_page(), Page::Settings, "{case}");
            assert_eq!(scroll(&screen), place, "{case}");
            assert!(screen.rest() == settings, "{case}: settings moved");

            to_the_end(&screen, 300.0);
            let (place, settings) = (scroll(&screen), screen.rest());
            screen.tap(row(Setting::Volume));
            assert_eq!(ui.get_page(), Page::AlarmVolume, "{case}");
            screen.tap(BACK);
            assert_eq!(ui.get_page(), Page::Settings, "{case}");
            assert_eq!(scroll(&screen), place, "{case}: after the volume");
            assert!(screen.rest() == settings, "{case}: after the volume");
        }
    }
}

/// The banner raises the bottom of each of the three pages by itself.
#[test]
fn the_volume_over_the_editor_goes_back_to_it_above_the_low_battery_banner() {
    const HOUR_UP: (f32, f32) = (230.0, 140.0);
    for size in STRIP_SIZES {
        let mut scene = scene_named("strip-alarms-many");
        low(&mut scene);
        let screen = Screen::on(scene, size);
        let ui = &screen.ui;
        assert!(ui.get_battery_banner().open, "{size:?}");
        let top = screen.rest();
        drag(&screen, &[(300.0, 480.0), (300.0, 430.0), (300.0, 430.0)]);
        let list = screen.rest();
        assert!(list != top, "{size:?}: not scrolled");

        screen.tap((300.0, 300.0));
        assert!(ui.get_editor().open, "{size:?}");
        let opened = screen.rest();
        screen.tap(HOUR_UP);
        let edited = screen.rest();
        assert!(edited != opened, "{size:?}: same hour");
        screen.tap(middle([840.0, 416.0, canvas(size) - 856.0, KEY]));
        assert!(ui.get_alarm_volume().for_alarm, "{size:?}");
        assert!(screen.rest() != edited, "{size:?}: no volume");

        screen.tap(BACK);
        assert!(ui.get_editor().open, "{size:?}");
        assert!(screen.rest() == edited, "{size:?}: another editor");
        screen.tap(BACK);
        assert!(!ui.get_editor().open, "{size:?}");
        assert_eq!(ui.get_page(), Page::Alarms, "{size:?}");
        assert!(screen.rest() == list, "{size:?}: the list moved");
    }
}

#[test]
fn an_opened_album_is_where_it_was_once_the_alarm_is_stopped() {
    for size in STRIP_SIZES {
        let mut scene = scene_named("opened-long-30");
        scene.strip = true;
        let (wall, at) = (scene.wall, scene.at);
        let screen = Screen::on(scene, size);
        let ui = &screen.ui;
        let tell = |update: &UiUpdate| {
            screen.model.borrow_mut().apply(update, at);
            present(ui, &screen.model.borrow(), &wall, at);
            screen.rest()
        };
        let top = screen.rest();
        drag(&screen, &[(700.0, 480.0), (700.0, 177.0), (700.0, 177.0)]);
        let album = screen.rest();
        assert!(album != top, "{size:?}: not scrolled");

        assert!(tell(&rings()) != album, "{size:?}: no alarm");
        screen.sink.sent.borrow_mut().clear();
        screen.tap(middle([canvas(size) - 801.0, 306.0, 753.0, 240.0]));
        assert_eq!(*screen.sink.sent.borrow(), [UiCommand::StopAlarm]);
        let after = tell(&UiUpdate::AlarmRinging(None));
        assert_eq!(ui.get_page(), Page::Browse, "{size:?}");
        assert!(after == album, "{size:?}: another album");
    }
}

/// As the application does: a text on two lines is split for the width of its field.
fn turn(ui: &AppWindow, model: &Rc<RefCell<Model>>, size: (u32, u32)) -> Vec<Rgb8Pixel> {
    if STRIP_SIZES.contains(&size) {
        assert!(set_strip(ui, info(size)));
    } else {
        set_screen(ui, info(size), None);
    }
    apply_nothing(ui, model);
    // Twice: a list places its rows from the height it had at the first.
    render_capture(ui, size.0, size.1).unwrap();
    render_capture(ui, size.0, size.1).unwrap().pixels
}

const OTHERS: [(u32, u32); 2] = [(720, 720), (1280, 720)];

/// What the pages show there comes from a server or from a choice: opened empty, they hide what
/// could go off the window.
#[test]
fn a_filled_page_follows_the_window_from_the_strip_to_the_other_shapes_and_back() {
    let scenes = || {
        [
            "strip-opened-album",
            "strip-opened-playlist",
            "strip-opened-playlist-grid",
            "strip-opened-folder",
            "strip-browse-albums-grid",
            "strip-night-page",
            "strip-theme-white",
            "strip-preview-red",
            "strip-volume-own",
            "strip-volume-settings",
            "strip-brightness",
        ]
        .into_iter()
        .map(scene_named)
        .chain([full(None)])
    };
    // The covers are made for the size of the window, the backdrop included.
    let resize = |ui: &AppWindow, model: &_, art: Option<scenes::Art>, size: (u32, u32)| {
        turn(ui, model, size);
        let sides = cover_sizes(ui, size.0, size.1);
        set_cover_pixels(ui, art.and_then(|a| a.covers(sides)).as_ref());
        turn(ui, model, size)
    };
    let mut wrong = Vec::new();
    for rank in 0..scenes().count() {
        let scene = || scenes().nth(rank).unwrap();
        let name = scene().name;
        let direct = OTHERS.map(|size| {
            let ui = offscreen_window().unwrap();
            let scene = scene();
            show_scene(&ui, &scene, size.0, size.1).unwrap();
            assert!(!ui.global::<Theme>().get_strip(), "{name} {size:?}");
            turn(&ui, &Rc::new(RefCell::new(scene.model)), size)
        });
        for size in STRIP_SIZES {
            let scene = scene();
            let art = scene.art;
            let screen = Screen::on(scene, size);
            let (ui, model) = (&screen.ui, &screen.model);
            let page = ui.get_page();
            let first = resize(ui, model, art, size);
            for (other, direct) in OTHERS.into_iter().zip(&direct) {
                if resize(ui, model, art, other) != *direct {
                    wrong.push(format!("{name} {size:?} then {other:?}"));
                }
                assert_eq!(ui.get_page(), page, "{name} {size:?} then {other:?}");
            }
            if resize(ui, model, art, size) != first {
                wrong.push(format!("{name} back to {size:?}"));
            }
            assert_eq!(ui.get_page(), page, "{name} {size:?}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Each page is drawn as if it had been opened in the shape the window has now.
#[test]
fn every_page_follows_the_window_from_the_strip_to_the_other_shapes_and_back() {
    let mut wrong = Vec::new();
    for page in PAGES {
        let opened = |size: (u32, u32)| {
            let mut scene = scene_named("strip-clock");
            // Without it the pages of the clock give way to Settings.
            let clock = UiUpdate::Clock(Some(by_hand()));
            let at = scene.at;
            scene.model.apply(&clock, at);
            let screen = Screen::on(scene, STRIP_SIZES[0]);
            turn(&screen.ui, &screen.model, size);
            screen.ui.invoke_open(page);
            screen.ui.invoke_end_slide();
            // The search starts with the first picture, and its mark turns with the time.
            turn(&screen.ui, &screen.model, size);
            let ended = UiUpdate::Server(ServerView::default());
            screen.model.borrow_mut().apply(&ended, at);
            let shot = turn(&screen.ui, &screen.model, size);
            (screen, shot)
        };
        let direct = OTHERS.map(|size| opened(size).1);
        for size in STRIP_SIZES {
            let (screen, first) = opened(size);
            for (other, direct) in OTHERS.into_iter().zip(&direct) {
                if turn(&screen.ui, &screen.model, other) != *direct {
                    wrong.push(format!("{page:?} {size:?} then {other:?}"));
                }
            }
            if turn(&screen.ui, &screen.model, size) != first {
                wrong.push(format!("{page:?} back to {size:?}"));
            }
            assert_eq!(screen.ui.get_page(), page, "{size:?}");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
