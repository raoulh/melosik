//! The Queue page of a strip and the queue beside its track: one queue, seen twice.

use std::time::Duration;

use melosik_core::QueuePage;

use super::*;
use crate::ScreenInfo;
use crate::queue::tests::listed;
use crate::render::advance_clock;
use crate::scenes::strip::STRIP_SIZES;

/// The rows that fit whole beside the track.
const IN_VIEW: u32 = 5;
const TOTAL: u32 = 80;

/// LMS and its queue: what a request reads is what the last change left.
struct Strip {
    rig: Rig,
    size: (u32, u32),
    ids: RefCell<Vec<u32>>,
    current: Cell<u32>,
    stamp: Cell<f64>,
}

impl Strip {
    fn new(size: (u32, u32), ids: Vec<u32>, current: u32, page: Page) -> Self {
        let rig = Rig::new();
        let info = ScreenInfo {
            width_px: size.0,
            height_px: size.1,
            diagonal_mm: None,
        };
        assert!(crate::set_strip(&rig.ui, info));
        let strip = Self {
            rig,
            size,
            ids: RefCell::new(ids),
            current: Cell::new(current),
            stamp: Cell::new(0.0),
        };
        strip.told();
        strip.rig.ui.invoke_choose(page);
        strip.arrived();
        strip
    }

    /// LMS says what plays, in a queue that just changed.
    fn told(&self) {
        self.stamp.set(self.stamp.get() + 1.0);
        self.says();
    }

    fn says(&self) {
        let total = u32::try_from(self.ids.borrow().len()).unwrap();
        let playing = playing(self.current.get(), total, self.stamp.get());
        self.rig.player(playing);
        self.turns();
    }

    fn arrived(&self) {
        self.rig.ui.invoke_end_slide();
        self.turns();
    }

    fn go(&self, page: Page) {
        if page == Page::Queue {
            self.rig.ui.invoke_open(page);
        } else {
            self.rig.ui.invoke_back();
        }
        self.arrived();
        assert_eq!(self.rig.ui.get_page(), page);
    }

    fn turns(&self) {
        for _ in 0..3 {
            self.settle();
            self.picture();
            advance_clock(Duration::ZERO);
        }
        self.settle();
    }

    fn settle(&self) {
        loop {
            let fresh = self.rig.fresh();
            if fresh.is_empty() {
                return;
            }
            for (ticket, action) in fresh {
                let LmsAction::QueuePage { start, count } = action else {
                    panic!("not a reading: {action:?}");
                };
                let ids = self.ids.borrow();
                let end = ids.len().min((start + count) as usize);
                let page = QueuePage {
                    offset: start,
                    total: u32::try_from(ids.len()).unwrap(),
                    ..listed(&ids[start as usize..end], self.current.get())
                };
                self.rig.reply(ticket, Ok(LmsReply::Queue(page)));
            }
        }
    }

    fn picture(&self) -> Vec<slint::Rgb8Pixel> {
        render_capture(&self.rig.ui, self.size.0, self.size.1)
            .unwrap()
            .pixels
    }

    /// The only request sent since the last reading, granted.
    fn granted(&self, expected: LmsAction) {
        let fresh = self.rig.fresh();
        let [(ticket, action)] = &fresh[..] else {
            panic!("one request, not {fresh:?}");
        };
        assert_eq!(*action, expected);
        self.rig.reply(*ticket, Ok(LmsReply::Done));
    }

    fn plays(&self, current: u32) {
        self.current.set(current);
        self.says();
    }

    /// A row taken out of the queue, by this device or another.
    fn drops(&self, row: u32) {
        self.ids.borrow_mut().remove(row as usize);
        let current = self.current.get();
        self.current.set(current - u32::from(row < current));
        self.told();
    }

    fn moves(&self, from: u32, to: u32) {
        let mut ids = self.ids.borrow_mut();
        let playing = ids[self.current.get() as usize];
        let id = ids.remove(from as usize);
        ids.insert(to as usize, id);
        let current = ids.iter().position(|id| *id == playing).unwrap();
        drop(ids);
        self.current.set(u32::try_from(current).unwrap());
        self.told();
    }

    /// The key behind a row, on the Queue page.
    fn removes(&self, row: u32) {
        let index = i32::try_from(row).unwrap();
        let ui = &self.rig.ui;
        ui.invoke_queue_swiped(index, -0.5, 0.0);
        ui.invoke_queue_swiped(index, -1.0, 0.0);
        ui.invoke_queue_swipe_released();
        ui.invoke_queue_remove(index);
        self.granted(LmsAction::QueueRemove(row));
        self.drops(row);
    }

    /// "Move" in the menu of a row, then a tap on its new place.
    fn puts(&self, from: u32, to: u32) {
        let [row, place] = [from, to].map(|row| i32::try_from(row).unwrap());
        let ui = &self.rig.ui;
        let mut screen = self.rig.screen.borrow_mut();
        assert!(screen.menu_of(ui, row).is_some());
        screen.act(ui, QueueAct::Move);
        drop(screen);
        if ui.invoke_queue_tapped(place, 0.0, 0.0) {
            ui.invoke_queue_play(place);
        }
        self.granted(LmsAction::QueueMove { from, to });
        self.moves(from, to);
    }

    fn first_seen(&self) -> u32 {
        self.rig.screen.borrow().visible.0
    }

    /// The row LMS plays is marked, alone, and whole beside the track.
    fn follows(&self, what: &str) {
        let (current, first) = (self.current.get(), self.first_seen());
        let marked = [i32::try_from(current).unwrap()];
        assert_eq!(self.rig.marked(), marked, "{what} {:?}", self.size);
        assert!(
            (first..first + IN_VIEW).contains(&current),
            "{what} {:?}: {current} from {first}",
            self.size
        );
    }

    /// Each next title stays in view, and moves the list only when it was out of it.
    fn follows_the_next_titles(&self, what: &str) {
        for _ in 0..2 * IN_VIEW {
            let (first, next) = (self.first_seen(), self.current.get() + 1);
            self.plays(next);
            self.follows(what);
            if (first..first + IN_VIEW).contains(&next) {
                assert_eq!(self.first_seen(), first, "{what} {:?}: {next}", self.size);
            }
        }
    }
}

fn tracks() -> Vec<u32> {
    (0..TOTAL).collect()
}

#[test]
fn the_list_beside_the_track_follows_a_queue_changed_from_its_page() {
    type Change = fn(&Strip);
    let changes: [(&str, u32, Change); 4] = [
        ("a row before is removed", 9, |strip| strip.removes(3)),
        ("a row before goes after", 9, |strip| strip.puts(3, 20)),
        ("a row after comes before", 11, |strip| strip.puts(20, 3)),
        ("the row just before goes", 9, |strip| strip.removes(9)),
    ];
    for size in STRIP_SIZES {
        for (what, current, change) in changes {
            let strip = Strip::new(size, tracks(), 10, Page::NowPlaying);
            strip.follows(what);
            strip.go(Page::Queue);
            change(&strip);
            assert_eq!(strip.current.get(), current, "{what}");
            strip.go(Page::NowPlaying);
            strip.follows(what);
            strip.follows_the_next_titles(what);
        }
    }
}

#[test]
fn the_list_beside_the_track_follows_a_queue_changed_from_elsewhere() {
    for size in STRIP_SIZES {
        // The current row is the first in view, then the third.
        for ahead in [0, 2] {
            let strip = Strip::new(size, tracks(), 10, Page::NowPlaying);
            strip.plays(10 + ahead);
            let first = strip.first_seen();
            strip.drops(3);
            strip.follows("removed");
            if ahead > 0 {
                assert_eq!(strip.first_seen(), first, "{size:?}");
            }
            strip.moves(4, 30);
            strip.follows("moved away");
            strip.moves(40, 2);
            strip.follows("moved before");
            strip.follows_the_next_titles("changed from elsewhere");
        }
    }
}

#[test]
fn the_list_beside_the_track_follows_a_queue_shuffled_from_elsewhere() {
    for size in STRIP_SIZES {
        let strip = Strip::new(size, tracks(), 40, Page::NowPlaying);
        let mut ids: Vec<u32> = tracks().into_iter().rev().filter(|id| *id != 40).collect();
        ids.insert(0, 40);
        strip.ids.replace(ids);
        strip.current.set(0);
        strip.told();
        strip.follows("shuffled");
        strip.follows_the_next_titles("shuffled");
    }
}

#[test]
fn the_page_and_the_list_beside_the_track_show_one_queue() {
    for size in STRIP_SIZES {
        let strip = Strip::new(size, tracks(), 10, Page::NowPlaying);
        let beside = strip.rig.marked();
        assert_eq!(beside, [10], "{size:?}");
        strip.go(Page::Queue);
        assert_eq!(strip.rig.marked(), beside, "{size:?}");

        strip.removes(12);
        strip.go(Page::NowPlaying);
        assert_eq!(strip.rig.row(12).title, "Track 13", "{size:?}");
        let ids = strip.ids.borrow().clone();
        let fresh = Strip::new(size, ids, 10, Page::NowPlaying);
        assert!(strip.picture() == fresh.picture(), "{size:?}: beside");

        strip.drops(11);
        strip.plays(11);
        strip.go(Page::Queue);
        assert_eq!(strip.rig.marked(), [11], "{size:?}");
        assert_eq!(strip.rig.row(11).title, "Track 13", "{size:?}");
        let ids = strip.ids.borrow().clone();
        let fresh = Strip::new(size, ids, 11, Page::NowPlaying);
        fresh.go(Page::Queue);
        assert!(strip.picture() == fresh.picture(), "{size:?}: the page");
    }
}
