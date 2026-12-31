//! The keyboard for each kind of field, and the player name page.

use std::time::Duration;

use melosik_core::{
    Language, LmsAnswer, LmsFailure, LmsReply, LmsRequest, SettingsView, UiCommand, UiUpdate,
};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{Model as _, ModelRc};

use super::pressed::{Finger, held_wide};
use super::{Art, Scene, T, connected, model, scene, settings};
use crate::keyboard::keys::{Key, KeyPage};
use crate::keyboard::{FieldKind, Keyboard};
use crate::text::{Label, Lang};
use crate::view::Model;
use crate::{AppWindow, KeyTone, NameData, NameStage, Page, SearchRow};

const NETWORK: &str = "Freebox-Salon";
const PASSWORD: &str = "Soleil-2026";
const LONGEST: &str = "correct-horse-battery-staple-correct-horse-battery-staple-12345";

/// The keyboard alone, over the player name page: its states are those of any page.
#[derive(Clone)]
pub struct KeyboardScene {
    keyboard: Keyboard,
    placeholder: String,
    /// The label of the send key and the error, when they are not those of the language.
    long: Option<(&'static str, &'static str)>,
    /// The last searches above the keys of a wide page.
    recents: Vec<SearchRow>,
    pressed: Option<Finger>,
}

impl KeyboardScene {
    pub(crate) fn apply(&self, ui: &AppWindow, lang: Lang) {
        crate::keyboard_screen::show_keyboard(ui, Some(&self.keyboard), &self.placeholder, lang);
        if matches!(self.keyboard.kind(), FieldKind::Search { .. }) {
            ui.set_keyboard_page(Page::Search);
            ui.set_keyboard_recents(ModelRc::from(self.recents.as_slice()));
        }
        let Some((send, error)) = self.long else {
            return;
        };
        let keys = ui.get_keyboard_keys();
        for (row, mut key) in keys.iter().enumerate() {
            if key.tone == KeyTone::Main {
                key.label = send.into();
                keys.set_row_data(row, key);
            }
        }
        let mut field = ui.get_keyboard_field();
        if !field.error.is_empty() {
            field.error = error.into();
        }
        ui.set_keyboard_field(field);
    }

    /// To call once the window has its size.
    pub(crate) fn press(&self, ui: &AppWindow) {
        use slint::ComponentHandle;

        let Some(finger) = self.pressed else { return };
        let size = ui.window().size();
        let (x, y) = finger.on(size.width, size.height);
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: slint::PhysicalPosition::new(x as i32, y as i32)
                .to_logical(ui.window().scale_factor()),
            button: PointerEventButton::Left,
        });
    }
}

pub(super) fn posted(lang: Lang) -> SettingsView {
    settings::posted(match lang {
        Lang::En => Language::English,
        Lang::Fr => Language::French,
    })
}

fn opened(view: SettingsView) -> Model {
    let updates = [connected(), UiUpdate::Settings(view)];
    let mut m = model(Lang::En, &updates, true);
    m.name_open();
    m
}

fn page(name: &'static str, model: Model) -> Scene {
    scene(name, Page::PlayerName, model, Some(Art::Warm))
}

fn named(name: &'static str, lang: Lang, player: &str) -> Scene {
    page(
        name,
        opened(SettingsView {
            player_name: player.into(),
            ..posted(lang)
        }),
    )
}

pub(super) fn field(name: &'static str, lang: Lang, keyboard: Keyboard) -> Scene {
    let placeholder = match keyboard.kind() {
        FieldKind::Password => lang.password_for(NETWORK),
        FieldKind::Name | FieldKind::Address | FieldKind::Playlist => String::new(),
        FieldKind::Search { .. } => lang.label(Label::SearchField).to_owned(),
    };
    let updates = [connected(), UiUpdate::Settings(posted(lang))];
    Scene {
        keyboard: Some(KeyboardScene {
            keyboard,
            placeholder,
            long: None,
            recents: Vec::new(),
            pressed: None,
        }),
        ..page(name, model(lang, &updates, true))
    }
}

fn long(scene: Scene, placeholder: &str) -> Scene {
    Scene {
        keyboard: scene.keyboard.map(|k| KeyboardScene {
            placeholder: placeholder.into(),
            long: Some(("Connect it", "This address is not valid")),
            ..k
        }),
        ..scene
    }
}

pub(super) fn with_recents(scene: Scene, recents: Vec<SearchRow>) -> Scene {
    Scene {
        keyboard: scene.keyboard.map(|k| KeyboardScene { recents, ..k }),
        ..scene
    }
}

fn held(scene: Scene, finger: Finger) -> Scene {
    Scene {
        keyboard: scene.keyboard.map(|k| KeyboardScene {
            pressed: Some(finger),
            ..k
        }),
        ..scene
    }
}

fn password(text: &str) -> Keyboard {
    Keyboard::new(FieldKind::Password, text)
}

fn on_page(mut keyboard: Keyboard, page: KeyPage) -> Keyboard {
    keyboard.press(Key::Page(page));
    keyboard
}

fn revealed(mut keyboard: Keyboard, back: i32) -> Keyboard {
    keyboard.toggle_reveal();
    keyboard.move_cursor(-back);
    keyboard
}

fn shifted(mut keyboard: Keyboard) -> Keyboard {
    keyboard.press(Key::Shift);
    keyboard
}

fn address(text: &str) -> Keyboard {
    Keyboard::new(FieldKind::Address, text)
}

fn refused_address(text: &str) -> Keyboard {
    let mut keyboard = address(text);
    keyboard.press(Key::Send);
    keyboard
}

/// The name page after its Save key, and the request this key sent.
fn sent(lang: Lang) -> (Model, Option<UiCommand>) {
    let mut m = opened(SettingsView {
        player_name: match lang {
            Lang::En => "Bedroom",
            Lang::Fr => "Chambre",
        }
        .into(),
        ..posted(lang)
    });
    let send = m
        .keyboard()
        .and_then(|k| k.keys(lang).iter().position(|k| k.key == Key::Send));
    let request = send.and_then(|index| m.keyboard_press(index, Duration::ZERO));
    (m, request)
}

fn answered(lang: Lang, result: Result<LmsReply, LmsFailure>) -> Model {
    let (mut m, request) = sent(lang);
    if let Some(UiCommand::Lms(LmsRequest { ticket, .. })) = request {
        m.apply(&UiUpdate::Answer(LmsAnswer { ticket, result }), T);
    }
    m
}

fn away(name: &'static str, lang: Lang) -> Scene {
    page(name, answered(lang, Err(LmsFailure::NotConnected)))
}

fn saved(name: &'static str, lang: Lang) -> Scene {
    let mut m = answered(lang, Ok(LmsReply::Done));
    m.name_leave();
    scene(name, Page::Settings, m, Some(Art::Warm))
}

fn locked(name: &'static str, lang: Lang, page: Page) -> Scene {
    let view = SettingsView {
        player_locked: true,
        ..posted(lang)
    };
    scene(name, page, opened(view), Some(Art::Warm))
}

fn long_locked() -> NameData {
    NameData {
        stage: NameStage::Locked,
        title: "Name of this player".into(),
        text: "Kitchen".into(),
        note:
            "This name was chosen when the player started.\nIt cannot be changed from this screen."
                .into(),
        action: "Set when the player started".into(),
        done: false,
    }
}

pub(super) fn all() -> Vec<Scene> {
    use Lang::{En, Fr};
    let digits = |lang, name| field(name, lang, on_page(password(PASSWORD), KeyPage::Digits));
    let signs = |lang, name| {
        let keyboard = on_page(password(PASSWORD), KeyPage::Digits);
        field(name, lang, on_page(keyboard, KeyPage::Signs))
    };
    vec![
        field("password-empty", En, password("")),
        field("password-empty-fr", Fr, password("")),
        long(
            field("password-empty-30", En, password("")),
            "Network password for Freebox-Salon",
        ),
        held(
            field("password-key", En, revealed(password(PASSWORD), 0)),
            held_wide((74.0, 226.0), (34.0, 314.0)).on_strip(97.0, 145.0),
        ),
        held(
            field("password-key-edge", En, revealed(password(PASSWORD), 0)),
            held_wide((650.0, 226.0), (-34.0, 314.0)).on_strip(-103.0, 145.0),
        ),
        field("password-masked", En, password(PASSWORD)),
        field("password-shift", En, shifted(password(PASSWORD))),
        field("password-fr", Fr, revealed(password(PASSWORD), 0)),
        digits(En, "password-digits"),
        digits(Fr, "password-digits-fr"),
        signs(En, "password-signs"),
        signs(Fr, "password-signs-fr"),
        field("password-63", En, revealed(password(LONGEST), 20)),
        field("password-63-masked", En, password(LONGEST)),
        field("address", En, address("192.168.1.3")),
        field("address-fr", Fr, address("192.168.1.3")),
        field("address-invalid", En, refused_address("192.168.1.300")),
        field("address-invalid-fr", Fr, refused_address("192.168.1.300")),
        long(
            field("address-invalid-30", En, refused_address("192.168.1.300")),
            "",
        ),
        field(
            "address-invalid-long-fr",
            Fr,
            refused_address("lyrion.salon.maison.example.net:90000"),
        ),
        field(
            "address-host",
            En,
            on_page(address("nas.local"), KeyPage::Letters),
        ),
        named("name", En, "Kitchen"),
        named("name-fr", Fr, "Chambre d'été"),
        named("name-empty", En, ""),
        named("name-empty-fr", Fr, ""),
        named(
            "name-words",
            En,
            "The little radio of the upstairs bedroom next to the window",
        ),
        named(
            "name-long-word",
            En,
            "Pi Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch",
        ),
        page("name-saving", sent(En).0),
        page("name-saving-fr", sent(Fr).0),
        saved("name-saved", En),
        saved("name-saved-fr", Fr),
        away("name-local", En),
        away("name-local-fr", Fr),
        locked("name-fixed", En, Page::PlayerName),
        locked("name-fixed-fr", Fr, Page::PlayerName),
        Scene {
            name_text: Some(long_locked()),
            ..locked("name-fixed-30", En, Page::PlayerName)
        },
        locked("settings-name-fixed", En, Page::Settings),
        locked("settings-name-fixed-fr", Fr, Page::Settings),
    ]
}
