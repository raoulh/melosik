//! Shows the keyboard of the model and brings its touches back.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model as _, ModelRc, SharedString, VecModel};

use crate::keyboard::keys::{Key, KeyPage, KeySpot, Spot, WIDE_COLS};
use crate::keyboard::{FieldKind, Keyboard};
use crate::network_screen::{self, NetworkSink};
use crate::server_screen::ServerSink;
use crate::text::{Label, Lang};
use crate::view::Model;
use crate::{
    AppWindow, ConfirmData, FieldData, KeyData, KeyGrid, KeyIcon, KeyPlace, KeyTone, KeyboardData,
    NameData, NetworkData, Page, ServerData, Theme, kept_rows,
};

thread_local! {
    /// The widths of single characters at one scale and in one form: measuring them all again at each key is
    /// felt while typing a long password. Nothing longer goes in, and it is emptied with the
    /// page: a password must not outlive it.
    static WIDTHS: RefCell<((f32, bool), HashMap<String, f32>)> = RefCell::default();
}

fn width_of(ui: &AppWindow, text: &str) -> f32 {
    if text.chars().nth(1).is_some() {
        return ui.invoke_text_width(text.into());
    }
    let theme = ui.global::<Theme>();
    let form = (theme.get_scale(), theme.get_strip());
    WIDTHS.with_borrow_mut(|(at, widths)| {
        if *at != form {
            *at = form;
            widths.clear();
        }
        if let Some(width) = widths.get(text) {
            return *width;
        }
        let width = ui.invoke_text_width(text.into());
        widths.insert(text.to_owned(), width);
        width
    })
}

fn forget_widths() {
    WIDTHS.with_borrow_mut(|(_, widths)| widths.clear());
}

#[cfg(test)]
pub(crate) fn kept_texts() -> Vec<String> {
    WIDTHS.with_borrow(|(_, widths)| widths.keys().cloned().collect())
}

fn page_label(page: KeyPage) -> &'static str {
    match page {
        KeyPage::Letters => "abc",
        KeyPage::Digits | KeyPage::Pad => "123",
        KeyPage::Signs => "#+=",
    }
}

fn key_view(spot: &KeySpot, keyboard: &Keyboard, lang: Lang) -> KeyData {
    let (label, icon, tone) = match spot.key {
        Key::Char(' ') => (
            lang.label(Label::Space).to_owned(),
            KeyIcon::None,
            KeyTone::Plain,
        ),
        Key::Char(c) if keyboard.shift() => (
            c.to_ascii_uppercase().to_string(),
            KeyIcon::None,
            KeyTone::Plain,
        ),
        Key::Char(c) => (c.to_string(), KeyIcon::None, KeyTone::Plain),
        Key::Shift => (String::new(), KeyIcon::Shift, KeyTone::Function),
        Key::Delete => (String::new(), KeyIcon::Delete, KeyTone::Function),
        Key::Page(page) => (
            page_label(page).to_owned(),
            KeyIcon::None,
            KeyTone::Function,
        ),
        Key::Port => (
            format!(":{}", crate::keyboard::address::DEFAULT_PORT),
            KeyIcon::None,
            KeyTone::Function,
        ),
        Key::Send => (
            lang.label(match keyboard.kind() {
                FieldKind::Name | FieldKind::Playlist => Label::Save,
                FieldKind::Password | FieldKind::Address => Label::Connect,
                FieldKind::Search { .. } => Label::Search,
            })
            .to_owned(),
            KeyIcon::None,
            KeyTone::Main,
        ),
    };
    let mut data = KeyData {
        label: label.into(),
        icon,
        tone,
        on: spot.key == Key::Shift && keyboard.shift(),
        off: spot.key == Key::Send && !keyboard.can_send(),
        wide_row: spot.wide.row.into(),
        wide_at: spot.wide.at.into(),
        wide_span: spot.wide.span.into(),
        strip_row: spot.strip.row.into(),
        strip_at: spot.strip.at.into(),
        strip_span: spot.strip.span.into(),
        ..Default::default()
    };
    data.place = match spot.spot {
        Spot::Grid {
            col,
            row,
            cols,
            rows,
        } => {
            data.col = col.into();
            data.row = row.into();
            data.cols = cols.into();
            data.rows = rows.into();
            KeyPlace::Grid
        }
        Spot::First => KeyPlace::First,
        Spot::Second => KeyPlace::Second,
        Spot::Space => KeyPlace::Space,
        Spot::Delete => KeyPlace::Delete,
        Spot::Send => KeyPlace::Send,
    };
    data
}

fn reason(keyboard: &Keyboard, lang: Lang) -> SharedString {
    keyboard
        .refused()
        .then_some(Label::BadAddress)
        .or(keyboard.note())
        .map(|label| lang.label(label).into())
        .unwrap_or_default()
}

/// The room for a line of text, which `reason` takes the end of, except on a strip, where it is
/// under the keys.
fn line_room(ui: &AppWindow, reason: &str) -> f32 {
    let room = ui.get_keyboard_line_w();
    if reason.is_empty() || ui.global::<Theme>().get_strip() {
        return room;
    }
    room - width_of(ui, reason) - ui.global::<Theme>().get_kb_field_pad()
}

pub(crate) fn show_keyboard(
    ui: &AppWindow,
    keyboard: Option<&Keyboard>,
    placeholder: &str,
    lang: Lang,
) {
    let Some(keyboard) = keyboard else {
        forget_widths();
        ui.set_keyboard(KeyboardData::default());
        ui.set_keyboard_field(FieldData::default());
        return;
    };
    ui.set_keyboard(KeyboardData {
        open: true,
        grid: match keyboard.page() {
            KeyPage::Letters => KeyGrid::Letters,
            KeyPage::Digits | KeyPage::Signs => KeyGrid::Signs,
            KeyPage::Pad => KeyGrid::Pad,
        },
        placeholder: placeholder.into(),
        eye: keyboard.kind() == FieldKind::Password,
        search: matches!(keyboard.kind(), FieldKind::Search { .. }),
        note: match keyboard.kind() {
            FieldKind::Name => lang.label(Label::NameInLms).into(),
            _ => SharedString::new(),
        },
        recent_label: match keyboard.kind() {
            FieldKind::Search { .. } => lang.label(Label::Recent).into(),
            _ => SharedString::new(),
        },
        half_cols: WIDE_COLS.into(),
    });
    let error = reason(keyboard, lang);
    let lines = keyboard.lines(line_room(ui, &error), &|text| width_of(ui, text));
    let [first, second] = &lines.shown;
    let (count, limit) = keyboard.counter().unwrap_or_default();
    ui.set_keyboard_field(FieldData {
        first: first.as_str().into(),
        second: second.as_str().into(),
        lines: i32::try_from(lines.used).unwrap_or(1),
        caret_line: i32::try_from(lines.caret_line).unwrap_or(0),
        caret_x: lines.caret_x,
        count: i32::try_from(count).unwrap_or(i32::MAX),
        limit: i32::try_from(limit).unwrap_or(i32::MAX),
        error,
    });
    let keys: Vec<KeyData> = keyboard
        .keys(lang)
        .iter()
        .map(|spot| key_view(spot, keyboard, lang))
        .collect();
    let fresh = ModelRc::new(VecModel::from(keys));
    ui.set_keyboard_keys(kept_rows(ui.get_keyboard_keys(), fresh));
}

/// Whether the model drops what `page` shows as soon as it is left.
pub(crate) fn dropped(page: Page) -> bool {
    matches!(
        page,
        Page::PlayerName | Page::Server | Page::Network | Page::PlaylistName | Page::Search
    )
}

/// The keyboard and the pages that open it, which the model drops as soon as they are left:
/// what they showed stays until the slide ends.
pub(crate) fn show(ui: &AppWindow, model: &Model, at: Duration) {
    if ui.get_sliding() && dropped(ui.get_page_left()) {
        ui.set_keyboard_knob(false);
        // Opened again before the slide ends, a page still done would close by itself.
        ui.set_player_name(NameData {
            done: false,
            ..ui.get_player_name()
        });
        ui.set_playlist_saved(false);
        ui.set_playlist_confirm(model.playlist_confirm());
        ui.set_network(network_screen::left(ui.get_network(), model));
        return;
    }
    ui.set_player_name(model.name_view());
    ui.set_playlist_saved(model.playlist_saved());
    ui.set_playlist_confirm(model.playlist_confirm());
    let mut server = model.server_view(at);
    server.rows = kept_rows(ui.get_server().rows, server.rows);
    ui.set_server(server);
    network_screen::show(ui, model, at);
    if model.keyboard().is_some() {
        ui.set_keyboard_page(model.keyboard_page());
    }
    show_keyboard(
        ui,
        model.keyboard(),
        &model.keyboard_placeholder(),
        model.lang(),
    );
    ui.set_keyboard_knob(model.keyboard_knob());
}

/// Drops what [`show`] kept for the slide.
pub(crate) fn clear(ui: &AppWindow) {
    forget_widths();
    ui.set_player_name(NameData::default());
    ui.set_playlist_saved(false);
    ui.set_playlist_confirm(ConfirmData::default());
    ui.set_server(ServerData::default());
    let network = ui.get_network();
    ui.set_network(NetworkData {
        wanted: network.wanted,
        first: network.first,
        due: network.due,
        ..Default::default()
    });
    ui.set_keyboard(KeyboardData::default());
    ui.set_keyboard_field(FieldData::default());
}

pub(crate) fn wire(
    ui: &AppWindow,
    model: Rc<RefCell<Model>>,
    sink: ServerSink,
    network: NetworkSink,
    clock: Rc<dyn Fn() -> Duration>,
) {
    let (weak, shared, now) = (ui.as_weak(), model.clone(), clock.clone());
    ui.on_playlist_replace_cancel(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut model = shared.borrow_mut();
        model.playlist_cancel();
        show(&ui, &model, now());
    });
    let (weak, shared, now) = (ui.as_weak(), model.clone(), clock.clone());
    let replace = sink.clone();
    ui.on_playlist_replace_ok(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut model = shared.borrow_mut();
        if let Some(command) = model.playlist_replace()
            && !replace.send(command)
        {
            model.playlist_refused();
        }
        show(&ui, &model, now());
    });
    let (weak, shared, now) = (ui.as_weak(), model.clone(), clock.clone());
    ui.on_keyboard_typed(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let mut model = shared.borrow_mut();
        let sent = usize::try_from(index)
            .ok()
            .and_then(|index| model.keyboard_press(index, now()));
        if let Some(command) = sent
            && !sink.send(command)
        {
            model.keyboard_refused();
        }
        show(&ui, &model, now());
        let search = model.search_taken();
        drop(model);
        network.flush();
        if let Some(words) = search {
            ui.invoke_search_sent(words.into_inner().into());
        }
    });
    let (weak, shared, now) = (ui.as_weak(), model.clone(), clock.clone());
    ui.on_keyboard_recent(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let recents = ui.get_keyboard_recents();
        let row = usize::try_from(index)
            .ok()
            .and_then(|index| recents.row_data(index));
        let Some(row) = row else { return };
        let mut model = shared.borrow_mut();
        model.search_again(&row.title);
        show(&ui, &model, now());
        let search = model.search_taken();
        drop(model);
        if let Some(words) = search {
            ui.invoke_search_sent(words.into_inner().into());
        }
    });
    let (weak, shared, now) = (ui.as_weak(), model.clone(), clock.clone());
    ui.on_keyboard_reveal(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut model = shared.borrow_mut();
        if let Some(keyboard) = model.keyboard_mut() {
            keyboard.toggle_reveal();
        }
        show(&ui, &model, now());
    });
    let (weak, shared) = (ui.as_weak(), model.clone());
    ui.on_search_open(move |words, hint, min_len| {
        let Some(ui) = weak.upgrade() else { return };
        let min_len = u32::try_from(min_len).unwrap_or(0);
        shared.borrow_mut().search_open(&words, &hint, min_len);
        ui.invoke_open(Page::Search);
    });
    let (weak, shared) = (ui.as_weak(), model);
    ui.on_keyboard_place(move |line, x| {
        let Some(ui) = weak.upgrade() else { return };
        let mut model = shared.borrow_mut();
        let lang = model.lang();
        if let Some(keyboard) = model.keyboard_mut() {
            let line = usize::try_from(line).unwrap_or(0);
            let room = line_room(&ui, &reason(keyboard, lang));
            keyboard.touch((line, x), room, &|text| width_of(&ui, text));
        }
        show(&ui, &model, clock());
    });
}
