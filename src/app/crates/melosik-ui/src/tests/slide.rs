//! The slide between two pages, frame by frame on a clock the test moves.

use super::*;

const SIDE: f32 = 720.0;
const SETTINGS_IN_MENU: (f32, f32) = (536.0, 632.0);
const HEADER_KEY: (f32, f32) = (60.0, 44.0);

pub(super) fn slide_time(ui: &AppWindow) -> Duration {
    Duration::from_millis(ui.global::<Theme>().get_slide_time().unsigned_abs())
}

/// Of the window, at scale 1.
pub(super) fn width(ui: &AppWindow) -> f32 {
    ui.window().size().width as f32
}

/// The left edge of the page in front.
pub(super) fn front_x(ui: &AppWindow) -> f32 {
    width(ui) * (1.0 - ui.get_front())
}

pub(super) fn rest(ui: &AppWindow) -> Vec<slint::Rgb8Pixel> {
    let size = ui.window().size();
    let capture = render_capture(ui, size.width, size.height);
    capture.unwrap().pixels
}

pub(super) fn later(ui: &AppWindow, by: Duration) -> Vec<slint::Rgb8Pixel> {
    let size = ui.window().size();
    let capture = render::render_after(ui, size.width, size.height, by);
    capture.unwrap().pixels
}

/// A tap, with the frame shown under the finger: what the slide starts from. A list that scrolls
/// shows the finger after 100 ms.
pub(super) fn tap_seen(ui: &AppWindow, at: (f32, f32)) -> Vec<slint::Rgb8Pixel> {
    press(ui, at);
    let pressed = later(ui, Duration::from_millis(110));
    release(ui, at);
    pressed
}

/// Where the left edge of `page`, drawn at rest, is found in `shot`, both 720 high.
fn edge(shot: &[slint::Rgb8Pixel], page: &[slint::Rgb8Pixel]) -> i32 {
    let mut best = (f64::INFINITY, 0);
    let whole = shot.len() / 720;
    let furthest = whole as i32 * 3 / 4;
    for shift in -furthest..=furthest {
        let width = whole - shift.unsigned_abs() as usize;
        let from = |at: i32| usize::try_from(at.max(0)).unwrap();
        let (in_shot, in_page) = (from(shift), from(-shift));
        let mut wrong = 0;
        for row in (20..700).step_by(12).map(|y| y * whole) {
            let shot = &shot[row + in_shot..][..width];
            let page = &page[row + in_page..][..width];
            wrong += shot.iter().zip(page).filter(|(a, b)| a != b).count();
            // A thousand places to try: a wrong one is left at the first rows that tell it.
            if wrong as f64 / width as f64 >= best.0 {
                break;
            }
        }
        let differ = wrong as f64 / width as f64;
        if differ < best.0 {
            best = (differ, shift);
        }
    }
    best.1
}

/// `left` and `right` side by side, `right` as far as `front` says.
pub(super) fn assert_side_by_side(
    ui: &AppWindow,
    shot: &[slint::Rgb8Pixel],
    left: &[slint::Rgb8Pixel],
    right: &[slint::Rgb8Pixel],
) {
    let front = ui.get_front();
    assert!((0.3..0.7).contains(&front), "{front}");
    let expected = front_x(ui).round() as i32;
    let found = (edge(shot, left) + width(ui) as i32, edge(shot, right));
    assert!((found.0 - expected).abs() <= 1, "{found:?} {expected}");
    assert!((found.1 - expected).abs() <= 1, "{found:?} {expected}");
}

/// The pages told as shown from now on.
fn told(ui: &AppWindow) -> Rc<RefCell<Vec<Page>>> {
    let pages = Rc::new(RefCell::new(Vec::new()));
    let log = pages.clone();
    ui.on_page_shown(move |page| log.borrow_mut().push(page));
    pages
}

#[test]
fn a_page_comes_from_the_right_and_back_sends_it_there() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let (x, y) = settings_row(&ui, Setting::Language);
    let settings = rest(&ui);
    tap(&ui, x, y);
    let language = rest(&ui);
    assert_eq!(ui.get_page(), Page::Language);
    ui.invoke_back();
    assert!(rest(&ui) == settings);

    let part = slide_time(&ui) / 5;
    let pressed = tap_seen(&ui, (x, y));
    assert!(pressed != settings);
    assert!(ui.get_sliding());
    assert!(later(&ui, Duration::ZERO) == pressed, "nothing jumps");
    // The page leaving still carries its lit row.
    assert_side_by_side(&ui, &later(&ui, part), &pressed, &language);
    assert!(rest(&ui) == language);
    assert!(!ui.get_sliding());

    ui.invoke_back();
    assert_eq!(ui.get_page(), Page::Settings);
    assert!(later(&ui, Duration::ZERO) == language, "nothing jumps");
    assert_side_by_side(&ui, &later(&ui, part), &settings, &language);
    assert!(rest(&ui) == settings);
    assert!(!ui.get_sliding());
}

#[test]
fn a_slide_lasts_the_time_of_the_theme_and_tells_the_page_at_its_end() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let told = told(&ui);
    let frame = Duration::from_millis(16);
    ui.invoke_open(Page::Language);
    render::advance_clock(slide_time(&ui) - frame);
    assert!(ui.get_sliding());
    assert!(told.borrow().is_empty());
    render::advance_clock(frame);
    render::advance_clock(frame);
    assert!(!ui.get_sliding());
    assert_eq!(*told.borrow(), [Page::Language]);
}

#[test]
fn back_during_a_slide_turns_it_round_from_where_it_is() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let told = told(&ui);
    let part = slide_time(&ui) / 5;
    ui.invoke_open(Page::Language);
    render::advance_clock(part);
    let at = ui.get_front();
    assert!(at > 0.1 && at < 0.9, "{at}");
    ui.invoke_back();
    assert_eq!(ui.get_page(), Page::Settings);
    assert!(ui.get_sliding());
    assert!((ui.get_front() - at).abs() < 0.01, "{at}");
    render::advance_clock(part);
    let back = ui.get_front();
    assert!(back > 0.0 && back < at, "{at} {back}");
    // Turned round once more, it comes in again from there.
    ui.invoke_open(Page::Language);
    assert!((ui.get_front() - back).abs() < 0.01);
    render::advance_clock(part);
    assert!(ui.get_front() > back);
    ui.invoke_back();
    rest(&ui);
    assert!(!ui.get_sliding());
    assert_eq!(*told.borrow(), [Page::Settings]);
}

#[test]
fn the_page_that_leaves_takes_no_touch() {
    let (ui, _model, sink) = alarms_with_sink("settings");
    let (x, y) = settings_row(&ui, Setting::Language);
    let scroll = ui.get_settings_scroll();
    let others = [Setting::Server, Setting::Waveform].map(|row| settings_row(&ui, row));
    assert_eq!(ui.get_settings_scroll(), scroll, "all on the screen");
    tap(&ui, x, y);
    for by in [Duration::ZERO, slide_time(&ui) / 10] {
        later(&ui, by);
        // So early, Settings still covers most of the screen, the point tapped included.
        tap(&ui, x, y);
        for (x, y) in others {
            tap(&ui, x, y);
        }
        assert_eq!(ui.get_page(), Page::Language);
    }
    assert!(sink.sent.borrow().is_empty());
    rest(&ui);
    assert_eq!(ui.get_page(), Page::Language);
    ui.invoke_back();
    assert_eq!(ui.get_page(), Page::Settings, "opened once");
}

#[test]
fn a_page_asked_during_a_slide_ends_it_and_slides_in() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let told = told(&ui);
    ui.invoke_open(Page::Language);
    render::advance_clock(slide_time(&ui) / 5);
    ui.invoke_open(Page::NightTheme);
    assert_eq!(*told.borrow(), [Page::Language]);
    assert!(ui.get_sliding());
    assert_eq!(ui.get_page_left(), Page::Language);
    assert!(ui.get_front() < 0.01);
    rest(&ui);
    assert_eq!(*told.borrow(), [Page::Language, Page::NightTheme]);
    for page in [Page::Language, Page::Settings] {
        ui.invoke_back();
        assert_eq!(ui.get_page(), page);
        rest(&ui);
    }
}

#[test]
fn an_alarm_that_rings_ends_the_slide() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let told = told(&ui);
    ui.invoke_open(Page::Language);
    render::advance_clock(slide_time(&ui) / 5);
    ui.set_ringing(true);
    render::advance_clock(Duration::ZERO);
    assert!(!ui.get_sliding());
    assert_eq!(*told.borrow(), [Page::Language]);
    ui.invoke_back();
    assert!(!ui.get_sliding(), "nothing slides under the alarm");
    assert_eq!(ui.get_page(), Page::Settings);
    ui.set_ringing(false);
    render::advance_clock(Duration::ZERO);
    ui.invoke_open(Page::Language);
    assert!(ui.get_sliding());
}

#[test]
fn the_night_ends_the_slide_on_the_clock() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let told = told(&ui);
    ui.invoke_open(Page::Language);
    render::advance_clock(slide_time(&ui) / 5);
    ui.set_asleep(true);
    ui.set_at_rest(true);
    render::advance_clock(Duration::ZERO);
    assert!(!ui.get_sliding());
    assert_eq!(ui.get_page(), Page::Clock);
    assert_eq!(told.borrow().last(), Some(&Page::Clock));
}

/// The volume page opened from Settings, at rest, its value moved from 35 to 37 %.
fn moved_volume() -> (AppWindow, Rc<RefCell<Model>>, Rc<Sink>) {
    let (ui, model, sink) = alarms_with_sink("settings");
    let (x, y) = settings_row(&ui, Setting::Volume);
    tap(&ui, x, y);
    rest(&ui);
    tap(&ui, MORE.0, MORE.1);
    assert_eq!(ui.get_alarm_volume().value, "37%");
    (ui, model, sink)
}

pub(super) fn refresh(ui: &AppWindow, model: &RefCell<Model>, update: &melosik_core::UiUpdate) {
    model.borrow_mut().apply(update, Duration::ZERO);
    let wall = &scenes::all()[0].wall;
    present(ui, &model.borrow(), wall, Duration::ZERO);
}

fn assert_sent(sink: &Sink, volumes: &[u8]) {
    let sent: Vec<u8> = asked(sink)
        .iter()
        .map(|action| match action {
            melosik_core::LmsAction::AlarmDefaultVolume(volume) => *volume,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(sent, volumes);
}

#[test]
fn no_key_stays_lit_on_a_page_that_has_slid() {
    let (ui, _model, _sink) = alarms_with_sink("settings");
    let (x, y) = settings_row(&ui, Setting::Language);
    let settings = rest(&ui);
    tap(&ui, x, y);
    let language = later(&ui, slide_time(&ui));
    assert!(language == rest(&ui));
    tap(&ui, BACK.0, BACK.1);
    assert!(later(&ui, slide_time(&ui)) == settings);
}

#[test]
fn the_volume_page_slides_in_filled_with_the_knob() {
    let (ui, _model, sink) = alarms_with_sink("settings");
    let settings = rest(&ui);
    let pressed = tap_seen(&ui, settings_row(&ui, Setting::Volume));
    assert!(ui.get_sliding());
    assert!(later(&ui, Duration::ZERO) == pressed, "nothing jumps");
    assert_eq!(knob_uses(&sink), [true]);
    let coming = later(&ui, slide_time(&ui) / 5);
    let front = ui.get_front();
    let volume = rest(&ui);
    assert!((edge(&coming, &settings) as f32 + SIDE * front).abs() <= 1.5);
    assert!((edge(&coming, &volume) as f32 - SIDE * (1.0 - front)).abs() <= 1.5);
    assert_eq!(knob_uses(&sink), [true]);
}

#[test]
fn the_volume_page_keeps_its_content_until_it_is_out() {
    use melosik_core::UiUpdate;
    let (ui, model, sink) = moved_volume();
    let volume = rest(&ui);
    let shown = ui.get_alarm_volume();
    let pressed = tap_seen(&ui, BACK);
    assert!(pressed != volume);
    assert_eq!(ui.get_page(), Page::Settings);
    assert!(later(&ui, Duration::ZERO) == pressed, "nothing jumps");
    assert_sent(&sink, &[37]);
    assert_eq!(knob_uses(&sink), [true, false]);

    later(&ui, slide_time(&ui) / 5);
    refresh(&ui, &model, &UiUpdate::AlarmDefaultVolume(Some(50)));
    let going = later(&ui, Duration::ZERO);
    let front = ui.get_front();
    assert!(ui.get_sliding() && (0.3..0.7).contains(&front), "{front}");
    let kept = VolumeData {
        knob: false,
        ..shown
    };
    assert_eq!(ui.get_alarm_volume(), kept);
    let settings = rest(&ui);
    assert!((edge(&going, &settings) as f32 + SIDE * front).abs() <= 1.5);
    assert!((edge(&going, &volume) as f32 - SIDE * (1.0 - front)).abs() <= 1.5);

    assert_eq!(ui.get_alarm_volume(), VolumeData::default());
    refresh(&ui, &model, &UiUpdate::AlarmDefaultVolume(Some(50)));
    rest(&ui);
    assert_eq!(ui.get_alarm_volume(), VolumeData::default());
    assert_sent(&sink, &[37]);
    assert_eq!(knob_uses(&sink), [true, false]);
}

#[test]
fn the_volume_keys_that_leave_take_no_touch() {
    let (ui, _model, sink) = moved_volume();
    // A repeat of the value already shown would not show in what is sent.
    let presses = Rc::new(std::cell::Cell::new(0));
    let seen = presses.clone();
    ui.on_volume_press(move |_| seen.set(seen.get() + 1));
    tap(&ui, BACK.0, BACK.1);
    for by in [Duration::ZERO, slide_time(&ui) / 10] {
        later(&ui, by);
        let moved = SIDE * (1.0 - ui.get_front());
        for (x, y) in [LESS, MORE] {
            assert!(x + moved < SIDE);
            tap(&ui, x + moved, y);
            assert_eq!(ui.get_alarm_volume().value, "37%");
        }
        assert!(ui.get_sliding());
    }
    rest(&ui);
    assert_eq!(presses.get(), 0);
    assert_eq!(ui.get_page(), Page::Settings);
    assert_sent(&sink, &[37]);
}

#[test]
fn the_volume_page_opened_again_while_it_leaves_is_live() {
    let (ui, _model, sink) = moved_volume();
    tap(&ui, BACK.0, BACK.1);
    later(&ui, slide_time(&ui) / 5);
    let front = ui.get_front();
    // The part of Settings already in.
    tap(
        &ui,
        SIDE * (1.0 - front) / 2.0,
        settings_row(&ui, Setting::Volume).1,
    );
    assert_eq!(ui.get_page(), Page::AlarmVolume);
    assert!(ui.get_sliding());
    assert!((ui.get_front() - front).abs() < 0.01, "turned round");
    rest(&ui);
    assert_eq!(ui.get_alarm_volume().value, "37%");
    assert_eq!(knob_uses(&sink), [true, false, true]);
    tap(&ui, MORE.0, MORE.1);
    assert_eq!(ui.get_alarm_volume().value, "39%");
    assert_sent(&sink, &[37]);
    tap(&ui, BACK.0, BACK.1);
    rest(&ui);
    assert_sent(&sink, &[37, 39]);
    assert_eq!(knob_uses(&sink), [true, false, true, false]);
}

#[test]
fn back_while_the_volume_page_enters_leaves_it_as_from_rest() {
    let (ui, _model, sink) = alarms_with_sink("settings");
    let (x, y) = settings_row(&ui, Setting::Volume);
    tap(&ui, x, y);
    later(&ui, slide_time(&ui) / 5);
    ui.invoke_back();
    later(&ui, Duration::ZERO);
    assert!(ui.get_sliding());
    assert_eq!(ui.get_alarm_volume().value, "35%");
    assert_eq!(knob_uses(&sink), [true, false]);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::Settings);
    assert_eq!(ui.get_alarm_volume(), VolumeData::default());
    assert_sent(&sink, &[]);
    assert_eq!(knob_uses(&sink), [true, false]);
}

#[test]
fn an_alarm_or_the_night_cuts_the_exit_of_the_volume_page() {
    use melosik_core::{AmbientView, RingSound, Ringing, UiUpdate};
    let ring = UiUpdate::AlarmRinging(Some(Ringing {
        id: "1".into(),
        sound: RingSound::Server,
    }));
    let night = UiUpdate::Ambient(AmbientView::NightClock);
    for (update, page) in [(ring, Page::Settings), (night, Page::Clock)] {
        let (ui, model, sink) = moved_volume();
        tap(&ui, BACK.0, BACK.1);
        later(&ui, slide_time(&ui) / 5);
        assert!(ui.get_sliding());
        refresh(&ui, &model, &update);
        render::advance_clock(Duration::ZERO);
        assert!(!ui.get_sliding());
        assert_eq!(ui.get_page(), page);
        assert_eq!(ui.get_alarm_volume(), VolumeData::default());
        assert_sent(&sink, &[37]);
        assert_eq!(knob_uses(&sink), [true, false]);
    }
}

#[test]
fn the_menu_fades_in_place() {
    let (ui, _model, _sink) = alarms_with_sink("now-playing");
    let page = rest(&ui);
    let part = Duration::from_millis(50);
    tap(&ui, HEADER_KEY.0, HEADER_KEY.1);
    assert!(ui.get_menu_open() && !ui.get_sliding());
    let opening = later(&ui, part);
    let menu = rest(&ui);
    assert!(opening != page && opening != menu);

    ui.invoke_close_menu();
    assert!(!ui.get_sliding());
    let closing = later(&ui, part);
    assert!(closing != page && closing != menu);
    tap(&ui, SETTINGS_IN_MENU.0, SETTINGS_IN_MENU.1);
    assert_eq!(ui.get_page(), Page::NowPlaying, "a menu that fades is gone");
    assert!(rest(&ui) == page);
}

#[test]
fn a_page_chosen_in_the_menu_slides_over_it_and_back_shows_it_again() {
    let (ui, _model, _sink) = alarms_with_sink("now-playing");
    rest(&ui);
    tap(&ui, HEADER_KEY.0, HEADER_KEY.1);
    let menu = rest(&ui);
    let part = slide_time(&ui) / 5;
    tap(&ui, SETTINGS_IN_MENU.0, SETTINGS_IN_MENU.1);
    assert_eq!(ui.get_page(), Page::Settings);
    let coming = later(&ui, part);
    let front = ui.get_front();
    let settings = rest(&ui);
    assert!((edge(&coming, &menu) as f32 + SIDE * front).abs() <= 1.5);
    assert!((edge(&coming, &settings) as f32 - SIDE * (1.0 - front)).abs() <= 1.5);

    ui.invoke_back();
    assert!(ui.get_sliding() && ui.get_menu_open());
    assert_side_by_side(&ui, &later(&ui, part), &menu, &settings);
    assert!(rest(&ui) == menu);
}

#[test]
fn the_menu_over_a_page_that_stays_is_no_visit() {
    let (ui, _model, _sink) = alarms_with_sink("now-playing");
    rest(&ui);
    let told = told(&ui);
    ui.invoke_open_menu();
    rest(&ui);
    ui.invoke_close_menu();
    rest(&ui);
    assert!(told.borrow().is_empty());
}
