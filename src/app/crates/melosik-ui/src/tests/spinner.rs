//! The spinner turns by steps, on a clock the test moves.

use super::*;
use std::path::Path;

const STEP: Duration = Duration::from_millis(90);
const TICK: Duration = Duration::from_millis(10);

fn step(ui: &AppWindow) -> i32 {
    ui.global::<Spin>().get_step()
}

fn show(ui: &AppWindow, name: &str) {
    let scene = scenes::all().into_iter().find(|s| s.name == name).unwrap();
    show_scene(ui, &scene, 720, 720).unwrap();
}

/// Whether the picture depends on the step: a spinner is on it.
fn drawn(ui: &AppWindow) -> bool {
    let shot = |at| {
        ui.global::<Spin>().set_step(at);
        render_capture(ui, 720, 720).unwrap().pixels
    };
    // What the scene shown before left moving starts at a first frame, and may start another.
    let mut rest = shot(0);
    for _ in 0..4 {
        let next = shot(0);
        if next == rest {
            break;
        }
        rest = next;
    }
    shot(6) != rest && shot(0) == rest
}

fn turns(ui: &AppWindow) -> bool {
    render_capture(ui, 720, 720).unwrap();
    let before = step(ui);
    render::advance_clock(STEP);
    step(ui) != before
}

/// Frames drawn in a second, the loop woken every 10 ms.
fn frames_in_a_second(ui: &AppWindow) -> usize {
    render_capture(ui, 720, 720).unwrap();
    render::redrawn(Duration::ZERO);
    (0..100).filter(|_| render::redrawn(TICK)).count()
}

#[test]
fn a_spinner_turns_wherever_it_is_seen_and_only_there() {
    let ui = offscreen_window().unwrap();
    let mut spinning = Vec::new();
    for scene in scenes::all() {
        show_scene(&ui, &scene, 720, 720).unwrap();
        let seen = drawn(&ui);
        assert_eq!(turns(&ui), seen, "{}", scene.name);
        if !seen {
            continue;
        }
        spinning.push(scene.name);
        let side = ui.global::<Theme>().get_spinner();
        let mut partial = render::Partial::new(&ui, 720, 720);
        let area = partial.frame(STEP).expect(scene.name);
        assert!(
            area.width as f32 <= side && area.height as f32 <= side,
            "{}: {} x {} repainted",
            scene.name,
            area.width,
            area.height
        );
    }
    for name in [
        "browse-loading",
        "sheet-waiting",
        "now-loading",
        "name-saving",
    ] {
        assert!(spinning.contains(&name), "{name}: {spinning:?}");
    }
}

#[test]
fn the_picture_changes_at_each_step_and_comes_back_after_a_turn() {
    let ui = offscreen_window().unwrap();
    show(&ui, "browse-loading");
    let first = render_capture(&ui, 720, 720).unwrap().pixels;
    let later = |by| render::render_after(&ui, 720, 720, by).unwrap().pixels;
    assert_ne!(later(STEP), first);
    for _ in 1..ui.global::<Spin>().get_steps() - 1 {
        assert_ne!(later(STEP), first);
    }
    assert_eq!(later(STEP), first);
}

#[test]
fn only_a_step_asks_for_a_frame_and_the_loop_sleeps_in_between() {
    let ui = offscreen_window().unwrap();
    show(&ui, "browse-loading");
    assert_eq!(frames_in_a_second(&ui), 11);
    // An animation would keep the event loop awake at the rate of the screen.
    assert!(!ui.window().has_active_animations());
    let wait = slint::platform::duration_until_next_timer_update().expect("a timer");
    assert!(wait <= STEP, "{wait:?}");
}

#[test]
fn a_spinner_out_of_sight_asks_for_nothing() {
    let ui = offscreen_window().unwrap();
    show(&ui, "browse-loading");
    let still = |why: &str| {
        render_capture(&ui, 720, 720).unwrap();
        let at = step(&ui);
        assert_eq!(frames_in_a_second(&ui), 0, "{why}");
        assert_eq!(step(&ui), at, "{why}");
    };
    ui.set_menu_open(true);
    still("under the menu");
    ui.set_menu_open(false);
    assert!(turns(&ui));
    ui.set_sliding(true);
    still("while the page slides");
    ui.set_sliding(false);
    ui.set_ringing(true);
    still("under the ring screen");
    ui.set_ringing(false);
    ui.set_asleep(true);
    render_capture(&ui, 720, 720).unwrap();
    let at = step(&ui);
    render::advance_clock(STEP);
    assert_eq!(step(&ui), at, "screen asleep");
    ui.set_asleep(false);
    ui.set_page(Page::Clock);
    still("on another page");

    show(&ui, "sheet-waiting");
    assert!(turns(&ui));
    ui.set_sheet_open(false);
    render_capture(&ui, 720, 720).unwrap();
    assert!(!turns(&ui), "sheet closed");
}

#[test]
fn no_slint_file_asks_for_a_transform_the_renderer_ignores() {
    fn check(folder: &Path, read: &mut usize) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                check(&path, read);
            } else if path.extension().is_some_and(|e| e == "slint") {
                *read += 1;
                let text = std::fs::read_to_string(&path).unwrap();
                for word in ["transform-rotation", "transform-scale", "rotation-angle"] {
                    assert!(!text.contains(word), "{}: {word}", path.display());
                }
            }
        }
    }
    let mut read = 0;
    check(&Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"), &mut read);
    assert!(read > 20, "{read} files read");
}
