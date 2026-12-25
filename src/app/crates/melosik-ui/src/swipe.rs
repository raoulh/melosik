//! The swipe that shows the key hidden behind a list row. Pure: distances come in widths of
//! that key, so nothing here knows the screen size.

/// Past this part of the key, the row stays open when the finger lifts.
const OPEN_PAST: f32 = 0.5;

/// A finger drifts by less than this during a tap.
const TAP_DRIFT: f32 = 0.25;

/// The direction a finger took first, kept until it lifts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    /// Along the row. What was shown of the key when the finger came down.
    Row(f32),
    /// The scroll of the list, or a move that is nobody's.
    Other,
}

/// The one row moved aside, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowSwipe {
    row: Option<usize>,
    /// Part of the key in sight, from 0 to 1.
    shown: f32,
    drag: Drag,
}

impl RowSwipe {
    pub fn row(&self) -> Option<usize> {
        self.row
    }

    /// The row moved aside is now at another place in its list.
    pub fn follow(&mut self, row: usize) {
        if self.row.is_some() {
            self.row = Some(row);
        }
    }

    pub fn view(&self) -> crate::RowSwipeData {
        let Some(row) = self.row else {
            return crate::RowSwipeData::default();
        };
        crate::RowSwipeData {
            row: i32::try_from(row).unwrap_or(i32::MAX),
            shown: self.shown,
            open: self.is_open(row),
        }
    }

    pub fn shown(&self) -> f32 {
        self.shown
    }

    /// Whether the key of `row` can be tapped: in full, and no finger is moving the row.
    pub fn is_open(&self, row: usize) -> bool {
        self.row == Some(row) && self.shown == 1.0 && !matches!(self.drag, Drag::Row(_))
    }

    /// The finger that came down on `row` is now at (`dx`, `dy`) from there.
    pub fn moved(&mut self, row: usize, dx: f32, dy: f32) {
        if self.drag == Drag::None {
            let along = dx.abs() > dy.abs();
            self.drag = if along && self.row == Some(row) {
                Drag::Row(self.shown)
            } else {
                self.close();
                if along && dx < 0.0 {
                    self.row = Some(row);
                    Drag::Row(0.0)
                } else {
                    Drag::Other
                }
            };
        }
        if let Drag::Row(from) = self.drag {
            self.shown = (from - dx).clamp(0.0, 1.0);
        }
    }

    pub fn released(&mut self) {
        if matches!(self.drag, Drag::Row(_)) {
            if self.shown > OPEN_PAST {
                self.shown = 1.0;
            } else {
                self.close();
            }
        }
        self.drag = Drag::None;
    }

    /// The rows are built again under the finger, which would go on with another one: the row
    /// is left as at a release, and that finger has no effect until it lifts.
    pub fn rebuilt(&mut self) {
        if matches!(self.drag, Drag::Row(_)) {
            self.released();
            self.drag = Drag::Other;
        }
    }

    /// A press and its release on `row`, (`dx`, `dy`) apart: whether the row takes it as a
    /// tap. Inside a list that scrolls, a swipe quicker than the delay before a press reaches
    /// the row arrives this way.
    pub fn tapped(&mut self, row: usize, dx: f32, dy: f32) -> bool {
        if dx.abs().max(dy.abs()) > TAP_DRIFT {
            self.moved(row, dx, dy);
            self.released();
            return false;
        }
        if self.row == Some(row) {
            return false;
        }
        self.row.is_none() || {
            self.close();
            false
        }
    }

    /// The row goes back in place. A finger still moving it has no effect until it lifts.
    pub fn close(&mut self) {
        self.row = None;
        self.shown = 0.0;
        if matches!(self.drag, Drag::Row(_)) {
            self.drag = Drag::Other;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dragged(swipe: &mut RowSwipe, row: usize, path: &[(f32, f32)]) {
        for &(dx, dy) in path {
            swipe.moved(row, dx, dy);
        }
        swipe.released();
    }

    fn open(row: usize) -> RowSwipe {
        let mut swipe = RowSwipe::default();
        dragged(&mut swipe, row, &[(-1.0, 0.0)]);
        assert!(swipe.is_open(row));
        swipe
    }

    #[test]
    fn the_key_follows_the_finger_within_its_width() {
        let mut swipe = RowSwipe::default();
        for (dx, shown) in [(-0.1, 0.1), (-0.75, 0.75), (-3.0, 1.0), (0.5, 0.0)] {
            swipe.moved(2, dx, 0.0);
            assert_eq!((swipe.row(), swipe.shown()), (Some(2), shown));
            assert!(!swipe.is_open(2), "not while the finger holds it");
        }
    }

    #[test]
    fn the_row_stays_open_only_past_half_of_the_key() {
        for (dx, stays) in [(-0.1, false), (-0.5, false), (-0.51, true), (-2.0, true)] {
            let mut swipe = RowSwipe::default();
            dragged(&mut swipe, 0, &[(dx, 0.0)]);
            assert_eq!(swipe.is_open(0), stays, "{dx}");
            assert_eq!(swipe.shown(), if stays { 1.0 } else { 0.0 });
            assert_eq!(swipe.row().is_some(), stays);
        }
    }

    #[test]
    fn an_open_row_is_pushed_back_past_half() {
        for (dx, stays) in [(0.49, true), (0.5, false), (2.0, false), (-1.0, true)] {
            let mut swipe = open(1);
            dragged(&mut swipe, 1, &[(dx, 0.0)]);
            assert_eq!(swipe.is_open(1), stays, "{dx}");
        }
    }

    #[test]
    fn one_row_is_open_at_a_time() {
        let mut swipe = open(1);
        dragged(&mut swipe, 0, &[(-0.9, 0.0)]);
        assert!(swipe.is_open(0) && !swipe.is_open(1));
        // Even a swipe too short to open the other one closes the first.
        dragged(&mut swipe, 2, &[(-0.2, 0.0)]);
        assert_eq!(swipe, RowSwipe::default());
    }

    #[test]
    fn the_first_direction_is_kept_until_release() {
        let mut swipe = RowSwipe::default();
        dragged(&mut swipe, 0, &[(-0.1, 0.2), (-2.0, 0.2)]);
        assert_eq!(swipe, RowSwipe::default(), "a scroll never opens a row");
        dragged(&mut swipe, 0, &[(-0.2, 0.1), (-0.8, 3.0)]);
        assert!(swipe.is_open(0), "nor does a swipe turn into a scroll");
    }

    #[test]
    fn a_closed_row_leaves_a_swipe_right_alone() {
        let mut swipe = RowSwipe::default();
        dragged(&mut swipe, 0, &[(0.2, 0.0), (-1.0, 0.0)]);
        assert_eq!(swipe, RowSwipe::default());
        let mut swipe = open(1);
        dragged(&mut swipe, 0, &[(0.2, 0.0)]);
        assert_eq!(swipe, RowSwipe::default(), "it closes the open one");
    }

    #[test]
    fn a_scroll_closes_the_open_row() {
        let mut swipe = open(1);
        dragged(&mut swipe, 1, &[(0.0, 0.1)]);
        assert_eq!(swipe, RowSwipe::default());
    }

    #[test]
    fn a_row_closed_under_the_finger_stays_closed() {
        let mut swipe = RowSwipe::default();
        swipe.moved(0, -0.9, 0.0);
        swipe.close();
        dragged(&mut swipe, 0, &[(-1.0, 0.0)]);
        assert_eq!(swipe, RowSwipe::default());
    }

    #[test]
    fn rows_built_again_leave_the_finger_without_effect() {
        for (shown, open) in [(0.9, Some(1)), (0.3, None)] {
            let mut swipe = RowSwipe::default();
            swipe.moved(1, -shown, 0.0);
            swipe.rebuilt();
            swipe.moved(1, -1.0, 0.0);
            assert_eq!(swipe.row(), open, "{shown}");
            swipe.released();
            assert_eq!(swipe.row(), open, "{shown}");
            swipe.moved(2, -1.0, 0.0);
            assert_eq!(swipe.row(), Some(2), "the next finger is heard");
        }
        let mut still = open(1);
        still.rebuilt();
        still.moved(1, 0.9, 0.0);
        assert_eq!(still.shown(), 1.0 - 0.9, "no finger was on the row");
    }

    #[test]
    fn a_tap_acts_only_when_no_row_is_open() {
        let mut swipe = RowSwipe::default();
        assert!(swipe.tapped(0, 0.1, -0.2));
        let mut swipe = open(1);
        assert!(!swipe.tapped(1, 0.0, 0.0), "the open row is inert");
        assert!(swipe.is_open(1));
        assert!(!swipe.tapped(0, 0.0, 0.0));
        assert_eq!(swipe, RowSwipe::default(), "a tap elsewhere closes it");
        assert!(swipe.tapped(0, 0.0, 0.0));
    }

    #[test]
    fn a_quick_swipe_reported_as_a_tap_is_a_swipe() {
        let mut swipe = RowSwipe::default();
        assert!(!swipe.tapped(0, -0.6, 0.1));
        assert!(swipe.is_open(0));
        assert!(!swipe.tapped(0, 0.6, 0.1));
        assert_eq!(swipe, RowSwipe::default());
        for (dx, dy) in [(0.6, 0.0), (-0.3, 0.0), (0.0, 0.6)] {
            assert!(!swipe.tapped(0, dx, dy));
            assert_eq!(swipe, RowSwipe::default());
        }
    }
}
