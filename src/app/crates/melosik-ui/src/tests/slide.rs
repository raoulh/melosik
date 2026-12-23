//! The slide between two pages, frame by frame on a clock the test moves.

use super::*;

const SIDE: f32 = 720.0;
const SETTINGS_IN_MENU: (f32, f32) = (360.0, 620.0);
const HEADER_KEY: (f32, f32) = (60.0, 44.0);

fn slide_time(ui: &AppWindow) -> Duration {
    Duration::from_millis(ui.global::<Theme>().get_slide_time().unsigned_abs())
}

fn rest(ui: &AppWindow) -> Vec<slint::Rgb8Pixel> {
    render_capture(ui, 720, 720).unwrap().pixels
}

fn later(ui: &AppWindow, by: Duration) -> Vec<slint::Rgb8Pixel> {
    render::render_after(ui, 720, 720, by).unwrap().pixels
}

/// Where the left edge of `page`, drawn at rest, is found in `shot`.
fn edge(shot: &[slint::Rgb8Pixel], page: &[slint::Rgb8Pixel]) -> i32 {
    let differ = |shift: i32| {
        let columns = shift.max(0)..(720 + shift).min(720);
        let mut wrong = 0_u32;
        for y in (20..700).step_by(12) {
            for x in columns.clone() {
                let at = |x: i32| usize::try_from(y * 720 + x).unwrap();
                wrong += u32::from(shot[at(x)] != page[at(x - shift)]);
            }
        }
        f64::from(wrong) / f64::from(columns.end - columns.start)
    };
    (-520..=520)
        .min_by(|a, b| differ(*a).total_cmp(&differ(*b)))
        .unwrap()
}

/// `left` and `right` side by side, `right` as far as `front` says.
fn assert_side_by_side(
    ui: &AppWindow,
    shot: &[slint::Rgb8Pixel],
    left: &[slint::Rgb8Pixel],
    right: &[slint::Rgb8Pixel],
) {
    let front = ui.get_front();
    assert!((0.3..0.7).contains(&front), "{front}");
    let expected = (SIDE * (1.0 - front)).round() as i32;
    let found = (edge(shot, left) + 720, edge(shot, right));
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
    let settings = rest(&ui);
    let (x, y) = settings_row(5);
    tap(&ui, x, y);
    let language = rest(&ui);
    assert_eq!(ui.get_page(), Page::Language);
    ui.invoke_back();
    assert!(rest(&ui) == settings);

    let part = slide_time(&ui) / 5;
    tap(&ui, x, y);
    assert!(ui.get_sliding());
    assert!(later(&ui, Duration::ZERO) == settings, "nothing jumps");
    assert_side_by_side(&ui, &later(&ui, part), &settings, &language);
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
    let ((x, y), (nx, ny)) = (settings_row(5), settings_row(0));
    let (wx, wy) = settings_row(1);
    tap(&ui, x, y);
    for by in [Duration::ZERO, slide_time(&ui) / 10] {
        later(&ui, by);
        // So early, Settings still covers most of the screen, the point tapped included.
        tap(&ui, x, y);
        tap(&ui, nx, ny);
        tap(&ui, wx, wy);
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
    render::advance_clock(Duration::ZERO);
    assert!(!ui.get_sliding());
    assert_eq!(ui.get_page(), Page::Clock);
    assert_eq!(told.borrow().last(), Some(&Page::Clock));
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
