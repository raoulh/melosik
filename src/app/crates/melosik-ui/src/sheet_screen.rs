//! The sheet on the window: the menu of a Browse row or of the track playing, its commands and
//! the banner that follows them.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use melosik_core::{
    CommandSink, LmsAnswer, LmsFailure, LmsRequest, MenuCommand, MenuOf, UiCommand, UiUpdate,
};
use slint::{ComponentHandle, Image, ModelRc, SharedPixelBuffer, VecModel};

use crate::art::{self, RgbImage};
use crate::browse_screen::{BrowseScreen, Then};
use crate::queue_screen::QueueScreen;
use crate::sheet::{Answered, Choice, Content, LIBRARY, Offer, Pressed, QUEUED, Sheet};
use crate::text::{Label, Lang};
use crate::{AppWindow, Model, Page, SheetChoice, SheetData, SheetState, Theme, ToastData};

/// What the sheet shows of the item before LMS answers.
#[derive(Clone, Debug, Default)]
pub struct Head {
    pub title: String,
    pub subtitle: String,
    pub cover: Option<Image>,
}

/// A list an entry of the menu opens, in Browse.
struct List {
    title: String,
    command: MenuCommand,
}

pub struct SheetScreen {
    sheet: Sheet,
    lang: Lang,
    sink: Rc<dyn CommandSink>,
    clock: Rc<dyn Fn() -> Duration>,
    keys: Rc<VecModel<SheetChoice>>,
    rows: Rc<VecModel<SheetChoice>>,
    /// Under "Server unreachable": the host and the next attempt.
    server: String,
    /// An answer came while the sheet was sliding in: it shows once the sheet is up.
    held: bool,
    /// The list "Play" was asked in, and whether a list changed: what they lead to builds rows
    /// or changes page, too long for a frame of the slide. Kept until the sheet is gone.
    plays: Option<u64>,
    changed: bool,
    /// Runs while a banner shows, and only then.
    pub(crate) hide: slint::Timer,
    me: Weak<RefCell<Self>>,
}

impl SheetScreen {
    pub fn new(
        lang: Lang,
        sink: Rc<dyn CommandSink>,
        clock: impl Fn() -> Duration + 'static,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|me| {
            RefCell::new(Self {
                sheet: Sheet::new(lang),
                lang,
                sink,
                clock: Rc::new(clock),
                keys: Rc::default(),
                rows: Rc::default(),
                server: String::new(),
                held: false,
                plays: None,
                changed: false,
                hide: slint::Timer::default(),
                me: me.clone(),
            })
        })
    }

    /// Slides the sheet of an item in, and asks its menu.
    pub fn open(&mut self, ui: &AppWindow, head: Head, of: MenuOf, offer: Offer) {
        let side = ui.global::<Theme>().get_sh_cover().round().max(1.0) as u32;
        let cover = head.cover.map(|c| reduced(c, side));
        ui.set_sheet(SheetData {
            title: head.title.into(),
            subtitle: head.subtitle.into(),
            of_item: true,
            has_cover: cover.is_some(),
            cover: cover.unwrap_or_default(),
            ..SheetData::default()
        });
        self.held = false;
        self.plays = None;
        let request = self.sheet.open(of, offer);
        self.send(request);
        self.show(ui);
        self.show_banner(ui);
        ui.set_sheet_open(true);
    }

    /// The one way out: the sheet slides away and the request of its menu is dropped. What it
    /// showed stays for the slide.
    pub fn close(&mut self, ui: &AppWindow) {
        if let Some(ticket) = self.sheet.close()
            && self.sink.send(UiCommand::DropItemMenu(ticket)).is_err()
        {
            tracing::debug!("ui: item menu not dropped");
        }
        self.held = false;
        ui.set_sheet_open(false);
    }

    fn retry(&mut self, ui: &AppWindow) {
        if let Some(request) = self.sheet.retry() {
            self.send(request);
            self.show(ui);
        }
    }

    fn pressed(&mut self, ui: &AppWindow, pressed: Option<Pressed>) -> Option<List> {
        let pressed = pressed?;
        self.close(ui);
        let list = match pressed {
            Pressed::Run(request) => {
                self.send(request);
                None
            }
            Pressed::List { title, command } => Some(List { title, command }),
        };
        self.show_banner(ui);
        list
    }

    fn send(&mut self, request: LmsRequest) {
        if self.sink.send(UiCommand::Lms(request.clone())).is_err() {
            self.sheet.refused(&request, (self.clock)());
        }
    }

    /// Returns where the action it answers leads, if the sheet is gone. `shown` is the list
    /// Browse shows.
    #[must_use]
    pub fn answer(&mut self, ui: &AppWindow, answer: &LmsAnswer, shown: Option<u64>) -> Then {
        match self.sheet.answer(answer, (self.clock)()) {
            Answered::Nothing => {}
            // Laying the menu out costs a long frame, and the sheet would jump.
            Answered::Sheet if ui.get_sheet_rise() < 1.0 => self.held = true,
            Answered::Sheet => self.show(ui),
            Answered::Banner => self.show_banner(ui),
            Answered::Plays { from } => self.plays = from.filter(|_| !self.sheet.is_open()),
            Answered::Changed => {
                self.show_banner(ui);
                self.changed = true;
            }
        }
        self.follow_up(ui, shown)
    }

    /// Where the actions answered lead, once and only when the sheet is gone.
    #[must_use]
    fn follow_up(&mut self, ui: &AppWindow, shown: Option<u64>) -> Then {
        if self.sheet.is_open() || ui.get_sheet_rise() > 0.0 {
            return Then::Stay;
        }
        let from = self.plays.take();
        let changed = std::mem::take(&mut self.changed);
        // Only from the list it was asked in: the user may have gone on meanwhile.
        if from.is_some() && from == shown && ui.get_page() == Page::Browse && !ui.get_menu_open() {
            Then::NowPlaying
        } else if changed {
            Then::Reread
        } else {
            Then::Stay
        }
    }

    /// The sheet is up: what was answered while it slid in shows.
    fn up(&mut self, ui: &AppWindow) {
        if std::mem::take(&mut self.held) {
            self.show(ui);
        }
    }

    pub fn apply(&mut self, ui: &AppWindow, update: &UiUpdate) {
        if let UiUpdate::Settings(settings) = update {
            self.lang = Lang::from(settings.language);
            self.sheet.set_lang(self.lang);
        }
        if *update == UiUpdate::ServerChanged {
            self.close(ui);
            self.sheet.forget_server();
            self.plays = None;
            self.changed = false;
            self.show_banner(ui);
        }
    }

    /// Called each tick: the countdown under "Server unreachable" moves.
    pub fn set_server(&mut self, ui: &AppWindow, detail: String) {
        if detail != self.server {
            self.server = detail;
            if self.sheet.banner((self.clock)()).is_some_and(|b| b.server) {
                self.show_banner(ui);
            }
        }
    }

    fn show(&self, ui: &AppWindow) {
        let mut data = ui.get_sheet();
        let (state, title) = match self.sheet.content() {
            Content::Waiting => (SheetState::Waiting, Some(Label::Loading)),
            Content::Ready { keys, rows } => {
                self.keys.set_vec(choices(keys));
                self.rows.set_vec(choices(rows));
                if keys.is_empty() && rows.is_empty() {
                    (SheetState::Empty, Some(Label::NothingHere))
                } else {
                    (SheetState::Ready, None)
                }
            }
            Content::Failed(why) => (
                SheetState::Error,
                Some(match why {
                    LmsFailure::NotConnected | LmsFailure::Expired => Label::ServerUnreachable,
                    _ => Label::CouldntLoad,
                }),
            ),
        };
        data.state = state;
        data.state_title = title.map(|t| self.lang.label(t)).unwrap_or_default().into();
        data.action = self.lang.label(Label::Retry).into();
        ui.set_sheet(data);
    }

    /// Shows the banner of the last action, and arms the timer that takes it away. Its text
    /// stays while it fades.
    fn show_banner(&self, ui: &AppWindow) {
        let at = (self.clock)();
        let Some(banner) = self.sheet.banner(at) else {
            self.hide.stop();
            let mut toast = ui.get_toast();
            toast.shown = false;
            ui.set_toast(toast);
            return;
        };
        let detail = if banner.server { &*self.server } else { "" };
        ui.set_toast(ToastData {
            shown: true,
            error: banner.error,
            title: self.lang.label(banner.title).into(),
            subtitle: detail.into(),
        });
        // Rounded up: a timer that fires early would find the banner still there.
        let left = self.sheet.banner_left(at).unwrap_or_default();
        let left = left.as_nanos().div_ceil(1_000_000);
        let left = Duration::from_millis(u64::try_from(left).unwrap_or(u64::MAX));
        let (me, weak) = (self.me.clone(), ui.as_weak());
        self.hide
            .start(slint::TimerMode::SingleShot, left, move || {
                if let (Some(me), Some(ui)) = (me.upgrade(), weak.upgrade()) {
                    me.borrow().show_banner(&ui);
                }
            });
    }
}

fn choices(choices: &[Choice]) -> Vec<SheetChoice> {
    let choice = |c: &Choice| SheetChoice {
        text: c.text.as_str().into(),
        icon: c.icon,
        opens: c.opens(),
    };
    choices.iter().map(choice).collect()
}

/// Whether a menu may open. A press begun before the alarm, the night clock or a change of page
/// can still end in one.
fn may_open(ui: &AppWindow) -> bool {
    !ui.get_ringing() && !ui.get_asleep() && !ui.get_sliding()
}

/// Whether the frames are taken by a page or a sheet on its way: the page under it builds, asks
/// and shows nothing then. A sheet asked for whose first frame is still to come counts.
pub(crate) fn moving(ui: &AppWindow) -> bool {
    let rise = ui.get_sheet_rise();
    let sheet = if ui.get_sheet_open() {
        rise < 1.0
    } else {
        rise > 0.0
    };
    sheet || ui.get_sliding()
}

/// `cover` at the size of the header: the renderer has no filter to reduce it, and would do it
/// again on each frame of the slide.
fn reduced(cover: Image, side: u32) -> Image {
    let Some(pixels) = cover.to_rgb8().filter(|p| p.width() > side) else {
        return cover;
    };
    let source = RgbImage {
        width: pixels.width(),
        height: pixels.height(),
        pixels: pixels.as_bytes().to_vec(),
    };
    let small = art::resize(&source, side, side);
    Image::from_rgb8(SharedPixelBuffer::clone_from_slice(
        &small.pixels,
        small.width,
        small.height,
    ))
}

/// Opens the sheet from the rows of `browse` and from what `model` plays, and runs what is
/// chosen there. The caller keeps the handle to feed it answers.
pub fn wire_sheet(
    ui: &AppWindow,
    screen: Rc<RefCell<SheetScreen>>,
    browse: Rc<RefCell<BrowseScreen>>,
    queue: Rc<RefCell<QueueScreen>>,
    model: Rc<RefCell<Model>>,
) -> Rc<RefCell<SheetScreen>> {
    {
        let screen = screen.borrow();
        ui.set_sheet_keys(ModelRc::from(screen.keys.clone()));
        ui.set_sheet_rows(ModelRc::from(screen.rows.clone()));
    }
    let (weak, handle) = (ui.as_weak(), screen.clone());
    let with = move |act: &dyn Fn(&mut SheetScreen, &AppWindow) -> Option<List>| {
        let ui = weak.upgrade()?;
        let list = act(&mut screen.borrow_mut(), &ui)?;
        Some((ui, list))
    };
    let (w, rows) = (with.clone(), browse.clone());
    ui.on_browse_item_menu(move |index| {
        w(&|s, ui| {
            if !may_open(ui) {
                return None;
            }
            let rows = rows.borrow();
            let (head, of) = rows.menu_of(index)?;
            s.sheet.set_from(rows.browse().shown_level());
            s.open(ui, head, of, LIBRARY);
            None
        });
    });
    let w = with.clone();
    ui.on_now_menu(move || {
        w(&|s, ui| {
            if !may_open(ui) {
                return None;
            }
            let model = model.borrow();
            let (track, of) = model.now_item()?;
            let head = Head {
                title: track.title.clone(),
                subtitle: track.artist.clone(),
                cover: ui.get_now().has_cover.then(|| ui.get_clock_cover()),
            };
            s.sheet.set_from(None);
            s.open(ui, head, of, QUEUED);
            None
        });
    });
    let (weak, down, list) = (ui.as_weak(), handle.clone(), browse.clone());
    let lists = (browse.clone(), queue);
    let settle = move |ui: &AppWindow| {
        lists.0.borrow_mut().settle(ui);
        lists.1.borrow_mut().settle(ui);
    };
    let at_rest = settle.clone();
    let gone = move || {
        if let Some(ui) = weak.upgrade() {
            let shown = list.borrow().browse().shown_level();
            let then = down.borrow_mut().follow_up(&ui, shown);
            crate::follow(&ui, then, &list);
            at_rest(&ui);
        }
    };
    let (w, g) = (with.clone(), gone.clone());
    ui.on_sheet_close(move || {
        w(&|s, ui| {
            s.close(ui);
            None
        });
        // A sheet that closes before its first frame never went up: no slide ends.
        g();
    });
    ui.on_sheet_down(gone);
    let w = with.clone();
    ui.on_sheet_up(move || {
        w(&|s, ui| {
            s.up(ui);
            settle(ui);
            None
        });
    });
    let w = with.clone();
    ui.on_sheet_retry(move || {
        w(&|s, ui| {
            s.retry(ui);
            None
        });
    });
    // Browse opens the list once the sheet is free: the page that changes closes the sheet.
    let open = move |chosen: Option<(AppWindow, List)>| {
        if let Some((ui, list)) = chosen {
            browse
                .borrow_mut()
                .open_list(&ui, list.title, &list.command);
            if ui.get_page() != Page::Browse {
                ui.invoke_browse();
            }
        }
    };
    let (w, o) = (with.clone(), open.clone());
    ui.on_sheet_key(move |index| {
        o(w(&|s, ui| {
            let pressed = s.sheet.key(usize::try_from(index).ok()?);
            s.pressed(ui, pressed)
        }));
    });
    ui.on_sheet_row(move |index| {
        open(with(&|s, ui| {
            let pressed = s.sheet.row(usize::try_from(index).ok()?);
            s.pressed(ui, pressed)
        }));
    });
    handle
}

#[cfg(test)]
mod tests;
