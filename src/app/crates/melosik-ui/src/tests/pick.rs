//! "Pick a source" over the alarm editor.

use melosik_core::{
    ActionKind, BUILT_IN_SOUND, CoverRef, LmsAction, LmsAnswer, LmsFailure, LmsReply, MenuCommand,
    MenuItem, MenuPage, UiUpdate,
};

use super::*;
use crate::browse_screen::{BrowseScreen, wire_browse, wire_picker};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::text::Lang;

/// At scale 1: the Source row of the editor, and the row `i` of the picker.
const SOURCE: (f32, f32) = (300.0, 543.0);

fn row(i: u8) -> (f32, f32) {
    (300.0, 150.0 + 103.0 * f32::from(i))
}

/// The row `i` of its home.
fn home_row(i: u8) -> (f32, f32) {
    (300.0, 144.0 + 88.0 * f32::from(i))
}

const BUILT_IN: u8 = 0;
const CURRENT: u8 = 1;
const FAVORITES: u8 = 2;
const ALBUMS: u8 = 5;

fn command(cmd: &str) -> MenuCommand {
    MenuCommand {
        cmd: cmd.split(' ').map(String::from).collect(),
        params: Vec::new(),
        paged: cmd.ends_with("items"),
        next_window: None,
    }
}

fn node(id: &str, parent: &str) -> MenuItem {
    MenuItem {
        id: Some(id.to_owned()),
        text: id.to_owned(),
        node: Some(parent.to_owned()),
        actions: vec![(ActionKind::Go, command(&format!("{id} items")))],
        ..MenuItem::default()
    }
}

fn menu(items: Vec<MenuItem>) -> MenuPage {
    MenuPage {
        title: None,
        offset: 0,
        total: items.len() as u32,
        items,
    }
}

const ALBUM_URL: &str = "db:album.title=Dummy&contributor.name=Portishead";

/// An album, which plays and opens; a folder, which opens; an entry an alarm cannot play.
fn level() -> MenuPage {
    let go = (ActionKind::Go, command("folder items"));
    let play = (ActionKind::Play, command("playlistcontrol"));
    menu(vec![
        MenuItem {
            text: "Dummy\nPortishead".into(),
            icon: Some(CoverRef::Artwork("1".into())),
            actions: vec![go.clone(), play.clone()],
            url: Some(ALBUM_URL.into()),
            ..MenuItem::default()
        },
        MenuItem {
            text: "Folder".into(),
            actions: vec![go],
            ..MenuItem::default()
        },
        MenuItem {
            text: "No address".into(),
            actions: vec![play],
            ..MenuItem::default()
        },
    ])
}

struct Rig {
    ui: AppWindow,
    model: Rc<RefCell<Model>>,
    sink: Rc<Sink>,
    screens: Screens,
    answered: std::cell::Cell<usize>,
    size: std::cell::Cell<(u32, u32)>,
}

impl Rig {
    fn new(scene: &str) -> Self {
        let (ui, model, sink) = alarms_with_sink(scene);
        let browse = wire_browse(&ui, BrowseScreen::new(Lang::En, sink.clone(), None));
        let queue = wire_queue(&ui, QueueScreen::new(Lang::En, sink.clone(), None));
        let picker = wire_picker(
            &ui,
            BrowseScreen::picker(Lang::En, sink.clone(), None),
            model.clone(),
            || Duration::ZERO,
        );
        let screens = wire_pages(&ui, browse, queue).with_picker(picker);
        Self {
            ui,
            model,
            sink,
            screens,
            answered: std::cell::Cell::new(0),
            size: std::cell::Cell::new((720, 720)),
        }
    }

    fn tap(&self, (x, y): (f32, f32)) {
        tap(&self.ui, x, y);
        self.draw();
    }

    fn draw(&self) {
        let (width, height) = self.size.get();
        render_capture(&self.ui, width, height).unwrap();
    }

    fn turn_to(&self, size: (u32, u32)) {
        let info = ScreenInfo {
            width_px: size.0,
            height_px: size.1,
            diagonal_mm: None,
        };
        set_screen(&self.ui, info, None);
        self.size.set(size);
        self.draw();
    }

    /// Answers what the picker asks, with `level` for anything but the root menu.
    fn settle(&self) {
        self.settle_with(&|action| {
            Ok(match action {
                LmsAction::RootMenu { .. } => menu(vec![
                    node("favorites", "home"),
                    node("radios", "home"),
                    node("myMusicAlbums", "myMusic"),
                ]),
                _ => level(),
            })
        });
    }

    fn settle_with(&self, reply: &dyn Fn(&LmsAction) -> Result<MenuPage, LmsFailure>) {
        while self.sink.sent.borrow().len() > self.answered.get() {
            let sent = self.sink.sent.borrow()[self.answered.get()].clone();
            self.answered.set(self.answered.get() + 1);
            let UiCommand::Lms(request) = sent else {
                continue;
            };
            self.screens.answer(
                &self.ui,
                LmsAnswer {
                    ticket: request.ticket,
                    result: reply(&request.action).map(LmsReply::Menu),
                },
            );
        }
        self.draw();
    }

    fn open(&self) {
        self.tap(SOURCE);
        assert!(self.ui.get_picking());
        self.settle();
    }

    fn source(&self) -> (String, String) {
        let editor = self.ui.get_editor();
        assert!(editor.open);
        (editor.source.into(), editor.source_sub.into())
    }

    fn home(&self, i: u8) -> crate::BrowseHome {
        self.ui.get_pick_home().row_data(usize::from(i)).unwrap()
    }

    /// The rows of the home with a filled circle.
    fn marked(&self) -> Vec<u8> {
        (0..7).filter(|i| self.home(*i).picked).collect()
    }

    fn url(&self) -> Option<String> {
        self.model.borrow().editor_url().map(str::to_owned)
    }

    /// The menus read; nothing else was asked, neither a play nor a queue change.
    fn only_menus(&self) {
        for action in asked(&self.sink) {
            assert!(
                matches!(action, LmsAction::RootMenu { .. } | LmsAction::Menu { .. }),
                "{action:?}"
            );
        }
    }
}

#[test]
fn an_album_picked_comes_back_to_the_editor_and_leaves_with_ok() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    rig.tap(home_row(ALBUMS));
    rig.settle();
    assert_eq!(rig.ui.get_pick_data().title, "Albums");
    rig.tap(row(0));
    assert!(!rig.ui.get_picking());
    assert_eq!(rig.source(), ("Source".into(), "Dummy".into()));
    rig.only_menus();

    rig.tap(OK);
    let sent = asked(&rig.sink);
    let Some(LmsAction::AlarmUpdate { spec, .. }) = sent.last() else {
        panic!("{sent:?}");
    };
    assert_eq!(spec.url.as_deref(), Some(ALBUM_URL));
    assert_eq!(spec.picked.as_deref(), Some("Dummy"));
}

#[test]
fn the_built_in_sound_is_picked_without_a_server() {
    let rig = Rig::new("alarm-edit");
    rig.tap(SOURCE);
    rig.settle_with(&|_| Err(LmsFailure::NotConnected));
    assert!(rig.ui.get_pick_data().banner);
    let home: Vec<_> = rig.ui.get_pick_home().iter().collect();
    let enabled: Vec<_> = home.iter().map(|h| h.enabled).collect();
    assert_eq!(enabled, [true, false, false, false, false, false, false]);

    rig.tap(home_row(BUILT_IN));
    assert!(!rig.ui.get_picking());
    assert_eq!(rig.url().as_deref(), Some(BUILT_IN_SOUND));
    assert_eq!(rig.source().1, "Built-in sound");
}

#[test]
fn back_climbs_then_leaves_without_a_choice() {
    let rig = Rig::new("alarm-edit");
    let (before, url) = (rig.source(), rig.url());
    rig.open();
    rig.tap(home_row(FAVORITES));
    rig.settle();
    rig.tap(row(1));
    rig.settle();
    assert_eq!(rig.ui.get_pick_data().title, "Folder");
    rig.tap(BACK);
    assert_eq!(rig.ui.get_pick_data().title, "Favorites");
    rig.tap(BACK);
    assert!(rig.ui.get_pick_data().home && rig.ui.get_picking());
    rig.tap(BACK);
    assert!(!rig.ui.get_picking());
    assert_eq!((rig.source(), rig.url()), (before, url));
    rig.only_menus();

    // It starts again from its first level.
    rig.open();
    assert!(rig.ui.get_pick_data().home);
}

/// Read whole on the Browse page, it would have one there.
#[test]
fn a_list_opened_in_the_picker_has_no_header() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    rig.tap(home_row(ALBUMS));
    let of_folder = |cmd: &str, key: &str, value: &str| MenuCommand {
        params: vec![(key.into(), value.into()), ("folder_id".into(), "7".into())],
        paged: true,
        ..command(cmd)
    };
    let folder = MenuItem {
        text: "Live".into(),
        actions: vec![
            (
                ActionKind::Go,
                of_folder("browselibrary items", "mode", "bmf"),
            ),
            (
                ActionKind::Play,
                of_folder("playlistcontrol", "cmd", "load"),
            ),
        ],
        ..MenuItem::default()
    };
    assert!(folder.opened().is_some());
    rig.settle_with(&|_| Ok(menu(vec![folder.clone()])));
    rig.tap(row(0));
    rig.settle();
    assert_eq!(rig.ui.get_pick_data().title, "Live");
    assert!(!rig.ui.get_browse_head().shown);
    // Its rows start where those of any list do.
    rig.tap(row(0));
    assert_eq!(rig.source(), ("Source".into(), "Dummy".into()));
    rig.only_menus();
}

#[test]
fn an_entry_without_an_address_is_shown_and_does_nothing() {
    let rig = Rig::new("alarm-edit");
    let url = rig.url();
    rig.open();
    rig.tap(home_row(FAVORITES));
    rig.settle();
    let rows: Vec<_> = rig.ui.get_pick_rows().iter().collect();
    assert_eq!(rows[2].title, "No address");
    assert!(!rows[2].available && !rows[2].picks);
    let sent = rig.sink.sent.borrow().len();
    rig.tap(row(2));
    assert!(rig.ui.get_picking());
    assert_eq!((rig.url(), rig.sink.sent.borrow().len()), (url, sent));
}

#[test]
fn the_source_of_the_alarm_is_checked() {
    let rig = Rig::new("alarm-edit-built-in");
    rig.open();
    assert_eq!(rig.marked(), [BUILT_IN]);
    rig.tap(home_row(ALBUMS));
    rig.settle();
    rig.tap(row(0));
    rig.open();
    assert_eq!(rig.marked(), [ALBUMS]);
    assert_eq!(rig.home(ALBUMS).subtitle, "Dummy");
    assert_eq!(rig.ui.get_pick_data().current, "");
    rig.tap(home_row(ALBUMS));
    rig.settle();
    let rows: Vec<_> = rig.ui.get_pick_rows().iter().collect();
    let marks: Vec<_> = rows.iter().map(|r| (r.picks, r.picked)).collect();
    assert_eq!(marks, [(true, true), (false, false), (false, false)]);
}

#[test]
fn the_current_playlist_is_picked_at_once_and_sent_as_such() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    rig.tap(home_row(CURRENT));
    assert!(!rig.ui.get_picking());
    assert_eq!(rig.url(), None);
    assert_eq!(rig.source(), ("Source".into(), "Current playlist".into()));
    rig.open();
    assert_eq!(rig.marked(), [CURRENT]);
    assert_eq!(rig.ui.get_pick_data().current, "");
    rig.tap(BACK);
    rig.only_menus();

    rig.tap(OK);
    let sent = asked(&rig.sink);
    let Some(LmsAction::AlarmUpdate { spec, .. }) = sent.last() else {
        panic!("{sent:?}");
    };
    assert_eq!(
        (spec.url.as_deref(), &spec.picked),
        (Some(melosik_core::CURRENT_PLAYLIST), &None)
    );
}

#[test]
fn the_current_playlist_cannot_be_picked_without_a_server() {
    let rig = Rig::new("alarm-edit");
    let url = rig.url();
    rig.open();
    rig.screens.apply(
        &rig.ui,
        &UiUpdate::Connection(melosik_core::ConnectionState::Disconnected),
    );
    assert!(rig.ui.get_pick_data().banner);
    let row = rig.home(CURRENT);
    assert!(!row.enabled);
    assert_eq!(row.subtitle, "Server required");
    let sent = rig.sink.sent.borrow().len();
    rig.tap(home_row(CURRENT));
    // The row takes no tap; the choice is refused as well if one gets there.
    rig.ui.invoke_pick_open_home(i32::from(CURRENT));
    assert!(rig.ui.get_picking());
    assert_eq!((rig.url(), rig.sink.sent.borrow().len()), (url, sent));
}

#[test]
fn a_source_of_unknown_category_is_named_under_the_title() {
    let rig = Rig::new("alarm-edit");
    let name = rig.source().1;
    rig.open();
    assert!(rig.marked().is_empty());
    assert_eq!(rig.ui.get_pick_data().current, format!("Current: {name}"));
    rig.only_menus();
    // Only the home has room for it.
    rig.tap(home_row(FAVORITES));
    rig.settle();
    assert_eq!(rig.ui.get_pick_data().current, "");
}

/// The server tells that the alarms play this source now.
fn plays_elsewhere(rig: &Rig, url: Option<&str>, station: Option<&str>) {
    let mut alarms = crate::scenes::alarm_list("Radio Nova", "Morning playlist");
    for alarm in &mut alarms {
        alarm.spec.url = url.map(str::to_owned);
        alarm.station = station.map(str::to_owned);
    }
    rig.screens.update(
        &rig.ui,
        &mut rig.model.borrow_mut(),
        UiUpdate::Alarms(alarms),
        Duration::ZERO,
    );
    rig.draw();
}

#[test]
fn the_mark_follows_a_source_changed_elsewhere() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    plays_elsewhere(&rig, Some(BUILT_IN_SOUND), None);
    assert_eq!(rig.marked(), [BUILT_IN]);
    assert_eq!(rig.ui.get_pick_data().current, "");
    plays_elsewhere(&rig, None, None);
    assert_eq!(rig.marked(), [CURRENT]);
    plays_elsewhere(&rig, Some("http://example.org/else"), Some("Elsewhere"));
    assert!(rig.marked().is_empty());
    assert_eq!(rig.ui.get_pick_data().current, "Current: Elsewhere");
    assert!(rig.ui.get_picking());
}

#[test]
fn the_row_marked_in_a_category_follows_a_source_changed_elsewhere() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    rig.tap(home_row(ALBUMS));
    rig.settle();
    let marks =
        |rig: &Rig| -> Vec<bool> { rig.ui.get_pick_rows().iter().map(|r| r.picked).collect() };
    assert_eq!(marks(&rig), [false, false, false]);
    plays_elsewhere(&rig, Some(ALBUM_URL), Some("Dummy"));
    assert_eq!(marks(&rig), [true, false, false]);
}

#[test]
fn a_list_already_read_tells_the_category() {
    let rig = Rig::new("alarm-edit");
    let url = rig.url().unwrap();
    let playing = |_: &LmsAction| {
        Ok(menu(vec![MenuItem {
            text: "France Inter".into(),
            actions: vec![(ActionKind::Play, command("playlistcontrol"))],
            url: Some(url.clone()),
            ..MenuItem::default()
        }]))
    };
    rig.open();
    rig.tap(home_row(FAVORITES));
    rig.settle_with(&playing);
    rig.tap(BACK);
    assert_eq!(rig.marked(), [FAVORITES]);
    assert_eq!(rig.home(FAVORITES).subtitle, rig.source().1);
    assert_eq!(rig.ui.get_pick_data().current, "");
    // The list where it was first seen stays its category.
    rig.tap(home_row(ALBUMS));
    rig.settle_with(&playing);
    rig.tap(BACK);
    assert_eq!(rig.marked(), [FAVORITES]);
    // The mark stays on a row that cannot be opened.
    rig.screens.apply(&rig.ui, &UiUpdate::Network(false));
    assert!(!rig.home(FAVORITES).enabled);
    assert_eq!(rig.marked(), [FAVORITES]);
    // Picked from another list, it is there that it was chosen.
    rig.screens.apply(&rig.ui, &UiUpdate::Network(true));
    rig.settle();
    rig.tap(home_row(ALBUMS));
    rig.settle_with(&playing);
    rig.tap(row(0));
    rig.open();
    assert_eq!(rig.marked(), [ALBUMS]);
    // The addresses of a server mean nothing on another one.
    change_server(&rig);
    rig.tap(ROW);
    rig.open();
    assert!(rig.marked().is_empty());
}

#[test]
fn the_picker_closes_with_its_editor() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    doze(&rig.ui, &rig.model, AmbientView::NightClock);
    doze(&rig.ui, &rig.model, AmbientView::Awake);
    assert!(!rig.ui.get_editor().open);
    assert!(!rig.ui.get_picking());
    assert_eq!(rig.ui.get_pick_rows().row_count(), 0);
}

#[test]
fn the_source_does_not_open_while_the_alarm_is_saved() {
    let rig = Rig::new("alarm-edit-saving");
    rig.tap(SOURCE);
    assert!(!rig.ui.get_picking());
    assert!(rig.sink.sent.borrow().is_empty());
}

#[test]
fn choosing_a_source_leaves_browse_where_it_was() {
    let rig = Rig::new("alarm-edit");
    // Leaving Browse drops its rows: entered under the editor, it has some to compare.
    rig.ui.invoke_page_shown(Page::Browse);
    rig.settle();
    rig.ui.invoke_browse_open_home(1);
    rig.settle_with(&|action| Ok(long_level(action)));
    rig.ui.invoke_browse_scrolled(12, 8);
    rig.settle_with(&|action| Ok(long_level(action)));
    let browse = || {
        let rows: Vec<_> = rig.ui.get_browse_rows().iter().map(|r| r.title).collect();
        (
            rig.ui.get_browse_data(),
            rows,
            rig.ui.get_browse_first(),
            rig.ui.get_browse_place(),
        )
    };
    let before = browse();
    assert_eq!(before.0.title, "Favorites");
    assert!(before.2 > 0);
    assert_eq!(before.1[0], format!("Station {}", before.2));

    rig.open();
    rig.tap(home_row(ALBUMS));
    rig.settle();
    rig.tap(row(0));
    assert_eq!(rig.source().1, "Dummy");
    assert_eq!(browse(), before);
}

/// The page asked of a level of 60 entries.
fn long_level(action: &LmsAction) -> MenuPage {
    let LmsAction::Menu { start, count, .. } = action else {
        panic!("{action:?}");
    };
    let total = 60;
    let station = |i: u32| MenuItem {
        text: format!("Station {i}"),
        actions: vec![(ActionKind::Go, command("folder items"))],
        ..MenuItem::default()
    };
    MenuPage {
        title: None,
        offset: *start,
        total,
        items: (*start..total.min(start + count)).map(station).collect(),
    }
}

#[test]
fn the_picker_follows_the_network() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    rig.screens.apply(&rig.ui, &UiUpdate::Network(false));
    assert!(rig.ui.get_pick_data().banner);
    rig.screens.apply(&rig.ui, &UiUpdate::Network(true));
    assert!(!rig.ui.get_pick_data().banner);
}

#[test]
fn an_answer_for_the_picker_changes_nothing_in_a_window_without_one() {
    let (ui, _, sink) = alarms_with_sink("alarm-edit");
    let browse = wire_browse(&ui, BrowseScreen::new(Lang::En, sink.clone(), None));
    let queue = wire_queue(&ui, QueueScreen::new(Lang::En, sink, None));
    let screens = wire_pages(&ui, browse, queue);
    let ticket = melosik_core::Ticket {
        lane: melosik_core::Lane::Pick,
        seq: 1,
    };
    let before = (ui.get_page(), ui.get_browse_data(), ui.get_pick_data());
    screens.answer(
        &ui,
        LmsAnswer {
            ticket,
            result: Err(LmsFailure::NotConnected),
        },
    );
    let after = (ui.get_page(), ui.get_browse_data(), ui.get_pick_data());
    assert_eq!(after, before);
}

fn change_server(rig: &Rig) {
    let update = UiUpdate::ServerChanged;
    // The order of the application's tick.
    rig.screens.apply(&rig.ui, &update);
    rig.model.borrow_mut().apply(&update, Duration::ZERO);
    let wall = &scenes::all()[0].wall;
    present(&rig.ui, &rig.model.borrow(), wall, Duration::ZERO);
    render_capture(&rig.ui, 720, 720).unwrap();
}

#[test]
fn another_server_closes_the_picker_and_its_editor() {
    let rig = Rig::new("alarm-edit");
    let source = rig.source();
    rig.open();
    rig.tap(home_row(ALBUMS));
    let sent = asked(&rig.sink).len();
    change_server(&rig);
    assert!(!rig.ui.get_editor().open);
    assert!(!rig.ui.get_picking());
    assert_eq!(rig.ui.get_pick_rows().row_count(), 0);
    assert_eq!(asked(&rig.sink).len(), sent, "nothing is read for it");
    // The list the old server was asked for.
    rig.settle();
    assert_eq!(rig.ui.get_pick_rows().row_count(), 0);

    rig.tap(ROW);
    assert!(rig.ui.get_editor().open);
    assert!(!rig.ui.get_picking());
    assert_eq!(rig.source(), source);
    rig.tap(SOURCE);
    let enabled = rig.ui.get_pick_home().iter().filter(|r| r.enabled).count();
    assert_eq!(
        enabled, 1,
        "the built-in sound, before the new server answers"
    );
}

#[test]
fn a_source_picked_on_the_server_left_is_not_saved_on_the_next_one() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    rig.tap(home_row(ALBUMS));
    rig.settle();
    rig.tap(row(0));
    assert_eq!(rig.url().as_deref(), Some(ALBUM_URL));
    change_server(&rig);
    assert!(!rig.ui.get_editor().open);
    rig.ui.invoke_editor_ok();
    rig.only_menus();
    rig.tap(ROW);
    assert_ne!(rig.url().as_deref(), Some(ALBUM_URL));
}

#[test]
fn another_server_leaves_the_volume_of_an_alarm_with_its_editor() {
    let rig = Rig::new("alarm-edit");
    rig.tap(VOLUME_ROW);
    rig.tap(MORE);
    assert!(rig.ui.get_alarm_volume().for_alarm);
    change_server(&rig);
    assert!(!rig.ui.get_alarm_volume().for_alarm);
    assert_eq!(rig.ui.get_page(), Page::Alarms);
    assert!(!rig.ui.get_editor().open);
    assert!(asked(&rig.sink).is_empty());
    assert_eq!(knob_uses(&rig.sink), [true, false]);
}

#[test]
fn a_default_volume_moved_for_the_server_left_is_not_sent_to_the_next_one() {
    let rig = Rig::new("settings");
    rig.tap(settings_row(&rig.ui, Setting::Volume));
    let before = rig.ui.get_alarm_volume().value;
    rig.tap(MORE);
    assert_ne!(rig.ui.get_alarm_volume().value, before);
    change_server(&rig);
    assert_eq!(rig.ui.get_page(), Page::AlarmVolume);
    assert_eq!(rig.ui.get_alarm_volume().value, before);
    rig.tap(BACK);
    assert_ne!(rig.ui.get_page(), Page::AlarmVolume);
    assert!(asked(&rig.sink).is_empty());
}

#[test]
fn a_source_list_slow_to_come_says_so() {
    let rig = Rig::new("alarm-edit");
    rig.open();
    let (x, y) = home_row(ALBUMS);
    tap(&rig.ui, x, y);
    let state = || rig.ui.get_pick_data().state_sub;
    assert_eq!(state(), "Loading…");
    crate::render::advance_clock(Duration::from_secs(4));
    assert_eq!(state(), "The server is slow to answer");
    rig.settle();
    assert_eq!(rig.ui.get_pick_data().state, BrowseState::Ready);
}

/// From the first level of the sources and from a list under it.
#[test]
fn the_wide_editor_is_as_it_was_left_after_its_sources() {
    for size in scenes::WIDE_SIZES {
        let unit = size.1 as f32 / 720.0;
        for list in [None, Some(ALBUMS)] {
            let what = format!("{size:?} {list:?}");
            let rig = Rig::new("alarm-edit");
            rig.turn_to(size);
            let touch = |x: f32, y: f32| rig.tap((x * unit, y * unit));
            let left = || {
                let time = rig.ui.get_editor().time;
                let shot = render_capture(&rig.ui, size.0, size.1).unwrap();
                let set = (time.hour.to_string(), time.minute, days_on(&rig.ui));
                (set, rig.source(), rig.url(), shot.pixels)
            };
            let opened = left();
            touch(148.0, 310.0);
            touch(588.0, 204.0);
            let before = left();
            assert!(
                before.0.0 != opened.0.0 && before.0.2 != opened.0.2,
                "{what}"
            );

            touch(800.0, 348.0);
            assert!(rig.ui.get_picking(), "{what}");
            rig.settle();
            if let Some(list) = list {
                touch(300.0, home_row(list).1);
                rig.settle();
                assert!(!rig.ui.get_pick_data().home, "{what}");
                touch(BACK.0, BACK.1);
            }
            assert!(rig.ui.get_pick_data().home, "{what}");
            touch(BACK.0, BACK.1);
            assert!(!rig.ui.get_picking(), "{what}");
            assert!(left() == before, "{what}");
            rig.only_menus();
        }
    }
}

#[test]
fn the_seven_sources_of_the_wide_picker_answer_over_its_whole_width() {
    for size in scenes::WIDE_SIZES {
        let unit = size.1 as f32 / 720.0;
        let right = size.0 as f32 / unit;
        // The albums are the last the server has: nothing answers for the row under them.
        for (source, title) in [(FAVORITES, "Favorites"), (ALBUMS, "Albums")] {
            for x in [28.0, right / 2.0, right - 28.0] {
                let rig = Rig::new("alarm-edit");
                rig.open();
                rig.turn_to(size);
                rig.tap((x * unit, home_row(source).1 * unit));
                rig.settle();
                assert_eq!(rig.ui.get_pick_data().title, title, "{size:?} {x}");
            }
        }
        let rig = Rig::new("alarm-edit");
        rig.open();
        rig.turn_to(size);
        for x in [12.0, right - 12.0] {
            rig.tap((x * unit, home_row(ALBUMS).1 * unit));
        }
        rig.tap((300.0 * unit, home_row(6).1 * unit));
        assert!(rig.ui.get_picking() && rig.ui.get_pick_data().home);
        rig.tap(((right - 28.0) * unit, home_row(BUILT_IN).1 * unit));
        assert!(!rig.ui.get_picking(), "{size:?}");
        assert_eq!(rig.url().as_deref(), Some(BUILT_IN_SOUND));
    }
}
