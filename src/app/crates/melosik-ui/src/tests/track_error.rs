//! The banner of a track LMS cannot play or of a missing sound output: where it is drawn, what hides it, the touch that
//! closes it.

use super::*;
use crate::scenes::battery::LOW;
use melosik_core::{AmbientView, UiUpdate};
use slint::Rgb8Pixel;

/// Middle of the banner at 720×720.
const BANNER: (f32, f32) = (360.0, 616.0);

fn error(title: &str) -> UiUpdate {
    let title = Some(title.into());
    UiUpdate::TrackError { title }
}

/// The pixels where the banner goes.
fn band(pixels: &[Rgb8Pixel]) -> Vec<Rgb8Pixel> {
    (560..672)
        .flat_map(|y| pixels[y * 720 + 60..y * 720 + 660].iter().copied())
        .collect()
}

fn capture(ui: &AppWindow, scene: &scenes::Scene) -> Vec<Rgb8Pixel> {
    show_scene(ui, scene, 720, 720).unwrap();
    render_capture(ui, 720, 720).unwrap().pixels
}

#[test]
fn it_is_over_every_page_but_not_over_what_rings_sleeps_is_asked_or_typed() {
    let ui = offscreen_window().unwrap();
    let mut all = scenes::all();
    let expected = [
        ("clock-day", true),
        ("clock-network-down", true),
        ("now-playing", true),
        ("menu", true),
        ("queue", true),
        ("alarms-six", true),
        ("alarm-edit", true),
        ("settings", true),
        ("night-page", true),
        ("browse-albums-list", true),
        ("search-found", true),
        ("set-clock", true),
        ("ringing", false),
        ("night-amber", false),
        ("night-red-ringing", false),
        ("night-preview-amber", false),
        ("off-day", false),
        ("delete", false),
        ("queue-clear", false),
        ("playlist-replace", false),
        ("name", false),
        ("search-keyboard", false),
        ("night-sheet", false),
    ];
    for (name, shown) in expected {
        let scene = all.iter_mut().find(|scene| scene.name == name).unwrap();
        let before = capture(&ui, scene);
        assert!(!ui.get_track_error().open, "{name}");
        for told in [error("Angel"), UiUpdate::OutputMissing(true)] {
            scene.model.apply(&told, scene.at);
            let after = capture(&ui, scene);
            assert!(ui.get_track_error().open, "{name}");
            assert_eq!(band(&before) != band(&after), shown, "{name} {told:?}");
            // Nothing else moves, and no light is raised.
            assert_eq!(before == after, !shown, "{name} {told:?}");
            scene.model.track_error_close();
        }
    }
}

#[test]
fn it_is_still_there_when_the_player_is_turned_on_again() {
    let ui = offscreen_window().unwrap();
    let mut scene = scene_named("alarms-six");
    let off = UiUpdate::Ambient(AmbientView::OffDay);
    scene.model.apply(&off, scene.at);
    let dark = capture(&ui, &scene);
    scene.model.apply(&error("Angel"), scene.at);
    assert!(dark == capture(&ui, &scene), "the off view draws it");
    scene.at += Duration::from_secs(3600);
    let on = UiUpdate::Ambient(AmbientView::Awake);
    scene.model.apply(&on, scene.at);
    let woken = capture(&ui, &scene);
    assert!(ui.get_track_error().open);
    scene.model.track_error_close();
    assert!(band(&woken) != band(&capture(&ui, &scene)));
}

#[test]
fn it_takes_the_place_of_the_low_battery() {
    let ui = offscreen_window().unwrap();
    let mut low = scene_named("now-playing");
    low.model.apply(&UiUpdate::Battery(Some(LOW)), low.at);
    let battery = capture(&ui, &low);
    low.model.apply(&error("Angel"), low.at);
    let both = capture(&ui, &low);
    assert!(band(&battery) != band(&both));
    let mut alone = scene_named("now-playing");
    alone.model.apply(&error("Angel"), alone.at);
    assert!(band(&both) == band(&capture(&ui, &alone)));
    low.model.track_error_close();
    assert!(band(&battery) == band(&capture(&ui, &low)));
}

#[test]
fn it_waits_behind_a_toast() {
    let ui = offscreen_window().unwrap();
    let mut scene = scene_named("now-playing");
    let toast = ToastData {
        shown: true,
        title: "Added to end".into(),
        ..ToastData::default()
    };
    let toasted = |scene: &scenes::Scene| {
        show_scene(&ui, scene, 720, 720).unwrap();
        ui.set_toast(toast.clone());
        render_capture(&ui, 720, 720).unwrap().pixels
    };
    let alone = toasted(&scene);
    scene.model.apply(&error("Angel"), scene.at);
    let both = toasted(&scene);
    assert!(ui.get_track_error().open);
    assert!(band(&alone) == band(&both));
    ui.set_toast(ToastData::default());
    let after = render_capture(&ui, 720, 720).unwrap().pixels;
    assert!(band(&after) != band(&both));
}

#[test]
fn a_touch_closes_it_and_the_page_under_it_answers_again() {
    let (ui, model, sink) = alarms_with_sink("alarms-six");
    let scene = scene_named("alarms-six");
    model.borrow_mut().apply(&error("Angel"), scene.at);
    present(&ui, &model.borrow(), &scene.wall, scene.at);
    render_capture(&ui, 720, 720).unwrap();
    assert!(ui.get_track_error().open);
    // Nothing plays: no deadline takes it away.
    assert_eq!(next_hide(&model.borrow(), scene.at), None);
    tap(&ui, BANNER.0, BANNER.1);
    assert!(!ui.get_track_error().open);
    assert!(!ui.get_editor().open, "the touch is for the banner alone");
    assert_eq!(ui.get_page(), Page::Alarms);
    assert!(sink.sent.borrow().is_empty());
    present(&ui, &model.borrow(), &scene.wall, scene.at);
    assert!(!ui.get_track_error().open);
    render_capture(&ui, 720, 720).unwrap();
    tap(&ui, 360.0, 664.0);
    assert!(ui.get_editor().open);
}

#[test]
fn a_missing_output_is_closed_by_a_touch_and_by_its_return() {
    let (ui, model, sink) = alarms_with_sink("alarms-six");
    let scene = scene_named("alarms-six");
    let bare = capture(&ui, &scene);
    let tell = |missing| {
        let update = UiUpdate::OutputMissing(missing);
        model.borrow_mut().apply(&update, scene.at);
        present(&ui, &model.borrow(), &scene.wall, scene.at);
        render_capture(&ui, 720, 720).unwrap().pixels
    };
    assert!(band(&tell(true)) != band(&bare));
    assert_eq!(next_hide(&model.borrow(), scene.at), None);
    tap(&ui, BANNER.0, BANNER.1);
    assert!(!ui.get_track_error().open);
    assert_eq!(ui.get_page(), Page::Alarms);
    assert!(sink.sent.borrow().is_empty());
    assert!(band(&tell(true)) != band(&bare));
    assert!(band(&tell(false)) == band(&bare));
}

#[test]
fn it_goes_at_its_deadline_while_the_music_goes_on() {
    let ui = offscreen_window().unwrap();
    let mut scene = scene_named("now-playing");
    let at = scene.at;
    let quiet = next_hide(&scene.model, at);
    assert_eq!(quiet, None);
    scene.model.apply(&error("Angel"), at);
    let end = at + Duration::from_secs(5);
    assert_eq!(next_hide(&scene.model, at), Some(end));
    present(
        &ui,
        &scene.model,
        &scene.wall,
        end - Duration::from_millis(1),
    );
    assert!(ui.get_track_error().open);
    present(&ui, &scene.model, &scene.wall, end);
    assert!(!ui.get_track_error().open);
    assert_eq!(next_hide(&scene.model, end), None);
}

#[test]
fn a_long_title_stays_in_the_banner_at_every_size() {
    let ui = offscreen_window().unwrap();
    for name in ["now-playing", "now-playing-fr", "clock-day"] {
        let bare = scene_named(name);
        let mut long = scene_named(name);
        long.model.apply(&error(&"Larghetto ".repeat(20)), long.at);
        for (width, height) in SIZES.into_iter().chain(scenes::WIDE_SIZES) {
            show_scene(&ui, &bare, width, height).unwrap();
            let before = render_capture(&ui, width, height).unwrap().pixels;
            show_scene(&ui, &long, width, height).unwrap();
            let after = render_capture(&ui, width, height).unwrap().pixels;
            let side = width.min(height) as usize;
            let pad = (width as usize - side) / 2;
            let units = |units: usize| side * units / 720;
            // On the wide Clock, up to the cards; on the wide Now playing, past the cover.
            let (left, right) = match (ui.get_wide(), name) {
                (false, _) => (pad, pad + side - 1),
                (true, "clock-day") => (0, width as usize - units(372)),
                (true, _) => (units(648) - 2, width as usize - units(24) + 1),
            };
            let changed: Vec<_> = (0..before.len())
                .filter(|i| before[*i] != after[*i])
                .map(|i| i % width as usize)
                .collect();
            assert!(!changed.is_empty(), "{name} {width}×{height}");
            let (min, max) = (changed.iter().min(), changed.iter().max());
            assert!(
                *min.unwrap() > left && *max.unwrap() < right,
                "{name} {width}×{height}: {min:?} {max:?}"
            );
        }
    }
}
