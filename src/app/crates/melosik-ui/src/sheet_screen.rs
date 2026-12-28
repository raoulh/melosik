//! The sheet on the window: the menu of a Browse row, of a track of the queue or of the whole
//! queue, its commands and the banner that follows them.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use melosik_core::{
    CommandSink, ItemMenu, LmsAnswer, LmsFailure, LmsRequest, MenuCommand, MenuOf, NowPlaying,
    QueueSpot, Ticket, UiCommand, UiUpdate,
};
use slint::{ComponentHandle, Image, ModelRc, SharedPixelBuffer, VecModel};

use crate::art::{self, RgbImage};
use crate::browse::{Said, Whole};
use crate::browse_screen::{BrowseScreen, SLOW_AFTER, Then};
use crate::queue::HeldChange;
use crate::queue_screen::QueueScreen;
use crate::sheet::{
    Answered, Choice, Content, LIBRARY, More, Offer, Pressed, QUEUE_ROW, QUEUED, QueueAct, Sheet,
};
use crate::text::{Label, Lang};
use crate::{
    AppWindow, ListAct, Model, Page, SheetChoice, SheetData, SheetMore, SheetState, Theme,
    ToastData,
};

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

/// What is left to do for a choice, once the sheet is free.
enum Next {
    List(List),
    Queue(QueueAct),
    /// The command sent under this ticket changes the queue, which is to wait for it.
    Edits(Ticket),
}

/// What the sheet is open on, and so what makes it stale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Source {
    #[default]
    Library,
    /// A row of the queue, whose track the queue follows.
    Row,
    Queue,
    Modes,
    /// The track of Now Playing, by its id.
    Playing(i64),
}

pub struct SheetScreen {
    sheet: Sheet,
    source: Source,
    /// The playlist LMS last told of: its stamp and its length.
    playlist: (Option<f64>, u32),
    /// Whether the queue takes no command that names a track by its index now.
    busy: bool,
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
    /// The sheet waits for a menu; `slow` once it did for longer than `SLOW_AFTER`.
    waits: bool,
    slow: bool,
    overdue: slint::Timer,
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
                source: Source::Library,
                playlist: (None, 0),
                busy: false,
                lang,
                sink,
                clock: Rc::new(clock),
                keys: Rc::default(),
                rows: Rc::default(),
                server: String::new(),
                held: false,
                plays: None,
                changed: false,
                waits: false,
                slow: false,
                overdue: slint::Timer::default(),
                hide: slint::Timer::default(),
                me: me.clone(),
            })
        })
    }

    /// Slides the sheet of an item in with what is `known` of its menu, or asks for it.
    pub fn open(
        &mut self,
        ui: &AppWindow,
        head: Head,
        of: MenuOf,
        known: Option<ItemMenu>,
        offer: Offer,
    ) {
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
        self.source = Source::Library;
        self.plays = None;
        if let Some(request) = self.sheet.open(of, known, offer) {
            self.send(request);
        }
        self.rises(ui);
    }

    /// Slides in the sheet of the whole queue, which asks LMS nothing.
    fn open_queue(&mut self, ui: &AppWindow, total: u32) {
        ui.set_sheet(SheetData {
            title: self.lang.queue_of(total).into(),
            ..SheetData::default()
        });
        self.source = Source::Queue;
        self.plays = None;
        self.sheet.set_from(None);
        self.sheet.open_queue();
        self.rises(ui);
    }

    fn rises(&mut self, ui: &AppWindow) {
        self.held = false;
        self.watch(ui, false);
        self.show(ui);
        self.show_banner(ui);
        ui.set_sheet_open(true);
    }

    /// The one way out: the sheet slides away and the request of its menu is dropped. What it
    /// showed stays for the slide.
    pub fn close(&mut self, ui: &AppWindow) {
        let asked = self.sheet.close();
        self.drop_menu(asked);
        self.held = false;
        self.watch(ui, false);
        ui.set_sheet_open(false);
    }

    fn drop_menu(&self, asked: Option<Ticket>) {
        if let Some(ticket) = asked
            && self.sink.send(UiCommand::Drop(ticket)).is_err()
        {
            tracing::debug!("ui: item menu not dropped");
        }
    }

    /// Whether the sheet is open on a row of the queue.
    pub(crate) fn on_row(&self) -> bool {
        self.source == Source::Row && self.sheet.is_open()
    }

    pub(crate) fn on_queue(&self) -> bool {
        self.source == Source::Queue && self.sheet.is_open()
    }

    /// What became of the track the queue holds; `item` is where its menu is asked now. A sheet
    /// open on a track that is lost is closed by the caller first.
    pub(crate) fn queue_changed(
        &mut self,
        ui: &AppWindow,
        change: HeldChange,
        item: Option<(MenuOf, bool)>,
        spot: QueueSpot,
    ) {
        match (change, item) {
            (HeldChange::Lost, _) => {
                self.sheet.queue_changed((self.clock)());
                self.show_banner(ui);
            }
            _ if !self.on_row() => {}
            (HeldChange::Searching, _) | (_, None) => {
                self.sheet.hold_back();
                self.show_once_up(ui);
            }
            (HeldChange::Found(_) | HeldChange::Marked, Some((of, moves))) => {
                self.moved(ui, of, spot, Offer { moves, ..QUEUE_ROW });
            }
        }
    }

    /// The sheet of the whole queue says how long it is.
    pub(crate) fn queue_counted(&self, ui: &AppWindow, total: u32) {
        if !self.on_queue() {
            return;
        }
        let title = self.lang.queue_of(total);
        let mut data = ui.get_sheet();
        if data.title != title {
            data.title = title.into();
            ui.set_sheet(data);
        }
    }

    /// The keys that name a track by its index are dimmed while the queue changes.
    pub(crate) fn set_busy(&mut self, ui: &AppWindow, busy: bool) {
        if std::mem::replace(&mut self.busy, busy) != busy && self.sheet.is_open() {
            self.show_once_up(ui);
        }
    }

    /// The track moved after the one playing by its key "Play Next" is there.
    pub(crate) fn plays_next(&mut self, ui: &AppWindow) {
        self.sheet.plays_next((self.clock)());
        self.show_banner(ui);
    }

    pub(crate) fn saved(&mut self, ui: &AppWindow) {
        self.sheet.saved((self.clock)());
        self.show_banner(ui);
    }

    /// How a command for a whole list ended.
    pub(crate) fn say(&mut self, ui: &AppWindow, said: &Said) {
        match said {
            Said::Added => self.sheet.added((self.clock)()),
            Said::Failed(why) => self.sheet.failed(why, (self.clock)()),
        }
        self.show_banner(ui);
    }

    fn moved(&mut self, ui: &AppWindow, of: MenuOf, spot: QueueSpot, offer: Offer) {
        if let MenuOf::Queued { index, .. } = of
            && self.sheet.moved(of, ItemMenu::queued(index, spot), offer)
        {
            self.show_once_up(ui);
        }
    }

    /// The sheet opened on the track playing names it by its index, which another controller may
    /// have moved. Only the track playing is known here: when it is another one and the playlist
    /// changed, where the first went is not.
    fn now_playing(&mut self, ui: &AppWindow, np: &NowPlaying) {
        let playlist = (np.playlist_timestamp, np.tracks);
        let same = std::mem::replace(&mut self.playlist, playlist) == playlist;
        let Source::Playing(id) = self.source else {
            return;
        };
        if !self.sheet.is_open() {
            return;
        }
        let of = if same {
            self.sheet.of().cloned()
        } else {
            let track = np.track.as_ref().filter(|t| t.id == Some(id));
            track.zip(np.index).and_then(|(t, index)| t.menu(index))
        };
        if let Some(of) = of {
            self.moved(ui, of, QueueSpot::of(np), QUEUED);
        } else {
            self.close(ui);
            self.sheet.queue_changed((self.clock)());
            self.show_banner(ui);
        }
    }

    /// Laying the menu out costs a long frame, and the sheet would jump.
    fn show_once_up(&mut self, ui: &AppWindow) {
        if ui.get_sheet_rise() < 1.0 {
            self.held = true;
        } else {
            self.show(ui);
        }
    }

    fn more(&mut self, ui: &AppWindow) {
        if let Some(request) = self.sheet.ask_more() {
            self.send(request);
            self.show(ui);
        }
    }

    fn retry(&mut self, ui: &AppWindow) {
        if let Some(request) = self.sheet.retry() {
            self.send(request);
            self.show(ui);
        }
    }

    fn pressed(&mut self, ui: &AppWindow, pressed: Option<Pressed>) -> Option<Next> {
        let pressed = pressed?;
        self.close(ui);
        let next = match pressed {
            Pressed::Run(request) => {
                let ticket = request.ticket;
                self.send(request);
                self.sheet.edits(ticket).then_some(Next::Edits(ticket))
            }
            Pressed::List { title, command } => Some(Next::List(List { title, command })),
            Pressed::Queue(act) => Some(Next::Queue(act)),
        };
        self.show_banner(ui);
        next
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
            Answered::Sheet => self.show_once_up(ui),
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
        if let UiUpdate::NowPlaying(np) = update {
            self.now_playing(ui, np);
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

    /// The time a menu is waited for counts from its request, its turn behind another included.
    fn watch(&mut self, ui: &AppWindow, waits: bool) {
        if waits == self.waits {
            return;
        }
        self.waits = waits;
        self.slow = false;
        if !waits {
            self.overdue.stop();
            return;
        }
        let weak = ui.as_weak();
        self.overdue
            .start(slint::TimerMode::SingleShot, SLOW_AFTER, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_sheet_slow();
                }
            });
    }

    fn slow(&mut self, ui: &AppWindow) {
        self.slow = self.waits;
        self.show_once_up(ui);
    }

    fn show(&mut self, ui: &AppWindow) {
        let waits = matches!(self.sheet.content(), Content::Waiting)
            || matches!(self.sheet.more(), More::Waiting);
        self.watch(ui, waits);
        let loading = if self.slow {
            Label::SlowServer
        } else {
            Label::Loading
        };
        let mut data = ui.get_sheet();
        let (more, more_text) = match self.sheet.more() {
            More::None => (SheetMore::None, None),
            More::Offered => (SheetMore::Offered, Some(Label::More)),
            More::Waiting => (SheetMore::Waiting, Some(loading)),
            More::Failed(_) => (SheetMore::Failed, Some(Label::MoreFailed)),
        };
        let (state, title) = match self.sheet.content() {
            Content::Waiting => (SheetState::Waiting, Some(loading)),
            Content::Ready { keys, rows } => {
                self.keys.set_vec(choices(keys, self.busy));
                self.rows.set_vec(choices(rows, self.busy));
                if keys.is_empty() && rows.is_empty() && more == SheetMore::None {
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
        data.more = more;
        data.more_text = more_text
            .map(|t| self.lang.label(t))
            .unwrap_or_default()
            .into();
        data.more_dim = self.sheet.held();
        data.state_title = title.map(|t| self.lang.label(t)).unwrap_or_default().into();
        data.action = self.lang.label(Label::Retry).into();
        ui.set_sheet(data);
    }

    /// The sheet of the playback modes, which draws them itself.
    pub(crate) fn open_modes(&mut self, ui: &AppWindow) {
        ui.set_sheet(SheetData {
            title: self.lang.label(Label::Playback).into(),
            modes: true,
            ..SheetData::default()
        });
        self.source = Source::Modes;
        self.plays = None;
        self.sheet.set_from(None);
        self.sheet.open_modes();
        self.rises(ui);
    }

    /// A playback mode was not set.
    pub(crate) fn cannot(&mut self, ui: &AppWindow, why: &LmsFailure) {
        self.sheet.failed(why, (self.clock)());
        self.show_banner(ui);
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
            above: matches!(self.source, Source::Modes) && ui.get_sheet_open(),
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

fn choices(choices: &[Choice], busy: bool) -> Vec<SheetChoice> {
    let choice = |c: &Choice| SheetChoice {
        text: c.text.as_str().into(),
        icon: c.icon,
        opens: c.opens,
        dim: c.dim() || busy && c.names_an_index(),
    };
    choices.iter().map(choice).collect()
}

/// Whether a menu may open. A press begun before the alarm, the night clock or a change of page
/// can still end in one.
pub(crate) fn may_open(ui: &AppWindow) -> bool {
    !ui.get_ringing() && !ui.get_covered() && !ui.get_sliding()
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
    let with = move |act: &dyn Fn(&mut SheetScreen, &AppWindow) -> Option<Next>| {
        let ui = weak.upgrade()?;
        let next = act(&mut screen.borrow_mut(), &ui)?;
        Some((ui, next))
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
            s.open(ui, head, of, rows.known_menu(index), LIBRARY);
            None
        });
    });
    let (w, list) = (with.clone(), browse.clone());
    ui.on_browse_whole(move |act| {
        w(&|s, ui| {
            let what = match act {
                ListAct::Play => Whole::Play,
                ListAct::Shuffle => Whole::Shuffle,
                ListAct::Add => Whole::Add,
            };
            let mut list = list.borrow_mut();
            list.whole(ui, what);
            // One that could not be sent gets no answer.
            if let Some(said) = list.take_said() {
                s.say(ui, &said);
            }
            None
        });
    });
    let (w, tracks) = (with.clone(), queue.clone());
    ui.on_now_menu(move || {
        w(&|s, ui| {
            if !may_open(ui) {
                return None;
            }
            let model = model.borrow();
            let (track, of, known) = model.now_item()?;
            let head = Head {
                title: track.title.clone(),
                subtitle: track.artist.clone(),
                cover: ui.get_has_cover().then(|| ui.get_clock_cover()),
            };
            s.sheet.set_from(None);
            s.busy = tracks.borrow().takes_no_act(false);
            s.open(ui, head, of, Some(known), QUEUED);
            s.source = track.id.map(Source::Playing).unwrap_or_default();
            None
        });
    });
    let (w, tracks) = (with.clone(), queue.clone());
    ui.on_queue_item_menu(move |index| {
        w(&|s, ui| {
            if !may_open(ui) {
                return None;
            }
            let (head, of, moves) = tracks.borrow_mut().menu_of(ui, index)?;
            let (busy, spot) = {
                let tracks = tracks.borrow();
                (tracks.takes_no_act(true), tracks.spot())
            };
            s.busy = busy;
            s.sheet.set_from(None);
            let known = ItemMenu::queued(u32::try_from(index).ok()?, spot);
            let offer = Offer { moves, ..QUEUE_ROW };
            s.open(ui, head, of, Some(known), offer);
            s.source = Source::Row;
            None
        });
    });
    let (w, tracks) = (with.clone(), queue.clone());
    ui.on_queue_menu(move || {
        w(&|s, ui| {
            if may_open(ui) {
                s.open_queue(ui, tracks.borrow_mut().whole(ui)?);
            }
            None
        });
    });
    let (weak, down, list) = (ui.as_weak(), handle.clone(), browse.clone());
    let lists = (browse.clone(), queue.clone());
    let settle = move |ui: &AppWindow| {
        lists.0.borrow_mut().settle(ui);
        lists.1.borrow_mut().settle(ui);
    };
    let (at_rest, tracks) = (settle.clone(), queue.clone());
    let gone = move || {
        if let Some(ui) = weak.upgrade() {
            let shown = list.borrow().browse().shown_level();
            let then = down.borrow_mut().follow_up(&ui, shown);
            crate::follow(&ui, then, &list);
            at_rest(&ui);
            let plays = tracks.borrow_mut().take_plays(&ui);
            if plays {
                ui.invoke_choose(Page::NowPlaying);
            }
        }
    };
    let (w, g, tracks) = (with.clone(), gone.clone(), queue.clone());
    ui.on_sheet_close(move || {
        w(&|s, ui| {
            s.close(ui);
            None
        });
        tracks.borrow_mut().sheet_closed();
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
    ui.on_sheet_more(move || {
        w(&|s, ui| {
            s.more(ui);
            None
        });
    });
    let w = with.clone();
    ui.on_sheet_slow(move || {
        w(&|s, ui| {
            s.slow(ui);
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
    let (tracks, down) = (queue.clone(), handle.clone());
    let open = move |chosen: Option<(AppWindow, Next)>| match chosen {
        Some((ui, Next::Queue(act))) => {
            tracks.borrow_mut().act(&ui, act);
            if act == QueueAct::Save {
                ui.invoke_open(Page::PlaylistName);
            }
        }
        Some((ui, Next::Edits(ticket))) => {
            let mut tracks = tracks.borrow_mut();
            tracks.changed_elsewhere(&ui, ticket);
            tracks.sheet_closed();
        }
        Some((ui, Next::List(list))) => {
            tracks.borrow_mut().sheet_closed();
            browse
                .borrow_mut()
                .open_list(&ui, list.title, &list.command);
            if ui.get_page() != Page::Browse {
                ui.invoke_browse();
            }
        }
        // A command of LMS closed it; a press refused leaves it open, over its track.
        None if !down.borrow().sheet.is_open() => tracks.borrow_mut().sheet_closed(),
        None => {}
    };
    // Asked again at the press: `busy` is what the keys drawn show.
    let busy = move |s: &SheetScreen| queue.borrow().takes_no_act(s.on_row());
    let (w, o, b) = (with.clone(), open.clone(), busy.clone());
    ui.on_sheet_key(move |index| {
        o(w(&|s, ui| {
            let pressed = s.sheet.key(usize::try_from(index).ok()?, b(s));
            s.pressed(ui, pressed)
        }));
    });
    ui.on_sheet_row(move |index| {
        open(with(&|s, ui| {
            let pressed = s.sheet.row(usize::try_from(index).ok()?, busy(s));
            s.pressed(ui, pressed)
        }));
    });
    handle
}

#[cfg(test)]
mod tests;
