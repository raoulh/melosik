//! The Brightness page under a finger and a knob, and what it leaves behind.

use std::cell::Cell;

use super::night::shows;
use super::press::move_to;
use super::settings::{Setting, settings_row};
use super::slide::{refresh, rest, slide_time};
use super::*;
use crate::scenes::battery::LOW;
use crate::scenes::settings::lit;
use crate::view::PREVIEW_GAP;
use melosik_core::{Language, RingSound, Ringing, SettingsView, UiUpdate};

const FOLLOW: (f32, f32) = (300.0, 156.0);
const DAY_Y: f32 = 348.0;
const NIGHT_Y: f32 = 524.0;

/// Where the page puts `percent` on a slider.
fn at(percent: f32, y: f32) -> (f32, f32) {
    (52.0 + percent * 6.16, y)
}

struct Shown {
    ui: AppWindow,
    model: Rc<RefCell<Model>>,
    sink: Rc<Sink>,
    now: Rc<Cell<Duration>>,
}

impl Shown {
    fn new(name: &str) -> Self {
        let ui = offscreen_window().unwrap();
        let scene = scene_named(name);
        show_scene(&ui, &scene, 720, 720).unwrap();
        rest(&ui);
        let model = Rc::new(RefCell::new(scene.model));
        let sink = Rc::new(Sink::default());
        let now = Rc::new(Cell::new(scene.at));
        let clock = now.clone();
        wire_commands(&ui, model.clone(), sink.clone(), move || clock.get());
        Self {
            ui,
            model,
            sink,
            now,
        }
    }

    fn wait(&self, by: Duration) {
        self.now.set(self.now.get() + by);
        render::advance_clock(by);
    }

    /// What was sent since the last call, the knob aside.
    fn sent(&self) -> Vec<UiCommand> {
        let mut sent = self.sink.sent.take();
        sent.retain(|command| !matches!(command, UiCommand::TakeKnob(_)));
        sent
    }

    fn turn(&self, turns: i32) {
        refresh(&self.ui, &self.model, &UiUpdate::Knob(turns));
        rest(&self.ui);
        render::advance_clock(Duration::ZERO);
    }

    /// Past the slide of a page.
    fn settle(&self) {
        rest(&self.ui);
        render::advance_clock(Duration::ZERO);
        render::advance_clock(slide_time(&self.ui));
        rest(&self.ui);
        render::advance_clock(Duration::ZERO);
    }

    fn levels(&self) -> (i32, i32) {
        let page = self.ui.get_brightness();
        (page.day.percent, page.night.percent)
    }
}

/// A way out of the page, and its name.
type Way<'a> = (&'a str, &'a dyn Fn(&Shown));

fn day(percent: u8) -> UiCommand {
    UiCommand::Setting(SettingChange::DayPercent(percent))
}

fn preview(percent: u8) -> UiCommand {
    UiCommand::PreviewLight(Some(percent))
}

const END: UiCommand = UiCommand::PreviewLight(None);

#[test]
fn the_screen_follows_the_finger_and_the_release_keeps_the_level() {
    let page = Shown::new("brightness");
    press(&page.ui, at(50.0, DAY_Y));
    assert_eq!(page.sent(), [preview(50)], "as soon as the finger lands");
    page.now.set(page.now.get() + PREVIEW_GAP / 2);
    move_to(&page.ui, at(51.0, DAY_Y));
    move_to(&page.ui, at(52.0, DAY_Y));
    assert_eq!(page.levels(), (52, 15));
    assert_eq!(page.sent(), [], "too soon after the first");
    page.wait(PREVIEW_GAP);
    assert_eq!(page.sent(), [preview(52)], "the finger rests there");
    page.wait(PREVIEW_GAP);
    assert_eq!(page.sent(), []);
    page.wait(PREVIEW_GAP * 50);
    assert_eq!(page.sent(), [preview(52)], "the preview is kept alive");
    release(&page.ui, at(52.0, DAY_Y));
    assert_eq!(page.sent(), [day(52), END]);
    page.wait(PREVIEW_GAP * 100);
    page.settle();
    assert_eq!(page.sent(), []);
    assert_eq!(page.levels(), (52, 15));
}

#[test]
fn a_low_battery_leaves_both_sliders_to_the_finger() {
    let page = Shown::new("brightness");
    refresh(&page.ui, &page.model, &UiUpdate::Battery(Some(LOW)));
    rest(&page.ui);
    assert!(page.ui.get_battery_banner().open);
    for (percent, y, kept) in [
        (90, DAY_Y, day(90)),
        (
            10,
            NIGHT_Y,
            UiCommand::Setting(SettingChange::NightPercent(10)),
        ),
    ] {
        let finger = at(f32::from(percent), y);
        press(&page.ui, finger);
        assert_eq!(page.sent(), [preview(percent)], "the level chosen");
        release(&page.ui, finger);
        assert_eq!(page.sent(), [kept, END]);
        page.wait(PREVIEW_GAP);
    }
    assert_eq!(page.levels(), (90, 10), "what is kept, not what is lit");
    assert!(page.ui.get_battery_banner().open, "no touch was for it");
}

#[test]
fn each_slider_stops_at_its_bounds() {
    let page = Shown::new("brightness-no-sensor");
    // Without the row of the sensor, both sliders are higher.
    let up = 112.0;
    for (y, x, shown) in [
        (DAY_Y - up, 34.0, (8, 15)),
        (DAY_Y - up, 686.0, (100, 15)),
        (NIGHT_Y - up, 34.0, (100, 8)),
        (NIGHT_Y - up, 686.0, (100, 20)),
    ] {
        tap(&page.ui, x, y);
        assert_eq!(page.levels(), shown, "{x} {y}");
    }
}

#[test]
fn a_page_left_with_the_finger_down_changes_nothing() {
    let ring = UiUpdate::AlarmRinging(Some(Ringing {
        id: "a".into(),
        sound: RingSound::Server,
    }));
    let ways: [Way; 5] = [
        ("back", &|page| page.ui.invoke_back()),
        ("alarm", &|page| refresh(&page.ui, &page.model, &ring)),
        ("night", &|page| {
            shows(&page.ui, &page.model, AmbientView::NightClock);
        }),
        ("off", &|page| {
            shows(&page.ui, &page.model, AmbientView::OffDay);
        }),
        ("finger", &|page| {
            page.ui
                .window()
                .dispatch_event(slint::platform::WindowEvent::PointerExited);
        }),
    ];
    for (name, leave) in ways {
        let page = Shown::new("brightness");
        press(&page.ui, at(15.0, NIGHT_Y));
        move_to(&page.ui, at(11.0, NIGHT_Y));
        page.sent();
        leave(&page);
        page.settle();
        assert_eq!(page.sent(), [END], "{name}");
        assert_eq!(page.model.borrow().brightness_view().night.percent, 15);
        release(&page.ui, at(11.0, NIGHT_Y));
        page.wait(PREVIEW_GAP * 100);
        assert_eq!(page.sent(), [], "{name}");
    }
}

#[test]
fn what_a_full_queue_refuses_is_offered_again_in_order() {
    let page = Shown::new("brightness");
    page.sink.full.set(true);
    press(&page.ui, at(50.0, DAY_Y));
    page.sink.full.set(false);
    page.wait(PREVIEW_GAP);
    assert_eq!(page.sent(), [preview(50)]);
    page.sink.full.set(true);
    release(&page.ui, at(50.0, DAY_Y));
    // The page may be gone before there is room.
    page.ui.invoke_back();
    page.settle();
    page.wait(OFFER_RETRY);
    assert_eq!(page.sent(), []);
    page.sink.full.set(false);
    page.wait(OFFER_RETRY);
    page.wait(OFFER_RETRY);
    assert_eq!(page.sent(), [day(50), END]);
}

#[test]
fn the_switch_asks_to_follow_the_room_and_waits_for_the_device() {
    for (name, asked) in [("brightness", true), ("brightness-follow", false)] {
        let page = Shown::new(name);
        page.sink.full.set(true);
        tap(&page.ui, FOLLOW.0, FOLLOW.1);
        page.sink.full.set(false);
        assert_eq!(page.sent(), []);
        for x in [FOLLOW.0, SWITCH.0] {
            tap(&page.ui, x, FOLLOW.1);
            assert_eq!(
                page.sent(),
                [UiCommand::Setting(SettingChange::FollowRoom(asked))]
            );
            assert_eq!(page.ui.get_brightness().follow_on, !asked);
        }
    }
    let page = Shown::new("brightness-no-sensor");
    page.ui.invoke_brightness_follow();
    assert_eq!(page.sent(), []);
}

#[test]
fn the_knob_moves_the_slider_touched_last() {
    let page = Shown::new("brightness");
    assert!(!page.ui.get_brightness().night_circled);
    page.turn(1);
    assert_eq!((page.levels(), page.sent()), ((85, 15), vec![day(85)]));
    tap(&page.ui, at(15.0, NIGHT_Y).0, NIGHT_Y);
    assert!(page.ui.get_brightness().night_circled);
    page.sent();
    page.turn(-1);
    assert_eq!(page.levels(), (85, 10));
    assert_eq!(
        page.sent(),
        [UiCommand::Setting(SettingChange::NightPercent(10))]
    );
    page.turn(9);
    page.turn(1);
    assert_eq!(page.levels(), (85, 20));
    assert_eq!(page.sent().len(), 1, "nothing past the bound");
}

/// Settings with the page opened from its row, on a device with a knob or without.
fn opened(knob: bool) -> Shown {
    let page = Shown::new("settings-light");
    let view = SettingsView {
        knob,
        ..lit(Language::English)
    };
    refresh(&page.ui, &page.model, &UiUpdate::Settings(view));
    let (x, y) = settings_row(&page.ui, Setting::Brightness);
    tap(&page.ui, x, y);
    page.settle();
    assert_eq!(page.ui.get_page(), Page::Brightness);
    page
}

#[test]
fn the_knob_goes_back_to_the_volume_whatever_closes_the_page() {
    let ring = UiUpdate::AlarmRinging(Some(Ringing {
        id: "a".into(),
        sound: RingSound::Server,
    }));
    let ways: [Way; 4] = [
        ("back", &|page| tap(&page.ui, BACK.0, BACK.1)),
        ("alarm", &|page| refresh(&page.ui, &page.model, &ring)),
        ("night", &|page| {
            shows(&page.ui, &page.model, AmbientView::NightClock);
        }),
        ("menu", &|page| {
            page.ui.invoke_open_menu();
            page.settle();
            page.ui.invoke_choose(Page::NowPlaying);
        }),
    ];
    for (name, leave) in ways {
        let page = opened(true);
        assert_eq!(knob_uses(&page.sink), [true], "{name}");
        leave(&page);
        page.settle();
        assert_eq!(knob_uses(&page.sink), [true, false], "{name}");
        page.sent();
        page.turn(1);
        assert!(!page.sent().contains(&day(85)), "{name}");
    }
}

#[test]
fn the_knob_is_on_the_volume_while_the_menu_is_over_the_page() {
    let page = opened(true);
    page.ui.invoke_open_menu();
    page.settle();
    assert_eq!(page.ui.get_page(), Page::Brightness);
    assert_eq!(knob_uses(&page.sink), [true, false]);
    page.ui.invoke_close_menu();
    page.settle();
    assert_eq!(knob_uses(&page.sink), [true, false, true]);
}

#[test]
fn a_device_without_a_knob_keeps_nothing_of_it() {
    let page = opened(false);
    assert!(knob_uses(&page.sink).is_empty());
    assert_eq!(page.ui.get_brightness().hint, "");
}
