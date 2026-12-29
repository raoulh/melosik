//! Fingers and knob on the keyboard, and the player renamed with it.

use melosik_core::{
    AmbientView, LmsAction, LmsAnswer, LmsFailure, LmsReply, NightTheme, RingSound, Ringing,
    SettingsView, UiUpdate,
};
use slint::platform::WindowEvent;

use super::slide::{rest, width};
use super::*;
use crate::keyboard::keys::{Key, KeyPage, KeySpot, Spot, Wide};
use crate::keyboard::{FieldKind, Keyboard};

/// Close or Back, at scale 1.
pub(super) const CLOSE: (f32, f32) = (46.0, 44.0);

/// How long the Player row says "Saved".
const SAVED: Duration = Duration::from_secs(4);

pub(super) type Shown = (AppWindow, Rc<RefCell<Model>>, Rc<Sink>);

/// The square and the wide form, both at scale 1.
pub(super) const FORMS: [(u32, u32); 2] = [(720, 720), (1280, 720)];

/// One form after the other: only the window created last is drawn.
pub(super) fn both<T>(opened: fn((u32, u32)) -> T) -> impl Iterator<Item = T> {
    FORMS.into_iter().map(opened)
}

/// The name page reached from Settings, as a finger does it.
pub(super) fn opened(size: (u32, u32)) -> Shown {
    keyboard_in("settings", size)
}

/// The same from a scene of the Settings page.
pub(super) fn keyboard_in(scene: &str, size: (u32, u32)) -> Shown {
    let (ui, model, sink) = alarms_at(size, scene);
    let (x, y) = settings_row(&ui, Setting::Player);
    tap(&ui, x, y);
    rest(&ui);
    assert_eq!(ui.get_page(), Page::PlayerName);
    (ui, model, sink)
}

/// The middle, at scale 1, of a key of `page`.
pub(super) fn middle(ui: &AppWindow, page: KeyPage, key: &KeySpot) -> (f32, f32) {
    if ui.get_wide() {
        let (top, step, high) = if ui.get_keyboard().search {
            (282.0, 106.0, 100.0)
        } else {
            (262.0, 112.0, 104.0)
        };
        let window = ui.window().size();
        let half = (720.0 * window.width as f32 / window.height as f32 - 8.0) / 20.0;
        let Wide { row, at, span } = key.wide;
        return (
            4.0 + half * f32::from(at) + (half * f32::from(span) - 4.0) / 2.0,
            top + step * f32::from(row) + high / 2.0,
        );
    }
    let (cell_w, cell_h) = match page {
        KeyPage::Letters => (144.0, 90.0),
        KeyPage::Digits | KeyPage::Signs => (103.0, 134.0),
        KeyPage::Pad => (180.0, 134.0),
    };
    let cell = |at: u8, count: u8| f32::from(at) + f32::from(count) / 2.0;
    match (key.spot, page) {
        (
            Spot::Grid {
                col,
                row,
                cols,
                rows,
            },
            _,
        ) => (cell_w * cell(col, cols), 91.0 + cell_h * cell(row, rows)),
        (Spot::First, KeyPage::Letters) => (72.0, 676.0),
        (Spot::First, _) => (58.0, 676.0),
        (Spot::Second, _) => (174.0, 676.0),
        (Spot::Space, KeyPage::Letters) => (322.0, 676.0),
        (Spot::Space, KeyPage::Pad) => (270.0, 676.0),
        (Spot::Space, _) => (306.0, 676.0),
        (Spot::Delete, _) => (440.0, 676.0),
        (Spot::Send, KeyPage::Pad) => (630.0, 607.0),
        (Spot::Send, _) => (610.0, 676.0),
    }
}

/// The middle, at scale 1, of a key of the page of keys shown.
pub(super) fn letter_key(ui: &AppWindow, model: &RefCell<Model>, key: Key) -> (f32, f32) {
    let model = model.borrow();
    let keyboard = model.keyboard().unwrap();
    let keys = keyboard.keys(model.lang());
    let key = keys.iter().find(|k| k.key == key).unwrap();
    middle(ui, keyboard.page(), key)
}

pub(super) fn hit(ui: &AppWindow, model: &RefCell<Model>, key: Key) {
    let (x, y) = letter_key(ui, model, key);
    tap(ui, x, y);
}

/// Letters tapped one after the other, no frame drawn between two.
pub(super) fn type_in(ui: &AppWindow, model: &RefCell<Model>, text: &str) {
    for c in text.chars() {
        hit(ui, model, Key::Char(c));
    }
}

pub(super) fn clear(ui: &AppWindow, model: &RefCell<Model>) {
    while !text(model).is_empty() {
        hit(ui, model, Key::Delete);
    }
}

pub(super) fn text(model: &RefCell<Model>) -> String {
    let model = model.borrow();
    let mut shown = String::new();
    if let Some(keyboard) = model.keyboard() {
        shown.push_str(keyboard.field().text());
    }
    shown
}

/// Shows the model anew, as after any change of the window.
pub(super) fn apply_nothing(ui: &AppWindow, model: &RefCell<Model>) {
    let scene = &scenes::all()[0];
    present(ui, &model.borrow(), &scene.wall, scene.at);
}

pub(super) fn apply(ui: &AppWindow, model: &RefCell<Model>, update: &UiUpdate, at: Duration) {
    model.borrow_mut().apply(update, at);
    present(ui, &model.borrow(), &scenes::all()[0].wall, at);
    rest(ui);
}

fn answer(
    ui: &AppWindow,
    model: &RefCell<Model>,
    sink: &Sink,
    result: Result<LmsReply, LmsFailure>,
    at: Duration,
) {
    let ticket = sink
        .sent
        .borrow()
        .iter()
        .rev()
        .find_map(|c| match c {
            UiCommand::Lms(request) => Some(request.ticket),
            _ => None,
        })
        .expect("a request");
    apply(
        ui,
        model,
        &UiUpdate::Answer(LmsAnswer { ticket, result }),
        at,
    );
}

pub(super) fn caret(ui: &AppWindow) -> f32 {
    ui.get_keyboard_field().caret_x
}

#[test]
fn the_player_row_opens_the_keyboard_on_the_current_name() {
    for (ui, model, _sink) in both(opened) {
        assert!(ui.get_keyboard().open);
        assert_eq!(text(&model), "Kitchen");
        assert_eq!(ui.get_keyboard_field().first, "Kitchen");
        assert!(caret(&ui) > 0.0, "the cursor is at the end");
    }
}

#[test]
fn quick_taps_give_their_letters_in_order() {
    for (ui, model, _sink) in both(opened) {
        clear(&ui, &model);
        assert_eq!(ui.get_keyboard().placeholder, "Player name");
        type_in(&ui, &model, "loft");
        hit(&ui, &model, Key::Char(' '));
        hit(&ui, &model, Key::Shift);
        type_in(&ui, &model, "ab");
        assert_eq!(text(&model), "loft Ab");
        assert_eq!(ui.get_keyboard_field().first, "loft Ab");
    }
}

#[test]
fn a_tap_under_the_popup_of_the_previous_key_types() {
    for (ui, model, _sink) in both(opened) {
        clear(&ui, &model);
        let first = letter_key(&ui, &model, Key::Char('g'));
        // The popup of this key covers the one above it.
        let above = letter_key(&ui, &model, Key::Char('t'));
        press(&ui, first);
        rest(&ui);
        release(&ui, first);
        press(&ui, above);
        release(&ui, above);
        assert_eq!(text(&model), "gt");
    }
}

#[test]
fn a_letter_is_typed_when_the_finger_lands() {
    for (ui, model, _sink) in both(opened) {
        clear(&ui, &model);
        let at = letter_key(&ui, &model, Key::Char('q'));
        press(&ui, at);
        assert_eq!(text(&model), "q");
        release(&ui, at);
        assert_eq!(text(&model), "q");
    }
}

#[test]
fn the_popup_goes_away_after_the_finger() {
    for (ui, model, _sink) in both(opened) {
        let at = letter_key(&ui, &model, Key::Char('n'));
        let middle = |ui: &AppWindow| {
            let shot = rest(ui);
            // The corner side of the popup, above the key and clear of its letter.
            let (x, y) = (at.0 as usize - 80, at.1 as usize - 60);
            luma(shot[y * width(ui) as usize + x])
        };
        let before = middle(&ui);
        press(&ui, at);
        let during = middle(&ui);
        assert!(during > 3 * 200, "{during}");
        release(&ui, at);
        ui.window().dispatch_event(WindowEvent::PointerExited);
        // The timer starts when the event loop turns, not in the release itself.
        render::advance_clock(Duration::ZERO);
        render::advance_clock(Duration::from_millis(200));
        assert_eq!(middle(&ui), before);
    }
}

#[test]
fn a_key_redraws_itself_its_popup_and_the_field_only() {
    for (ui, model, _sink) in both(opened) {
        let at = letter_key(&ui, &model, Key::Char('h'));
        let drawn = [
            render::damage(|| press(&ui, at)),
            render::damage(|| {
                release(&ui, at);
                ui.window().dispatch_event(WindowEvent::PointerExited);
                render::advance_clock(Duration::ZERO);
            }),
            render::damage(|| render::advance_clock(Duration::from_millis(200))),
        ];
        assert!(!drawn[0].is_empty() && !drawn[2].is_empty(), "{drawn:?}");
        // Wider than the key and kept on the screen.
        let popup = (at.0 as i32 - 100).clamp(0, width(&ui) as i32 - 200);
        // The count of letters has its own line on a wide screen, and may share an area with the
        // popup: only so many of them are kept apart.
        let (field, half_key) = if ui.get_wide() { (134, 52) } else { (90, 44) };
        let joined = if ui.get_wide() {
            width(&ui) as i32 - 24
        } else {
            0
        };
        for (step, areas) in drawn.iter().enumerate() {
            for &(x, y, w, h) in areas {
                let in_field = y + h <= field;
                let near_key = y >= at.1 as i32 - half_key - 146
                    && y + h <= at.1 as i32 + half_key + 4
                    && x >= popup
                    && x + w <= popup + 200;
                let with_count = y >= 100
                    && y + h <= at.1 as i32 + half_key + 4
                    && x >= popup
                    && x + w <= joined;
                assert!(in_field || near_key || with_count, "step {step}: {areas:?}");
            }
        }
    }
}

/// None of them redraws the whole page: neither the top edge nor the bottom row of keys, which a
/// change of case leaves alone.
fn assert_not_whole(ui: &AppWindow, areas: &[(i32, i32, i32, i32)]) {
    let bottom_row = if ui.get_wide() { 598 } else { 632 };
    assert!(!areas.is_empty());
    for &(_, y, _, h) in areas {
        assert!(y > 0 && y + h <= bottom_row, "{areas:?}");
    }
}

#[test]
fn a_letter_after_shift_redraws_the_keys_but_not_the_whole_page() {
    for (ui, model, _sink) in both(opened) {
        let shift = render::damage(|| hit(&ui, &model, Key::Shift));
        assert_eq!(ui.get_keyboard_keys().row_data(0).unwrap().label, "Q");
        assert_not_whole(&ui, &shift);
        let letter = render::damage(|| hit(&ui, &model, Key::Char('q')));
        assert_eq!(ui.get_keyboard_keys().row_data(0).unwrap().label, "q");
        assert_eq!(text(&model), "KitchenQ");
        assert_not_whole(&ui, &letter);
    }
}

#[test]
fn a_cursor_move_redraws_the_field_only() {
    for (ui, model, _sink) in both(opened) {
        // Not `apply`: it draws, and nothing would be left to measure.
        let areas = render::damage(|| {
            model
                .borrow_mut()
                .apply(&UiUpdate::Knob(-3), Duration::ZERO);
            present(&ui, &model.borrow(), &scenes::all()[0].wall, Duration::ZERO);
        });
        assert!(!areas.is_empty());
        // Down to the count of letters, on a wide screen.
        let bottom = if ui.get_wide() { 134 } else { 92 };
        assert!(
            areas.iter().all(|&(_, y, _, h)| y + h <= bottom),
            "{areas:?}"
        );
    }
}

#[test]
fn a_tap_in_the_field_places_the_cursor() {
    for (ui, model, _sink) in both(opened) {
        let end = caret(&ui);
        let start = if ui.get_wide() { 134.0 } else { 106.0 };
        tap(&ui, start, 44.0);
        assert_eq!(caret(&ui), 0.0);
        type_in(&ui, &model, "a");
        assert_eq!(text(&model), "aKitchen");
        tap(&ui, 600.0, 44.0);
        assert!(caret(&ui) > end);
    }
}

#[test]
fn the_knob_moves_the_cursor_and_leaves_the_volume() {
    for (ui, model, sink) in both(opened) {
        assert_eq!(knob_uses(&sink), [true]);
        let end = caret(&ui);
        apply(&ui, &model, &UiUpdate::Knob(-3), Duration::ZERO);
        assert!(caret(&ui) < end);
        type_in(&ui, &model, "s");
        assert_eq!(text(&model), "Kitcshen");
        apply(&ui, &model, &UiUpdate::Knob(99), Duration::ZERO);
        type_in(&ui, &model, "s");
        assert_eq!(text(&model), "Kitcshens");
        assert!(asked(&sink).is_empty());
        tap(&ui, CLOSE.0, CLOSE.1);
        rest(&ui);
        assert_eq!(knob_uses(&sink), [true, false]);
    }
}

/// The two pages are never open together: were a preview left behind, the keyboard still wins.
#[test]
fn the_keyboard_takes_the_knob_before_a_preview() {
    for (ui, model, _sink) in both(opened) {
        model.borrow_mut().preview_open(NightTheme::White);
        let end = caret(&ui);
        apply(&ui, &model, &UiUpdate::Knob(-3), Duration::ZERO);
        assert!(caret(&ui) < end);
        let preview = model.borrow().preview_view().unwrap();
        assert_eq!(preview.theme, crate::NightTint::White);
    }
}

#[test]
fn the_knob_is_given_back_while_an_alarm_rings_over_the_keyboard() {
    for (ui, model, sink) in both(opened) {
        let ringing = Ringing {
            id: "e1".into(),
            sound: RingSound::Server,
        };
        let ring = |on: bool| UiUpdate::AlarmRinging(on.then(|| ringing.clone()));
        apply(&ui, &model, &ring(true), Duration::ZERO);
        assert_eq!(knob_uses(&sink), [true, false]);
        apply(&ui, &model, &ring(false), Duration::ZERO);
        assert_eq!(knob_uses(&sink), [true, false, true]);
        assert_eq!(text(&model), "Kitchen");
    }
}

#[test]
fn the_night_clock_closes_the_keyboard_and_gives_the_knob_back() {
    for (ui, model, sink) in both(opened) {
        type_in(&ui, &model, "x");
        for ambient in [AmbientView::NightClock, AmbientView::Awake] {
            let night = UiUpdate::Ambient(ambient);
            apply(&ui, &model, &night, Duration::ZERO);
            assert_eq!(knob_uses(&sink), [true, false]);
            assert_eq!(ui.get_page(), Page::Clock);
            assert!(model.borrow().keyboard().is_none());
        }
        assert!(asked(&sink).is_empty());
    }
}

#[test]
fn close_drops_what_was_typed() {
    for (ui, model, sink) in both(opened) {
        type_in(&ui, &model, "x");
        tap(&ui, CLOSE.0, CLOSE.1);
        rest(&ui);
        assert_eq!(ui.get_page(), Page::Settings);
        assert!(!ui.get_keyboard().open);
        assert!(asked(&sink).is_empty());
        let (x, y) = settings_row(&ui, Setting::Player);
        tap(&ui, x, y);
        rest(&ui);
        assert_eq!(text(&model), "Kitchen");
    }
}

#[test]
fn nothing_typed_stays_in_the_width_cache() {
    for size in FORMS {
        let kept = keyboard_screen::kept_texts;
        let (ui, model, _sink) = opened(size);
        type_in(&ui, &model, "xyz");
        assert!(!kept().is_empty());
        assert!(
            kept().iter().all(|t| t.chars().count() == 1),
            "{:?}",
            kept()
        );
        tap(&ui, CLOSE.0, CLOSE.1);
        rest(&ui);
        assert!(kept().is_empty(), "{:?}", kept());

        let mut password = Keyboard::new(FieldKind::Password, "Secret-7");
        password.toggle_reveal();
        keyboard_screen::show_keyboard(&ui, Some(&password), "", Lang::En);
        assert!(!kept().is_empty());
        keyboard_screen::show_keyboard(&ui, None, "", Lang::En);
        assert!(kept().is_empty(), "{:?}", kept());
    }
}

#[test]
fn a_saved_name_comes_back_to_settings_and_says_so_for_a_while() {
    for (ui, model, sink) in both(opened) {
        clear(&ui, &model);
        type_in(&ui, &model, "attic");
        hit(&ui, &model, Key::Send);
        rest(&ui);
        assert_eq!(asked(&sink), [LmsAction::Rename("attic".into())]);
        assert_eq!(ui.get_player_name().text, "Saving…");
        assert_eq!(knob_uses(&sink), [true, false]);

        let at = Duration::from_secs(100);
        answer(&ui, &model, &sink, Ok(LmsReply::Done), at);
        assert_eq!(ui.get_page(), Page::Settings);
        let row = |at| model.borrow().settings_view(at).player_sub;
        assert_eq!(row(at), "attic · Saved");
        assert_eq!(next_hide(&model.borrow(), at), Some(at + SAVED));
        let named = SettingsView {
            language: Language::English,
            waveform: true,
            player_name: "attic".into(),
            player_locked: false,
            server: None,
            server_locked: false,
            network_chosen: true,
            not_kept: None,
            night_theme: NightTheme::Amber,
            turn_off_when_idle: Default::default(),
            ..SettingsView::default()
        };
        apply(&ui, &model, &UiUpdate::Settings(named), at);
        assert_eq!(ui.get_settings().player_sub, "attic · Saved");
        let later = at + SAVED;
        present(&ui, &model.borrow(), &scenes::all()[0].wall, later);
        assert_eq!(ui.get_settings().player_sub, "attic");
        assert_eq!(next_hide(&model.borrow(), later), None);
    }
}

#[test]
fn a_name_the_server_did_not_take_says_where_it_is_kept() {
    for (ui, model, sink) in both(opened) {
        hit(&ui, &model, Key::Send);
        let failure = Err(LmsFailure::NotConnected);
        answer(&ui, &model, &sink, failure, Duration::ZERO);
        let shown = ui.get_player_name();
        assert_eq!(shown.stage, NameStage::Local);
        assert_eq!(shown.text, "Saved on this player only");
        assert_eq!(ui.get_page(), Page::PlayerName);
        tap(&ui, CLOSE.0, CLOSE.1);
        assert_eq!(ui.get_page(), Page::Settings);
    }
}

#[test]
fn a_full_queue_keeps_the_name_on_the_player() {
    for (ui, model, sink) in both(opened) {
        sink.full.set(true);
        hit(&ui, &model, Key::Send);
        assert_eq!(ui.get_player_name().stage, NameStage::Local);
    }
}

#[test]
fn an_answer_after_the_page_was_left_changes_nothing() {
    for (ui, model, sink) in both(opened) {
        hit(&ui, &model, Key::Send);
        rest(&ui);
        tap(&ui, CLOSE.0, CLOSE.1);
        rest(&ui);
        assert_eq!(ui.get_page(), Page::Settings);
        answer(&ui, &model, &sink, Ok(LmsReply::Done), Duration::ZERO);
        assert_eq!(ui.get_page(), Page::Settings);
        assert_eq!(ui.get_settings().player_sub, "Kitchen");
    }
}

#[test]
fn a_fixed_name_opens_no_keyboard() {
    for size in FORMS {
        let (ui, _model, sink) = alarms_at(size, "settings-name-fixed");
        assert!(ui.get_settings().player_locked);
        let (x, y) = settings_row(&ui, Setting::Player);
        tap(&ui, x, y);
        rest(&ui);
        assert_eq!(ui.get_page(), Page::PlayerName);
        assert!(!ui.get_keyboard().open);
        assert_eq!(ui.get_player_name().text, "Kitchen");
        assert!(sink.sent.borrow().is_empty());
    }
}

#[test]
fn letters_the_keyboard_lacks_are_shown_and_can_be_edited() {
    for size in FORMS {
        let (ui, model, _sink) = alarms_at(size, "name-fr");
        assert_eq!(ui.get_keyboard_field().first, "Chambre d'été");
        hit(&ui, &model, Key::Delete);
        type_in(&ui, &model, "e");
        assert_eq!(ui.get_keyboard_field().first, "Chambre d'éte");
    }
}

#[test]
fn an_empty_name_cannot_be_saved() {
    for (ui, model, sink) in both(opened) {
        clear(&ui, &model);
        hit(&ui, &model, Key::Send);
        assert!(asked(&sink).is_empty());
        assert!(ui.get_keyboard().open);
    }
}

fn send_key(ui: &AppWindow) -> KeyData {
    let keys = ui.get_keyboard_keys();
    keys.iter().find(|k| k.tone == KeyTone::Main).unwrap()
}

#[test]
fn a_password_is_masked_until_the_eye_key() {
    let ui = offscreen_window().unwrap();
    let mut keyboard = Keyboard::new(FieldKind::Password, "Secret-7");
    let show = |k: &Keyboard| keyboard_screen::show_keyboard(&ui, Some(k), "", Lang::En);
    show(&keyboard);
    assert!(ui.get_keyboard().eye);
    let field = ui.get_keyboard_field();
    assert_eq!(
        (field.first.as_str(), field.count, field.limit),
        ("••••••••", 8, 63)
    );
    let counter = ui.global::<KeyboardCounter>();
    let shown = |wide| counter.invoke_text(field.count, field.limit, wide);
    assert_eq!((&*shown(false), &*shown(true)), ("8/63", "8 / 63"));
    let send = send_key(&ui);
    assert_eq!((send.label.as_str(), send.off), ("Connect", false));
    keyboard.toggle_reveal();
    keyboard.press(Key::Delete);
    show(&keyboard);
    assert_eq!(ui.get_keyboard_field().first, "Secret-");
    assert!(send_key(&ui).off);
}

#[test]
fn an_address_starts_on_the_pad_and_shows_its_error() {
    let ui = offscreen_window().unwrap();
    let mut keyboard = Keyboard::new(FieldKind::Address, "");
    let show = |k: &Keyboard| keyboard_screen::show_keyboard(&ui, Some(k), "", Lang::En);
    show(&keyboard);
    assert_eq!(ui.get_keyboard().grid, KeyGrid::Pad);
    assert!(ui.get_keyboard_keys().iter().any(|k| k.label == ":9000"));
    for c in "1.2.3.400".chars() {
        keyboard.press(Key::Char(c));
    }
    assert_eq!(keyboard.press(Key::Send), None);
    show(&keyboard);
    assert_eq!(ui.get_keyboard_field().error, "Not a valid address");
    keyboard.press(Key::Page(KeyPage::Letters));
    keyboard.press(Key::Delete);
    show(&keyboard);
    assert_eq!(ui.get_keyboard().grid, KeyGrid::Letters);
    assert_eq!(ui.get_keyboard_field().error, "");
}

#[test]
fn a_key_held_in_a_scene_leaves_the_next_one_alone() {
    for (w, h) in FORMS {
        let capture = |ui: &AppWindow, name| {
            show_scene(ui, &scene_named(name), w, h).unwrap();
            render_capture(ui, w, h).unwrap().pixels
        };
        let alone = capture(&offscreen_window().unwrap(), "password-masked");
        let ui = offscreen_window().unwrap();
        capture(&ui, "password-key");
        assert!(capture(&ui, "password-masked") == alone);
    }
}

#[test]
fn the_caret_follows_the_size_of_the_screen() {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("name");
    let at = |w, h| {
        show_scene(&ui, &scene, w, h).unwrap();
        render_capture(&ui, w, h).unwrap();
        present(&ui, &scene.model, &scene.wall, scene.at);
        caret(&ui)
    };
    // Each advance of the seven letters of "Kitchen" is rounded to a pixel at both sizes.
    let rounding = 7.0 * 0.5 * (1.0 + 2.25);
    for (narrow, broad) in [(480, 1080), (800, 1920)] {
        let (small, large) = (at(narrow, 480), at(broad, 1080));
        assert!((large - 2.25 * small).abs() <= rounding, "{small} {large}");
    }
}

#[test]
fn a_touch_without_a_keyboard_does_nothing() {
    let (ui, _model, sink) = alarms_with_sink("settings");
    ui.invoke_keyboard_typed(0);
    ui.invoke_keyboard_typed(-1);
    ui.invoke_keyboard_reveal();
    ui.invoke_keyboard_place(0, 10.0);
    assert!(sink.sent.borrow().is_empty());
}
