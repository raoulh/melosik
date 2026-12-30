//! The strip form of the night themes, of their preview and of the volume of an alarm: fingers on
//! each key at its place, what is drawn where, the banners, a window that changes shape.

use super::super::wide::rings;
use super::*;
use crate::scenes::settings::posted;
use crate::tests::delete::finger;
use melosik_core::{BatteryState, BatteryView, Language, NightTheme, SettingsView};

const BACK: [f32; 4] = [16.0, 0.0, KEY, KEY];
const TINTS: [NightTint; 3] = [NightTint::Amber, NightTint::White, NightTint::Red];
/// The tops of the bar and of its keys, then those above the low battery banner.
const BAR: f32 = 260.0;
const KEYS: f32 = 300.0;
const RAISED_KEYS: f32 = 280.0;

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

fn at(screen: &Screen, (x, y): (f32, f32)) -> (f32, f32) {
    (x * screen.unit(), y * screen.unit())
}

fn cell(size: (u32, u32), rank: usize) -> [f32; 4] {
    let wide = (canvas(size) - 4.0 * 24.0) / 3.0;
    [24.0 + rank as f32 * (wide + 24.0), 100.0, wide, 340.0]
}

fn use_key(size: (u32, u32)) -> [f32; 4] {
    [canvas(size) / 2.0 - 250.0, 490.0, 500.0, KEY]
}

/// "−" then "+".
fn keys(size: (u32, u32), top: f32) -> [[f32; 4]; 2] {
    [96.0, canvas(size) - 336.0].map(|x| [x, top, 240.0, 120.0])
}

fn default_row(size: (u32, u32), top: f32, high: f32) -> [f32; 4] {
    [24.0, top, canvas(size) - 48.0, high]
}

fn themes(screen: &Screen) -> Vec<NightTheme> {
    let sent = screen.sink.sent.borrow();
    sent.iter()
        .filter_map(|c| match c {
            UiCommand::Setting(SettingChange::NightTheme(theme)) => Some(*theme),
            _ => None,
        })
        .collect()
}

/// All that a finger can change on these pages.
#[derive(Clone, Debug, PartialEq)]
struct State {
    page: Page,
    editor: bool,
    previewed: NightTint,
    kept: Vec<NightTheme>,
    for_alarm: bool,
    volume: String,
    default_on: bool,
}

fn state(screen: &Screen) -> State {
    let volume = screen.ui.get_alarm_volume();
    State {
        page: screen.ui.get_page(),
        editor: screen.ui.get_editor().open,
        previewed: screen.ui.get_night_preview().theme,
        kept: themes(screen),
        for_alarm: volume.for_alarm,
        volume: volume.value.into(),
        default_on: volume.default_on,
    }
}

fn percent(screen: &Screen) -> i32 {
    let value = state(screen).volume;
    value.trim_end_matches(['%', '\u{a0}']).parse().unwrap()
}

fn told(screen: &Screen, name: &str, update: &UiUpdate) {
    let scene = scene_named(name);
    screen.model.borrow_mut().apply(update, scene.at);
    present(&screen.ui, &screen.model.borrow(), &scene.wall, scene.at);
    screen.rest();
}

fn turn(screen: &Screen, size: (u32, u32), strip: bool) -> Vec<Rgb8Pixel> {
    if strip {
        assert!(set_strip(&screen.ui, info(size)));
    } else {
        set_screen(&screen.ui, info(size), None);
    }
    let by = Duration::from_millis(50);
    render::render_after(&screen.ui, size.0, size.1, by)
        .unwrap()
        .pixels
}

/// Each corner of a key does `after`, a point beside each side does nothing.
fn only_within(name: &str, size: (u32, u32), key: [f32; 4], after: impl Fn(&mut State)) {
    assert!(key[2] >= KEY && key[3] >= KEY, "{key:?}");
    for point in corners(key) {
        let screen = Screen::named(name, size);
        let mut wanted = state(&screen);
        after(&mut wanted);
        screen.tap(point);
        assert_eq!(state(&screen), wanted, "{name} {size:?} {point:?}");
    }
    let screen = Screen::named(name, size);
    let before = state(&screen);
    for point in around(key) {
        screen.tap(point);
        assert_eq!(state(&screen), before, "{name} {size:?} beside {point:?}");
    }
}

/// The box of what differs, in the units of the canvas: left, top, right, bottom.
fn extent(screen: &Screen, size: (u32, u32), a: &[Rgb8Pixel], b: &[Rgb8Pixel]) -> [f32; 4] {
    let mut found = [u32::MAX, u32::MAX, 0, 0];
    for (rank, _) in a.iter().zip(b).enumerate().filter(|(_, (a, b))| a != b) {
        let (x, y) = (rank as u32 % size.0, rank as u32 / size.0);
        found = [
            found[0].min(x),
            found[1].min(y),
            found[2].max(x + 1),
            found[3].max(y + 1),
        ];
    }
    assert!(found[2] > 0, "{size:?}: nothing differs");
    found.map(|v| v as f32 / screen.unit())
}

fn within(place: [f32; 4], [left, top, right, bottom]: [f32; 4], what: &str) {
    let slack = 2.0;
    let inside = place[0] >= left - slack
        && place[1] >= top - slack
        && place[2] <= right + slack
        && place[3] <= bottom + slack;
    assert!(inside, "{what}: {place:?}");
}

/// `within`, and up to each side.
fn fills(place: [f32; 4], wanted: [f32; 4], what: &str) {
    let near = place.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 3.0);
    assert!(near, "{what}: {place:?}, not {wanted:?}");
}

fn pixel(screen: &Screen, size: (u32, u32), shot: &[Rgb8Pixel], point: (f32, f32)) -> Rgb8Pixel {
    let (x, y) = at(screen, point);
    shot[y as usize * size.0 as usize + x as usize]
}

/// Nothing is kept before "Use this theme".
#[test]
fn each_cell_of_the_strip_night_themes_opens_its_preview() {
    for size in STRIP_SIZES {
        for (rank, tint) in TINTS.into_iter().enumerate() {
            only_within("strip-theme-amber", size, cell(size, rank), |state| {
                state.page = Page::NightPreview;
                state.previewed = tint;
            });
        }
        only_within("strip-theme-amber", size, BACK, |state| {
            state.page = Page::Clock;
        });
        let screen = Screen::named("strip-clock", size);
        for page in [Page::Night, Page::NightTheme] {
            screen.ui.invoke_open(page);
            screen.ui.invoke_end_slide();
        }
        screen.rest();
        assert_eq!(screen.found().0, Page::NightTheme, "{size:?}");
        screen.tap(middle(BACK));
        assert_eq!(screen.found().0, Page::Night, "{size:?}");
    }
}

/// The mark stands in the cell of the theme that is kept.
#[test]
fn the_mark_goes_with_the_theme_from_one_strip_cell_to_the_other() {
    for size in STRIP_SIZES {
        let name = "strip-theme-amber";
        let screen = Screen::named(name, size);
        let amber = screen.rest();
        let [white, red] = [NightTheme::White, NightTheme::Red].map(|night_theme| {
            let settings = SettingsView {
                night_theme,
                ..posted(Language::English)
            };
            told(&screen, name, &UiUpdate::Settings(settings));
            screen.rest()
        });
        for (first, a, second, b) in [(0, &amber, 1, &white), (1, &white, 2, &red)] {
            let place = extent(&screen, size, a, b);
            let mark = |rank| {
                let [x, _, w, _] = cell(size, rank);
                x + w - 24.0
            };
            let wanted = [mark(first) - 44.0, 362.0, mark(second), 406.0];
            fills(place, wanted, &format!("{size:?} {first}"));
        }
    }
}

/// The whole screen is black, and what is on it has the colour of the theme at any strength.
#[test]
fn the_strip_preview_is_black_but_for_its_theme() {
    for size in STRIP_SIZES {
        let mut inks = Vec::new();
        for name in [
            "strip-preview-amber",
            "strip-preview-white-fr",
            "strip-preview-red",
            "strip-preview-no-alarm",
            "strip-preview-12h",
        ] {
            let screen = Screen::named(name, size);
            let shot = screen.rest();
            let light = |p: &Rgb8Pixel| u32::from(p.r) + u32::from(p.g) + u32::from(p.b);
            let ink = *shot.iter().max_by_key(|p| light(p)).unwrap();
            // One step of each channel, a pixel of 16 bits being drawn in 5 or 6.
            let far = |a: u8, of_a: u8, b: u8, of_b: u8| {
                let cross = i32::from(a) * i32::from(of_b) - i32::from(b) * i32::from(of_a);
                cross.abs() > 8 * 255
            };
            let odd = (shot.iter())
                .filter(|p| far(p.r, ink.r, p.g, ink.g) || far(p.r, ink.r, p.b, ink.b))
                .count();
            assert_eq!(odd, 0, "{name} {size:?}: {ink:?}");
            let black = Rgb8Pixel::new(0, 0, 0);
            let w = canvas(size);
            for corner in [(4.0, 4.0), (w - 4.0, 4.0), (4.0, 590.0), (w - 4.0, 590.0)] {
                let found = pixel(&screen, size, &shot, corner);
                assert_eq!(found, black, "{name} {size:?} {corner:?}");
            }
            // A cross has no ink at its sides, the menu key of the night clock has some there.
            for x in [48.0, 72.0] {
                let found = pixel(&screen, size, &shot, (x, 44.0));
                assert_eq!(found, black, "{name} {size:?} {x}");
            }
            inks.push(ink);
        }
        inks.sort_by_key(|p| (p.r, p.g, p.b));
        inks.dedup();
        assert_eq!(inks.len(), 3, "{size:?}: {inks:?}");
    }
}

#[test]
fn the_strip_preview_puts_each_part_at_its_height() {
    for size in STRIP_SIZES {
        let screen = Screen::named("strip-preview-amber", size);
        let shown = screen.rest();
        let night = screen.ui.get_night();
        let data = screen.ui.get_night_preview();
        let w = canvas(size);
        let drawn = |change: &dyn Fn(), top: f32, bottom: f32, what: &str| {
            change();
            let place = extent(&screen, size, &shown, &screen.rest());
            screen.ui.set_night(night.clone());
            screen.ui.set_night_preview(data.clone());
            within(place, [124.0, top, w - 124.0, bottom], what);
            let centre = (place[0] + place[2]) / 2.0;
            assert!((centre - w / 2.0).abs() < 6.0, "{what} {size:?}: {place:?}");
        };
        let mut other = data.clone();
        other.name = "".into();
        let named = || screen.ui.set_night_preview(other.clone());
        drawn(&named, 26.0, 74.0, "name");
        let mut other = night.clone();
        other.time.hour = "".into();
        let timed = || screen.ui.set_night(other.clone());
        drawn(&timed, 96.0, 336.0, "time");
        let mut other = night.clone();
        other.date = "".into();
        let dated = || screen.ui.set_night(other.clone());
        drawn(&dated, 342.0, 390.0, "date");
        let mut other = night.clone();
        other.has_alarm = false;
        let armed = || screen.ui.set_night(other.clone());
        drawn(&armed, 390.0, 438.0, "alarm");
        let mut other = data.clone();
        other.use_label = "".into();
        let kept = || screen.ui.set_night_preview(other.clone());
        drawn(&kept, 490.0, 578.0, "key");
    }
}

/// The page under the preview tells nothing over it, and neither does the battery.
#[test]
fn no_banner_covers_the_strip_preview() {
    for size in STRIP_SIZES {
        let name = "strip-preview-amber";
        let screen = Screen::named(name, size);
        let bare = screen.rest();
        told(&screen, name, &UiUpdate::Network(false));
        assert!(screen.rest() == bare, "{size:?}");
        assert!(Screen::named("strip-preview-low-battery", size).rest() == bare);
        only_within("strip-preview-low-battery", size, use_key(size), |state| {
            state.page = Page::Clock;
            state.kept = vec![NightTheme::Amber];
        });
    }
}

#[test]
fn the_keys_of_the_strip_preview_keep_the_theme_or_leave_it() {
    for size in STRIP_SIZES {
        only_within("strip-preview-red", size, use_key(size), |state| {
            state.page = Page::Clock;
            state.kept = vec![NightTheme::Red];
        });
        only_within("strip-preview-red", size, BACK, |state| {
            state.page = Page::Clock;
        });
        for (key, kept) in [(use_key(size), vec![NightTheme::White]), (BACK, vec![])] {
            let screen = Screen::named("strip-theme-amber", size);
            screen.tap(middle(cell(size, 1)));
            screen.tap(middle(key));
            let found = state(&screen);
            assert_eq!(
                (found.page, found.kept),
                (Page::NightTheme, kept),
                "{key:?}"
            );
        }
    }
}

/// From the time and from a key alike: the key under the finger does nothing then.
#[test]
fn a_swipe_and_the_knob_turn_the_theme_of_the_strip_preview() {
    use NightTint::{Amber, Red, White};
    for size in STRIP_SIZES {
        let name = "strip-preview-amber";
        let screen = Screen::named(name, size);
        let (half, w) = (canvas(size) / 2.0, canvas(size));
        for (from, to, y, tint) in [
            (w - 20.0, w - 150.0, 250.0, White),
            (150.0, 20.0, 250.0, Red),
            (20.0, 150.0, 250.0, White),
            (60.0, 190.0, 44.0, Amber),
            (half, half - 130.0, 534.0, White),
            (half + 240.0, half + 110.0, 534.0, Red),
        ] {
            let path = [(from, y), (to, y)].map(|point| at(&screen, point));
            finger(&screen.ui, 16, &path);
            screen.ui.invoke_end_slide();
            screen.rest();
            let found = state(&screen);
            assert_eq!(found.previewed, tint, "{size:?} {from} {y}");
            assert_eq!(found.page, Page::NightPreview, "{size:?} {from} {y}");
            assert_eq!(found.kept, [], "{size:?} {from} {y}");
        }
        for (by, tint) in [(1, Red), (-1, White), (-5, Amber), (1, White)] {
            told(&screen, name, &UiUpdate::Knob(by));
            assert_eq!(state(&screen).previewed, tint, "{size:?} {by}");
        }
    }
}

#[test]
fn the_keys_of_the_strip_volume_move_it_at_their_corners() {
    for size in STRIP_SIZES {
        for (name, values) in [
            ("strip-volume-own", ["43%", "47%"]),
            ("strip-volume-settings", ["33%", "37%"]),
        ] {
            for (key, value) in keys(size, KEYS).into_iter().zip(values) {
                only_within(name, size, key, |state| state.volume = value.into());
            }
        }
        only_within("strip-volume-own", size, BACK, |state| {
            state.for_alarm = false;
            state.volume = String::new();
        });
        let screen = Screen::named("strip-volume-settings", size);
        screen.tap(middle(BACK));
        assert_ne!(screen.found().0, Page::AlarmVolume, "{size:?}");
    }
}

/// A finger that stays on a key: one step, then a run, until it leaves the key.
#[test]
fn a_held_key_of_the_strip_volume_repeats_until_it_is_released() {
    for size in STRIP_SIZES {
        for name in ["strip-volume-own", "strip-volume-settings"] {
            for (key, step) in keys(size, KEYS).into_iter().zip([-2, 2]) {
                let screen = Screen::named(name, size);
                let first = percent(&screen);
                let key = at(&screen, middle(key));
                press(&screen.ui, key);
                held_for(350);
                assert_eq!(percent(&screen), first + step, "{name} {size:?}");
                held_for(350);
                assert_eq!(percent(&screen), first + 4 * step, "{name} {size:?}");
                release(&screen.ui, key);
                held_for(1000);
                assert_eq!(percent(&screen), first + 4 * step, "{name} {size:?}");
            }
        }
    }
}

#[test]
fn the_strip_volume_stops_at_both_limits() {
    for size in STRIP_SIZES {
        for (name, value, stops) in [
            ("strip-volume-min", "10%", [true, false]),
            ("strip-volume-under-min", "6%", [true, false]),
            ("strip-volume-settings-min", "10%", [true, false]),
            ("strip-volume-full-fr", "100\u{a0}%", [false, true]),
            ("strip-volume-settings-full", "100%", [false, true]),
        ] {
            for (key, stop) in keys(size, KEYS).into_iter().zip(stops) {
                let screen = Screen::named(name, size);
                assert_eq!(state(&screen).volume, value, "{name} {size:?}");
                screen.tap(middle(key));
                assert_eq!(state(&screen).volume == value, stop, "{name} {key:?}");
            }
        }
        // Held to the end, it goes no further.
        for (key, end) in keys(size, KEYS).into_iter().zip([10, 100]) {
            let screen = Screen::named("strip-volume-own", size);
            let key = at(&screen, middle(key));
            press(&screen.ui, key);
            held_for(20_000);
            assert_eq!(percent(&screen), end, "{size:?}");
            release(&screen.ui, key);
        }
    }
}

/// An alarm rings while a key is held: the volume stops there, and the page comes back as it was.
#[test]
fn an_alarm_that_rings_stops_the_held_key_of_the_strip_volume() {
    for size in STRIP_SIZES {
        for name in ["strip-volume-own", "strip-volume-settings"] {
            for key in keys(size, KEYS) {
                let screen = Screen::named(name, size);
                let first = percent(&screen);
                let key = at(&screen, middle(key));
                press(&screen.ui, key);
                held_for(700);
                told(&screen, name, &rings());
                assert!(screen.ui.get_ringing(), "{size:?}");
                let before = state(&screen);
                assert_ne!(percent(&screen), first, "{name} {size:?}: not held");
                held_for(2000);
                release(&screen.ui, key);
                held_for(1000);
                assert_eq!(state(&screen), before, "{name} {size:?}");
                for point in keys(size, KEYS).into_iter().chain([BACK]).map(middle) {
                    screen.tap(point);
                    assert_eq!(state(&screen), before, "{name} {size:?} {point:?}");
                }
                told(&screen, name, &UiUpdate::AlarmRinging(None));
                held_for(1000);
                assert_eq!(state(&screen), before, "{name} {size:?}: over");
            }
        }
    }
}

#[test]
fn the_knob_moves_the_strip_volume_as_it_does_in_the_wide_form() {
    let turned = |name: &str, size, by| {
        let screen = Screen::named(name, size);
        let first = percent(&screen);
        told(&screen, name, &UiUpdate::Knob(by));
        percent(&screen) - first
    };
    for (strip, wide) in [
        ("strip-volume-own", "alarm-volume-own"),
        ("strip-volume-settings", "alarm-volume-settings"),
    ] {
        for by in [1, -1, 3] {
            let wanted = turned(wide, (1280, 800), by);
            assert_eq!(wanted.signum(), by.signum(), "{wide}");
            for size in STRIP_SIZES {
                assert_eq!(turned(strip, size, by), wanted, "{strip} {size:?} {by}");
            }
        }
    }
}

/// The bar goes from one margin to the other, filled up to its value, and takes no touch.
#[test]
fn the_bar_of_the_strip_volume_shows_the_value_between_the_margins() {
    for size in STRIP_SIZES {
        let w = canvas(size);
        let y = BAR + 6.0;
        let shot = |name| {
            let screen = Screen::named(name, size);
            let shot = screen.rest();
            move |x| pixel(&screen, size, &shot, (x, y))
        };
        for (full, empty) in [
            ("strip-volume-full-fr", "strip-volume-empty"),
            ("strip-volume-settings-full", "strip-volume-settings-empty"),
        ] {
            let (full, empty) = (shot(full), shot(empty));
            let ink = full(w / 2.0);
            for x in [102.0, 400.0, w - 400.0, w - 102.0] {
                assert_eq!(full(x), ink, "{size:?} {x}");
                assert_ne!(empty(x), ink, "{size:?} {x}");
            }
            for x in [90.0, w - 90.0] {
                assert_ne!(full(x), ink, "{size:?} {x}");
            }
        }
        let half = shot("strip-volume-settings-half");
        assert_eq!(half(w / 2.0 - 12.0), half(120.0), "{size:?}");
        assert_ne!(half(w / 2.0 + 12.0), half(120.0), "{size:?}");
        for name in ["strip-volume-own", "strip-volume-settings"] {
            let screen = Screen::named(name, size);
            let before = state(&screen);
            for x in [100.0, 400.0, w / 2.0, w - 400.0, w - 100.0] {
                screen.tap((x, y));
                assert_eq!(state(&screen), before, "{name} {size:?} {x}");
            }
        }
    }
}

/// The value stands between the header and the bar.
#[test]
fn the_value_of_the_strip_volume_stands_over_the_bar() {
    for size in STRIP_SIZES {
        for (name, bottom) in [
            ("strip-volume-own", BAR),
            ("strip-volume-full-fr", BAR),
            ("strip-volume-settings", BAR),
            ("strip-volume-own-low-battery", 246.0),
        ] {
            let screen = Screen::named(name, size);
            let shown = screen.rest();
            let mut data = screen.ui.get_alarm_volume();
            data.value = "".into();
            screen.ui.set_alarm_volume(data);
            let place = extent(&screen, size, &shown, &screen.rest());
            let w = canvas(size);
            within(place, [336.0, 90.0, w - 336.0, bottom - 2.0], name);
            let centre = (place[0] + place[2]) / 2.0;
            assert!((centre - w / 2.0).abs() < 8.0, "{name} {size:?}: {place:?}");
        }
    }
}

/// The row sets the default from one end to the other, and the default volume has none.
#[test]
fn the_whole_strip_row_of_the_default_answers() {
    for size in STRIP_SIZES {
        let row = default_row(size, 460.0, 100.0);
        only_within("strip-volume-own", size, row, |state| {
            state.default_on = true;
            state.volume = "35%".into();
        });
        let screen = Screen::named("strip-volume-default", size);
        assert!(state(&screen).default_on, "{size:?}");
        screen.tap(middle(keys(size, KEYS)[1]));
        assert!(!state(&screen).default_on, "{size:?}");
        let screen = Screen::named("strip-volume-settings", size);
        let before = state(&screen);
        for point in corners(row).into_iter().chain([middle(row)]) {
            screen.tap(point);
            assert_eq!(state(&screen), before, "{size:?} {point:?}");
        }
    }
}

/// Where the row of the default ends over the low battery banner, and once it has left.
#[test]
fn the_low_battery_banner_raises_the_bottom_of_the_strip_volume() {
    for size in STRIP_SIZES {
        let name = "strip-volume-own-low-battery";
        let row = default_row(size, 416.0, KEY);
        assert!(row[1] + row[3] <= 506.0);
        only_within(name, size, row, |state| {
            state.default_on = true;
            state.volume = "35%".into();
        });
        for (name, values) in [
            (name, ["43%", "47%"]),
            ("strip-volume-settings-low-battery", ["33%", "37%"]),
        ] {
            for (key, value) in keys(size, RAISED_KEYS).into_iter().zip(values) {
                only_within(name, size, key, |state| state.volume = value.into());
            }
        }
        let screen = Screen::named(name, size);
        let charging = BatteryView {
            state: BatteryState::Charging,
            percent: None,
            low: false,
        };
        assert!(screen.ui.get_battery_banner().open, "{size:?}");
        let low = [canvas(size) / 2.0, 552.0];
        screen.tap(low.into());
        assert!(!state(&screen).default_on, "{size:?}");
        told(&screen, name, &UiUpdate::Battery(Some(charging)));
        assert!(!screen.ui.get_battery_banner().open, "{size:?}");
        screen.tap(low.into());
        assert!(state(&screen).default_on, "{size:?}");
    }
}

/// The volume of one alarm is kept by the editor: only the default one tells that the server
/// is away, over its bottom edge or over the low battery banner.
#[test]
fn only_the_default_strip_volume_tells_that_the_server_is_away() {
    for size in STRIP_SIZES {
        for (name, top, low) in [
            ("strip-volume-unreachable", 508.0, false),
            ("strip-volume-unreachable-low-battery", 416.0, true),
        ] {
            let screen = Screen::named(name, size);
            let shown = screen.rest();
            let mut data = screen.ui.get_alarm_volume();
            assert!(data.banner, "{name}");
            data.banner = false;
            // Its note is drawn again once the banner has left.
            data.note = "".into();
            screen.ui.set_alarm_volume(data.clone());
            let without = screen.rest();
            data.banner = true;
            screen.ui.set_alarm_volume(data);
            let bare = screen.rest();
            let place = extent(&screen, size, &bare, &without);
            let wanted = [24.0, top, canvas(size) - 24.0, top + 78.0];
            fills(place, wanted, name);
            // Over the low battery banner, the error banner takes the place of the note.
            assert_eq!(shown == bare, low, "{name} {size:?}");
        }
        let name = "strip-volume-own";
        let screen = Screen::named(name, size);
        let row = |shot: &[Rgb8Pixel]| {
            let from = (456.0 * screen.unit()) as usize * size.0 as usize;
            shot[from..].to_vec()
        };
        let before = row(&screen.rest());
        told(&screen, name, &UiUpdate::Network(false));
        assert!(!screen.ui.get_alarm_volume().banner, "{size:?}");
        assert!(row(&screen.rest()) == before, "{size:?}");
    }
}

/// The window takes another shape: the page and what it shows stay, and a key that was held
/// does not go on without the finger.
#[test]
fn the_volume_and_the_theme_go_from_the_strip_to_another_shape_and_back() {
    let strip = (1280, 400);
    for other in [(1024, 768), (720, 720), (1280, 800)] {
        for name in ["strip-volume-own", "strip-volume-settings"] {
            let screen = Screen::named(name, strip);
            let first = state(&screen);
            let key = at(&screen, middle(keys(strip, KEYS)[1]));
            press(&screen.ui, key);
            held_for(700);
            turn(&screen, other, false);
            let turned = state(&screen);
            assert_ne!(turned.volume, first.volume, "{name} {other:?}");
            held_for(2000);
            release(&screen.ui, key);
            held_for(1000);
            assert_eq!(state(&screen), turned, "{name} {other:?}: went on");
            turn(&screen, strip, true);
            assert_eq!(state(&screen), turned, "{name} {other:?}: back");
            let value = percent(&screen);
            screen.tap(middle(keys(strip, KEYS)[0]));
            assert_eq!(percent(&screen), value - 2, "{name} {other:?}");
        }
        for name in ["strip-theme-white", "strip-preview-red"] {
            let screen = Screen::named(name, strip);
            let (first, shown) = (state(&screen), screen.rest());
            turn(&screen, other, false);
            assert_eq!(state(&screen), first, "{name} {other:?}");
            assert!(turn(&screen, strip, true) == shown, "{name} {other:?}");
            assert_eq!(state(&screen), first, "{name} {other:?}: back");
        }
    }
}

/// Guards the length of the strings, in both languages, not the drawing: the widths of the boxes
/// are written here.
#[test]
fn no_string_of_these_strip_pages_is_too_long_for_its_place() {
    let mut seen = [0; 3];
    for size in STRIP_SIZES {
        let w = canvas(size);
        for scene in scenes::all() {
            let name = scene.name;
            let fits = |text: &str, high, weight, room: f32| {
                let found = width(text, high, weight);
                assert!(found <= room, "{name} {size:?} {text:?}: {found} > {room}");
            };
            let ui = if name.starts_with("strip-theme-") || name.starts_with("strip-preview-") {
                Screen::on(scene, size).ui
            } else if name.starts_with("strip-volume-") {
                seen[2] += 1;
                let data = Screen::on(scene, size).ui.get_alarm_volume();
                fits(&data.title, 36.0, 600.0, w - 240.0);
                fits(&data.value, 128.0, 600.0, w - 672.0);
                fits(&data.default_label, 36.0, 600.0, w - 48.0 - 24.0 - 152.0);
                fits(&data.default_sub, 28.0, 300.0, w - 48.0 - 24.0 - 152.0);
                fits(&data.note, 28.0, 300.0, w - 48.0);
                fits(&data.banner_title, 28.0, 600.0, w - 48.0 - 120.0);
                fits(&data.banner_sub, 28.0, 300.0, w - 48.0 - 120.0);
                continue;
            } else {
                continue;
            };
            if name.starts_with("strip-theme-") {
                seen[0] += 1;
                let data = ui.get_night_theme();
                fits(&data.title, 36.0, 600.0, w - 240.0);
                for label in [&data.amber, &data.white, &data.red] {
                    fits(label, 36.0, 600.0, cell(size, 0)[2] - 3.0 * 24.0 - 44.0);
                }
                fits(&data.note, 28.0, 300.0, w - 48.0);
            } else {
                seen[1] += 1;
                let data = ui.get_night_preview();
                fits(&data.name, 36.0, 600.0, w - 240.0);
                fits(&data.use_label, 36.0, 600.0, 500.0 - 24.0);
            }
        }
    }
    assert!(seen.iter().all(|count| *count >= 9), "{seen:?}");
}
