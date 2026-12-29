//! The night clock over the pages: what it draws, what wakes it, what it leaves behind.

use super::slide::{later, rest};
use super::*;
use crate::render::{advance_clock, redrawn};
use melosik_core::{AmbientView, NowPlaying, RingSound, Ringing, Track, UiUpdate};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{Rgb8Pixel, SharedPixelBuffer};

const S: fn(u64) -> Duration = Duration::from_secs;

pub(super) const TINTS: [(&str, Rgb8Pixel); 3] = [
    ("night-amber", Rgb8Pixel::new(0xb8, 0x74, 0x1a)),
    ("night-white", Rgb8Pixel::new(0x8a, 0x8a, 0x8a)),
    ("night-red", Rgb8Pixel::new(0xb8, 0x1c, 0x1c)),
];

/// Between black and `tint`, the edges of the glyphs included.
pub(super) fn shade_of(p: Rgb8Pixel, tint: Rgb8Pixel) -> bool {
    let near = |a: u8, b: u8, c: u8, d: u8| {
        (i32::from(a) * i32::from(b) - i32::from(c) * i32::from(d)).abs() <= 3 * 255
    };
    p.r <= tint.r && near(p.g, tint.r, p.r, tint.g) && near(p.b, tint.r, p.r, tint.b)
}

#[test]
fn the_night_clock_is_its_color_on_black() {
    let ui = offscreen_window().unwrap();
    for (name, tint) in TINTS {
        for name in [name.to_owned(), format!("{name}-no-alarm")] {
            let pixels = capture_of(&ui, &name);
            assert!(pixels.contains(&tint), "{name}");
            let other = pixels.iter().find(|p| !shade_of(**p, tint));
            assert_eq!(other, None, "{name}");
        }
    }
}

#[test]
fn the_alarm_line_is_absent_without_an_alarm() {
    let ui = offscreen_window().unwrap();
    let lit = |pixels: &[Rgb8Pixel]| pixels[720 * 500..].iter().any(|p| luma(*p) > 0);
    assert!(lit(&capture_of(&ui, "night-amber")));
    assert!(!lit(&capture_of(&ui, "night-amber-no-alarm")));
}

#[test]
fn the_first_touch_only_wakes() {
    // The menu button, then the two cards of the Clock underneath.
    for at in [(60.0, 44.0), (180.0, 500.0), (540.0, 500.0)] {
        let (ui, _model, sink) = alarms_with_sink("night-amber");
        press(&ui, at);
        assert_eq!(sink.touches.get(), 1, "as soon as the finger lands");
        // The day Clock comes back under the finger, which then lifts.
        ui.set_asleep(false);
        render_capture(&ui, 720, 720).unwrap();
        release(&ui, at);
        render_capture(&ui, 720, 720).unwrap();
        assert_eq!((ui.get_page(), ui.get_menu_open()), (Page::Clock, false));
        assert!(sink.sent.borrow().is_empty());
        tap(&ui, at.0, at.1);
        assert!(
            ui.get_menu_open() || ui.get_page() != Page::Clock,
            "the next touch acts: {at:?}"
        );
    }
}

/// The screen may be lit again before the finger lifts, or only after.
#[test]
fn a_whole_tap_at_night_does_nothing_else() {
    let (ui, _model, sink) = alarms_with_sink("night-amber");
    tap(&ui, 60.0, 44.0);
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(sink.touches.get(), 1);
    assert_eq!((ui.get_page(), ui.get_menu_open()), (Page::Clock, false));
    assert!(ui.get_asleep(), "the night policy, not the tap, wakes");
}

#[test]
fn the_night_finds_the_clock_whatever_was_open() {
    for name in [
        "settings",
        "language",
        "brightness",
        "night-page",
        "night-sheet",
        "night-theme",
        "menu",
        "alarms",
        "alarm-edit",
        "queue",
        "now-playing",
        "alarms-swipe",
        "delete",
    ] {
        let (ui, model, sink) = alarms_with_sink(name);
        ui.set_asleep(true);
        ui.set_at_rest(true);
        render_capture(&ui, 720, 720).unwrap();
        // The page left closes what it held one turn after it changes.
        advance_clock(Duration::ZERO);
        assert_eq!(ui.get_page(), Page::Clock, "{name}");
        assert!(!ui.get_menu_open() && !ui.get_editor().open, "{name}");
        assert!(!ui.get_confirm().open, "{name}");
        assert!(!ui.get_alarm_swipe().open, "{name}");
        assert!(!model.borrow().delete_is_asked(), "{name}");
        let saved = |c: &UiCommand| !matches!(c, UiCommand::TakeKnob(_));
        assert!(
            !sink.sent.borrow().iter().any(saved),
            "{name}: nothing is saved"
        );
        ui.invoke_back();
        ui.invoke_end_slide();
        assert_eq!(ui.get_page(), Page::Clock, "{name}: nothing is left below");
        assert!(!ui.get_menu_open(), "{name}: nothing is left below");
    }
}

pub(super) fn shows(ui: &AppWindow, model: &RefCell<Model>, ambient: AmbientView) {
    model.borrow_mut().apply(&UiUpdate::Ambient(ambient), S(1));
    present(ui, &model.borrow(), &scenes::all()[0].wall, S(1));
    rest(ui);
    advance_clock(Duration::ZERO);
    // No touch goes through while a page slides or the menu fades.
    let slide = ui.global::<Theme>().get_slide_time().unsigned_abs();
    later(ui, Duration::from_millis(slide));
    rest(ui);
}

#[test]
fn the_touch_that_turns_the_player_on_does_nothing_else() {
    for off in [AmbientView::OffDay, AmbientView::OffNight] {
        let (ui, model, sink) = alarms_with_sink("now-playing");
        shows(&ui, &model, off);
        assert_eq!(ui.get_page(), Page::Clock);
        // The menu button.
        press(&ui, (60.0, 44.0));
        assert_eq!(
            sink.touches.get(),
            1,
            "{off:?}: as soon as the finger lands"
        );
        shows(&ui, &model, AmbientView::Awake);
        release(&ui, (60.0, 44.0));
        render_capture(&ui, 720, 720).unwrap();
        assert!(!ui.get_menu_open(), "{off:?}");
        assert!(sink.sent.borrow().is_empty(), "{off:?}");
        tap(&ui, 60.0, 44.0);
        assert!(ui.get_menu_open(), "{off:?}: the next one acts");
    }
}

/// By day too, and the pages are there again at the first touch.
#[test]
fn standby_by_day_finds_the_clock_whatever_was_open() {
    const SLIDING: &str = "the keyboard on its way in";
    const SLIDING_WIDE: &str = "the wide keyboard on its way in";
    for name in [
        "settings",
        "menu",
        "alarm-edit",
        "queue",
        "now-playing",
        "delete",
        "name",
        "album-menu",
        "album-menu-more",
        "now-menu-more",
        SLIDING,
        SLIDING_WIDE,
    ] {
        let (ui, model, sink) = match name {
            SLIDING => keyboard_slide::entering((720, 720)),
            SLIDING_WIDE => keyboard_slide::entering((1280, 720)),
            _ => alarms_with_sink(name),
        };
        let sheet = ui.as_weak();
        ui.on_sheet_close(move || sheet.unwrap().set_sheet_open(false));
        assert_eq!(ui.get_sheet_open(), name.contains("-menu"));
        shows(&ui, &model, AmbientView::DayClock);
        assert!(!ui.get_asleep(), "{name}: the day Clock is not covered");
        assert_eq!(ui.get_page(), Page::Clock, "{name}");
        assert!(!ui.get_menu_open() && !ui.get_editor().open, "{name}");
        assert!(!ui.get_confirm().open, "{name}");
        assert!(!ui.get_sheet_open() && !ui.get_sliding(), "{name}");
        assert_eq!(ui.get_keyboard(), KeyboardData::default(), "{name}");
        let mut sent = sink.sent.borrow().clone();
        sent.retain(|c| !matches!(c, UiCommand::TakeKnob(_)));
        assert!(sent.is_empty(), "{name}: nothing is saved, not {sent:?}");
        let knob = knob_uses(&sink);
        assert_ne!(knob.last(), Some(&true), "{name}: the volume has its knob");

        tap(&ui, 60.0, 44.0);
        assert!(ui.get_menu_open(), "{name}: a touch acts at once");
        shows(&ui, &model, AmbientView::Awake);
        assert!(ui.get_menu_open(), "{name}: and what it opened stays");
    }
}

const HEADER: std::ops::Range<usize> = 720 * 20..720 * 60;
const TIME: std::ops::Range<usize> = 720 * 60..720 * 240;
/// The Snooze and Stop keys.
const KEYS: std::ops::RangeFrom<usize> = 720 * 250..;

#[test]
fn the_alarm_screen_takes_the_night_color_but_for_its_keys() {
    let ui = offscreen_window().unwrap();
    let by_day = capture_of(&ui, "ringing");
    let white = Rgb8Pixel::new(255, 255, 255);
    assert!(by_day[TIME].contains(&white));
    assert!(by_day[HEADER].iter().all(|p| p.r < 255 && p.r == p.g));
    for (name, tint) in TINTS {
        let night = capture_of(&ui, &format!("{name}-ringing"));
        assert!(night[HEADER].contains(&tint), "{name}: the header");
        assert!(night[TIME].contains(&tint), "{name}: the time");
        let above = ..KEYS.start;
        assert!(night[above].iter().all(|p| shade_of(*p, tint)), "{name}");
        for (day, night) in by_day[above].iter().zip(&night[above]) {
            assert!(luma(*day) < 32 || luma(*night) > 0, "{name}: same shapes");
            assert!(luma(*day) > 0 || luma(*night) == 0, "{name}: same shapes");
        }
        assert!(night[KEYS] == by_day[KEYS], "{name}: the keys");
        let key = |y: usize| night[720 * y + 360];
        assert_eq!(key(262), Rgb8Pixel::new(0xf0, 0xa0, 0x30), "{name}: Snooze");
        assert_eq!(key(486), white, "{name}: Stop");
    }
}

#[test]
fn the_alarm_screen_follows_the_night_clock_underneath() {
    let ui = offscreen_window().unwrap();
    let by_day = capture_of(&ui, "ringing");
    let by_night = capture_of(&ui, "night-white-ringing");
    let mut scene = scene_named("night-white-ringing");
    use AmbientView::{Awake, NightClock};
    for ambient in [Awake, NightClock, Awake] {
        scene.model.apply(&UiUpdate::Ambient(ambient), S(1));
        present(&ui, &scene.model, &scene.wall, S(1));
        let shown = render_capture(&ui, 720, 720).unwrap().pixels;
        let expected = match ambient {
            NightClock => &by_night,
            _ => &by_day,
        };
        assert!(shown == *expected, "{ambient:?}");
    }
}

#[test]
fn an_alarm_rings_over_the_night_then_gives_it_back() {
    let expected = capture_of(&offscreen_window().unwrap(), "night-red-ringing");
    let (ui, model, sink) = alarms_with_sink("night-red");
    let wall = scene_named("night-red").wall;
    let night = render_capture(&ui, 720, 720).unwrap().pixels;
    let show = |id: Option<&str>| {
        let sound = RingSound::Server;
        let ringing = id.map(|id| Ringing {
            id: id.into(),
            sound,
        });
        model
            .borrow_mut()
            .apply(&UiUpdate::AlarmRinging(ringing), S(1));
        present(&ui, &model.borrow(), &wall, S(1));
        render_capture(&ui, 720, 720).unwrap().pixels
    };
    let rung = show(Some("1"));
    assert!(rung == expected);
    assert!(show(None) == night);
    assert_eq!(sink.touches.get(), 0);
}

#[test]
fn snooze_and_stop_at_night_do_not_wake_the_day_clock() {
    for (y, sent) in [(360.0, UiCommand::Snooze), (588.0, UiCommand::StopAlarm)] {
        let (ui, _model, sink) = alarms_with_sink("night-red-ringing");
        tap(&ui, 360.0, y);
        advance_clock(S(2));
        assert_eq!(*sink.sent.borrow(), [sent]);
        assert_eq!(sink.touches.get(), 0);
        ui.set_ringing(false);
        let after = render_capture(&ui, 720, 720).unwrap().pixels;
        assert!(after == capture_of(&ui, "night-red"));
    }
}

#[test]
fn snooze_and_stop_with_the_player_off_do_not_turn_it_on() {
    for off in [AmbientView::OffDay, AmbientView::OffNight] {
        for (y, sent) in [(360.0, UiCommand::Snooze), (588.0, UiCommand::StopAlarm)] {
            let (ui, model, sink) = alarms_with_sink("now-playing");
            let ringing = Ringing {
                id: "a1".into(),
                sound: RingSound::Server,
            };
            let rings = UiUpdate::AlarmRinging(Some(ringing));
            model.borrow_mut().apply(&rings, S(1));
            shows(&ui, &model, off);
            tap(&ui, 360.0, y);
            advance_clock(S(2));
            assert_eq!(*sink.sent.borrow(), [sent], "{off:?}");
            assert_eq!(sink.touches.get(), 0, "{off:?}");
        }
    }
}

fn plain_cover(secs: u64) -> CoverPixels {
    let side = |side: u32| {
        let mut pixels = SharedPixelBuffer::new(side, side);
        let color = Rgb8Pixel::new(secs as u8, 200, 40);
        pixels.make_mut_slice().fill(color);
        pixels
    };
    CoverPixels {
        cover: side(320),
        card: side(96),
        tile: side(160),
        backdrop: side(720),
        blend: None,
        of: None,
    }
}

#[test]
fn the_night_is_drawn_once_a_minute_while_music_plays() {
    let ui = offscreen_window().unwrap();
    let mut scene = scene_named("night-amber");
    show_scene(&ui, &scene, 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    let playing = |secs: u64| {
        UiUpdate::NowPlaying(NowPlaying {
            elapsed: S(secs),
            volume: Some((secs % 100) as u8),
            track: Some(Track {
                title: format!("Track {secs}"),
                ..Default::default()
            }),
            ..Default::default()
        })
    };
    for secs in 1..60 {
        scene.model.apply(&playing(secs), S(secs));
        present(&ui, &scene.model, &scene.wall, S(secs));
        set_cover_pixels(&ui, Some(&plain_cover(secs)));
        assert!(!redrawn(S(1)), "second {secs}");
    }
    scene.wall.minute += 1;
    present(&ui, &scene.model, &scene.wall, S(60));
    assert!(redrawn(S(1)));
    // A change of volume shows its banner over the night screen.
    scene.model.apply(&UiUpdate::Volume(30), S(60));
    present(&ui, &scene.model, &scene.wall, S(60));
    assert!(redrawn(S(1)));
    present(&ui, &scene.model, &scene.wall, S(63));
    assert!(!ui.get_volume_shown());
    assert!(redrawn(S(1)), "the banner goes");
    present(&ui, &scene.model, &scene.wall, S(64));
    assert!(!redrawn(S(1)));
    // The same updates by day do redraw.
    let awake = UiUpdate::Ambient(AmbientView::Awake);
    scene.model.apply(&awake, S(65));
    present(&ui, &scene.model, &scene.wall, S(65));
    assert!(redrawn(S(1)));
    scene.model.apply(&playing(70), S(70));
    scene.model.apply(&UiUpdate::Volume(70), S(70));
    present(&ui, &scene.model, &scene.wall, S(70));
    assert!(redrawn(S(1)), "the title and the volume");
    set_cover_pixels(&ui, Some(&plain_cover(70)));
    assert!(redrawn(S(1)), "the cover");
}

#[test]
fn the_use_of_a_page_is_told_once_a_second() {
    let (ui, _model, sink) = alarms_with_sink("language");
    let mut touches = 0;
    // A button, a row, then an empty part of the page.
    for (x, y) in [(300.0, 152.0), (300.0, 255.0), (300.0, 600.0)] {
        tap(&ui, x, y);
        advance_clock(Duration::from_millis(100));
        tap(&ui, x, y + 5.0);
        advance_clock(Duration::from_millis(100));
        touches += 1;
        assert_eq!(sink.touches.get(), touches, "{x},{y}");
        advance_clock(S(1));
    }
    assert_eq!(sink.sent.borrow().len(), 4, "the rows still act");
    // A finger that stays down and moves, as in a scroll.
    press(&ui, (300.0, 600.0));
    for step in 1..=3 {
        let position = slint::LogicalPosition::new(300.0, 600.0 - 10.0 * step as f32);
        ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        advance_clock(S(1));
        advance_clock(Duration::from_millis(1));
    }
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: slint::LogicalPosition::new(300.0, 570.0),
        button: PointerEventButton::Left,
    });
    assert!(sink.touches.get() >= touches + 3);
}

/// The list takes the drag from the area that watches it: the scroll must still be told.
#[test]
fn the_scroll_of_a_long_list_is_told() {
    let (ui, _model, sink) = alarms_with_sink("browse-albums-list");
    let move_to = |y: f32| {
        let position = slint::LogicalPosition::new(300.0, y);
        ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
    };
    let mut shown = render_capture(&ui, 720, 720).unwrap().pixels;
    for gesture in 1..=3 {
        let before = sink.touches.get();
        press(&ui, (300.0, 600.0));
        for step in 1..=10_u8 {
            move_to(600.0 - 12.0 * f32::from(step));
            advance_clock(Duration::from_millis(16));
        }
        release(&ui, (300.0, 480.0));
        advance_clock(S(2));
        assert!(sink.touches.get() > before, "gesture {gesture}");
        let now = render_capture(&ui, 720, 720).unwrap().pixels;
        assert!(now != shown, "gesture {gesture} scrolled");
        shown = now;
    }
    // One drag that lasts, back to the top.
    press(&ui, (300.0, 200.0));
    let before = sink.touches.get();
    for step in 1..=50_u8 {
        move_to(200.0 + 8.0 * f32::from(step));
        advance_clock(Duration::from_millis(100));
    }
    let told = sink.touches.get() - before;
    assert!((4..=6).contains(&told), "{told} in 5 s of drag");
    release(&ui, (300.0, 600.0));
    let now = render_capture(&ui, 720, 720).unwrap().pixels;
    assert!(now != shown, "the drag scrolled");
}

#[test]
fn a_page_left_alone_tells_nothing() {
    let (_ui, _model, sink) = alarms_with_sink("settings");
    for _ in 0..120 {
        advance_clock(S(1));
    }
    assert_eq!(sink.touches.get(), 0);
}

/// Each row shows its own color, whatever is selected.
#[test]
fn the_night_theme_rows_preview_their_color() {
    let ui = offscreen_window().unwrap();
    let pixels = capture_of(&ui, "night-theme");
    for (row, (_, tint)) in TINTS.iter().enumerate() {
        let top = 100 + 124 * row;
        for (other, (_, color)) in TINTS.iter().enumerate() {
            let found =
                (top + 22..top + 98).any(|y| pixels[y * 720 + 28..y * 720 + 220].contains(color));
            assert_eq!(found, row == other, "row {row}, {tint:?}");
        }
    }
}
