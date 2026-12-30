//! A press of the knob on the screen: the play/pause key, from any page.

use melosik_core::{LmsAction, NowPlaying, PlayMode, Track, UiUpdate};

use super::*;
use crate::browse_screen::{BrowseScreen, wire_browse};
use crate::queue_screen::{QueueScreen, wire_queue};
use crate::sheet_screen::{SheetScreen, wire_sheet};

struct Rig {
    ui: AppWindow,
    model: Rc<RefCell<Model>>,
    sink: Rc<Sink>,
    screens: Screens,
}

impl Rig {
    fn new(scene: &str) -> Self {
        let ui = offscreen_window().unwrap();
        let scene = scene_named(scene);
        show_scene(&ui, &scene, 720, 720).unwrap();
        let model = Rc::new(RefCell::new(scene.model));
        let sink = Rc::new(Sink::default());
        wire_commands(&ui, model.clone(), sink.clone(), || Duration::ZERO);
        let browse = wire_browse(&ui, BrowseScreen::new(Lang::En, sink.clone(), None));
        let queue = wire_queue(&ui, QueueScreen::new(Lang::En, sink.clone(), None));
        let sheet = SheetScreen::new(Lang::En, sink.clone(), || Duration::ZERO);
        let sheet = wire_sheet(&ui, sheet, browse.clone(), queue.clone(), model.clone());
        let screens = wire_pages(&ui, browse, queue).with_sheet(sheet);
        let rig = Self {
            ui,
            model,
            sink,
            screens,
        };
        rig.lms_says(PlayMode::Play);
        rig
    }

    fn update(&self, update: UiUpdate) {
        let model = &mut self.model.borrow_mut();
        self.screens.update(&self.ui, model, update, Duration::ZERO);
    }

    fn lms_says(&self, mode: PlayMode) {
        self.update(UiUpdate::NowPlaying(NowPlaying {
            mode,
            track: Some(Track {
                title: "A".into(),
                ..Default::default()
            }),
            ..Default::default()
        }));
        render::advance_clock(Duration::ZERO);
    }

    /// A press, then what it asked of LMS.
    fn press(&self) -> Vec<LmsAction> {
        self.sink.sent.take();
        self.update(UiUpdate::PlayPause);
        render::advance_clock(Duration::ZERO);
        let sent = self.sink.sent.take();
        let actions = sent.into_iter().filter_map(|command| match command {
            UiCommand::Lms(request) => Some(request.action),
            _ => None,
        });
        actions.collect()
    }
}

#[test]
fn a_press_is_the_key_on_every_page() {
    for scene in [
        "now-playing",
        "clock-day",
        "settings",
        "brightness",
        "alarm-edit",
    ] {
        let rig = Rig::new(scene);
        let page = rig.ui.get_page();
        let edits = rig.model.borrow().editor_is_open();
        assert_eq!(edits, scene == "alarm-edit");
        assert_eq!(rig.press(), [LmsAction::Pause], "{scene}");
        rig.lms_says(PlayMode::Pause);
        assert_eq!(rig.press(), [LmsAction::Play], "{scene}");
        rig.lms_says(PlayMode::Stop);
        assert_eq!(rig.press(), [LmsAction::Play], "{scene}");
        // As after a pause that was given up.
        rig.lms_says(PlayMode::Play);
        assert_eq!(rig.press(), [LmsAction::Pause], "{scene}");
        assert_eq!(rig.ui.get_page(), page, "{scene}");
        assert_eq!(rig.model.borrow().editor_is_open(), edits, "{scene}");
    }
}

#[test]
fn a_press_sees_the_state_that_came_with_it() {
    let rig = Rig::new("now-playing");
    rig.sink.sent.take();
    rig.update(UiUpdate::PlayPause);
    rig.lms_says(PlayMode::Pause);
    let sent = rig.sink.sent.take();
    let [UiCommand::Lms(request)] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(request.action, LmsAction::Play);
}

#[test]
fn a_press_that_fails_shows_the_banner_of_the_key() {
    let key = Rig::new("now-playing");
    key.sink.full.set(true);
    key.ui.invoke_toggle();
    let banner = key.ui.get_now();
    let knob = Rig::new("now-playing");
    assert_ne!(knob.ui.get_now(), banner);
    knob.sink.full.set(true);
    assert_eq!(knob.press(), []);
    assert_eq!(knob.ui.get_now(), banner);
}
