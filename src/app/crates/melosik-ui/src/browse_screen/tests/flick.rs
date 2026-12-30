//! A list flicked by a finger, then left while it still glides.

use super::*;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(20);
/// Longer than any glide of these tests.
const GLIDE: Duration = Duration::from_secs(4);

impl Sized {
    fn flick(&self) {
        flick(&self.rig.ui, self.size);
    }

    fn after(&self, by: Duration) -> Vec<slint::Rgb8Pixel> {
        let (width, height) = self.size;
        let cap = crate::render::render_after(&self.rig.ui, width, height, by);
        self.rows_of(&cap.unwrap())
    }

    fn glides(&self) -> bool {
        self.after(FRAME) != self.after(FRAME)
    }

    /// The arrow of the header, at the left of the window in the wide form, of the square in a
    /// strip. No time passes.
    fn tap_back(&self) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let side = if self.rig.ui.get_wide() {
            margin(self.size)
        } else {
            0.0
        };
        let position = self.at(44.0 - side, 44.0);
        let button = PointerEventButton::Left;
        let window = self.rig.ui.window();
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    fn stays(&self, view: &[slint::Rgb8Pixel]) -> bool {
        let mut time = Duration::ZERO;
        while time < GLIDE {
            if self.after(FRAME * 5) != view {
                return false;
            }
            time += FRAME * 5;
        }
        true
    }
}

#[test]
fn a_list_flicked_then_left_does_not_move_the_one_above() {
    for (width, height) in SIZES {
        for grid in [false, true] {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.folders(1000, grid);
            let lines = 900 / screen.per_line(grid).max(3);
            screen.scroll((lines as f32 + 0.3) * screen.pitch(grid));
            screen.serve(1000, 1000);
            let left = screen.above_banner();
            screen.station_at(screen.x_of(0, grid), screen.first_line(grid));
            screen.serve(1000, 1000);
            assert_eq!(screen.depth(), 2, "{at}");

            screen.flick();
            assert!(screen.glides(), "{at}");
            screen.tap_back();
            assert_eq!(screen.depth(), 1, "{at}");
            assert!(screen.after(FRAME) == left, "opens where left, {at}");
            assert!(screen.stays(&left), "keeps the speed of the other, {at}");
        }
    }
}

/// The page of another list arrives while a finger has flicked the first one.
#[test]
fn a_list_changed_while_it_glides_opens_at_its_top() {
    for size in [(720, 720), (1280, 800)] {
        let screen = Sized::new(size.0, size.1);
        screen.folders(1000, false);
        screen.flick();
        assert!(screen.glides(), "{size:?}");
        screen.rig.ui.invoke_browse_open(0);
        screen.serve(1000, 1000);
        assert_eq!(screen.depth(), 2, "{size:?}");
        let top = screen.above_banner();
        assert!(screen.stays(&top), "{size:?}");
        let row = screen.station_at(LEFT, screen.rows_top() + 51.5);
        assert_eq!(row, Some(0), "{size:?}");
    }
}

#[test]
fn a_list_that_glides_when_an_alarm_rings_is_found_where_it_was() {
    for (width, height) in SIZES {
        for grid in [false, true] {
            let at = format!("{width}x{height} grid {grid}");
            let screen = Sized::new(width, height);
            screen.folders(1000, grid);
            screen.flick();
            assert!(screen.glides(), "{at}");
            let left = screen.after(FRAME);
            screen.rig.ui.set_ringing(true);
            screen.after(Duration::ZERO);
            screen.after(GLIDE);
            screen.rig.ui.set_ringing(false);
            assert!(screen.after(FRAME) == left, "found elsewhere, {at}");
            assert!(screen.stays(&left), "goes on, {at}");
        }
    }
}

#[test]
fn a_glide_that_ends_by_itself_keeps_its_length() {
    let screen = Sized::new(720, 720);
    screen.folders(1000, false);
    screen.flick();
    assert!(screen.glides());
    let mut time = Duration::ZERO;
    while time < GLIDE {
        screen.after(FRAME);
        time += FRAME;
    }
    let end = screen.above_banner();
    assert!(screen.stays(&end));
    let row = screen.station_at(LEFT, 151.5);
    assert_eq!(row, Some(45));
}
