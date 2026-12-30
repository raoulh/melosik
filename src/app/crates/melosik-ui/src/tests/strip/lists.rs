//! The lists of a strip in two columns: the row a finger finds in each, the scroll, the swipe.

use super::*;
use crate::scenes::battery::LOW;
use crate::tests::delete::finger;
use melosik_core::AlarmsOwner;

const TOP: f32 = 88.0;
const PITCH: f32 = 101.0;

type Hits = Rc<RefCell<Vec<i32>>>;

/// The box of a row, counted from the first in sight: read from left to right, then down.
fn row(canvas: f32, seen: usize) -> [f32; 4] {
    let wide = (canvas - 16.0) / 2.0;
    let x = if seen.is_multiple_of(2) {
        0.0
    } else {
        wide + 16.0
    };
    [x, TOP + PITCH * (seen / 2) as f32, wide, PITCH - 1.0]
}

pub(super) fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

/// Every handler that opens a row tells its index here in place of its page.
fn hits(screen: &Screen) -> Hits {
    let hits = Hits::default();
    let told = |hits: &Hits| {
        let hits = hits.clone();
        move |row| hits.borrow_mut().push(row)
    };
    screen.ui.on_browse_open_home(told(&hits));
    screen.ui.on_browse_open(told(&hits));
    screen.ui.on_browse_open_search(told(&hits));
    screen.ui.on_pick_open_home(told(&hits));
    screen.ui.on_pick_open(told(&hits));
    screen.ui.on_queue_play(told(&hits));
    screen.ui.on_alarm_open(told(&hits));
    hits
}

pub(super) fn drag(screen: &Screen, path: &[(f32, f32)]) {
    let unit = screen.unit();
    let path: Vec<_> = path.iter().map(|(x, y)| (x * unit, y * unit)).collect();
    finger(&screen.ui, 100, &path);
    render::advance_clock(Duration::from_secs(2));
    screen.rest();
}

/// A list of each page, with the rows it has in sight at least.
const LISTS: [(&str, usize); 6] = [
    ("browse", 4),
    ("browse-albums-list", 6),
    ("search-found", 4),
    ("pick-source", 7),
    ("queue", 6),
    ("alarms-six", 6),
];

pub(super) fn on_strip(name: &str, size: (u32, u32)) -> Screen {
    let mut scene = scene_named(name);
    scene.strip = true;
    Screen::on(scene, size)
}

#[test]
fn a_finger_opens_the_row_it_touches_in_both_columns() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (name, seen) in LISTS {
            let screen = on_strip(name, size);
            let hits = hits(&screen);
            screen.tap(middle(row(canvas, 0)));
            let first = hits.take();
            assert_eq!(first.len(), 1, "{size:?} {name}");
            for rank in 0..seen {
                let [x, y, w, h] = row(canvas, rank);
                for at in [
                    (x + 3.0, y + 3.0),
                    (x + 3.0, y + h - 3.0),
                    (x + w / 2.0, y + 3.0),
                    (x + w / 2.0, y + h - 3.0),
                ] {
                    screen.tap(at);
                    let row = first[0] + rank as i32;
                    assert_eq!(hits.take(), [row], "{size:?} {name} {rank} {at:?}");
                }
            }
            screen.tap((canvas / 2.0, TOP + 50.0));
            assert!(hits.take().is_empty(), "{size:?} {name}: between");
        }
    }
}

#[test]
fn a_list_scrolls_under_a_finger_in_either_column() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for x in [canvas / 4.0, canvas * 3.0 / 4.0] {
            let screen = on_strip("browse-albums-list", size);
            let hits = hits(&screen);
            screen.tap(middle(row(canvas, 1)));
            let before = hits.take();
            drag(&screen, &[(x, 500.0), (x, 399.0), (x, 399.0)]);
            assert!(hits.take().is_empty(), "{size:?} {x}");
            screen.tap(middle(row(canvas, 1)));
            assert_eq!(hits.take(), [before[0] + 2], "{size:?} {x}");
        }
    }
}

#[test]
fn an_alarm_of_either_column_is_swiped_then_deleted() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for rank in [0, 1, 4, 5] {
            let screen = on_strip("alarms-six", size);
            let (x, y) = middle(row(canvas, rank));
            drag(&screen, &[(x + 100.0, y), (x - 150.0, y)]);
            let shown = screen.ui.get_alarm_swipe();
            assert!(shown.open && shown.row == rank as i32, "{size:?} {rank}");
            assert!(!screen.ui.get_editor().open, "{size:?} {rank}");

            let [left, top, wide, high] = row(canvas, rank);
            screen.tap((left + wide - 40.0, top + high / 2.0));
            assert!(screen.ui.get_confirm().open, "{size:?} {rank}");
        }
    }
}

#[test]
fn a_finger_on_the_empty_place_of_an_odd_list_does_nothing() {
    for size in STRIP_SIZES {
        let screen = on_strip("alarms", size);
        assert_eq!(screen.ui.get_alarms().rows.row_count(), 3);
        let shown = screen.rest();
        let hits = hits(&screen);
        let (x, y) = middle(row(canvas(size), 3));
        drag(&screen, &[(x + 100.0, y), (x - 150.0, y)]);
        assert!(!screen.ui.get_alarm_swipe().open, "{size:?}");
        screen.tap((x, y));
        assert!(hits.take().is_empty(), "{size:?}");
        assert!(!screen.ui.get_confirm().open, "{size:?}");
        assert!(screen.sink.sent.borrow().is_empty(), "{size:?}");
        assert!(screen.rest() == shown, "{size:?}");
    }
}

#[test]
fn a_list_starts_under_the_network_banner_and_scrolls_from_there() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for name in ["browse-network-down-list", "alarms-network-down"] {
            let screen = on_strip(name, size);
            let hits = hits(&screen);
            for x in [canvas / 4.0, canvas * 3.0 / 4.0] {
                screen.tap((x, TOP + 50.0));
                assert!(hits.take().is_empty(), "{size:?} {name}: the banner");
            }
            for rank in 0..2 {
                let (x, y) = middle(row(canvas, rank));
                screen.tap((x, y + KEY));
                assert_eq!(hits.take(), [rank as i32], "{size:?} {name}");
            }
        }
    }
}

/// The last line stands at the bottom of the canvas, and above the banner of a low battery.
#[test]
fn the_end_of_a_list_rises_above_the_banner_of_a_low_battery() {
    const BANNER: f32 = 506.0;
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let left = canvas / 4.0;
        for (battery, y) in [(None, BANNER + 30.0), (Some(LOW), BANNER - 50.0)] {
            let mut scene = scene_named("browse-albums-list");
            scene.strip = true;
            if battery.is_some() {
                scene
                    .model
                    .apply(&UiUpdate::Battery(battery), Duration::from_secs(1));
            }
            let screen = Screen::on(scene, size);
            let hits = hits(&screen);
            let last = screen.ui.get_browse_rows().row_count() as i32 - 2;
            for _ in 0..8 {
                drag(&screen, &[(left, 480.0), (left, 120.0), (left, 120.0)]);
            }
            screen.tap((left, y));
            assert_eq!(hits.take(), [last], "{size:?} battery {battery:?}");
        }
    }
}

/// A tap every third of a row, down both columns: the last row is found whole, above the
/// banner as without it.
#[test]
fn the_last_row_of_every_list_scrolls_clear_of_the_banner_of_a_low_battery() {
    for size in STRIP_SIZES {
        let columns = [canvas(size) / 4.0, canvas(size) * 0.75];
        for (name, _) in LISTS {
            // Six tracks or six alarms end above the banner without a scroll.
            let name = match name {
                "queue" => "strip-queue-many",
                "alarms-six" => "strip-alarms-many",
                _ => name,
            };
            let ends = [None, Some(LOW)].map(|battery| {
                let mut scene = scene_named(name);
                scene.strip = true;
                let at = Duration::from_secs(1);
                scene.model.apply(&UiUpdate::Battery(battery), at);
                let screen = Screen::on(scene, size);
                let low = battery.is_some();
                assert_eq!(screen.ui.get_battery_banner().open, low, "{name}");
                let hits = hits(&screen);
                let x = columns[0];
                for _ in 0..8 {
                    drag(&screen, &[(x, 480.0), (x, 120.0), (x, 120.0)]);
                }
                for x in columns {
                    let mut y = if low { 502.0 } else { 590.0 };
                    while y > TOP + 10.0 {
                        screen.tap((x, y));
                        y -= PITCH / 3.0;
                    }
                }
                let hits = hits.take();
                let last = *hits.iter().max().expect(name);
                let times = hits.iter().filter(|row| **row == last).count();
                assert!(times >= 3, "{name} {size:?} low {low}: {last} cut");
                last
            });
            assert_eq!(ends[0], ends[1], "{name} {size:?}");
        }
    }
}

#[test]
fn the_search_of_the_library_opens_from_the_header_of_a_list() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let screen = on_strip("browse-albums-list", size);
        let asked = Rc::new(std::cell::Cell::new(0));
        let count = asked.clone();
        screen
            .ui
            .on_browse_search(move || count.set(count.get() + 1));
        let key = [canvas - 16.0 - 2.0 * KEY, 0.0, KEY, KEY];
        for (at, corner) in corners(key).into_iter().enumerate() {
            screen.tap(corner);
            assert_eq!(asked.get(), at + 1, "{size:?} {corner:?}");
        }
        screen.tap((key[0] - 4.0, 44.0));
        assert_eq!(asked.get(), 4, "{size:?}");
    }
}

pub(super) const SQUARE: (u32, u32) = (720, 720);

/// The window takes another size, on a strip or not.
pub(super) fn turn(ui: &AppWindow, (width, height): (u32, u32), strip: bool) {
    if strip {
        assert!(set_strip(ui, info((width, height))));
    } else {
        set_screen(ui, info((width, height)), None);
        assert!(!ui.get_wide());
    }
    render_capture(ui, width, height).unwrap();
}

#[test]
fn a_window_that_becomes_a_strip_and_back_keeps_the_first_rows() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        let screen = on_strip("browse-albums-list", size);
        let hits = hits(&screen);
        let ui = &screen.ui;
        let x = canvas / 4.0;
        drag(&screen, &[(x, 500.0), (x, 399.0), (x, 399.0)]);
        screen.tap(middle(row(canvas, 0)));
        assert_eq!(hits.take(), [2], "{size:?}");
        turn(ui, SQUARE, false);
        finger(ui, 16, &[(300.0, 149.0)]);
        assert_eq!(hits.take(), [2], "{size:?}: square");
        turn(ui, size, true);
        screen.tap(middle(row(canvas, 0)));
        assert_eq!(hits.take(), [2], "{size:?}: strip again");
    }
}

/// Fourteen alarms, at every hour from midnight.
fn many_alarms() -> UiUpdate {
    let one = scenes::alarm_list("FIP", "FIP").remove(0);
    let at = |hour: u64| {
        let mut alarm = one.clone();
        alarm.id = hour.to_string();
        alarm.spec.time = Duration::from_secs(hour * 3600);
        alarm
    };
    UiUpdate::Alarms((0..14).map(at).collect())
}

/// The alarms in the list, or all of the queue.
fn long_list(name: &str, size: (u32, u32)) -> Screen {
    let mut scene = scene_named(name);
    scene.strip = true;
    scene.model.apply(&many_alarms(), scene.at);
    Screen::on(scene, size)
}

#[test]
fn a_line_half_passed_keeps_its_first_row_in_sight_out_of_the_strip() {
    for size in STRIP_SIZES {
        let canvas = canvas(size);
        for (name, square) in [("strip-queue-many", 253.0), ("alarms", 159.0)] {
            let screen = long_list(name, size);
            let hits = hits(&screen);
            let ui = &screen.ui;
            let x = canvas / 4.0;
            let top = (x, TOP + 10.0);
            screen.tap(top);
            let first = hits.take()[0];
            drag(&screen, &[(x, 500.0), (x, 325.0), (x, 325.0)]);
            screen.tap(top);
            assert_eq!(hits.take(), [first + 2], "{size:?} {name}");
            screen.tap((x, TOP + PITCH * 0.5));
            assert_eq!(hits.take(), [first + 4], "{size:?} {name}: half passed");
            turn(ui, SQUARE, false);
            finger(ui, 16, &[(300.0, square)]);
            assert_eq!(hits.take(), [first + 2], "{size:?} {name}: square");
            turn(ui, size, true);
            screen.tap(middle(row(canvas, 0)));
            assert_eq!(hits.take(), [first + 2], "{size:?} {name}: strip again");
        }
    }
}

#[test]
fn the_alarms_keep_their_place_out_of_the_strip_after_the_server_came_back() {
    for size in STRIP_SIZES {
        let mut scene = scene_named("alarms");
        scene.strip = true;
        scene.model.apply(&many_alarms(), scene.at);
        let away = UiUpdate::AlarmsOf(AlarmsOwner::Absent("Salon".into()));
        scene.model.apply(&away, scene.at);
        let (at, wall) = (scene.at, scene.wall);
        let screen = Screen::on(scene, size);
        let hits = hits(&screen);
        let canvas = canvas(size);
        let x = canvas / 4.0;
        drag(&screen, &[(x, 500.0), (x, 399.0), (x, 399.0)]);
        let back = UiUpdate::AlarmsOf(AlarmsOwner::Joined);
        screen.model.borrow_mut().apply(&back, at);
        present(&screen.ui, &screen.model.borrow(), &wall, at);
        screen.rest();
        screen.tap(middle(row(canvas, 0)));
        assert_eq!(hits.take(), [2], "{size:?}");
        turn(&screen.ui, SQUARE, false);
        finger(&screen.ui, 16, &[(300.0, 159.0)]);
        assert_eq!(hits.take(), [2], "{size:?}: square");
    }
}
