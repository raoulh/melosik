//! The playback modes on the window: the pill of Now Playing, its sheet and the two keys of
//! the queue, all fed by [`Modes`].

use std::cell::RefCell;
use std::rc::Rc;

use melosik_core::{
    CommandSink, Lane, LmsAnswer, LmsRequest, Repeat, Shuffle, UiCommand, UiUpdate,
};
use slint::ComponentHandle;

use crate::modes::Modes;
use crate::queue::Wait;
use crate::queue_screen::{ANSWER_LOST, EDIT_SETTLES, QueueScreen};
use crate::sheet_screen::{SheetScreen, may_open};
use crate::text::{Label, Lang};
use crate::{AppWindow, ModeData, ModesLabels, Page, PillData};

/// No value of a mode: none of its choices is lit.
const UNKNOWN: i32 = -1;

const REPEATS: [Repeat; 3] = [Repeat::Off, Repeat::One, Repeat::All];
const SHUFFLES: [Shuffle; 3] = [Shuffle::Off, Shuffle::Tracks, Shuffle::Albums];

pub struct ModesScreen {
    modes: Modes,
    lang: Lang,
    sink: Rc<dyn CommandSink>,
    late: slint::Timer,
    /// The wait `late` bounds.
    watched: Option<(Wait, u64)>,
    /// The track playing, by its index, and how many the queue has.
    place: Option<(u32, u32)>,
}

impl ModesScreen {
    pub fn new(lang: Lang, sink: Rc<dyn CommandSink>) -> Self {
        Self {
            modes: Modes::default(),
            lang,
            sink,
            late: slint::Timer::default(),
            watched: None,
            place: None,
        }
    }

    pub(crate) fn apply(&mut self, ui: &AppWindow, update: &UiUpdate) {
        match update {
            UiUpdate::NowPlaying(np) => self.place = np.index.map(|index| (index, np.tracks)),
            UiUpdate::Settings(settings) => self.lang = Lang::from(settings.language),
            _ => {}
        }
        self.modes.apply(update);
        self.show(ui);
    }

    pub(crate) fn answer(&mut self, answer: &LmsAnswer) {
        self.modes.answer(answer);
    }

    fn show(&mut self, ui: &AppWindow) {
        self.watch(ui);
        let (modes, lang) = (&self.modes, self.lang);
        let known = modes.repeat().is_some() && modes.shuffle().is_some();
        ui.set_pill(PillData {
            shown: known || modes.live(),
            live: modes.live(),
            text: match self.place {
                _ if modes.live() => lang.label(Label::LiveRadio).into(),
                Some((index, tracks)) => {
                    lang.place_in_queue(index.saturating_add(1), tracks).into()
                }
                None => Default::default(),
            },
        });
        let mode = |at: Option<usize>, waits: bool, text: Option<&str>| ModeData {
            shown: at.is_some(),
            value: at.map_or(UNKNOWN, |at| at as i32),
            dim: at.is_none() || waits || modes.offline(),
            text: text.unwrap_or_default().into(),
        };
        ui.set_repeat_mode(mode(
            modes
                .repeat()
                .and_then(|v| REPEATS.iter().position(|r| *r == v)),
            modes.repeat_waits(),
            modes.repeat().map(|v| lang.repeat_is(v)),
        ));
        ui.set_shuffle_mode(mode(
            modes
                .shuffle()
                .and_then(|v| SHUFFLES.iter().position(|s| *s == v)),
            modes.shuffle_waits(),
            modes.shuffle().map(|v| lang.shuffle_is(v)),
        ));
        ui.set_modes_labels(ModesLabels {
            repeat: lang.label(Label::Repeat).into(),
            shuffle: lang.label(Label::Shuffle).into(),
            off: lang.label(Label::Off).into(),
            one_track: lang.label(Label::OneTrack).into(),
            all: lang.label(Label::All).into(),
            tracks: lang.label(Label::Tracks).into(),
            albums: lang.label(Label::Albums).into(),
        });
    }

    /// The queue bounds the wait for a new order, this one the wait for the repeat mode.
    fn watch(&mut self, ui: &AppWindow) {
        let wait = self.modes.wait();
        if wait == self.watched {
            return;
        }
        self.watched = wait;
        let bound = match wait {
            None => {
                self.late.stop();
                return;
            }
            Some((Wait::Playlist, _)) => EDIT_SETTLES,
            Some((Wait::Answer, _)) => ANSWER_LOST,
        };
        let weak = ui.as_weak();
        self.late
            .start(slint::TimerMode::SingleShot, bound, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_modes_overdue();
                }
            });
    }

    /// Whether `request` left: one that does not gets no answer.
    fn send(&mut self, request: LmsRequest) -> bool {
        let lane: Lane = request.ticket.lane;
        let left = self.sink.send(UiCommand::Lms(request)).is_ok();
        if !left {
            self.modes.refused(lane);
        }
        left
    }

    fn set_repeat(&mut self, value: Repeat) {
        if let Some(request) = self.modes.ask_repeat(value) {
            self.send(request);
        }
    }

    /// Gives every track another index: the queue agrees first, then takes no command that
    /// names one until it knows the new order.
    fn set_shuffle(&mut self, ui: &AppWindow, queue: &RefCell<QueueScreen>, value: Shuffle) {
        if !queue.borrow().can_shuffle() {
            return;
        }
        let Some(request) = self.modes.ask_shuffle(value) else {
            return;
        };
        let ticket = request.ticket;
        if self.send(request) {
            queue.borrow_mut().shuffled(ui, ticket, value);
        }
    }
}

/// Shows the modes after `queue` or LMS taught something, and says why a change was not made:
/// on the queue under its own banner, elsewhere under the one of the sheets.
pub(crate) fn tell(
    ui: &AppWindow,
    modes: &RefCell<ModesScreen>,
    queue: &RefCell<QueueScreen>,
    sheet: &RefCell<SheetScreen>,
) {
    let mut screen = modes.borrow_mut();
    screen.modes.queue_waits(queue.borrow().shuffling());
    screen.show(ui);
    let Some(why) = screen.modes.take_failure() else {
        return;
    };
    if ui.get_page() == Page::Queue && !ui.get_sheet_open() {
        queue.borrow_mut().cannot(ui, why);
    } else {
        sheet.borrow_mut().cannot(ui, &why);
    }
}

fn nth<T: Copy>(values: &[T], at: i32) -> Option<T> {
    values.get(usize::try_from(at).ok()?).copied()
}

/// Hands the callbacks of the modes to `screen`. The caller keeps the handle to feed it the
/// player state and its answers.
pub fn wire_modes(
    ui: &AppWindow,
    screen: ModesScreen,
    queue: Rc<RefCell<QueueScreen>>,
    sheet: Rc<RefCell<SheetScreen>>,
) -> Rc<RefCell<ModesScreen>> {
    let screen = Rc::new(RefCell::new(screen));
    screen.borrow_mut().show(ui);
    let (weak, opened) = (ui.as_weak(), sheet.clone());
    ui.on_now_modes(move || {
        let free = |ui: &AppWindow| may_open(ui) && !ui.get_sheet_open();
        if let Some(ui) = weak.upgrade().filter(free) {
            opened.borrow_mut().open_modes(&ui);
        }
    });
    let (weak, handle) = (ui.as_weak(), screen.clone());
    let with = move |act: &dyn Fn(&mut ModesScreen, &AppWindow, &RefCell<QueueScreen>)| {
        if let Some(ui) = weak.upgrade() {
            act(&mut screen.borrow_mut(), &ui, &queue);
            tell(&ui, &screen, &queue, &sheet);
        }
    };
    let w = with.clone();
    ui.on_set_repeat(move |at| {
        w(&|s, _, _| {
            if let Some(value) = nth(&REPEATS, at) {
                s.set_repeat(value);
            }
        });
    });
    let w = with.clone();
    ui.on_set_shuffle(move |at| {
        w(&|s, ui, queue| {
            if let Some(value) = nth(&SHUFFLES, at) {
                s.set_shuffle(ui, queue, value);
            }
        });
    });
    let w = with.clone();
    ui.on_next_repeat(move || {
        w(&|s, _, _| {
            if let Some(value) = s.modes.repeat() {
                s.set_repeat(value.next());
            }
        });
    });
    let w = with.clone();
    ui.on_next_shuffle(move || {
        w(&|s, ui, queue| {
            if let Some(value) = s.modes.shuffle() {
                s.set_shuffle(ui, queue, value.next());
            }
        });
    });
    let w = with.clone();
    ui.on_modes_overdue(move || w(&|s, _, _| s.modes.overdue()));
    ui.on_queue_gave_up(move || with(&|_, _, _| {}));
    handle
}
