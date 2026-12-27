//! The slide from one page to the next: both exist until it ends, then the one left is dropped.

use std::cell::Cell;

use crate::nav::Navigator;
use crate::{AppWindow, Page, VolumeData, keyboard_screen};

/// What the window shows of the `Navigator`, read before the window is changed: setting a
/// property may run a callback that borrows the `Navigator` again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    page: Page,
    menu_open: bool,
    over: bool,
}

impl Shown {
    pub fn of(nav: &Navigator) -> Self {
        Self {
            page: nav.page(),
            menu_open: nav.menu_open(),
            over: nav.linked(),
        }
    }

    fn set(self, ui: &AppWindow) {
        ui.set_page(self.page);
        ui.set_menu_open(self.menu_open);
        ui.set_page_over(self.over);
    }
}

/// `Page-shown` is told when a slide ends, never on its frames: that is where screens ask,
/// build and drop.
pub(crate) struct Slides {
    shown: Cell<Shown>,
    /// While a slide runs: what it leaves, and whether the page entered is the one in front.
    from: Cell<Option<(Shown, bool)>>,
}

impl Slides {
    pub fn new(ui: &AppWindow, shown: Shown) -> Self {
        ui.set_sliding(false);
        ui.set_menu_left(false);
        shown.set(ui);
        ui.invoke_page_shown(shown.page);
        Self {
            shown: Cell::new(shown),
            from: Cell::new(None),
        }
    }

    pub fn go(&self, ui: &AppWindow, to: Shown, forward: bool) {
        let at = self.shown.get();
        if let Some((from, was_forward)) = self.from.get() {
            if to == at && !still(ui) {
                return;
            }
            if to == from && !still(ui) {
                self.start(ui, at, to, !was_forward);
                return;
            }
            self.end(ui);
        }
        if to.page == at.page || still(ui) {
            self.shown.set(to);
            to.set(ui);
            // The menu over a page that stays is no visit: a read that failed there would be
            // asked again.
            if to.page != at.page {
                ui.invoke_page_shown(to.page);
            }
            return;
        }
        ui.invoke_put_front(if forward { 0.0 } else { 1.0 });
        // Evaluated here: the animation starts from the last value read.
        ui.get_front();
        self.start(ui, at, to, forward);
    }

    fn start(&self, ui: &AppWindow, from: Shown, to: Shown, forward: bool) {
        self.shown.set(to);
        self.from.set(Some((from, forward)));
        ui.set_page_left(from.page);
        ui.set_page_left_over(from.over);
        ui.set_menu_left(from.menu_open);
        ui.set_forward(forward);
        ui.set_sliding(true);
        to.set(ui);
        ui.invoke_slide_front(if forward { 1.0 } else { 0.0 });
    }

    /// Drops the page left and tells the page shown; nothing when no slide runs.
    pub fn end(&self, ui: &AppWindow) {
        if self.from.take().is_none() {
            return;
        }
        ui.set_sliding(false);
        ui.set_menu_left(false);
        // Kept on the frames of the slide only.
        match ui.get_page_left() {
            Page::AlarmVolume => ui.set_alarm_volume(VolumeData::default()),
            page if keyboard_screen::dropped(page) => keyboard_screen::clear(ui),
            _ => {}
        }
        ui.invoke_page_shown(self.shown.get().page);
    }
}

/// Nothing slides under the Clock of the night or of the player turned off, nor under a ringing
/// alarm.
fn still(ui: &AppWindow) -> bool {
    ui.get_covered() || ui.get_ringing()
}
