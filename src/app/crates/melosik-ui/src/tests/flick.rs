//! The lists of the settings and of the alarms, left while they still glide.

use super::slide::{later, rest};
use super::*;
use crate::browse_screen::tests::flick_by;

const SQUARE: (u32, u32) = (720, 720);
const FRAME: Duration = Duration::from_millis(20);
/// Less than a slide: the page left is still there.
const PART: Duration = Duration::from_millis(60);
const SLID: Duration = Duration::from_secs(1);

fn glides(ui: &AppWindow) -> bool {
    later(ui, FRAME) != later(ui, FRAME)
}

struct Way {
    scene: &'static str,
    /// The top of the list, when the window owns its place.
    top: fn(&AppWindow),
    open: fn(&AppWindow),
    /// The app says where the list opens.
    placed: bool,
}

const WAYS: &[Way] = &[
    Way {
        scene: "cities-america",
        top: |ui| ui.set_cities_scroll(0.0),
        open: |ui| {
            ui.invoke_open_region(1);
            ui.set_cities_scroll(ui.invoke_cities_start());
            ui.invoke_open(Page::ZoneCities);
        },
        placed: true,
    },
    Way {
        scene: "settings",
        top: |ui| ui.set_settings_scroll(0.0),
        open: |ui| {
            ui.set_settings_scroll(0.0);
            ui.invoke_choose(Page::Settings);
        },
        placed: true,
    },
    Way {
        scene: "network-list-many",
        top: |_| {},
        open: |ui| ui.invoke_open(Page::Network),
        placed: false,
    },
    Way {
        scene: "alarms-six",
        top: |_| {},
        open: |ui| ui.invoke_choose(Page::Alarms),
        placed: false,
    },
];

/// Enough networks in range for a list that glides.
fn lengthen(ui: &AppWindow) {
    let mut data = ui.get_network();
    let rows: Vec<_> = (0..4).flat_map(|_| data.rows.iter()).collect();
    data.rows = ModelRc::new(VecModel::from(rows));
    ui.set_network(data);
}

#[test]
fn a_list_left_while_it_glides_opens_still_and_where_the_app_puts_it() {
    let mut wrong = Vec::new();
    for way in WAYS {
        for wait in [SLID, PART] {
            let (ui, _, _) = alarms_with_sink(way.scene);
            let page = ui.get_page();
            ui.invoke_back();
            rest(&ui);
            (way.open)(&ui);
            let opened = rest(&ui);
            assert_eq!(ui.get_page(), page, "{}", way.scene);

            lengthen(&ui);
            (way.top)(&ui);
            rest(&ui);
            // Slow enough for the end of the shortest list to be far.
            flick_by(&ui, SQUARE, 12.0);
            if !glides(&ui) {
                wrong.push(format!("{}: does not glide", way.scene));
            }
            ui.invoke_back();
            later(&ui, wait);
            (way.open)(&ui);
            let shown = later(&ui, SLID);
            let then = rest(&ui);
            if shown != then {
                wrong.push(format!("{} {wait:?}: moves", way.scene));
            }
            if way.placed && then != opened {
                wrong.push(format!("{} {wait:?}: elsewhere", way.scene));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_list_that_glides_when_an_alarm_rings_is_found_where_it_was() {
    let mut wrong = Vec::new();
    for way in WAYS {
        let (ui, _, _) = alarms_with_sink(way.scene);
        lengthen(&ui);
        (way.top)(&ui);
        let top = rest(&ui);
        flick_by(&ui, SQUARE, 12.0);
        if !glides(&ui) {
            wrong.push(format!("{}: does not glide", way.scene));
        }
        let left = later(&ui, FRAME);
        assert!(left != top, "{}", way.scene);
        ui.set_ringing(true);
        later(&ui, Duration::ZERO);
        rest(&ui);
        ui.set_ringing(false);
        if later(&ui, FRAME) != left {
            wrong.push(format!("{}: elsewhere", way.scene));
        }
        if rest(&ui) != left {
            wrong.push(format!("{}: moves", way.scene));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}
