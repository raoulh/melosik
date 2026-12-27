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
        "browse-slow",
        "opened-slow",
        "queue-slow",
        "pick-slow",
        "sheet-waiting",
        "album-menu-more-waiting",
        "now-loading",
        "name-saving",
        "server-searching",
        "network-searching",
        "pick-loading",
    ] {
        assert!(spinning.contains(&name), "{name}: {spinning:?}");
    }
}

#[test]
fn the_picture_changes_at_each_step_and_comes_back_after_a_turn() {
    let ui = offscreen_window().unwrap();
    show(&ui, "browse-loading");
    let first = render_capture(&ui, 720, 720).unwrap().pixels;
    let mut before = first.clone();
    for _ in 1..ui.global::<Spin>().get_steps() {
        let next = render::render_after(&ui, 720, 720, STEP).unwrap().pixels;
        assert_ne!(next, before);
        assert_ne!(next, first);
        before = next;
    }
    let last = render::render_after(&ui, 720, 720, STEP).unwrap().pixels;
    assert_eq!(last, first);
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
    // A spinner out of sight draws nothing whether or not its timer runs, and a whole second
    // of steps can bring the arc back where it started: one step alone tells.
    let still = |why: &str| {
        assert!(!turns(&ui), "{why}");
        assert_eq!(frames_in_a_second(&ui), 0, "{why}");
    };
    ui.set_menu_open(true);
    still("under the menu");
    ui.set_menu_open(false);
    assert!(turns(&ui));
    ui.set_sliding(true);
    still("while the page slides");
    ui.set_sliding(false);
    assert!(turns(&ui));
    ui.set_ringing(true);
    still("under the ring screen");
    // Ringing runs change handlers: the spinner must not have stopped for want of its page.
    assert_eq!(ui.get_page(), Page::Browse);
    assert!(ui.get_browse_data().state == BrowseState::Loading);
    ui.set_ringing(false);
    assert!(turns(&ui));
    let sheet = ui.get_sheet();
    let mut modes = sheet.clone();
    modes.modes = true;
    ui.set_sheet(modes);
    ui.set_sheet_open(true);
    still("under a sheet with no spinner");
    ui.set_sheet_open(false);
    ui.set_sheet(sheet);
    assert!(turns(&ui));
    let listing = ui.get_browse_data();
    ui.set_asleep(true);
    ui.set_at_rest(true);
    // Falling asleep asks for the clock and drops the listing: both are put back, or the
    // timer would stop for want of a spinner. The handler may only run on the second pass of
    // the loop.
    render_capture(&ui, 720, 720).unwrap();
    render_capture(&ui, 720, 720).unwrap();
    assert_eq!(ui.get_page(), Page::Clock);
    ui.set_page(Page::Browse);
    ui.set_browse_data(listing);
    still("screen asleep");
    assert_eq!(ui.get_page(), Page::Browse);
    ui.set_asleep(false);
    ui.set_at_rest(false);
    assert!(turns(&ui));
    let mut editor = ui.get_editor();
    editor.open = true;
    ui.set_editor(editor.clone());
    still("under the alarm editor");
    editor.open = false;
    ui.set_editor(editor);
    assert!(turns(&ui));
    let mut confirm = ui.get_queue_confirm();
    confirm.open = true;
    ui.set_queue_confirm(confirm.clone());
    still("under the queue confirmation");
    confirm.open = false;
    ui.set_queue_confirm(confirm);
    assert!(turns(&ui));
    let mut confirm = ui.get_playlist_confirm();
    confirm.open = true;
    ui.set_playlist_confirm(confirm.clone());
    still("under the playlist confirmation");
    confirm.open = false;
    ui.set_playlist_confirm(confirm);
    assert!(turns(&ui));
    let mut keyboard = ui.get_keyboard();
    keyboard.open = true;
    ui.set_keyboard(keyboard.clone());
    ui.set_keyboard_page(Page::Browse);
    still("under the keyboard");
    ui.set_keyboard_page(Page::PlayerName);
    assert!(turns(&ui), "keyboard of another page");
    ui.set_keyboard_page(Page::Browse);
    keyboard.open = false;
    ui.set_keyboard(keyboard);
    assert!(turns(&ui));
    ui.set_page(Page::Clock);
    still("on another page");

    for scene in ["sheet-waiting", "album-menu-more-waiting"] {
        show(&ui, scene);
        assert!(turns(&ui), "{scene}");
        ui.set_sheet_open(false);
        render_capture(&ui, 720, 720).unwrap();
        assert!(!turns(&ui), "{scene} closed");
    }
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
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    check(&manifest.join("ui"), &mut read);
    assert!(read > 20, "{read} files read");
    let app = read;
    check(&manifest.join("../../tools/bench/ui"), &mut read);
    assert!(read > app, "no file of the bench read");
}
