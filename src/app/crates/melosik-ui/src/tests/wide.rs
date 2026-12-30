//! The wide layout: every page fills the window, what a tap finds from one end to the other,
//! the window that turns from one shape to the other.

use super::date_time::width;
use super::delete::finger;
use super::slide::slide_time;
use super::*;
use crate::scale::STRIP_HEIGHT;
use crate::scenes::date_time::by_hand;
use melosik_core::{RingSound, Ringing};
use slint::Rgb8Pixel;

mod albums;
mod night_volume;
pub(super) mod playing;
mod sheet;

/// The third is one of `SIZES`.
pub(crate) const WIDE: [(u32, u32); 4] = [WIDE_SIZES[0], WIDE_SIZES[1], (800, 480), WIDE_SIZES[2]];
const MENU: (f32, f32) = (60.0, 44.0);
/// Pixels of a sharp corner that may round further than their neighbours. One column of a page
/// out of its place has hundreds.
const STRAY: usize = 10;

pub(super) const PAGES: [Page; 28] = [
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
    Page::DateFormat,
    Page::TimeZone,
    Page::ZoneCities,
    Page::SetClock,
];

pub(super) struct Screen {
    pub(super) ui: AppWindow,
    pub(super) sink: Rc<Sink>,
    pub(super) model: Rc<RefCell<Model>>,
    size: (u32, u32),
    /// Units in the height of the window.
    high: f32,
}

impl Screen {
    pub(super) fn on(scene: scenes::Scene, size: (u32, u32)) -> Self {
        let ui = offscreen_window().unwrap();
        show_scene(&ui, &scene, size.0, size.1).unwrap();
        let strip = ui.global::<Theme>().get_strip();
        assert_ne!(ui.get_wide(), strip, "{size:?}");
        // The page of the scene is told as a change once: wired, it would open that page anew
        // and drop the message of a refused key.
        render_capture(&ui, size.0, size.1).unwrap();
        let sink = Rc::new(Sink::default());
        let at = scene.at;
        let model = Rc::new(RefCell::new(scene.model));
        wire_commands(&ui, model.clone(), sink.clone(), move || at);
        let screen = Self {
            ui,
            sink,
            model,
            size,
            high: if strip { STRIP_HEIGHT } else { 720.0 },
        };
        screen.rest();
        screen
    }

    pub(super) fn named(name: &str, size: (u32, u32)) -> Self {
        Self::on(scene_named(name), size)
    }

    pub(super) fn unit(&self) -> f32 {
        self.size.1 as f32 / self.high
    }

    /// Width of the window, in the same units.
    pub(super) fn width(&self) -> f32 {
        self.size.0 as f32 / self.unit()
    }

    fn margin(&self) -> f32 {
        (self.width() - 720.0) / 2.0
    }

    /// A tap in the canvas of the layout.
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

    pub(super) fn later(&self, by: Duration) -> Vec<Rgb8Pixel> {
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

    /// Where the pixels are not those of `left` then `right`, whole and side by side, where
    /// `front` says. Each text and picture is put on a whole pixel by itself, and its edges
    /// with it: a pixel may take any shade between those around its place, the ones just out of
    /// the window included.
    fn stray(
        &self,
        front: f32,
        shot: &[Rgb8Pixel],
        left: &[Rgb8Pixel],
        right: &[Rgb8Pixel],
    ) -> Vec<(usize, usize)> {
        const SHADES: u8 = 16;
        const CHANNELS: [fn(&Rgb8Pixel) -> u8; 3] = [|p| p.r, |p| p.g, |p| p.b];
        let width = self.size.0 as usize;
        assert!((0.2..0.8).contains(&front), "{front}");
        let edge = (width as f32 * (1.0 - front)).round() as usize;
        let gone = width - edge;
        let rows: Vec<_> = left
            .chunks(width)
            .zip(right.chunks(width))
            .map(|(left, right)| [left, right].concat())
            .collect();
        let is_near = |x: usize, y: usize, pixel: Rgb8Pixel| {
            let columns = (gone + x).saturating_sub(1)..(gone + x + 2).min(2 * width);
            let around = &rows[y.saturating_sub(1)..(y + 2).min(rows.len())];
            let near = || around.iter().flat_map(|row| &row[columns.clone()]);
            CHANNELS.iter().all(|of| {
                let low = near().map(of).min().unwrap();
                let high = near().map(of).max().unwrap();
                (low.saturating_sub(SHADES)..=high.saturating_add(SHADES)).contains(&of(&pixel))
            })
        };
        (0..shot.len())
            .map(|at| (at % width, at / width))
            .filter(|(x, y)| shot[y * width + x] != rows[*y][gone + x])
            // A letter cut by the edge of the window may come from the column beyond.
            .filter(|(x, _)| (1..width - 1).contains(x))
            .filter(|(x, y)| !is_near(*x, *y, shot[y * width + x]))
            .collect()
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
        assert!(stray.len() < STRAY, "{what} on the way: {stray:?}");
        assert!(self.rest() == right, "{what}: end");
        self.leave_for(from);
        assert!(self.later(Duration::ZERO) == right, "{what}: start back");
        let shot = self.later(part);
        let stray = self.stray(ui.get_front(), &shot, &left, &right);
        assert!(stray.len() < STRAY, "{what} on the way back: {stray:?}");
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
        // Both over the whole width.
        Screen::named("clock-day", size).there_and_back(Page::Settings);
        Screen::named("settings", size).there_and_back(Page::Language);
        Screen::named("clock-day", size).there_and_back(Page::Alarms);
        Screen::named("clock-day", size).there_and_back(Page::NowPlaying);
        Screen::named("now-playing", size).there_and_back(Page::Settings);
        Screen::named("now-playing", size).there_and_back(Page::Queue);
        Screen::named("settings", size).there_and_back(Page::AlarmVolume);
        Screen::named("night-theme", size).there_and_back(Page::NightPreview);
    }
}

#[test]
fn the_menu_leaves_whole_beside_the_wide_clock() {
    for size in WIDE {
        let screen = Screen::named("now-playing", size);
        screen.tap(MENU);
        assert!(screen.ui.get_menu_open());
        let menu = screen.rest();
        screen.ui.invoke_open(Page::Clock);
        assert!(screen.later(Duration::ZERO) == menu, "{size:?}");
        let shot = screen.later(slide_time(&screen.ui) / 5);
        let front = screen.ui.get_front();
        let clock = screen.rest();
        assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?}");
        let stray = screen.stray(front, &shot, &clock, &menu);
        assert!(stray.len() < STRAY, "{size:?}: {stray:?}");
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
        // Over the cards of the Clock, where the editor has nothing.
        let shown = screen.rest();
        for x in [20.0, screen.width() - 40.0] {
            screen.tap((x, 560.0));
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
fn the_banner_of_a_track_error_closes_where_it_is_drawn() {
    for size in WIDE {
        for (name, in_column) in [
            ("track-error-clock", true),
            ("track-error-clock-network", true),
            ("track-error-now", false),
        ] {
            let screen = Screen::named(name, size);
            let (left, right, y) = if in_column {
                (24.0, screen.width() - 396.0, 540.0)
            } else {
                (648.0, screen.width() - 24.0, 616.0)
            };
            for x in [left + 4.0, right - 4.0] {
                let screen = Screen::named(name, size);
                assert!(screen.ui.get_track_error().open, "{name} {size:?}");
                let before = screen.found();
                screen.tap((x, y));
                assert!(!screen.ui.get_track_error().open, "{name} {size:?} {x}");
                assert_eq!(screen.found(), before, "{name} {size:?} {x}");
            }
            for x in [left - 8.0, right + 8.0] {
                let screen = Screen::named(name, size);
                screen.tap((x, y));
                assert!(screen.ui.get_track_error().open, "{name} {size:?} {x}");
            }
        }
    }
}

/// Bounds of the pixels that differ, in the units of a height of 720: left, top, right, bottom.
fn changed(screen: &Screen, before: &[Rgb8Pixel], after: &[Rgb8Pixel]) -> [f32; 4] {
    let width = screen.size.0 as usize;
    let spots: Vec<_> = (0..before.len())
        .filter(|i| before[*i] != after[*i])
        .map(|i| (i % width, i / width))
        .collect();
    assert!(!spots.is_empty(), "{:?}: nothing changed", screen.size);
    let across = spots.iter().map(|spot| spot.0);
    let down = spots.iter().map(|spot| spot.1);
    [
        across.clone().min().unwrap(),
        down.clone().min().unwrap(),
        across.max().unwrap() + 1,
        down.max().unwrap() + 1,
    ]
    .map(|at| at as f32 / screen.unit())
}

fn failed(name: &str) -> scenes::Scene {
    let mut scene = scene_named(name);
    let title = Some("Angel".into());
    scene.model.apply(&UiUpdate::TrackError { title }, scene.at);
    scene
}

/// Where the second scene differs from the first. One screen after the other: only the last
/// window created is drawn.
fn difference(before: scenes::Scene, after: scenes::Scene, size: (u32, u32)) -> [f32; 4] {
    let before = Screen::on(before, size).rest();
    let screen = Screen::on(after, size);
    changed(&screen, &before, &screen.rest())
}

/// Where the banner of an error is drawn over a scene.
fn error_place(name: &str, size: (u32, u32)) -> [f32; 4] {
    difference(scene_named(name), failed(name), size)
}

fn assert_place(place: [f32; 4], expected: [f32; 4], what: &str) {
    let near = place
        .iter()
        .zip(expected)
        .all(|(a, b)| (a - b).abs() <= 2.0);
    assert!(near, "{what}: {place:?}, not {expected:?}");
}

#[test]
fn a_track_error_on_the_wide_clock_covers_no_network_and_no_card() {
    for size in WIDE {
        let screen = Screen::on(failed("clock-network-down"), size);
        let both = screen.rest();
        screen.tap((60.0, 540.0));
        let network = screen.rest();
        assert!(network == Screen::named("clock-network-down", size).rest());

        let column = [24.0, 500.0, screen.width() - 396.0, 580.0];
        // The width of the time does not move it.
        for name in ["clock-day", "clock-12h", "clock-12h-widest-fr"] {
            assert_place(error_place(name, size), column, name);
        }

        // Without any banner, on the same background.
        let mut plain = scene_named("clock-network-down");
        plain.model.apply(&UiUpdate::Network(true), plain.at);
        let mut alone = failed("clock-network-down");
        alone.model.apply(&UiUpdate::Network(true), alone.at);
        let plain = Screen::on(plain, size).rest();
        let alone = Screen::on(alone, size).rest();
        assert_place(
            changed(&screen, &plain, &alone),
            column,
            "over the plain Clock",
        );
        // The Playing card says it too, and keeps it.
        let cards = ((screen.width() - 372.0) * screen.unit()) as usize;
        let width = size.0 as usize;
        let hidden = (0..both.len()).filter(|i| i % width < cards && network[*i] != plain[*i]);
        assert!(
            hidden.clone().count() > 1000,
            "{size:?}: No network is not drawn"
        );
        // The smooth edge of the rounded corners lets a shade of what is under it through.
        const RADIUS: f32 = 20.0;
        let [left, top, right, bottom] = column;
        let seen = hidden.filter(|i| both[*i] != alone[*i]).find(|i| {
            let [x, y] = [i % width, i / width].map(|at| at as f32 / screen.unit());
            let pixel = 1.0 / screen.unit();
            let is_inside = (left - pixel..=right + pixel).contains(&x)
                && (top - pixel..=bottom + pixel).contains(&y);
            let is_corner = (x < left + RADIUS || x > right - RADIUS)
                && (y < top + RADIUS || y > bottom - RADIUS);
            !(is_inside && is_corner)
        });
        assert_eq!(seen, None, "{size:?}: a pixel of No network");
    }
}

#[test]
fn a_track_error_stays_in_the_square_over_what_is_in_the_square() {
    for size in WIDE {
        for name in [
            "clock-snooze",
            "clock-no-server",
            "menu-clock",
            "menu",
            "queue",
        ] {
            let left = Screen::named(name, size).margin() + 24.0;
            let square = [left, 548.0, left + 672.0, 684.0];
            assert_place(error_place(name, size), square, &format!("{name} {size:?}"));
        }
        let [bare, with] = [scene_named("clock-day"), failed("clock-day")].map(|mut scene| {
            scene.model.editor_new();
            scene
        });
        let left = Screen::named("clock-day", size).margin() + 24.0;
        let square = [left, 548.0, left + 672.0, 684.0];
        assert_place(difference(bare, with, size), square, "editor");
    }
}

/// Where a toast is drawn over a scene.
fn toast_place(name: &str, toast: ToastData, size: (u32, u32)) -> [f32; 4] {
    let screen = Screen::named(name, size);
    let before = screen.rest();
    screen.ui.set_toast(toast);
    changed(&screen, &before, &screen.rest())
}

#[test]
fn a_track_error_and_a_toast_on_the_wide_now_playing_cover_its_keys_alone() {
    let refused = ToastData {
        shown: true,
        error: true,
        title: "Couldn’t do that".into(),
        subtitle: "The music server refused this action. Try again.".into(),
        ..ToastData::default()
    };
    for size in WIDE {
        let right = Screen::named("now-playing", size).width() - 24.0;
        let column = [648.0, 548.0, right, 684.0];
        for name in ["now-playing", "now-playing-fr", "now-waveform-light"] {
            let what = format!("{name} {size:?}");
            assert_place(error_place(name, size), column, &what);
            assert_place(toast_place(name, refused.clone(), size), column, &what);
        }
        let done = ToastData {
            error: false,
            ..refused.clone()
        };
        let [left, _, end, _] = toast_place("now-playing", done, size);
        // Its shadow is soft, and takes nothing of the cover.
        assert!(left >= 616.0, "{size:?}: {left}");
        assert!(end <= right + 24.0, "{size:?}: {end}");
        // Over the modes of playback it is above their sheet, in the square with them.
        let above = ToastData {
            above: true,
            ..refused.clone()
        };
        let left = Screen::named("now-playing", size).margin() + 24.0;
        let [from, _, to, _] = toast_place("now-playing", above, size);
        assert!((from - left).abs() <= 2.0, "{size:?}: {from}");
        assert!((to - left - 672.0).abs() <= 2.0, "{size:?}: {to}");
        // Over a page of rows, the square.
        let [from, _, to, _] = toast_place("queue", refused.clone(), size);
        assert!((from - left).abs() <= 2.0, "{size:?}: {from}");
        assert!((to - left - 672.0).abs() <= 2.0, "{size:?}: {to}");
    }
}

#[test]
fn no_page_stays_in_its_square() {
    let names = include_str!("../../ui/page.slint").split(',').count();
    assert_eq!(PAGES.len(), names, "a page is missing from the list");
    let screen = Screen::named("clock-day", WIDE[0]);
    let square: Vec<_> = PAGES
        .into_iter()
        .filter(|page| !screen.ui.invoke_has_wide(*page))
        .collect();
    assert_eq!(square, []);
}

#[test]
fn the_keyboard_hides_the_wide_page_it_is_opened_for() {
    for size in WIDE {
        for name in ["name-fr", "server-entry", "network-password"] {
            let screen = Screen::named(name, size);
            assert!(screen.ui.get_keyboard().open, "{name}");
            let shown = screen.rest();
            let ui = &screen.ui;
            // The model empties some of these pages as long as their text is typed.
            let fill = |title: &str| {
                ui.set_player_name(NameData {
                    stage: NameStage::Locked,
                    title: title.into(),
                    ..NameData::default()
                });
                ui.set_server(ServerData {
                    stage: ServerStage::List,
                    title: title.into(),
                    ..ServerData::default()
                });
                ui.set_network(NetworkData {
                    stage: NetworkStage::List,
                    title: title.into(),
                    ..NetworkData::default()
                });
            };
            for title in ["", "Under the keys"] {
                fill(title);
                assert!(screen.rest() == shown, "{name} {size:?} {title:?}");
            }
            ui.set_keyboard(KeyboardData::default());
            let filled = screen.rest();
            fill("");
            assert!(screen.rest() != filled, "{name} {size:?}");
        }
    }
}

/// Snooze then Stop: the left and the top, the width of both being that of the screen less 48,
/// and the height.
pub(super) const RING_KEYS: [(f32, f32, UiCommand); 2] = [
    (256.0, 208.0, UiCommand::Snooze),
    (480.0, 216.0, UiCommand::StopAlarm),
];

pub(super) fn rings() -> UiUpdate {
    UiUpdate::AlarmRinging(Some(Ringing {
        id: "a".into(),
        sound: RingSound::Server,
    }))
}

#[test]
fn snooze_and_stop_answer_up_to_their_corners_and_nothing_between_them() {
    for size in WIDE {
        for name in ["ringing", "ringing-over-menu", "off-night-red-ringing"] {
            let screen = Screen::named(name, size);
            let before = screen.found();
            let sent = || std::mem::take(&mut *screen.sink.sent.borrow_mut());
            let (left, right) = (24.0, screen.width() - 24.0);
            for (top, high, command) in RING_KEYS {
                for x in [left + 4.0, screen.width() / 2.0, right - 4.0] {
                    for y in [top + 4.0, top + high - 4.0] {
                        screen.tap((x, y));
                        let what = format!("{name} {size:?} {x},{y}");
                        assert_eq!(sent(), std::slice::from_ref(&command), "{what}");
                    }
                }
                for x in [left - 4.0, right + 4.0] {
                    screen.tap((x, top + high / 2.0));
                    assert_eq!(sent(), [], "{name} {size:?} {x}: beside");
                }
            }
            let shown = screen.rest();
            for x in [28.0, screen.width() / 2.0, right - 4.0] {
                for y in [30.0, 150.0, 251.0, 472.0, 701.0] {
                    screen.tap((x, y));
                    assert_eq!(sent(), [], "{name} {size:?} {x},{y}");
                }
            }
            assert!(screen.rest() == shown, "{name} {size:?}");
            assert_eq!(screen.found(), before, "{name} {size:?}");
            assert!(screen.ui.get_ringing(), "{name} {size:?}");
        }
    }
}

/// The scene with the alarm rung over it, and the frame that follows.
pub(super) fn ring_over(screen: &Screen, scene: &mut scenes::Scene) -> Vec<Rgb8Pixel> {
    scene.model.apply(&rings(), scene.at);
    present(&screen.ui, &scene.model, &scene.wall, scene.at);
    screen.later(Duration::ZERO)
}

#[test]
fn an_alarm_takes_the_whole_wide_screen_at_once_whatever_is_open() {
    let size = (800, 480);
    let shown = || {
        let mut scene = scene_named("clock-day");
        scene
            .model
            .apply(&UiUpdate::Clock(Some(by_hand())), scene.at);
        scene
    };
    let expected = ring_over(&Screen::on(shown(), size), &mut shown());
    let side = size.0 as usize;
    for (y, inside) in [
        (20, false),
        (360 * 480 / 720, true),
        (587 * 480 / 720, true),
    ] {
        for x in [side / 40, side - 1 - side / 40] {
            let lit = luma(expected[y * side + x]) > 0;
            assert_eq!(lit, inside, "{x},{y}");
        }
    }
    for page in PAGES {
        for menu in [false, true] {
            let screen = Screen::on(shown(), size);
            screen.ui.invoke_open(page);
            screen.ui.invoke_end_slide();
            screen.ui.set_menu_open(menu);
            screen.rest();
            let shot = ring_over(&screen, &mut shown());
            assert!(shot == expected, "{page:?}, menu {menu}");
        }
        if page != Page::Clock {
            let screen = Screen::on(shown(), size);
            screen.ui.invoke_open(page);
            screen.later(slide_time(&screen.ui) / 5);
            assert!(screen.ui.get_sliding(), "{page:?}");
            let shot = ring_over(&screen, &mut shown());
            assert!(!screen.ui.get_sliding(), "{page:?}");
            assert!(shot == expected, "{page:?}: during its slide");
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
            let reached = reached_under(&screen.ui);
            screen.tap_beside();
            // Between its texts and its keys, over the rows of the page.
            for y in [44.0, 150.0, 254.0, 440.0, 480.0, 650.0] {
                for x in [120.0, screen.width() / 2.0, screen.width() - 72.0] {
                    screen.tap((x, y));
                }
            }
            assert_eq!(reached.take(), [""; 0], "{name} {size:?}");
            assert!(open(), "{name} {size:?}");
            assert_eq!(screen.found(), before, "{name} {size:?}");
            assert!(screen.rest() == shown, "{name} {size:?}");
        }
    }
}

/// What touches ask of the queue and of the library from now on. A scene answers them itself:
/// the sink of the screen sees nothing of them.
fn reached_under(ui: &AppWindow) -> Rc<RefCell<Vec<&'static str>>> {
    let reached = Rc::new(RefCell::new(Vec::new()));
    let say = |what: &'static str| {
        let reached = reached.clone();
        move || reached.borrow_mut().push(what)
    };
    let said = say("a row of the queue");
    ui.on_queue_tapped(move |_, _, _| {
        said();
        false
    });
    let said = say("a track to play");
    ui.on_queue_play(move |_| said());
    let said = say("the menu of a track");
    ui.on_queue_item_menu(move |_| said());
    ui.on_queue_menu(say("the menu of the queue"));
    let said = say("a row of the library");
    ui.on_browse_open(move |_| said());
    let said = say("the menu of a row");
    ui.on_browse_item_menu(move |_| said());
    ui.on_browse_back(say("back"));
    reached
}

#[test]
fn a_row_of_the_queue_is_reached_when_no_question_covers_it() {
    for size in WIDE {
        let screen = Screen::named("queue-long", size);
        let reached = reached_under(&screen.ui);
        screen.tap((screen.width() / 2.0, 254.0));
        assert!(!reached.take().is_empty(), "{size:?}");
    }
}

/// On its way out the menu leaves the banner where it was over the page.
#[test]
fn the_low_battery_keeps_the_whole_width_while_the_menu_closes() {
    for size in WIDE {
        let shown = |battery| {
            let mut scene = scene_named("now-playing");
            scene.model.apply(&UiUpdate::Battery(battery), scene.at);
            let screen = Screen::on(scene, size);
            screen.tap(MENU);
            assert!(screen.ui.get_menu_open());
            screen
        };
        let ways = [Some(crate::scenes::battery::LOW), None].map(|battery| {
            let screen = shown(battery);
            let open = screen.rest();
            screen.ui.invoke_close_menu();
            let closing = screen.later(Duration::from_millis(30));
            assert!(screen.ui.get_menu_shade() > 0.0, "{size:?}");
            (open, closing, screen.rest(), screen)
        });
        let [low, bare] = &ways;
        let place = [24.0, 624.0, low.3.width() - 24.0, 704.0];
        for (what, a, b) in [
            ("open", &bare.0, &low.0),
            ("closing", &bare.1, &low.1),
            ("closed", &bare.2, &low.2),
        ] {
            let found = changed(&low.3, &below(size, a), &below(size, b));
            assert_place(found, place, &format!("{what} {size:?}"));
        }
    }
}

#[test]
fn the_low_battery_is_as_wide_as_the_page_it_covers() {
    for size in WIDE {
        for name in ["pick-source", "settings"] {
            let [low, bare] = [Some(crate::scenes::battery::LOW), None].map(|battery| {
                let mut scene = scene_named(name);
                scene.model.apply(&UiUpdate::Battery(battery), scene.at);
                let screen = Screen::on(scene, size);
                (screen.rest(), screen)
            });
            let place = [24.0, 624.0, low.1.width() - 24.0, 704.0];
            let found = changed(&low.1, &below(size, &bare.0), &below(size, &low.0));
            assert_place(found, place, &format!("{name} {size:?}"));
        }
    }
}

/// The part of a picture under the pill of the battery, the rest black.
fn below(size: (u32, u32), shot: &[Rgb8Pixel]) -> Vec<Rgb8Pixel> {
    let mut shot = shot.to_vec();
    let header = size.0 as usize * (size.1 as usize * 600 / 720);
    shot[..header].fill(Rgb8Pixel::default());
    shot
}

#[test]
fn the_wide_menu_leads_to_the_wide_clock_and_back() {
    for size in WIDE {
        let screen = Screen::named("menu", size);
        screen.tap((184.0, 242.0));
        assert_eq!(screen.found(), (Page::Clock, false, 0), "{size:?}");
        screen.tap(MENU);
        assert_eq!(screen.found(), (Page::Clock, true, 0), "{size:?}");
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
        ((1280, 400), Layout::Strip),
        ((800, 480), Layout::Wide),
        ((1280, 400), Layout::Strip),
        ((1280, 800), Layout::Wide),
        ((720, 720), Layout::Square),
    ];
    for name in [
        "clock-day",
        "now-playing",
        "queue-long",
        "browse-albums-list",
        "browse-albums-grid",
        "opened-album",
        "opened-playlist-grid",
        "opened-folder",
        "alarms-six",
        "alarm-edit",
        "tile-menu",
        "album-menu",
        "name",
        "search",
        "search-keyboard",
        "menu",
        "clock-snooze",
        "off-day",
        "ringing",
        "settings-network",
        "brightness",
        "night-page",
        "night-theme",
        "night-preview-amber",
        "night-preview-red",
        "alarm-volume-own",
        "alarm-volume-settings",
        "alarm-volume-unreachable",
        "set-clock",
        "time-zone",
        "about",
    ] {
        let plain = |ui: &AppWindow, (w, h): (u32, u32)| {
            // The first drawing makes a list ask its covers again, at the new size.
            render_capture(ui, w, h).unwrap();
            // Pictures are out of the comparison: those of a scene depend on what was asked before.
            ui.set_has_backdrop(false);
            ui.set_has_cover(false);
            let mut head = ui.get_browse_head();
            head.has_cover = false;
            ui.set_browse_head(head);
            let mut sheet = ui.get_sheet();
            sheet.has_cover = false;
            ui.set_sheet(sheet);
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
        let scene = scene_named(name);
        show_scene(&turned, &scene, 720, 720).unwrap();
        // All of them before the next window, which takes the place of this one in the captures.
        let shown = shapes.map(|((w, h), layout)| {
            let screen = ScreenInfo {
                width_px: w,
                height_px: h,
                diagonal_mm: None,
            };
            if layout == Layout::Strip {
                assert!(set_strip(&turned, screen), "{name} {w}x{h}");
            } else {
                let (chosen, _) = set_screen(&turned, screen, None);
                assert_eq!(chosen, layout, "{name} {w}x{h}");
            }
            assert_eq!(turned.get_wide(), layout == Layout::Wide);
            // The lines of the field are cut to its width by the loop of the app.
            if let Some(keyboard) = &scene.keyboard {
                keyboard.apply(&turned, scene.model.lang());
            } else if turned.get_keyboard().open {
                keyboard_screen::show(&turned, &scene.model, scene.at);
            }
            plain(&turned, (w, h))
        });
        for (((w, h), layout), shown) in shapes.into_iter().zip(shown) {
            let ui = offscreen_window().unwrap();
            let mut scene = scene_named(name);
            scene.strip = layout == Layout::Strip;
            show_scene(&ui, &scene, w, h).unwrap();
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
    use crate::view::WallClock;
    use crate::written::{clock_time, date};
    use melosik_core::{DateFormat, TimeFormat};
    let suffix = width("PM", 48.0, 200.0).max(width("AM", 48.0, 200.0)) + 48.0 / 4.0;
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
        for hour in 0..24 {
            // A minute takes two cells as wide as a "0".
            let digits = format!("{}:00", clock_time(TimeFormat::H12, hour, 0).hour);
            fits(&digits, 200.0, 200.0, column - suffix);
        }
        for lang in [Lang::En, Lang::Fr] {
            for day in 0..7 * 31 * 12_u16 {
                let (month, day) = (day / 217, day % 217);
                let of = |n: u16| u8::try_from(n).unwrap();
                let wall = WallClock {
                    weekday: of(day % 7),
                    day: of(day / 7 + 1),
                    month: of(month + 1),
                    year: 2026,
                    ..WallClock::default()
                };
                for format in DateFormat::ALL {
                    fits(&date(format, lang, &wall), 36.0, 300.0, column);
                }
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
    assert!(told > 3 * 2 * 4 * 7 * 31 * 12);
}

/// Of a time as it is drawn: in 12 hours each digit of the minute takes a cell as wide as a "0".
pub(super) fn time_width(time: &WrittenTime, size: f32, suffix: f32, weight: f32) -> f32 {
    if time.suffix.is_empty() {
        return width(&format!("{}:{:02}", time.hour, time.minute), size, weight);
    }
    let digits = width(&format!("{}:00", time.hour), size, weight);
    digits + suffix / 4.0 + width(&time.suffix, suffix, weight)
}

/// Each block of the wide forms that has a box narrower than the screen, with the longest words
/// of the scenes, those of a source of thirty characters among them.
#[test]
fn no_text_of_the_wide_alarm_nor_of_the_off_view_is_wider_than_its_box() {
    let (mut rung, mut snoozed, mut off) = (0, 0, 0);
    for (w, h) in WIDE {
        let screen = 720.0 * w as f32 / h as f32;
        let fits = |text: &str, size, weight, room: f32| {
            let found = width(text, size, weight);
            assert!(found <= room, "{w}x{h} {text:?}: {found} > {room}");
        };
        for scene in scenes::all() {
            let model = &scene.model;
            if model.ringing() {
                rung += 1;
                let ring = scene
                    .ring_text
                    .clone()
                    .unwrap_or_else(|| model.ringing_view(&scene.wall));
                fits(&ring.header, 28.0, 400.0, screen - 48.0 - 40.0);
                let told = time_width(&ring.time, 200.0, 48.0, 600.0);
                assert!(told <= screen, "{w}x{h} {:?}: {told}", ring.time);
                for label in [&ring.snooze, &ring.stop] {
                    fits(label, 48.0, 600.0, 520.0);
                }
                for detail in [&ring.snooze_detail, &ring.stop_detail] {
                    fits(detail, 28.0, 400.0, 520.0);
                }
            }
            let clock = scene
                .clock_text
                .clone()
                .unwrap_or_else(|| model.clock_view(&scene.wall, scene.at));
            if clock.snoozed {
                snoozed += 1;
                fits(&clock.snooze_line, 36.0, 300.0, screen - 48.0);
                fits(&clock.stop, 48.0, 600.0, 520.0);
                fits(&clock.stop_hold, 28.0, 400.0, 520.0);
                fits(&clock.banner_title, 28.0, 600.0, screen - 48.0 - 120.0);
                fits(&clock.banner_sub, 28.0, 300.0, screen - 48.0 - 120.0);
            }
            if model.off() {
                off += 1;
                let view = model.off_view(&scene.wall);
                let told = time_width(&view.time, 240.0, 48.0, 200.0);
                assert!(told <= screen, "{w}x{h} {:?}: {told}", view.time);
                fits(&view.date, 36.0, 300.0, screen);
                fits(&view.alarm, 28.0, 300.0, screen - 48.0 - 40.0);
                fits(&view.banner_title, 28.0, 600.0, screen - 48.0 - 120.0);
                fits(&view.banner_sub, 28.0, 300.0, screen - 48.0 - 120.0);
            }
        }
    }
    assert!(
        rung > 30 && snoozed > 30 && off > 30,
        "{rung} {snoozed} {off}"
    );
}
