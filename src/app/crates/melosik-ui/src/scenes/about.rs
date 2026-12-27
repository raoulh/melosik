//! About and the pages under it: the network in use, the licences and their texts.

use melosik_core::{About, Host, Mac, NetworkView, ServerAddress, SettingsView, UiUpdate};
use slint::Model as _;

use super::keyboard::posted;
use super::network::{home, player, plugged, wifi};
use super::{Art, Scene, T, scene, scroll_to_end};
use crate::Page;
use crate::text::Lang;
use crate::view::Model;

/// Rows of the list of licences.
const MELOSIK: usize = 0;
const SYMPHONIA: usize = 2;

/// Locally administered: no device carries them.
const PLAYER_MAC: Mac = Mac([0x02, 0, 0, 0x4a, 0x1f, 0xc3]);
const HOST_MAC: Mac = Mac([0x02, 0, 0, 0, 0, 0x44]);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Top,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AboutScene {
    /// The row whose text is shown.
    pub licence: Option<usize>,
    pub place: Place,
}

pub(crate) fn show(ui: &crate::AppWindow, about: AboutScene, model: &Model) {
    use slint::ComponentHandle;

    if let Some(text) = about.licence.and_then(|row| model.licence_text(row)) {
        ui.set_licence(text);
    }
    match about.place {
        Place::Top => {}
        Place::Middle => {
            let middle = (ui.get_licence().lines.row_count() / 2) as f32;
            ui.set_licence_scroll(-middle * ui.global::<crate::Theme>().get_about_text_pitch());
        }
        Place::End => scroll_to_end(ui, 0.5),
    }
}

/// What the board says at its start.
pub(crate) fn board() -> About {
    About {
        app: "0.1.0".into(),
        system: Some("0.1.0".into()),
        kernel: "Linux 6.1 · armv7".into(),
        player_mac: PLAYER_MAC,
    }
}

fn desktop() -> About {
    About {
        system: None,
        kernel: "Linux 6.12 · x86_64".into(),
        ..board()
    }
}

/// A device whose config names no network.
fn host() -> NetworkView {
    NetworkView {
        host: Some(Host {
            address: [192, 168, 1, 44].into(),
            mac: Some(HOST_MAC),
        }),
        ..Default::default()
    }
}

fn no_network(lang: Lang) -> NetworkView {
    wifi(super::network::around(lang))
}

fn widest() -> (About, SettingsView, NetworkView) {
    let about = About {
        app: "0.1640.0-rc.12+20261227.wide".into(),
        system: Some("0.1640.0-rc.12+20261227.wide.w".into()),
        kernel: "Linux 6.12 · loongarch64".into(),
        ..board()
    };
    let settings = SettingsView {
        player_name: "Chambre des parents, côté jardin".into(),
        server: Some(ServerAddress {
            host: "music-server.living-room.home.example".into(),
            port: 9000,
        }),
        ..posted(Lang::Fr)
    };
    let network = NetworkView {
        host: Some(Host {
            address: [
                0x2001, 0xdb8, 0xaaaa, 0xbbbb, 0xcccc, 0xdddd, 0xeeee, 0xffff,
            ]
            .into(),
            mac: Some(HOST_MAC),
        }),
        ..Default::default()
    };
    (about, settings, network)
}

fn told(lang: Lang, about: About, view: NetworkView) -> Model {
    let mut m = player(lang, posted(lang), view);
    m.apply(&UiUpdate::About(about), T);
    m
}

fn page(name: &'static str, page: Page, model: Model) -> Scene {
    scene(name, page, model, Some(Art::Warm))
}

fn licences(name: &'static str, lang: Lang, place: Place) -> Scene {
    Scene {
        about: Some(AboutScene {
            licence: None,
            place,
        }),
        ..page(name, Page::Licences, told(lang, board(), home(lang)))
    }
}

fn text(name: &'static str, lang: Lang, licence: usize, place: Place) -> Scene {
    Scene {
        about: Some(AboutScene {
            licence: Some(licence),
            place,
        }),
        ..page(name, Page::LicenceText, told(lang, board(), home(lang)))
    }
}

pub(super) fn all() -> Vec<Scene> {
    let (en, fr) = (Lang::En, Lang::Fr);
    let wide = || {
        let (about, settings, network) = widest();
        let mut m = player(fr, settings, network);
        m.apply(&UiUpdate::About(about), T);
        m
    };
    let wired = |lang| plugged(home(lang));
    vec![
        page("about", Page::About, told(en, board(), home(en))),
        page("about-fr", Page::About, told(fr, board(), home(fr))),
        page("about-desktop", Page::About, told(en, desktop(), host())),
        page("about-desktop-fr", Page::About, told(fr, desktop(), host())),
        page(
            "about-no-network",
            Page::About,
            told(en, board(), no_network(en)),
        ),
        page(
            "about-no-network-fr",
            Page::About,
            told(fr, board(), no_network(fr)),
        ),
        page("about-widest-fr", Page::About, wide()),
        page(
            "about-network-wifi",
            Page::NetworkInfo,
            told(en, board(), home(en)),
        ),
        page(
            "about-network-wifi-fr",
            Page::NetworkInfo,
            told(fr, board(), home(fr)),
        ),
        page(
            "about-network-wired",
            Page::NetworkInfo,
            told(en, board(), wired(en)),
        ),
        page(
            "about-network-wired-fr",
            Page::NetworkInfo,
            told(fr, board(), wired(fr)),
        ),
        page(
            "about-network-none",
            Page::NetworkInfo,
            told(en, board(), no_network(en)),
        ),
        page(
            "about-network-none-fr",
            Page::NetworkInfo,
            told(fr, board(), no_network(fr)),
        ),
        page("about-network-widest-fr", Page::NetworkInfo, wide()),
        licences("licences", en, Place::Top),
        licences("licences-end", en, Place::End),
        licences("licences-fr", fr, Place::Top),
        licences("licences-end-fr", fr, Place::End),
        text("licence-text", en, MELOSIK, Place::Top),
        text("licence-text-middle", en, MELOSIK, Place::Middle),
        text("licence-text-end", en, MELOSIK, Place::End),
        text("licence-text-fr", fr, SYMPHONIA, Place::Top),
        text("licence-text-middle-fr", fr, SYMPHONIA, Place::Middle),
    ]
}
