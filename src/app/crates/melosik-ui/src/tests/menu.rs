//! The six tiles of the menu: where a tap leads, what stays inside them, what is drawn again.

use super::*;
use crate::render::{Capture, damage, redrawn};
use slint::Rgb8Pixel;

/// Of an area at scale 1: x, y, width and height.
type Area = (f32, f32, f32, f32);

struct Tile {
    area: Area,
    /// On the left and on the right, where nothing is drawn.
    padding: (f32, f32),
    page: Page,
}

const PAGES: [Page; 6] = [
    Page::Clock,
    Page::NowPlaying,
    Page::Queue,
    Page::Browse,
    Page::Alarms,
    Page::Settings,
];
const CLOCK: usize = 0;
const NOW: usize = 1;
const QUEUE: usize = 2;
const ALARMS: usize = 4;

/// What is left of an area above the banner, all of it when the banner does not reach it.
fn clear_of((left, top, width, height): Area, (x, y, w, h): Area) -> Area {
    let covered = x < left + width && left < x + w && y < top + height && top < y + h;
    (x, y, w, if covered { top - y } else { h })
}

/// Where the menu is drawn, in physical pixels: the whole wide screen, or its centered square.
struct Canvas {
    x0: f32,
    y0: f32,
    scale: f32,
    /// Its height being 720.
    width: f32,
}

impl Canvas {
    fn of(ui: &AppWindow, width: u32, height: u32) -> Self {
        let side = width.min(height);
        let scale = side as f32 / 720.0;
        let drawn = if ui.get_wide() { width } else { side };
        Self {
            x0: (width - drawn) as f32 / 2.0,
            y0: (height - side) as f32 / 2.0,
            scale,
            width: drawn as f32 / scale,
        }
    }

    fn is_wide(&self) -> bool {
        self.width > 720.0
    }

    fn tiles(&self) -> [Tile; 6] {
        let areas = if self.is_wide() {
            let (large, small) = ((self.width - 64.0) / 2.0, (self.width - 96.0) / 4.0);
            let under = |n: f32| (24.0 + n * (small + 16.0), 460.0, small, 244.0);
            [
                (24.0, 100.0, large, 344.0),
                (40.0 + large, 100.0, large, 344.0),
                under(0.0),
                under(1.0),
                under(2.0),
                under(3.0),
            ]
        } else {
            [
                (16.0, 100.0, 336.0, 284.0),
                (368.0, 100.0, 336.0, 292.0),
                (16.0, 400.0, 336.0, 144.0),
                (368.0, 400.0, 336.0, 144.0),
                (16.0, 560.0, 336.0, 144.0),
                (368.0, 560.0, 336.0, 144.0),
            ]
        };
        std::array::from_fn(|n| Tile {
            area: areas[n],
            padding: match (self.is_wide(), n) {
                (true, NOW) => (32.0, 32.0),
                (false, QUEUE..) => (16.0, 12.0),
                _ => (16.0, 16.0),
            },
            page: PAGES[n],
        })
    }

    /// Of the cover in its tile, for a title on one line above an artist: x, y and side.
    fn cover(&self) -> (f32, f32, f32) {
        if self.is_wide() {
            (self.width / 2.0 + 40.0, 192.0, 160.0)
        } else {
            (456.0, 124.0, 160.0)
        }
    }

    /// The low battery banner, which covers a part of the last tiles.
    fn banner(&self) -> Area {
        (24.0, 624.0, self.width - 48.0, 80.0)
    }

    /// Around the tiles, where the ground shows.
    fn gaps(&self) -> Vec<Area> {
        if !self.is_wide() {
            return vec![
                (0.0, 96.0, 16.0, 624.0),
                (352.0, 96.0, 16.0, 624.0),
                (704.0, 96.0, 16.0, 624.0),
                (0.0, 384.0, 368.0, 16.0),
                (368.0, 392.0, 352.0, 8.0),
                (0.0, 544.0, 720.0, 16.0),
                (0.0, 704.0, 720.0, 16.0),
            ];
        }
        let small = (self.width - 96.0) / 4.0;
        let beside = |n: f32| (8.0 + n * (small + 16.0), 460.0, 16.0, 244.0);
        vec![
            (0.0, 96.0, 24.0, 624.0),
            (self.width - 24.0, 96.0, 24.0, 624.0),
            (self.width / 2.0 - 8.0, 96.0, 16.0, 364.0),
            beside(1.0),
            beside(2.0),
            beside(3.0),
            (0.0, 444.0, self.width, 16.0),
            (0.0, 704.0, self.width, 16.0),
        ]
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
        (x, y, w, h): Area,
    ) -> Option<(u32, u32)> {
        let (left, top) = self.at(x, y);
        let (right, bottom) = self.at(x + w, y + h);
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

/// The two shapes of the menu, at scale 1.
const SHAPES: [(u32, u32); 2] = [(720, 720), (1280, 720)];

/// The square and wide scenes of the menu alone, on a plain ground: what differs from it was drawn.
fn plain_menus() -> Vec<scenes::Scene> {
    let mut menus = scenes::all();
    menus.retain(|s| s.menu && s.finger.is_none() && !s.model.volume_shown(s.at));
    menus.retain(|s| !s.strip);
    menus.retain(|s| !s.model.ringing() && !s.model.track_error_view(s.at).open);
    for scene in &mut menus {
        scene.art = None;
    }
    menus
}

fn each_tile_leads_to_its_page((w, h): (u32, u32)) {
    let ui = offscreen_window().unwrap();
    let mut scene = scene_named("menu-nothing");
    show_scene(&ui, &scene, w, h).unwrap();
    let canvas = Canvas::of(&ui, w, h);
    for Tile { area, page, .. } in canvas.tiles() {
        let (x, y, tw, th) = area;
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
            let (px, py) = canvas.at(x + fx, y + fy);
            tap(&ui, px, py);
            assert!(!ui.get_menu_open(), "{page:?} {fx},{fy}");
            assert_eq!(ui.get_page(), page, "{fx},{fy}");
        }
    }
}

fn a_tap_between_two_tiles_does_nothing((w, h): (u32, u32)) {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("menu-nothing");
    show_scene(&ui, &scene, w, h).unwrap();
    render_capture(&ui, w, h).unwrap();
    let canvas = Canvas::of(&ui, w, h);
    let places = if canvas.is_wide() {
        let small = (canvas.width - 96.0) / 4.0;
        let beside = |n: f32| (16.0 + n * (small + 16.0), 580.0);
        vec![
            (canvas.width / 2.0, 270.0),
            (canvas.width / 4.0, 452.0),
            (canvas.width * 0.75, 452.0),
            beside(1.0),
            beside(2.0),
            beside(3.0),
            (12.0, 270.0),
            (canvas.width - 12.0, 580.0),
            (canvas.width / 2.0, 712.0),
        ]
    } else {
        vec![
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
        ]
    };
    for (x, y) in places {
        let (px, py) = canvas.at(x, y);
        tap(&ui, px, py);
        assert!(ui.get_menu_open(), "{x},{y}");
        assert_eq!(ui.get_page(), scene.page, "{x},{y}");
    }
}

/// Every state, both languages, labels 30 % longer included.
fn nothing_is_drawn_between_the_tiles_nor_in_their_padding((w, h): (u32, u32)) {
    let ui = offscreen_window().unwrap();
    let menus = plain_menus();
    assert!(menus.iter().any(|s| s.name == "menu-long"));
    assert!(menus.iter().any(|s| s.model.battery_banner(&s.wall).open));
    for scene in &menus {
        let name = scene.name;
        show_scene(&ui, scene, w, h).unwrap();
        let cap = render_capture(&ui, w, h).unwrap();
        let canvas = Canvas::of(&ui, w, h);
        let banner = ui.get_battery_banner().open;
        let seen = |area| {
            if banner {
                clear_of(canvas.banner(), area)
            } else {
                area
            }
        };
        let ground = canvas.color(&cap, 8.0, 480.0);
        for gap in canvas.gaps() {
            let drawn = canvas.other_than(ground, &cap, seen(gap));
            assert_eq!(drawn, None, "{name} {gap:?}");
        }
        for tile in canvas.tiles() {
            let ((x, y, tw, th), page) = (tile.area, tile.page);
            let fill = canvas.color(&cap, x + 6.0, y + 40.0);
            assert_ne!(fill, ground, "{name} {page:?}");
            let (left, right) = tile.padding;
            // Clear of the rounded corners.
            let (y, th) = (y + 24.0, th - 48.0);
            for side in [(x, y, left, th), (x + tw - right, y, right, th)] {
                let drawn = canvas.other_than(fill, &cap, seen(side));
                assert_eq!(drawn, None, "{name} {page:?}");
            }
        }
    }
}

macro_rules! at_each_size {
    ($($name:ident: $size:literal),* $(,)?) => {
        $(mod $name {
            use super::squares_and_wide;

            #[test]
            fn each_tile_leads_to_its_page() {
                super::each_tile_leads_to_its_page(squares_and_wide()[$size]);
            }

            #[test]
            fn a_tap_between_two_tiles_does_nothing() {
                super::a_tap_between_two_tiles_does_nothing(squares_and_wide()[$size]);
            }

            #[test]
            fn nothing_is_drawn_between_the_tiles_nor_in_their_padding() {
                super::nothing_is_drawn_between_the_tiles_nor_in_their_padding(squares_and_wide()[$size]);
            }
        })*

        #[test]
        fn the_tiles_are_tried_at_every_size() {
            assert!([$($size),*].into_iter().eq(0..squares_and_wide().len()));
        }
    };
}

at_each_size! {
    at_720x720: 0,
    at_480x480: 1,
    at_1080x1080: 2,
    at_1000x400: 3,
    at_800x480: 4,
    at_1280x720: 5,
    at_1024x600: 6,
    at_1280x800: 7,
}

#[test]
fn without_a_track_or_a_server_the_art_does_not_show() {
    let ui = offscreen_window().unwrap();
    for (w, h) in SHAPES {
        let shown = |name: &str| {
            show_scene(&ui, &scene_named(name), w, h).unwrap();
            render_capture(&ui, w, h).unwrap()
        };
        let plain = shown("menu-nothing").pixel(8, 480);
        let left_out = |cap: &Capture| (96..720).all(|y| cap.pixel(8, y) == plain);
        for name in ["menu-unreachable", "menu-network-down"] {
            assert!(left_out(&shown(name)), "{name} {w}x{h}");
        }
        assert!(!left_out(&shown("menu-long-title")), "{w}x{h}");
    }
}

#[test]
fn a_pressed_tile_has_one_opaque_color() {
    let ui = offscreen_window().unwrap();
    let pressed = ui.global::<Theme>().get_mn_pressed();
    let pressed = Rgb8Pixel::new(pressed.red(), pressed.green(), pressed.blue());
    for (w, h) in SHAPES {
        for (name, held) in [
            ("pressed-menu-clock", CLOCK),
            ("pressed-menu-now", NOW),
            ("pressed-menu-queue", QUEUE),
        ] {
            let cap = capture_scene(&ui, &scene_named(name), w, h).unwrap();
            let canvas = Canvas::of(&ui, w, h);
            for (i, tile) in canvas.tiles().into_iter().enumerate() {
                let (x, y, tw, th) = tile.area;
                let on = [x + 4.0, x + tw - 5.0]
                    .iter()
                    .all(|x| canvas.color(&cap, *x, y + th / 2.0) == pressed);
                assert_eq!(on, i == held, "{name} {w}x{h}, tile {i}");
            }
        }
    }
}

/// Whether each of `areas` lies in the area given at scale 1, a pixel of rounding allowed.
fn within(areas: &[(i32, i32, i32, i32)], (x, y, w, h): Area) -> bool {
    areas.iter().all(|(ax, ay, aw, ah)| {
        *ax as f32 >= x - 1.0
            && *ay as f32 >= y - 1.0
            && (ax + aw) as f32 <= x + w + 1.0
            && (ay + ah) as f32 <= y + h + 1.0
    })
}

#[test]
fn only_the_text_that_changes_is_drawn_again() {
    for (w, h) in SHAPES {
        let ui = offscreen_window().unwrap();
        let scene = scene_named("menu");
        show_scene(&ui, &scene, w, h).unwrap();
        render_capture(&ui, w, h).unwrap();
        let canvas = Canvas::of(&ui, w, h);
        let tiles = canvas.tiles();
        let mut model = scene.model.clone();
        let at = scene.at;
        let same = damage(|| present(&ui, &model, &scene.wall, at));
        assert_eq!(same, [], "a tick that changes nothing");

        let mut wall = scene.wall;
        wall.minute = (wall.minute + 1) % 60;
        let minute = damage(|| present(&ui, &model, &wall, at));
        assert!(!minute.is_empty());
        let (x, y, tw, _) = tiles[CLOCK].area;
        // The time and the date.
        let (top, both) = if canvas.is_wide() {
            (45.0, 200.0)
        } else {
            (36.0, 160.0)
        };
        assert!(within(&minute, (x, y + top, tw, both)), "{minute:?}");

        let alarm = damage(|| {
            model.apply(&melosik_core::UiUpdate::NextAlarm(None), at);
            present(&ui, &model, &wall, at);
        });
        assert!(!alarm.is_empty());
        let (x, y, tw, th) = tiles[ALARMS].area;
        // The icon is beside the text in the square, above it in the wide form.
        let text = if canvas.is_wide() {
            (x + 16.0, y + 96.0, tw - 32.0, th - 96.0)
        } else {
            (x + 108.0, y, tw - 120.0, th)
        };
        assert!(within(&alarm, text), "{alarm:?}");

        let mut now = ui.get_menu_now();
        now.title = "Pasilda".into();
        let title = damage(|| ui.set_menu_now(now));
        assert!(!title.is_empty());
        let (x, y, tw, th) = tiles[NOW].area;
        let text = if canvas.is_wide() {
            (x + 220.0, y, tw - 252.0, th)
        } else {
            (x + 16.0, y, tw - 32.0, th)
        };
        assert!(within(&title, text), "{title:?}");
    }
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
    for (w, h) in SHAPES {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene_named("settings"), w, h).unwrap();
        render_capture(&ui, w, h).unwrap();
        render_capture(&ui, w, h).unwrap();
        ui.set_menu_clock(MenuClock {
            time: crate::written::clock_time(melosik_core::TimeFormat::H24, 23, 59),
            ..Default::default()
        });
        ui.set_menu_now(MenuNow {
            title: "Pasilda".into(),
            ..Default::default()
        });
        assert!(!redrawn(Duration::from_secs(1)), "{w}x{h}");
    }
}

#[test]
fn an_open_menu_at_rest_draws_nothing() {
    for (w, h) in SHAPES {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene_named("menu"), w, h).unwrap();
        render_capture(&ui, w, h).unwrap();
        render_capture(&ui, w, h).unwrap();
        for _ in 0..5 {
            assert!(!redrawn(Duration::from_millis(400)), "{w}x{h}");
        }
    }
}

#[test]
fn a_cover_that_comes_moves_nothing_of_its_tile() {
    for (w, h) in SHAPES {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene_named("menu"), w, h).unwrap();
        let with = render_capture(&ui, w, h).unwrap();
        ui.set_has_cover(false);
        let without = render_capture(&ui, w, h).unwrap();
        let (x, y, side) = Canvas::of(&ui, w, h).cover();
        let mut drawn = 0;
        for py in (0..h).step_by(4) {
            for px in 0..w {
                if with.pixel(px, py) != without.pixel(px, py) {
                    let (left, top) = (px as f32 - x, py as f32 - y);
                    let inside = (0.0..side).contains(&left) && (0.0..side).contains(&top);
                    assert!(inside, "{px},{py} {w}x{h}");
                    drawn += 1;
                }
            }
        }
        assert!(drawn as f32 > side * side / 8.0, "{drawn} pixels {w}x{h}");
    }
}
