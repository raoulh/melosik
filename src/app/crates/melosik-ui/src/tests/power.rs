//! The off view turns into the Clock and back: what shows on the way, what cuts it, what it
//! holds back.

use super::night::{TINTS, shade_of};
use super::wide::WIDE;
use super::*;
use crate::power_motion::follow;
use crate::render::{Area, Partial, advance_clock};
use crate::scenes::battery::{LOW, SILENT, UNSURE, on_battery};
use melosik_core::{
    AlarmDay, BatteryView, NextAlarm, NowPlaying, PlayMode, RingSound, Ringing, Track, UiUpdate,
};
use slint::Rgb8Pixel;

const AT: Duration = Duration::from_secs(1);
/// Each way with its length in milliseconds.
pub(super) const WAYS: [(AmbientView, u64); 2] =
    [(AmbientView::DayClock, 400), (AmbientView::OffDay, 250)];
const MENU: (f32, f32) = (60.0, 44.0);
/// The alarm card and the key of the playing card.
const CARDS: [(f32, f32); 2] = [(180.0, 500.0), (640.0, 560.0)];

const fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn plays(title: &str, power: bool) -> UiUpdate {
    in_mode(PlayMode::Pause, title, power)
}

fn in_mode(mode: PlayMode, title: &str, power: bool) -> UiUpdate {
    UiUpdate::NowPlaying(NowPlaying {
        power: Some(power),
        mode,
        volume: Some(35),
        track: Some(Track {
            title: title.into(),
            artist: "Massive Attack".into(),
            ..Track::default()
        }),
        ..NowPlaying::default()
    })
}

fn rings_at(hour: u8) -> UiUpdate {
    UiUpdate::NextAlarm(Some(NextAlarm {
        hour,
        minute: 0,
        day: AlarmDay::Tomorrow,
        source: "Radio Nova".into(),
        built_in: false,
    }))
}

/// The view a way leaves.
pub(super) fn other(view: AmbientView) -> AmbientView {
    match view {
        AmbientView::DayClock => AmbientView::OffDay,
        _ => AmbientView::DayClock,
    }
}

pub(super) struct Stage {
    pub(super) ui: AppWindow,
    model: Rc<RefCell<Model>>,
    pub(super) sink: Rc<Sink>,
    wall: WallClock,
    screen: Partial,
}

impl Stage {
    /// On the scene `name`, the player seen on.
    fn on(name: &str) -> Self {
        let (ui, model, sink) = alarms_with_sink(name);
        let screen = Partial::new(&ui, 720, 720);
        let mut stage = Self {
            ui,
            model,
            sink,
            wall: scene_named(name).wall,
            screen,
        };
        stage.tell(&[plays("Teardrop", true)]);
        stage.later(2000);
        stage
    }

    /// At rest on `view`, the player seen on before.
    fn new(view: AmbientView, more: &[UiUpdate]) -> Self {
        Self::sized(view, more, None, (720, 720))
    }

    fn sized(
        view: AmbientView,
        more: &[UiUpdate],
        art: Option<scenes::Art>,
        size: (u32, u32),
    ) -> Self {
        Self::shaped(view, more, art, size, false)
    }

    pub(super) fn on_strip(view: AmbientView, more: &[UiUpdate], size: (u32, u32)) -> Self {
        Self::shaped(view, more, None, size, true)
    }

    fn shaped(
        view: AmbientView,
        more: &[UiUpdate],
        art: Option<scenes::Art>,
        (width, height): (u32, u32),
        strip: bool,
    ) -> Self {
        let ui = offscreen_window().unwrap();
        let mut scene = scene_named("clock-day");
        scene.strip = strip;
        scene.art = art;
        scene.model = Model::new(crate::text::Lang::En, "lms");
        scene.model.set_has_cover(art.is_some());
        for update in [plays("Teardrop", true), rings_at(7)].iter().chain(more) {
            scene.model.apply(update, AT);
        }
        show_scene(&ui, &scene, width, height).unwrap();
        let screen = Partial::new(&ui, width, height);
        let model = Rc::new(RefCell::new(scene.model));
        let sink = Rc::new(Sink::default());
        wire_commands(&ui, model.clone(), sink.clone(), || AT);
        let mut stage = Self {
            ui,
            model,
            sink,
            wall: scene.wall,
            screen,
        };
        stage.tell(&[]);
        stage.tell(&[UiUpdate::Ambient(view)]);
        stage.later(2000);
        assert!(!stage.ui.get_powering());
        stage
    }

    pub(super) fn tell(&mut self, updates: &[UiUpdate]) {
        for update in updates {
            self.model.borrow_mut().apply(update, AT);
        }
        let model = self.model.borrow();
        follow(&self.ui, &model, &self.wall, AT);
        present(&self.ui, &model, &self.wall, AT);
        drop(model);
        self.later(0);
    }

    pub(super) fn turn(&mut self, view: AmbientView) {
        self.tell(&[UiUpdate::Ambient(view)]);
    }

    pub(super) fn later(&mut self, by: u64) -> Option<Area> {
        self.screen.frame(ms(by))
    }

    pub(super) fn touch(&mut self, (x, y): (f32, f32)) {
        tap(&self.ui, x, y);
        self.later(0);
    }

    pub(super) fn pixels(&self) -> Vec<Rgb8Pixel> {
        self.screen.pixels.clone()
    }

    /// The pixels of the view once at rest, all drawn again.
    pub(super) fn rest(&self) -> Vec<Rgb8Pixel> {
        self.screen.settled()
    }
}

/// The first pixel wider apart than `by`, to tell where two pictures differ.
pub(super) fn apart(a: &[Rgb8Pixel], b: &[Rgb8Pixel], by: u8, width: u32) -> String {
    let found = (0..a.len()).find(|i| gap(&a[*i..=*i], &b[*i..=*i]) > by);
    found.map_or_else(String::new, |i| {
        let (x, y) = (i % width as usize, i / width as usize);
        format!("at {x},{y}: {:?} and {:?}", a[i], b[i])
    })
}

/// The widest gap between two levels of the same pixel.
fn gap(a: &[Rgb8Pixel], b: &[Rgb8Pixel]) -> u8 {
    let level = |(a, b): (&Rgb8Pixel, &Rgb8Pixel)| {
        let by = [a.r.abs_diff(b.r), a.g.abs_diff(b.g), a.b.abs_diff(b.b)];
        by.into_iter().max().unwrap_or(0)
    };
    a.iter().zip(b).map(level).max().unwrap_or(0)
}

/// Both ways leave the very pixels of the view at rest, and are on those of the other one when
/// they end.
fn ends_on_the_views(name: &str, more: &[UiUpdate], art: Option<scenes::Art>, size: (u32, u32)) {
    ends_as_opened(name, size, |view| Stage::sized(view, more, art, size));
}

pub(super) fn ends_as_opened(name: &str, size: (u32, u32), open: impl Fn(AmbientView) -> Stage) {
    for (view, len) in WAYS {
        let mut stage = open(other(view));
        // The movement has no background but the plain one.
        let backdrop = stage.ui.get_has_backdrop();
        stage.ui.set_has_backdrop(false);
        let before = stage.rest();
        stage.ui.set_has_backdrop(backdrop);
        stage.later(0);
        stage.turn(view);
        assert!(stage.ui.get_powering(), "{name} {view:?}");
        assert_eq!(
            apart(&stage.pixels(), &before, 0, size.0),
            "",
            "{name} {view:?}: start"
        );
        // In two steps: one jump from the first frame redraws rectangles that overlap, and the
        // renderer blends an icon twice where they do.
        stage.later(len - 2);
        stage.later(1);
        assert!(stage.ui.get_power_moves(), "{name} {view:?}");
        let last = stage.pixels();
        stage.later(1);
        assert!(!stage.ui.get_power_moves(), "{name} {view:?}");
        stage.later(1000);
        stage.ui.set_has_backdrop(false);
        let rest = stage.rest();
        assert_eq!(apart(&last, &rest, 4, size.0), "", "{name} {view:?}: end");
        // The view opened by itself, without any movement before.
        let alone = open(view);
        alone.ui.set_has_backdrop(false);
        assert_eq!(
            apart(&rest, &alone.rest(), 0, size.0),
            "",
            "{name} {view:?}: at rest"
        );
    }
}

#[test]
fn each_way_starts_and_ends_on_the_views_at_rest() {
    ends_on_the_views("720", &[], None, (720, 720));
    ends_on_the_views("480", &[], None, (480, 480));
}

#[test]
fn each_way_starts_and_ends_on_the_views_of_a_wider_screen() {
    ends_on_the_views("1280", &[], None, (1280, 400));
}

#[test]
fn each_way_starts_and_ends_on_the_views_with_a_cover() {
    ends_on_the_views("warm", &[], Some(scenes::Art::Warm), (720, 720));
}

#[test]
fn each_way_starts_and_ends_on_the_views_without_an_alarm_nor_a_track() {
    let nothing = NowPlaying {
        power: Some(true),
        ..NowPlaying::default()
    };
    let more = [UiUpdate::NextAlarm(None), UiUpdate::NowPlaying(nothing)];
    ends_on_the_views("nothing", &more, None, (720, 720));
}

fn ends_on_battery(name: &str, battery: BatteryView) {
    ends_on_the_views(name, &[UiUpdate::Battery(Some(battery))], None, (720, 720));
}

#[test]
fn each_way_starts_and_ends_on_the_views_on_battery() {
    ends_on_battery("on battery", on_battery(60));
    ends_on_battery("low", LOW);
}

#[test]
fn each_way_starts_and_ends_on_the_views_with_a_gauge_in_doubt() {
    ends_on_battery("unsure", UNSURE);
    ends_on_battery("silent", SILENT);
}

/// The pill and the low banner lie on the way of the date.
#[test]
fn on_the_way_back_the_date_passes_over_no_word_of_the_battery() {
    for (name, battery) in [
        ("on battery", on_battery(60)),
        ("silent", SILENT),
        ("low", LOW),
    ] {
        let mut with = Stage::new(AmbientView::DayClock, &[UiUpdate::Battery(Some(battery))]);
        let mut without = Stage::new(AmbientView::DayClock, &[]);
        for stage in [&mut with, &mut without] {
            stage.turn(AmbientView::OffDay);
        }
        assert!(with.pixels() != without.pixels(), "{name}: first frame");
        for (step, at) in [(1, 1), (15, 16), (34, 50), (50, 100), (49, 149)] {
            // One clock for both.
            with.later(step);
            without.later(0);
            let (a, b) = (with.pixels(), without.pixels());
            assert!(a == b, "{name}, {at} ms, {}", apart(&a, &b, 0, 720));
        }
    }
}

#[test]
fn a_late_frame_is_the_one_of_its_time() {
    for (view, _) in WAYS {
        let mut stage = Stage::new(other(view), &[]);
        stage.turn(view);
        for _ in 0..10 {
            stage.later(20);
        }
        let steps = stage.pixels();
        let mut stage = Stage::new(other(view), &[]);
        stage.turn(view);
        stage.later(200);
        assert!(stage.ui.get_powering(), "{view:?}");
        assert!(stage.pixels() == steps, "{view:?}");
    }
}

#[test]
fn a_frame_past_the_end_shows_the_view_and_nothing_is_drawn_after() {
    for art in [None, Some(scenes::Art::Warm)] {
        for (view, _) in WAYS {
            let mut stage = Stage::sized(other(view), &[], art, (720, 720));
            stage.turn(view);
            assert!(stage.later(900).is_some(), "{view:?}");
            assert!(!stage.ui.get_powering());
            stage.later(1);
            assert_eq!(stage.later(20), None, "{view:?}");
            assert_eq!(stage.later(1000), None, "{view:?}");
            assert!(stage.pixels() == stage.rest(), "{view:?}");
        }
    }
}

/// The rows and columns of the time: the first band of light rows, away from the keys.
fn time_ink(pixels: &[Rgb8Pixel]) -> (usize, usize, usize, usize) {
    let lit = |y: usize, x: usize| luma(pixels[y * 720 + x]) > 500;
    let row = |y: &usize| (110..610).any(|x| lit(*y, x));
    let top = (0..720).find(row).expect("a time");
    let bottom = (top..720).find(|y| !row(y)).expect("an end");
    let column = |x: &usize| (top..bottom).any(|y| lit(y, *x));
    let left = (0..720).find(column).expect("a side");
    let right = (0..720).rfind(column).expect("a side");
    (top, bottom, left, right)
}

#[test]
fn the_time_shrinks_around_its_centre_without_shaking() {
    let mut stage = Stage::new(AmbientView::OffDay, &[]);
    let (top, bottom, left, right) = time_ink(&stage.pixels());
    let (centre, mut height, mut width) = (left + right, bottom - top, right - left);
    let (mut middle, mut sizes) = (top + bottom, 1);
    stage.turn(AmbientView::DayClock);
    for step in 1..=20 {
        stage.later(20);
        let (top, bottom, left, right) = time_ink(&stage.pixels());
        assert!(centre.abs_diff(left + right) <= 4, "{step}: side to side");
        assert!(top + bottom <= middle + 2, "{step}: goes back down");
        assert!(bottom - top <= height && right - left <= width, "{step}");
        sizes += u32::from(bottom - top < height);
        (middle, height, width) = (top + bottom, bottom - top, right - left);
    }
    assert_eq!(sizes, 5, "each size is seen");
}

#[test]
fn the_background_of_a_cover_comes_in_two_steps_after_the_wake() {
    background_in_two_steps(PlayMode::Pause);
}

#[test]
fn the_background_of_a_cover_that_plays_comes_in_two_steps_too() {
    background_in_two_steps(PlayMode::Play);
}

fn background_in_two_steps(mode: PlayMode) {
    let art = Some(scenes::Art::Warm);
    let more = [in_mode(mode, "Teardrop", true)];
    let mut stage = Stage::sized(AmbientView::OffDay, &more, art, (720, 720));
    // Under the header, between the two cards and below them.
    let ground =
        |stage: &Stage| [720 * 110 + 40, 720 * 710 + 360].map(|at| stage.screen.pixels[at]);
    let plain = ground(&stage);
    stage.turn(AmbientView::DayClock);
    stage.later(399);
    assert_eq!(ground(&stage), plain);
    stage.later(11);
    stage.later(0);
    let half = ground(&stage);
    stage.later(89);
    assert_eq!(ground(&stage), half);
    stage.later(1);
    let full = ground(&stage);
    for at in 0..plain.len() {
        let levels = [plain[at].r, half[at].r, full[at].r];
        assert!(levels.is_sorted() || levels.iter().rev().is_sorted());
        assert!(
            levels[0] != levels[1] && levels[1] != levels[2],
            "{levels:?}"
        );
    }
    assert!(stage.pixels() == stage.rest());
}

#[test]
fn a_wake_at_night_has_the_colors_of_the_day_from_its_first_frame() {
    let day = Stage::new(AmbientView::OffDay, &[]).pixels();
    let mut stage = Stage::new(AmbientView::OffNight, &[]);
    assert!(stage.pixels() != day);
    stage.turn(AmbientView::DayClock);
    assert!(stage.pixels() == day);
}

#[test]
fn the_colors_of_the_night_come_at_the_end_of_the_way_back() {
    let day = Stage::new(AmbientView::OffDay, &[]).pixels();
    let mut stage = Stage::new(AmbientView::DayClock, &[]);
    stage.turn(AmbientView::OffNight);
    stage.later(249);
    assert!(gap(&stage.pixels(), &day) <= 4);
    stage.later(1);
    let of_a_night = |tint: Rgb8Pixel| stage.pixels().iter().all(|p| shade_of(*p, tint));
    assert!(TINTS.into_iter().any(|(_, tint)| of_a_night(tint)));
}

/// All but the place of the low banner of the off view: at night a plain line stands there, since
/// the banner would light the room.
#[test]
fn on_battery_at_night_each_way_has_the_frames_of_the_day() {
    const BANNER: std::ops::Range<usize> = 516 * 720..594 * 720;
    for (name, battery, apart_there) in [("on battery", on_battery(60), false), ("low", LOW, true)]
    {
        let more = [UiUpdate::Battery(Some(battery))];
        let mut day = Stage::new(AmbientView::OffDay, &more);
        let mut night = Stage::new(AmbientView::OffNight, &more);
        let asleep = night.pixels();
        assert!(asleep != day.pixels(), "{name}");
        for (of_day, of_night, len) in [
            (AmbientView::DayClock, AmbientView::DayClock, 400),
            (AmbientView::OffDay, AmbientView::OffNight, 250),
        ] {
            day.turn(of_day);
            night.turn(of_night);
            for (step, at) in [(0, 0), (100, 100), (100, 200), (len - 201, len - 1)] {
                // One clock for both.
                day.later(step);
                night.later(0);
                assert!(night.ui.get_power_moves(), "{name}, {of_night:?}, {at} ms");
                let (a, mut b) = (night.pixels(), day.pixels());
                if apart_there {
                    let line = a[BANNER].iter().any(|p| *p != a[BANNER.start]);
                    let shown = [(true, 0), (true, 100), (false, 249)];
                    let shown = shown.contains(&(of_night == AmbientView::DayClock, at));
                    assert!(line || !shown, "{of_night:?}, {at} ms: no line");
                    b[BANNER].copy_from_slice(&a[BANNER]);
                }
                let apart = apart(&a, &b, 0, 720);
                assert_eq!(apart, "", "{name}, {of_night:?}, {at} ms");
            }
            day.later(1000);
            night.later(0);
        }
        assert_eq!(apart(&night.pixels(), &asleep, 0, 720), "", "{name}: end");
    }
}

/// The Clock is already drawn under the finger, before its whole background.
#[test]
fn a_touch_before_the_whole_background_only_brings_it() {
    let mut acted = Vec::new();
    for (key, place) in [("menu", MENU), ("alarm", CARDS[0]), ("play", CARDS[1])] {
        let art = Some(scenes::Art::Warm);
        let mut stage = Stage::sized(AmbientView::OffDay, &[], art, (720, 720));
        stage.turn(AmbientView::DayClock);
        stage.later(450);
        assert!(stage.ui.get_power_half(), "{key}");
        stage.touch(place);
        let ended = !stage.ui.get_powering();
        stage.later(1000);
        let still = stage.later(1000).is_none() && stage.pixels() == stage.rest();
        let nothing = stage.sink.sent.borrow().is_empty()
            && !stage.ui.get_menu_open()
            && stage.ui.get_page() == Page::Clock;
        if !(ended && still && nothing) {
            acted.push(key);
        }
    }
    assert_eq!(acted, [""; 0]);
}

#[test]
fn a_touch_on_the_way_only_skips_to_the_end() {
    for (view, len) in WAYS {
        for (at, place) in [(0, MENU), (100, CARDS[0]), (len - 1, CARDS[1])] {
            let mut stage = Stage::new(other(view), &[]);
            stage.turn(view);
            stage.later(at);
            stage.touch(place);
            assert!(!stage.ui.get_powering(), "{view:?} at {at}");
            assert_eq!(*stage.sink.sent.borrow(), [], "{view:?} at {at}");
            // The finger lifts off the Clock already back: that is a use of it.
            let uses = usize::from(view == AmbientView::DayClock);
            assert!(stage.sink.touches.get() <= uses, "{view:?} at {at}");
            assert!(!stage.ui.get_menu_open(), "{view:?} at {at}");
            assert_eq!(stage.ui.get_page(), Page::Clock, "{view:?} at {at}");
            let shown = stage.pixels();
            // The key under the finger is drawn again when the pointer leaves it, not lit.
            stage.later(1000);
            assert!(shown == stage.pixels(), "{view:?} at {at}");
            assert_eq!(stage.later(1000), None, "{view:?} at {at}");
            assert!(shown == stage.rest(), "{view:?} at {at}");
        }
    }
}

#[test]
fn the_touch_right_after_the_end_acts_as_usual() {
    let mut stage = Stage::new(AmbientView::OffDay, &[]);
    stage.turn(AmbientView::DayClock);
    stage.later(100);
    stage.touch(MENU);
    stage.touch(MENU);
    assert!(stage.ui.get_menu_open());

    let mut stage = Stage::new(AmbientView::DayClock, &[]);
    stage.turn(AmbientView::OffDay);
    stage.later(100);
    stage.touch(MENU);
    assert_eq!(stage.sink.touches.get(), 0);
    stage.touch(MENU);
    assert_eq!(stage.sink.touches.get(), 1, "it wakes the device");
}

/// The page does not follow a finger that landed before it was there.
#[test]
fn a_finger_that_ends_the_movement_slides_no_page() {
    for (art, at) in [(None, 100), (Some(scenes::Art::Warm), 450)] {
        let mut stage = Stage::sized(AmbientView::OffDay, &[], art, (720, 720));
        stage.turn(AmbientView::DayClock);
        stage.later(at);
        press(&stage.ui, CARDS[1]);
        stage.later(20);
        for x in [500.0, 300.0, 100.0] {
            super::press::move_to(&stage.ui, (x, CARDS[1].1));
            stage.later(20);
        }
        release(&stage.ui, (100.0, CARDS[1].1));
        stage.later(1000);
        assert_eq!(stage.ui.get_page(), Page::Clock, "at {at}");
        assert_eq!(*stage.sink.sent.borrow(), [], "at {at}");
    }
}

/// The finger that asked for the wake lifts during it.
#[test]
fn the_end_of_the_waking_touch_does_not_end_the_movement() {
    let mut stage = Stage::new(AmbientView::OffDay, &[]);
    press(&stage.ui, CARDS[1]);
    stage.turn(AmbientView::DayClock);
    stage.later(100);
    release(&stage.ui, CARDS[1]);
    stage.later(0);
    assert!(stage.ui.get_powering());
    assert_eq!(*stage.sink.sent.borrow(), []);
}

#[test]
fn an_alarm_shows_without_waiting_for_the_end() {
    let ringing = UiUpdate::AlarmRinging(Some(Ringing {
        id: "a".into(),
        sound: RingSound::Server,
    }));
    for size in [(720, 720), (1280, 720), (800, 480)] {
        for (view, _) in WAYS {
            let mut stage = Stage::sized(other(view), &[], None, size);
            stage.turn(view);
            stage.later(100);
            assert!(stage.ui.get_powering(), "{size:?} {view:?}");
            stage.tell(std::slice::from_ref(&ringing));
            assert!(stage.ui.get_ringing(), "{size:?} {view:?}");
            assert!(!stage.ui.get_powering(), "{size:?} {view:?}");
            assert!(stage.pixels() == stage.rest(), "{size:?} {view:?}");
            stage.turn(other(view));
            assert!(!stage.ui.get_powering(), "nothing moves under it");
        }
    }
}

#[test]
fn the_clock_of_the_night_shows_at_once() {
    for (view, _) in WAYS {
        let mut stage = Stage::new(other(view), &[]);
        stage.turn(view);
        stage.later(100);
        stage.turn(AmbientView::NightClock);
        assert!(!stage.ui.get_powering(), "{view:?}");
        assert!(stage.ui.get_asleep(), "{view:?}");
        assert!(stage.pixels() == stage.rest(), "{view:?}");
        stage.turn(other(view));
        assert!(!stage.ui.get_powering(), "nor does it turn into {view:?}");
    }
}

#[test]
fn power_changed_again_on_the_way_shows_its_view_at_once() {
    for (view, _) in WAYS {
        let mut stage = Stage::new(other(view), &[]);
        let before = stage.pixels();
        stage.turn(view);
        stage.later(100);
        assert!(stage.pixels() != before, "{view:?}");
        stage.turn(other(view));
        assert!(!stage.ui.get_powering(), "{view:?}");
        assert!(stage.pixels() == before, "{view:?}");
        stage.turn(view);
        assert!(stage.ui.get_powering(), "{view:?}: the next one moves");
    }
}

#[test]
fn what_arrives_on_the_way_shows_once_it_is_over() {
    for (view, _) in WAYS {
        let mut alone = Stage::new(other(view), &[]);
        alone.turn(view);
        alone.later(150);
        let (on_the_way, at_the_end) = (alone.pixels(), alone.rest());

        let mut stage = Stage::new(other(view), &[]);
        stage.turn(view);
        stage.later(100);
        stage.wall.minute += 1;
        let cover = scenes::Art::Light.covers(cover_sizes(&stage.ui, 720, 720));
        set_cover_pixels(&stage.ui, cover.as_ref());
        stage.model.borrow_mut().set_has_cover(true);
        let news = [
            plays("Angel", true),
            rings_at(8),
            UiUpdate::Battery(Some(on_battery(60))),
        ];
        stage.tell(&news);
        stage.later(50);
        assert!(stage.ui.get_powering(), "{view:?}");
        assert!(stage.pixels() == on_the_way, "{view:?}");
        stage.later(900);
        stage.later(1);
        assert!(stage.pixels() != at_the_end, "{view:?}");
        assert!(stage.pixels() == stage.rest(), "{view:?}");
    }
}

#[test]
fn from_another_page_the_off_view_shows_at_once() {
    let mut stage = Stage::new(AmbientView::DayClock, &[]);
    stage.ui.set_page(Page::NowPlaying);
    stage.later(1000);
    stage.turn(AmbientView::OffDay);
    assert!(stage.ui.get_off() && !stage.ui.get_powering());

    for size in [(720, 720), (800, 480)] {
        for view in [AmbientView::OffDay, AmbientView::OffNight] {
            let mut stage = Stage::sized(AmbientView::DayClock, &[], None, size);
            stage.ui.set_menu_open(true);
            stage.later(1000);
            stage.turn(view);
            assert!(stage.ui.get_off() && !stage.ui.get_powering(), "{view:?}");
            let alone = Stage::sized(view, &[], None, size);
            assert!(stage.rest() == alone.rest(), "{size:?} {view:?}");
        }
    }
}

/// A window made square on the way, then left to its end.
#[test]
fn a_change_of_shape_during_a_movement_ends_on_the_view_of_the_new_one() {
    const TO: (u32, u32) = (600, 600);
    for (view, len) in WAYS {
        let shown = |ui: &AppWindow| {
            ui.set_has_backdrop(false);
            render_capture(ui, TO.0, TO.1).unwrap().pixels
        };
        let mut stage = Stage::sized(other(view), &[], None, (1024, 600));
        stage.turn(view);
        stage.later(len / 2);
        assert!(stage.ui.get_power_moves(), "{view:?}");
        let screen = ScreenInfo {
            width_px: TO.0,
            height_px: TO.1,
            diagonal_mm: None,
        };
        set_screen(&stage.ui, screen, None);
        render_capture(&stage.ui, TO.0, TO.1).unwrap();
        render::advance_clock(ms(2000));
        let turned = shown(&stage.ui);
        assert!(!stage.ui.get_powering(), "{view:?}");
        let alone = Stage::sized(view, &[], None, TO);
        assert_eq!(apart(&turned, &shown(&alone.ui), 0, TO.0), "", "{view:?}");
    }
}

#[test]
fn a_page_open_when_the_player_turns_off_leaves_the_wake_its_movement() {
    for (name, typing) in [
        ("search", false),
        ("search", true),
        ("brightness", false),
        ("night-page", false),
        ("date-time", false),
        ("time-zone", false),
    ] {
        let mut stage = Stage::on(name);
        if typing {
            stage.ui.invoke_search_open("daft".into(), "".into(), 0);
            stage.tell(&[]);
            stage.later(2000);
        }
        assert_ne!(stage.ui.get_page(), Page::Clock, "{name}");
        assert_eq!(stage.ui.get_keyboard().open, typing, "{name}");
        stage.turn(AmbientView::OffDay);
        assert!(stage.ui.get_off() && !stage.ui.get_powering(), "{name}");
        let at_once = stage.rest();

        stage.turn(AmbientView::DayClock);
        assert!(stage.ui.get_powering(), "{name}");
        assert_eq!(apart(&stage.pixels(), &at_once, 0, 720), "", "{name}");
        stage.later(2000);
        assert_eq!(stage.ui.get_page(), Page::Clock, "{name}");
        assert!(!stage.ui.get_keyboard().open, "{name}");
        // The background of a cover is cut on the first frame.
        let backdrop = stage.ui.get_has_backdrop();
        stage.ui.set_has_backdrop(false);
        let clock = stage.rest();
        stage.ui.set_has_backdrop(backdrop);

        stage.turn(AmbientView::OffDay);
        assert!(stage.ui.get_powering(), "{name}");
        assert_eq!(apart(&stage.pixels(), &clock, 0, 720), "", "{name}");
        stage.later(2000);
        assert_eq!(apart(&stage.rest(), &at_once, 0, 720), "", "{name}");
    }
}

#[test]
fn nothing_moves_when_the_app_starts() {
    let scene = scene_named("clock-day");
    for power in [true, false] {
        let ui = offscreen_window().unwrap();
        let mut model = Model::new(crate::text::Lang::En, "lms");
        let mut look = |update: UiUpdate| {
            model.apply(&update, AT);
            follow(&ui, &model, &scene.wall, AT);
            present(&ui, &model, &scene.wall, AT);
            advance_clock(Duration::ZERO);
            ui.get_powering()
        };
        assert!(!look(rings_at(7)));
        if power {
            // The off view first, as when the app starts with what it saved.
            assert!(!look(UiUpdate::Ambient(AmbientView::OffDay)));
        } else {
            // LMS tells that the player was off all along.
            assert!(!look(plays("Teardrop", false)));
            assert!(!look(UiUpdate::Ambient(AmbientView::OffDay)));
        }
    }
}

#[test]
fn each_way_starts_and_ends_on_the_wide_views_at_rest() {
    for size in WIDE {
        ends_on_the_views(&format!("{size:?}"), &[], None, size);
    }
    let warm = Some(scenes::Art::Warm);
    ends_on_the_views("warm", &[], warm, (800, 480));
}

#[test]
fn each_way_starts_and_ends_on_the_wide_views_whatever_the_clock_shows() {
    let snoozed = || {
        UiUpdate::Snoozed(Some(melosik_core::SnoozeEnd {
            hour: 6,
            minute: 50,
        }))
    };
    let battery = |view| UiUpdate::Battery(Some(view));
    let nothing = NowPlaying {
        power: Some(true),
        ..NowPlaying::default()
    };
    for (name, more) in [
        ("on battery", vec![battery(on_battery(60))]),
        ("silent", vec![battery(SILENT)]),
        ("low", vec![battery(LOW)]),
        ("no network", vec![UiUpdate::Network(false)]),
        (
            "nothing",
            vec![UiUpdate::NextAlarm(None), UiUpdate::NowPlaying(nothing)],
        ),
    ] {
        ends_on_the_views(name, &more, None, (800, 480));
    }
    // Without its cards the Clock has nothing to bring in beside the time: only its other end
    // is that of a view, the rest of a snooze coming with the page.
    let size = (800, 480);
    let mut stage = Stage::sized(AmbientView::OffDay, &[snoozed()], None, size);
    let before = stage.rest();
    stage.later(0);
    stage.turn(AmbientView::DayClock);
    assert_eq!(apart(&stage.pixels(), &before, 0, size.0), "", "start");
    stage.later(WAYS[0].1 - 1);
    assert!(stage.ui.get_power_moves());
    let last = time_columns(&stage.pixels(), size);
    stage.later(1);
    assert!(!stage.ui.get_power_moves());
    stage.later(1000);
    let rest = time_columns(&stage.rest(), size);
    let near = last.0.abs_diff(rest.0) <= 2 && last.1.abs_diff(rest.1) <= 2;
    assert!(near, "{last:?} and {rest:?}");
}

/// The lit columns of a band of rows that the time crosses all along, and no text of the cards.
fn time_columns(pixels: &[Rgb8Pixel], (w, h): (u32, u32)) -> (usize, usize) {
    let (w, h) = (w as usize, h as usize);
    let rows = h * 240 / 720..h * 285 / 720;
    let lit = |x: &usize| rows.clone().any(|y| luma(pixels[y * w + x]) > 500);
    let left = (0..w).find(lit).expect("a time");
    (left, (0..w).rfind(lit).expect("a time"))
}

#[test]
fn the_time_goes_to_the_column_of_the_wide_clock_without_coming_back() {
    for size in WIDE {
        for (view, len) in WAYS {
            let mut stage = Stage::sized(other(view), &[], None, size);
            let (left, right) = time_columns(&stage.pixels(), size);
            let mut centre = left + right;
            let start = centre;
            stage.turn(view);
            for step in 1..=len / 20 {
                stage.later(20);
                let (left, right) = time_columns(&stage.pixels(), size);
                let there = left + right;
                // The two halves of a digit do not round alike from one size to the next.
                let back = if view == AmbientView::DayClock {
                    there.saturating_sub(centre)
                } else {
                    centre.saturating_sub(there)
                };
                assert!(back <= 3, "{size:?} {view:?} {step}: {centre} then {there}");
                centre = there;
            }
            let gone = start.abs_diff(centre) as f32 * 720.0 / size.1 as f32;
            assert!((gone - 372.0).abs() < 4.0, "{size:?} {view:?}: {gone}");
        }
    }
}

#[test]
fn a_touch_wakes_the_off_view_of_a_wide_screen() {
    for (width, height) in WIDE {
        let (w, h) = (width as f32, height as f32);
        // Both margins, where the menu key and the cards of the wide Clock are, and the square.
        for place in [
            (4.0, h / 2.0),
            (w - 40.0, h / 2.0),
            (50.0, 30.0),
            (w / 2.0, h / 2.0),
        ] {
            let mut stage = Stage::sized(AmbientView::OffDay, &[], None, (width, height));
            stage.touch(place);
            assert_eq!(stage.sink.touches.get(), 1, "{width} {place:?}");
            assert_eq!(*stage.sink.sent.borrow(), [], "{width} {place:?}");
            stage.turn(AmbientView::DayClock);
            assert!(!stage.ui.get_menu_open(), "{width} {place:?}");
            assert_eq!(stage.ui.get_page(), Page::Clock, "{width} {place:?}");
        }
    }
}
