//! The wide layout: a page with a wide form beside one in its square, what a tap finds in each,
//! the window that turns from one shape to the other.

use super::date_time::width;
use super::delete::finger;
use super::slide::slide_time;
use super::*;
use crate::scenes::date_time::by_hand;
use slint::Rgb8Pixel;

/// The third is one of `SIZES`.
pub(crate) const WIDE: [(u32, u32); 3] = [WIDE_SIZES[0], WIDE_SIZES[1], (800, 480)];
const MENU: (f32, f32) = (60.0, 44.0);
/// Of Now Playing, in its square.
const PLAY: (f32, f32) = (360.0, 620.0);
/// Pixels of a sharp corner that may round further than their neighbours. One column of a page
/// out of its place has hundreds.
const STRAY: usize = 10;

const PAGES: [Page; 27] = [
    Page::Clock,
    Page::NowPlaying,
    Page::Queue,
    Page::Browse,
    Page::Alarms,
    Page::Settings,
    Page::Language,
    Page::NightTheme,
    Page::NightPreview,
    Page::AlarmVolume,
    Page::PlayerName,
    Page::Server,
    Page::Network,
    Page::PlaylistName,
    Page::Search,
    Page::About,
    Page::NetworkInfo,
    Page::Licences,
    Page::LicenceText,
    Page::IdleDelay,
    Page::Brightness,
    Page::Night,
    Page::BatteryLevel,
    Page::DateTime,
    Page::TimeZone,
    Page::ZoneCities,
    Page::SetClock,
];

pub(super) struct Screen {
    pub(super) ui: AppWindow,
    pub(super) sink: Rc<Sink>,
    size: (u32, u32),
}

impl Screen {
    fn on(scene: scenes::Scene, size: (u32, u32)) -> Self {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene, size.0, size.1).unwrap();
        assert!(ui.get_wide(), "{size:?}");
        // The page of the scene is told as a change once: wired, it would open that page anew.
        render_capture(&ui, size.0, size.1).unwrap();
        let sink = Rc::new(Sink::default());
        let at = scene.at;
        let model = Rc::new(RefCell::new(scene.model));
        wire_commands(&ui, model, sink.clone(), move || at);
        let screen = Self { ui, sink, size };
        screen.rest();
        screen
    }

    pub(super) fn named(name: &str, size: (u32, u32)) -> Self {
        Self::on(scene_named(name), size)
    }

    pub(super) fn unit(&self) -> f32 {
        self.size.1 as f32 / 720.0
    }

    /// Width of the window, its height being 720.
    pub(super) fn width(&self) -> f32 {
        self.size.0 as f32 / self.unit()
    }

    fn margin(&self) -> f32 {
        (self.width() - 720.0) / 2.0
    }

    /// A tap in the canvas of the wide layout.
    pub(super) fn tap(&self, (x, y): (f32, f32)) {
        tap(&self.ui, x * self.unit(), y * self.unit());
        self.ui.invoke_end_slide();
        self.rest();
    }

    /// A tap in the centered square, at scale 1.
    pub(super) fn tap_in_square(&self, (x, y): (f32, f32)) {
        self.tap((self.margin() + x, y));
    }

    pub(super) fn rest(&self) -> Vec<Rgb8Pixel> {
        let (w, h) = self.size;
        render_capture(&self.ui, w, h).unwrap().pixels
    }

    fn later(&self, by: Duration) -> Vec<Rgb8Pixel> {
        let (w, h) = self.size;
        render::render_after(&self.ui, w, h, by).unwrap().pixels
    }

    /// Taps all over both margins of the square; tells how many.
    pub(super) fn tap_beside(&self) -> usize {
        let mut taps = 0;
        for x in [4.0, 60.0, self.margin() - 4.0] {
            for y in (4..720).step_by(89) {
                self.tap((x, y as f32));
                self.tap((self.width() - x, y as f32));
                taps += 2;
            }
        }
        taps
    }

    /// The pixels of `shot` in both margins of the square.
    fn beside(&self, shot: &[Rgb8Pixel]) -> Vec<Rgb8Pixel> {
        let (w, h) = self.size;
        let margin = ((w - h) / 2) as usize;
        shot.chunks(w as usize)
            .flat_map(|row| [&row[..margin], &row[row.len() - margin..]].concat())
            .collect()
    }

    pub(super) fn found(&self) -> (Page, bool, usize) {
        let sent = self.sink.sent.borrow().len();
        (self.ui.get_page(), self.ui.get_menu_open(), sent)
    }

    /// How many pixels are not those of `left` then `right`, whole and side by side, where
    /// `front` says. Each text and picture is put on a whole pixel by itself, and its edges
    /// with it: a pixel may take any shade between those around its place.
    fn stray(
        &self,
        front: f32,
        shot: &[Rgb8Pixel],
        left: &[Rgb8Pixel],
        right: &[Rgb8Pixel],
    ) -> usize {
        const SHADES: u8 = 16;
        const CHANNELS: [fn(&Rgb8Pixel) -> u8; 3] = [|p| p.r, |p| p.g, |p| p.b];
        let width = self.size.0 as usize;
        assert!((0.2..0.8).contains(&front), "{front}");
        let edge = (width as f32 * (1.0 - front)).round() as usize;
        let expected: Vec<_> = left
            .chunks(width)
            .zip(right.chunks(width))
            .flat_map(|(left, right)| [&left[width - edge..], &right[..width - edge]].concat())
            .collect();
        let rows: Vec<_> = expected.chunks(width).collect();
        let is_near = |x: usize, y: usize, pixel: Rgb8Pixel| {
            let columns = x.saturating_sub(1)..(x + 2).min(width);
            let around = &rows[y.saturating_sub(1)..(y + 2).min(rows.len())];
            let near = || around.iter().flat_map(|row| &row[columns.clone()]);
            CHANNELS.iter().all(|of| {
                let low = near().map(of).min().unwrap();
                let high = near().map(of).max().unwrap();
                (low.saturating_sub(SHADES)..=high.saturating_add(SHADES)).contains(&of(&pixel))
            })
        };
        (0..shot.len())
            .filter(|at| shot[*at] != expected[*at])
            .filter(|at| !is_near(at % width, at / width, shot[*at]))
            .count()
    }

    /// Between the two pages of the first level there is no way back, only to the other.
    fn leave_for(&self, page: Page) {
        if self.ui.get_page() == Page::NowPlaying {
            self.ui.invoke_open(page);
        } else {
            self.ui.invoke_back();
        }
    }

    /// Opens `page` and comes back, looking at the start, on the way and at the end of both
    /// slides.
    fn there_and_back(&self, page: Page) {
        let ui = &self.ui;
        let part = slide_time(ui) / 5;
        let from = ui.get_page();
        let what = format!("{from:?} {page:?} {:?}", self.size);
        let left = self.rest();
        ui.invoke_open(page);
        ui.invoke_end_slide();
        let right = self.rest();
        assert_eq!(ui.get_page(), page, "{what}");
        assert!(left != right, "{what}");
        self.leave_for(from);
        ui.invoke_end_slide();
        assert!(self.rest() == left, "{what}: back at once");

        ui.invoke_open(page);
        assert!(ui.get_sliding(), "{what}");
        assert!(self.later(Duration::ZERO) == left, "{what}: start");
        let shot = self.later(part);
        let stray = self.stray(ui.get_front(), &shot, &left, &right);
        assert!(stray < STRAY, "{what}: {stray} on the way");
        assert!(self.rest() == right, "{what}: end");
        self.leave_for(from);
        assert!(self.later(Duration::ZERO) == right, "{what}: start back");
        let shot = self.later(part);
        let stray = self.stray(ui.get_front(), &shot, &left, &right);
        assert!(stray < STRAY, "{what}: {stray} on the way back");
        assert!(self.rest() == left, "{what}: end back");
    }
}

#[test]
fn every_page_slides_beside_the_wide_clock() {
    let mut scene = scene_named("clock-day");
    // Without it the pages of the clock give way to Settings.
    let clock = UiUpdate::Clock(Some(by_hand()));
    scene.model.apply(&clock, scene.at);
    let screen = Screen::on(scene, (800, 480));
    for page in PAGES.into_iter().filter(|page| *page != Page::Clock) {
        screen.there_and_back(page);
    }
}

#[test]
fn a_page_slides_by_the_width_of_the_window_at_every_wide_size() {
    for size in WIDE {
        Screen::named("clock-day", size).there_and_back(Page::Settings);
        // Both in their square.
        Screen::named("now-playing", size).there_and_back(Page::Settings);
        // Both over the whole width.
        Screen::named("clock-day", size).there_and_back(Page::Alarms);
    }
}

#[test]
fn the_menu_leaves_whole_beside_the_wide_clock() {
    for size in WIDE {
        let screen = Screen::named("now-playing", size);
        screen.tap_in_square(MENU);
        assert!(screen.ui.get_menu_open());
        let menu = screen.rest();
        screen.ui.invoke_open(Page::Clock);
        assert!(screen.later(Duration::ZERO) == menu, "{size:?}");
        let shot = screen.later(slide_time(&screen.ui) / 5);
        let front = screen.ui.get_front();
        let clock = screen.rest();
        assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?}");
        let stray = screen.stray(front, &shot, &clock, &menu);
        assert!(stray < STRAY, "{size:?}: {stray}");
    }
}

#[test]
fn each_target_of_the_wide_clock_answers_where_it_is_drawn() {
    for size in WIDE {
        let day = || Screen::named("clock-day", size);
        let right = day().width() - 24.0;
        let lands = |(x, y): (f32, f32), page: Page, menu: bool| {
            let screen = day();
            screen.tap((x, y));
            assert_eq!(screen.found(), (page, menu, 0), "{size:?} {x},{y}");
        };
        lands(MENU, Page::Clock, true);
        for (top, page) in [(104.0, Page::Alarms), (408.0, Page::NowPlaying)] {
            for x in [right - 320.0, right - 162.0, right - 4.0] {
                lands((x, top + 4.0), page, false);
                lands((x, top + 276.0), page, false);
            }
            for (x, y) in [
                (right - 328.0, top + 140.0),
                (right + 4.0, top + 140.0),
                (right - 162.0, top - 4.0),
                (right - 162.0, top + 284.0),
            ] {
                lands((x, y), Page::Clock, false);
            }
        }
        // The time, the date and where the cards of the square are.
        for at in [(400.0, 300.0), (400.0, 430.0), (180.0, 560.0)] {
            lands(at, Page::Clock, false);
        }
    }
}

#[test]
fn the_wide_clock_without_an_alarm_adds_one() {
    for size in WIDE {
        let screen = Screen::named("clock-no-alarm", size);
        assert!(!screen.ui.get_editor().open);
        screen.tap((screen.width() - 186.0, 298.0));
        assert!(screen.ui.get_editor().open, "{size:?}");
        // The editor covers the cards on both sides of its square.
        let shown = screen.rest();
        for x in [20.0, screen.width() - 40.0] {
            screen.tap((x, 500.0));
            assert!(screen.ui.get_editor().open, "{size:?} {x}");
            assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?} {x}");
        }
        assert!(screen.rest() == shown, "{size:?}");
    }
}

#[test]
fn the_banner_of_the_wide_clock_opens_the_network() {
    for size in WIDE {
        let scene = scenes::all().into_iter().find(|scene| {
            let view = scene.model.clock_view(&scene.wall, scene.at);
            scene.page == Page::Clock && view.banner_opens && !view.snoozed && !view.no_server
        });
        let screen = Screen::on(scene.unwrap(), size);
        for x in [28.0, screen.width() - 372.0 - 28.0] {
            screen.tap((x, 540.0));
            assert_eq!(screen.ui.get_page(), Page::Network, "{size:?} {x}");
            screen.ui.invoke_back();
            screen.ui.invoke_end_slide();
            screen.rest();
        }
        screen.tap((screen.width() - 372.0, 540.0));
        assert_eq!(screen.ui.get_page(), Page::Clock, "{size:?}: beside it");
    }
}

#[test]
fn a_tap_in_the_margins_of_a_square_page_does_nothing() {
    for size in WIDE {
        for (name, page, menu) in [
            ("now-playing", Page::NowPlaying, false),
            ("settings", Page::Settings, false),
            ("menu", Page::NowPlaying, true),
            // Over the wide Clock, whose cards reach into the margin.
            ("menu-clock", Page::Clock, true),
        ] {
            let screen = Screen::named(name, size);
            screen.ui.set_menu_open(menu);
            let shown = screen.rest();
            let (page_at, _, _) = screen.found();
            assert!(menu || page_at == page, "{name}");
            screen.tap_beside();
            assert_eq!(screen.found(), (page_at, menu, 0), "{name} {size:?}");
            assert!(screen.rest() == shown, "{name} {size:?}");
        }
    }
}

#[test]
fn a_tap_beside_a_ringing_alarm_reaches_nothing() {
    for size in WIDE {
        for name in ["ringing", "ringing-over-menu"] {
            let screen = Screen::named(name, size);
            let before = screen.found();
            let shown = screen.rest();
            assert!(screen.ui.get_ringing(), "{name} {size:?}");
            screen.tap_beside();
            assert_eq!(screen.found(), before, "{name} {size:?}");
            assert!(screen.ui.get_ringing(), "{name} {size:?}");
            assert!(screen.rest() == shown, "{name} {size:?}");
        }
    }
}

#[test]
fn a_tap_beside_a_dialog_reaches_nothing_and_the_page_stays_in_sight() {
    for size in WIDE {
        let screen = Screen::named("alarms-six", size);
        let list = screen.beside(&screen.rest());
        let row = 150.0 + 104.0;
        let from = (screen.width() - 224.0, row);
        let points = [from, (from.0 - 200.0, row)];
        let points = points.map(|(x, y)| (x * screen.unit(), y * screen.unit()));
        finger(&screen.ui, 16, &points);
        screen.rest();
        screen.tap((screen.width() - 88.0, row));
        assert!(screen.ui.get_confirm().open, "{size:?}");
        let shown = screen.rest();
        let veiled = screen.beside(&shown);
        let darker = |of: fn(&Rgb8Pixel) -> u8| {
            let brightest = |shot: &[Rgb8Pixel]| shot.iter().map(of).max().unwrap();
            brightest(&veiled) < brightest(&list)
        };
        assert!(darker(|p| p.r) && darker(|p| p.g), "{size:?}: no veil");
        let ground = veiled[0];
        let drawn = veiled.iter().filter(|p| **p != ground).count();
        assert!(drawn > veiled.len() / 100, "{size:?}: {drawn}");

        let before = screen.found();
        assert!(screen.tap_beside() > 0);
        assert!(screen.ui.get_confirm().open, "{size:?}");
        assert!(!screen.ui.get_editor().open, "{size:?}");
        assert_eq!(screen.found(), before, "{size:?}");
        assert!(screen.rest() == shown, "{size:?}");
    }
}

#[test]
fn a_full_page_question_takes_the_whole_window() {
    for size in WIDE {
        // Over a page in its wide form, then over one in its square.
        for name in ["queue-clear", "playlist-replace"] {
            let screen = Screen::named(name, size);
            let open =
                || screen.ui.get_queue_confirm().open || screen.ui.get_playlist_confirm().open;
            assert!(open(), "{name} {size:?}");
            let shown = screen.rest();
            let ground = screen.ui.global::<Theme>().get_card_solid().to_argb_u8();
            let ground = Rgb8Pixel::new(ground.red, ground.green, ground.blue);
            let beside = screen.beside(&shown);
            assert!(beside.iter().all(|p| *p == ground), "{name} {size:?}");
            let (w, h) = (size.0 as usize, size.1 as usize);
            assert_eq!(shown[w * (h / 20) + w / 2], ground, "{name} {size:?}");

            let before = screen.found();
            screen.tap_beside();
            assert!(open(), "{name} {size:?}");
            assert_eq!(screen.found(), before, "{name} {size:?}");
            assert!(screen.rest() == shown, "{name} {size:?}");
        }
    }
}

#[test]
fn a_page_in_its_square_answers_where_it_is_drawn() {
    for size in WIDE {
        let screen = Screen::named("now-playing", size);
        screen.tap_in_square(PLAY);
        assert_eq!(screen.found(), (Page::NowPlaying, false, 1), "{size:?}");
        screen.tap_in_square(MENU);
        assert_eq!(screen.found(), (Page::NowPlaying, true, 1), "{size:?}");
        // The tile of the Clock, which then takes the whole width.
        screen.tap_in_square((184.0, 242.0));
        assert_eq!(screen.found(), (Page::Clock, false, 1), "{size:?}");
        screen.tap(MENU);
        assert_eq!(screen.found(), (Page::Clock, true, 1), "{size:?}");
    }
}

#[test]
fn a_touch_beside_the_night_clock_wakes_it() {
    for size in WIDE {
        for x in [4.0, 640.0, -4.0] {
            let screen = Screen::named("night-amber", size);
            let x = if x < 0.0 { screen.width() + x } else { x };
            screen.tap((x, 600.0));
            assert_eq!(screen.sink.touches.get(), 1, "{size:?} {x}");
            assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?} {x}");
        }
    }
}

/// The window takes each shape in turn, and shows what a window opened in that shape does.
#[test]
fn the_window_changes_shape_and_back() {
    let shapes = [
        ((720, 720), Layout::Square),
        ((1024, 600), Layout::Wide),
        ((720, 720), Layout::Square),
        ((1280, 720), Layout::Wide),
        ((1280, 400), Layout::CenteredSquare),
        ((800, 480), Layout::Wide),
        ((720, 720), Layout::Square),
    ];
    for name in [
        "clock-day",
        "now-playing",
        "queue-long",
        "browse-albums-list",
        "alarms-six",
    ] {
        let plain = |ui: &AppWindow, (w, h): (u32, u32)| {
            // The first drawing makes a list ask its covers again, at the new size.
            render_capture(ui, w, h).unwrap();
            // Pictures are out of the comparison: those of a scene depend on what was asked before.
            ui.set_has_backdrop(false);
            ui.set_has_cover(false);
            let rows = ui.get_queue_rows();
            for (i, row) in rows.iter().enumerate() {
                rows.set_row_data(
                    i,
                    QueueRow {
                        has_cover: false,
                        ..row
                    },
                );
            }
            let rows = ui.get_browse_rows();
            for (i, row) in rows.iter().enumerate() {
                rows.set_row_data(
                    i,
                    BrowseRow {
                        has_cover: false,
                        ..row
                    },
                );
            }
            render_capture(ui, w, h).unwrap().pixels
        };
        let turned = offscreen_window().unwrap();
        show_scene(&turned, &scene_named(name), 720, 720).unwrap();
        // All of them before the next window, which takes the place of this one in the captures.
        let shown = shapes.map(|((w, h), layout)| {
            let screen = ScreenInfo {
                width_px: w,
                height_px: h,
                diagonal_mm: None,
            };
            let (chosen, _) = set_screen(&turned, screen, None);
            assert_eq!(chosen, layout, "{name} {w}x{h}");
            assert_eq!(turned.get_wide(), layout == Layout::Wide);
            plain(&turned, (w, h))
        });
        for (((w, h), _), shown) in shapes.into_iter().zip(shown) {
            let ui = offscreen_window().unwrap();
            show_scene(&ui, &scene_named(name), w, h).unwrap();
            let fresh = plain(&ui, (w, h));
            let off: Vec<_> = (0..fresh.len()).filter(|&i| fresh[i] != shown[i]).collect();
            let lines = (
                off.first().map(|i| i / w as usize),
                off.last().map(|i| i / w as usize),
            );
            assert!(off.is_empty(), "{name} {w}x{h}: lines {lines:?} differ");
        }
    }
}

/// Turning the window over with a finger down or a page on its way must only not stop the app.
#[test]
fn the_window_changes_shape_under_a_finger_and_during_a_slide() {
    let screen = Screen::named("clock-day", (1024, 600));
    let square = ScreenInfo {
        width_px: 600,
        height_px: 600,
        diagonal_mm: None,
    };
    press(&screen.ui, (900.0, 200.0));
    set_screen(&screen.ui, square, None);
    render_capture(&screen.ui, 600, 600).unwrap();
    release(&screen.ui, (900.0, 200.0));
    screen.ui.invoke_open(Page::Settings);
    render::render_after(&screen.ui, 600, 600, slide_time(&screen.ui) / 5).unwrap();
    let wide = ScreenInfo {
        width_px: 1024,
        ..square
    };
    set_screen(&screen.ui, wide, None);
    screen.rest();
    assert_eq!(screen.ui.get_page(), Page::Settings);
}

#[test]
fn a_forced_scale_keeps_the_page_in_the_window() {
    let screen = Screen::named("clock-day", (1024, 600));
    let info = ScreenInfo {
        width_px: 1024,
        height_px: 600,
        diagonal_mm: None,
    };
    assert_eq!(set_screen(&screen.ui, info, Some(1.5)), (Layout::Wide, 1.5));
    screen.rest();
    assert_eq!(
        (screen.ui.get_view_w(), screen.ui.get_side()),
        (1024.0, 600.0)
    );
}

/// The boxes of the left column; those of the cards have the sizes of the square.
#[test]
fn no_text_of_the_wide_clock_is_wider_than_its_box() {
    use crate::text::Lang;
    let mut told = 0;
    for (w, h) in WIDE {
        let column = 720.0 * w as f32 / h as f32 - 372.0;
        let mut fits = |text: &str, size, weight, room: f32| {
            let found = width(text, size, weight);
            told += usize::from(!text.is_empty());
            assert!(found <= room, "{w}x{h} {text:?}: {found} > {room}");
        };
        for figure in '0'..='9' {
            let time = format!("{figure}{figure}:{figure}{figure}");
            fits(&time, 200.0, 200.0, column);
        }
        for lang in [Lang::En, Lang::Fr] {
            for day in 0..7 * 31 * 12_u16 {
                let (month, day) = (day / 217, day % 217);
                let of = |n: u16| u8::try_from(n).unwrap();
                let date = lang.date(of(day % 7), of(day / 7 + 1), of(month + 1));
                fits(&date, 36.0, 300.0, column);
            }
        }
        for scene in scenes::all().iter().filter(|s| s.page == Page::Clock) {
            let view = scene.model.clock_view(&scene.wall, scene.at);
            if view.no_server || view.snoozed {
                continue;
            }
            fits(&view.battery.text, 28.0, 300.0, column - 56.0 - 14.0);
            fits(&view.banner_title, 28.0, 600.0, column - 48.0 - 96.0 - 24.0);
            fits(&view.banner_sub, 28.0, 300.0, column - 48.0 - 96.0 - 24.0);
        }
    }
    assert!(told > 3 * 2 * 7 * 31 * 12);
}
