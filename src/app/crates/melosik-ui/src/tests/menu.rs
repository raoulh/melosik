//! The six tiles of the menu: where a tap leads, what stays inside them, what is drawn again.

use super::*;
use crate::render::{Capture, damage, redrawn};
use slint::Rgb8Pixel;

/// The tiles at scale 1: x, y, width, height, the padding on the right, the page each leads to.
const TILES: [(u32, u32, u32, u32, u32, Page); 6] = [
    (16, 100, 336, 284, 16, Page::Clock),
    (368, 100, 336, 292, 16, Page::NowPlaying),
    (16, 400, 336, 144, 12, Page::Queue),
    (368, 400, 336, 144, 12, Page::Browse),
    (16, 560, 336, 144, 12, Page::Alarms),
    (368, 560, 336, 144, 12, Page::Settings),
];
const CLOCK: usize = 0;
const NOW: usize = 1;
const QUEUE: usize = 2;
/// Of the cover in its tile, for a title on one line above an artist: x, y and side.
const COVER: (u32, u32, u32) = (456, 124, 160);

/// The low battery banner, which covers a part of the last tiles.
const BANNER: (u32, u32, u32, u32) = (24, 624, 672, 80);

/// What is left of an area above the banner, all of it when the banner does not reach it.
fn clear_of_banner((x, y, w, h): (u32, u32, u32, u32)) -> (u32, u32, u32, u32) {
    let (left, top, width, height) = BANNER;
    let covered = x < left + width && left < x + w && y < top + height && top < y + h;
    (x, y, w, if covered { top - y } else { h })
}

/// The centered square of a screen, in physical pixels.
struct Square {
    x0: f32,
    y0: f32,
    scale: f32,
}

impl Square {
    fn of(width: u32, height: u32) -> Self {
        let side = width.min(height);
        Self {
            x0: (width - side) as f32 / 2.0,
            y0: (height - side) as f32 / 2.0,
            scale: side as f32 / 720.0,
        }
    }

    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x0 + x * self.scale, self.y0 + y * self.scale)
    }

    /// The first pixel that is not `color` in one row out of four of an area given at scale 1,
    /// a pixel left out all around for the edges that fall between two.
    fn other_than(
        &self,
        color: Rgb8Pixel,
        cap: &Capture,
        (x, y, w, h): (u32, u32, u32, u32),
    ) -> Option<(u32, u32)> {
        let (left, top) = self.at(x as f32, y as f32);
        let (right, bottom) = self.at((x + w) as f32, (y + h) as f32);
        let columns = left.ceil() as u32 + 1..right.floor() as u32 - 1;
        (top.ceil() as u32 + 1..bottom.floor() as u32 - 1)
            .step_by(4)
            .flat_map(|y| columns.clone().map(move |x| (x, y)))
            .find(|(x, y)| cap.pixel(*x, *y) != color)
    }

    fn color(&self, cap: &Capture, x: f32, y: f32) -> Rgb8Pixel {
        let (x, y) = self.at(x, y);
        cap.pixel(x as u32, y as u32)
    }
}

/// The scenes of the menu alone, on a plain ground: what differs from it was drawn.
fn plain_menus() -> Vec<scenes::Scene> {
    let mut menus = scenes::all();
    menus.retain(|s| s.menu && s.finger.is_none() && !s.model.volume_shown(s.at));
    menus.retain(|s| !s.model.ringing() && !s.model.track_error_view(s.at).open);
    for scene in &mut menus {
        scene.art = None;
    }
    menus
}

fn each_tile_leads_to_its_page((w, h): (u32, u32)) {
    let ui = offscreen_window().unwrap();
    let mut scene = scene_named("menu-nothing");
    let square = Square::of(w, h);
    for (x, y, tw, th, _, page) in TILES {
        let (x, y, tw, th) = (x as f32, y as f32, tw as f32, th as f32);
        // Any page but the one of the tile.
        scene.page = if page == Page::Clock {
            Page::NowPlaying
        } else {
            Page::Clock
        };
        for (fx, fy) in [
            (tw / 2.0, th / 2.0),
            (3.0, 3.0),
            (tw - 3.0, 3.0),
            (3.0, th - 3.0),
            (tw - 3.0, th - 3.0),
        ] {
            show_scene(&ui, &scene, w, h).unwrap();
            render_capture(&ui, w, h).unwrap();
            assert!(ui.get_menu_open());
            let (px, py) = square.at(x + fx, y + fy);
            tap(&ui, px, py);
            assert!(!ui.get_menu_open(), "{page:?} {fx},{fy}");
            assert_eq!(ui.get_page(), page, "{fx},{fy}");
        }
    }
}

fn a_tap_between_two_tiles_does_nothing((w, h): (u32, u32)) {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("menu-nothing");
    let square = Square::of(w, h);
    show_scene(&ui, &scene, w, h).unwrap();
    render_capture(&ui, w, h).unwrap();
    for (x, y) in [
        (360.0, 240.0),
        (184.0, 392.0),
        (536.0, 396.0),
        (360.0, 472.0),
        (360.0, 552.0),
        (184.0, 552.0),
        (536.0, 552.0),
        (8.0, 240.0),
        (712.0, 632.0),
        (360.0, 712.0),
    ] {
        let (px, py) = square.at(x, y);
        tap(&ui, px, py);
        assert!(ui.get_menu_open(), "{x},{y}");
        assert_eq!(ui.get_page(), scene.page, "{x},{y}");
    }
}

/// Every state, both languages, labels 30 % longer included.
fn nothing_is_drawn_between_the_tiles_nor_in_their_padding((w, h): (u32, u32)) {
    let ui = offscreen_window().unwrap();
    let square = Square::of(w, h);
    let menus = plain_menus();
    assert!(menus.iter().any(|s| s.name == "menu-long"));
    assert!(menus.iter().any(|s| s.model.battery_banner(&s.wall).open));
    for scene in &menus {
        let name = scene.name;
        show_scene(&ui, scene, w, h).unwrap();
        let cap = render_capture(&ui, w, h).unwrap();
        let banner = ui.get_battery_banner().open;
        let seen = |area| if banner { clear_of_banner(area) } else { area };
        let ground = square.color(&cap, 8.0, 480.0);
        for gap in [
            (0, 96, 16, 624),
            (352, 96, 16, 624),
            (704, 96, 16, 624),
            (0, 384, 368, 16),
            (368, 392, 352, 8),
            (0, 544, 720, 16),
            (0, 704, 720, 16),
        ] {
            assert_eq!(
                square.other_than(ground, &cap, seen(gap)),
                None,
                "{name} {gap:?}"
            );
        }
        for (x, y, tw, th, right, page) in TILES {
            let fill = square.color(&cap, x as f32 + 6.0, (y + 40) as f32);
            assert_ne!(fill, ground, "{name} {page:?}");
            let (y, th) = (y + 24, th - 48);
            for side in [(x, y, 16, th), (x + tw - right, y, right, th)] {
                let drawn = square.other_than(fill, &cap, seen(side));
                assert_eq!(drawn, None, "{name} {page:?}");
            }
        }
    }
}

macro_rules! at_each_size {
    ($($name:ident: $size:literal),* $(,)?) => {
        $(mod $name {
            use super::SIZES;

            #[test]
            fn each_tile_leads_to_its_page() {
                super::each_tile_leads_to_its_page(SIZES[$size]);
            }

            #[test]
            fn a_tap_between_two_tiles_does_nothing() {
                super::a_tap_between_two_tiles_does_nothing(SIZES[$size]);
            }

            #[test]
            fn nothing_is_drawn_between_the_tiles_nor_in_their_padding() {
                super::nothing_is_drawn_between_the_tiles_nor_in_their_padding(SIZES[$size]);
            }
        })*

        #[test]
        fn the_tiles_are_tried_at_every_size() {
            assert!([$($size),*].into_iter().eq(0..SIZES.len()));
        }
    };
}

at_each_size! {
    at_720x720: 0,
    at_480x480: 1,
    at_1080x1080: 2,
    at_1280x400: 3,
    at_800x480: 4,
}

#[test]
fn without_a_track_or_a_server_the_art_does_not_show() {
    let ui = offscreen_window().unwrap();
    let mut menus = scenes::all();
    menus.retain(|s| s.menu);
    let shown = |name: &str| {
        let scene = menus.iter().find(|s| s.name == name).unwrap();
        show_scene(&ui, scene, 720, 720).unwrap();
        render_capture(&ui, 720, 720).unwrap()
    };
    let plain = shown("menu-nothing").pixel(8, 480);
    let left_out = |cap: &Capture| (96..720).all(|y| cap.pixel(8, y) == plain);
    for name in ["menu-unreachable", "menu-network-down"] {
        assert!(left_out(&shown(name)), "{name}");
    }
    assert!(!left_out(&shown("menu-long-title")));
}

#[test]
fn a_pressed_tile_has_one_opaque_color() {
    let ui = offscreen_window().unwrap();
    let pressed = ui.global::<Theme>().get_mn_pressed();
    let pressed = Rgb8Pixel::new(pressed.red(), pressed.green(), pressed.blue());
    let mut scenes = scenes::all();
    scenes.retain(|s| s.name.starts_with("pressed-menu-"));
    for (name, tile) in [
        ("pressed-menu-clock", CLOCK),
        ("pressed-menu-now", NOW),
        ("pressed-menu-queue", QUEUE),
    ] {
        let scene = scenes.iter().find(|s| s.name == name).unwrap();
        let cap = capture_scene(&ui, scene, 720, 720).unwrap();
        for (i, (x, y, w, h, ..)) in TILES.into_iter().enumerate() {
            let edge = [(x + 4, y + h / 2), (x + w - 5, y + h / 2)];
            let on = edge.iter().all(|(x, y)| cap.pixel(*x, *y) == pressed);
            assert_eq!(on, i == tile, "{name}, tile {i}");
        }
    }
}

/// Whether each of `areas` lies in the area given at scale 1, a pixel of rounding allowed.
fn within(areas: &[(i32, i32, i32, i32)], (x, y, w, h): (u32, u32, u32, u32)) -> bool {
    let (x, y) = (x.cast_signed(), y.cast_signed());
    let (right, bottom) = (x + w.cast_signed(), y + h.cast_signed());
    areas.iter().all(|(ax, ay, aw, ah)| {
        *ax >= x - 1 && *ay >= y - 1 && ax + aw <= right + 1 && ay + ah <= bottom + 1
    })
}

#[test]
fn only_the_text_that_changes_is_drawn_again() {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("menu");
    show_scene(&ui, &scene, 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    let mut model = scene.model.clone();
    let at = scene.at;
    let same = damage(|| present(&ui, &model, &scene.wall, at));
    assert_eq!(same, [], "a tick that changes nothing");

    let mut wall = scene.wall;
    wall.minute = (wall.minute + 1) % 60;
    let minute = damage(|| present(&ui, &model, &wall, at));
    assert!(!minute.is_empty());
    assert!(within(&minute, (16, 136, 336, 160)), "{minute:?}");

    let alarm = damage(|| {
        model.apply(&melosik_core::UiUpdate::NextAlarm(None), at);
        present(&ui, &model, &wall, at);
    });
    assert!(!alarm.is_empty());
    assert!(within(&alarm, (124, 560, 216, 144)), "{alarm:?}");

    let mut now = ui.get_menu_now();
    now.title = "Pasilda".into();
    let title = damage(|| ui.set_menu_now(now));
    assert!(!title.is_empty());
    assert!(within(&title, (384, 100, 304, 292)), "{title:?}");
}

/// The line of a name is lower than its letters: "Settings" goes below 652, the bottom of its box.
#[test]
fn the_tail_of_a_letter_is_whole() {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named("menu"), 720, 720).unwrap();
    let cap = render_capture(&ui, 720, 720).unwrap();
    let lit = |y| (476..690).any(|x| cap.pixel(x, y).r > 120);
    assert!(lit(651) && lit(652));
    assert!(!lit(655));
}

#[test]
fn a_closed_menu_draws_nothing() {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named("settings"), 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    ui.set_menu_clock(MenuClock {
        time: crate::written::clock_time(melosik_core::TimeFormat::H24, 23, 59),
        ..Default::default()
    });
    ui.set_menu_now(MenuNow {
        title: "Pasilda".into(),
        ..Default::default()
    });
    assert!(!redrawn(Duration::from_secs(1)));
}

#[test]
fn an_open_menu_at_rest_draws_nothing() {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named("menu"), 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    for _ in 0..5 {
        assert!(!redrawn(Duration::from_millis(400)));
    }
}

#[test]
fn a_cover_that_comes_moves_nothing_of_its_tile() {
    let ui = offscreen_window().unwrap();
    show_scene(&ui, &scene_named("menu"), 720, 720).unwrap();
    let with = render_capture(&ui, 720, 720).unwrap();
    ui.set_has_cover(false);
    let without = render_capture(&ui, 720, 720).unwrap();
    let (x, y, side) = COVER;
    let mut drawn = 0;
    for py in (0..720).step_by(4) {
        for px in 0..720 {
            if with.pixel(px, py) != without.pixel(px, py) {
                let inside = (x..x + side).contains(&px) && (y..y + side).contains(&py);
                assert!(inside, "{px},{py}");
                drawn += 1;
            }
        }
    }
    assert!(drawn > side * side / 8, "{drawn} pixels of the cover");
}
