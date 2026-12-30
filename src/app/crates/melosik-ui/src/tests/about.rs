//! About, the network in use, the licences and their texts.

use melosik_core::{
    AmbientView, CurrentWifi, Level, NetworkCommand, NetworkView, RingSound, Ringing, Ssid,
    UiUpdate, Watch, Wifi, Wired,
};

use super::keyboard::Shown;
use super::night::shows;
use super::slide::{refresh, rest};
use super::*;
use crate::licences::{LICENCES, drawn_width, lines};

/// The two rows of About, at scale 1.
const NETWORK: (f32, f32) = (300.0, 504.0);
const LICENCES_ROW: (f32, f32) = (300.0, 600.0);
const PITCH: f32 = 46.0;

fn touch(ui: &AppWindow, (x, y): (f32, f32)) {
    tap(ui, x, y);
    ui.invoke_end_slide();
    rest(ui);
}

fn said(ui: &AppWindow) -> Vec<String> {
    let lines = ui.get_about().lines;
    lines.iter().map(|l| l.text.to_string()).collect()
}

fn pairs(ui: &AppWindow) -> Vec<(String, String)> {
    let pairs = ui.get_network_info().pairs;
    let text = |pair: InfoPair| (pair.key.to_string(), format!("{}{}", pair.value, pair.port));
    pairs.iter().map(text).collect()
}

fn assert_pairs(ui: &AppWindow, expected: &[(&str, &str)]) {
    let found = pairs(ui);
    let found: Vec<_> = found
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(found, expected);
}

/// Whether `rows` of the left column hold a text.
fn written(ui: &AppWindow, rows: std::ops::Range<u32>) -> bool {
    let shot = render_capture(ui, 720, 720).unwrap();
    rows.into_iter()
        .any(|y| (32..400).any(|x| shot.pixel(x, y) != shot.pixel(4, y)))
}

#[test]
fn about_says_only_what_the_device_says() {
    for (scene, expected) in [
        (
            "about",
            vec![
                "Application 0.1.0",
                "System 0.1.0",
                "Linux 6.1 · armv7",
                "by raoulh",
            ],
        ),
        (
            "about-fr",
            vec![
                "Application 0.1.0",
                "Système 0.1.0",
                "Linux 6.1 · armv7",
                "par raoulh",
            ],
        ),
        (
            "about-desktop",
            vec!["Application 0.1.0", "Linux 6.12 · x86_64", "by raoulh"],
        ),
    ] {
        let (ui, _model, _sink) = alarms_with_sink(scene);
        assert_eq!(said(&ui), expected, "{scene}");
        ui.set_has_backdrop(false);
        for place in 0..4 {
            let top = 196 + 42 * place;
            let there = (place as usize) < expected.len();
            assert_eq!(written(&ui, top..top + 35), there, "{scene} {place}");
        }
    }
}

#[test]
fn before_the_device_is_read_about_names_the_project_only() {
    let model = Model::new(Lang::En, "lms.local");
    let about = model.about_view();
    let said: Vec<_> = about.lines.iter().map(|l| l.text).collect();
    assert_eq!(said, ["by raoulh"]);
    assert_eq!(about.project, "github.com/raoulh/melosik");
    let pairs: Vec<_> = model.info_view().pairs.iter().map(|p| p.key).collect();
    assert_eq!(pairs, ["Network"]);
}

#[test]
fn the_network_row_has_a_second_line_only_with_an_address() {
    for (scene, sub) in [
        ("about", "192.168.1.27"),
        ("about-desktop", "192.168.1.44"),
        ("about-no-network", ""),
    ] {
        let (ui, _model, _sink) = alarms_with_sink(scene);
        assert_eq!(ui.get_about().network_sub, sub, "{scene}");
    }
}

#[test]
fn the_network_page_tells_the_network_in_use() {
    let rest_en = [
        ("Music server", "192.168.1.20:9000"),
        ("Player name", "Kitchen"),
    ];
    let (ui, _model, _sink) = alarms_with_sink("about-network-wifi");
    let wifi = [
        ("Wi-Fi", "Livebox-4F2A"),
        ("IP address", "192.168.1.27"),
        ("MAC address", "02:00:00:00:00:27"),
    ];
    assert_pairs(&ui, &[wifi.as_slice(), rest_en.as_slice()].concat());

    let (ui, _model, _sink) = alarms_with_sink("about-network-wired");
    let wired = [
        ("IP address", "192.168.1.31"),
        ("MAC address", "02:00:00:00:00:31"),
    ];
    assert_pairs(&ui, &[wired.as_slice(), rest_en.as_slice()].concat());

    let (ui, _model, _sink) = alarms_with_sink("about-network-none-fr");
    assert_pairs(
        &ui,
        &[
            ("Réseau", "Non connecté"),
            ("Adresse MAC", "02:00:00:4A:1F:C3"),
            ("Nom du lecteur", "Cuisine"),
        ],
    );
}

/// What the pages asked the network service since the last call.
fn network_asked(sink: &Sink) -> Vec<NetworkCommand> {
    let network = |c| match c {
        UiCommand::Network(command) => Some(command),
        _ => None,
    };
    let sent = sink.sent.take().into_iter();
    sent.filter_map(network).collect()
}

#[test]
fn a_long_server_name_is_cut_and_its_port_is_not() {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("about-network-widest-fr");
    for (width, height) in SIZES {
        show_scene(&ui, &scene, width, height).unwrap();
        let pairs = ui.get_network_info().pairs;
        let rows = 0..pairs.row_count();
        let mut served = rows.filter_map(|row| Some((row, pairs.row_data(row)?)));
        let (row, server) = served.find(|(_, pair)| !pair.port.is_empty()).unwrap();
        let drawn = |value: &str, port: &str| {
            let (value, port) = (value.into(), port.into());
            let key = server.key.clone();
            pairs.set_row_data(row, InfoPair { key, value, port });
            render_capture(&ui, width, height).unwrap().pixels
        };
        // Doubled, so it is too long at every size.
        let long = server.value.repeat(2);
        let cut = drawn(&long, &server.port);
        let longer = format!("{long}.and.more");
        assert!(drawn(&longer, &server.port) == cut, "{width}x{height}");
        assert!(drawn(&long, ":9001") != cut, "{width}x{height}");
    }
}

#[test]
fn the_network_page_follows_the_network_while_it_is_open() {
    let (ui, model, sink) = alarms_with_sink("about");
    let enter = |page| {
        ui.invoke_open(page);
        ui.invoke_end_slide();
        rest(&ui);
    };
    touch(&ui, NETWORK);
    assert_eq!(ui.get_page(), Page::NetworkInfo);
    assert_eq!(pairs(&ui).len(), 5);
    let before = rest(&ui);

    let unplugged = NetworkView {
        wired: Some(Wired::NoCable),
        ..Default::default()
    };
    refresh(&ui, &model, &UiUpdate::Networks(unplugged));
    assert_eq!(pairs(&ui).len(), 3);
    assert!(before != rest(&ui));

    // The interface has its MAC before it has an address: this line only is missing.
    let waiting = NetworkView {
        wired: Some(Wired::Connected {
            address: None,
            mac: Some(melosik_core::Mac([0x02, 0, 0, 0, 0, 0x31])),
        }),
        ..Default::default()
    };
    refresh(&ui, &model, &UiUpdate::Networks(waiting));
    let keys: Vec<_> = pairs(&ui).into_iter().map(|p| p.0).collect();
    assert_eq!(keys, ["MAC address", "Music server", "Player name"]);
    assert_eq!(ui.get_page(), Page::NetworkInfo);

    // A cable still without an address gives way to the Wi-Fi that has one.
    let network = |address: Option<[u8; 4]>| {
        let cable = Wired::Connected {
            address: address.map(Into::into),
            mac: Some(melosik_core::Mac([0x02, 0, 0, 0, 0, 0x31])),
        };
        let wifi = Wifi {
            current: Some(CurrentWifi {
                ssid: Ssid::new("Livebox-4F2A").unwrap(),
                level: Some(Level::Good),
                address: Some([192, 168, 1, 27].into()),
                mac: Some(melosik_core::Mac([0x02, 0, 0, 0, 0, 0x27])),
            }),
            ..Default::default()
        };
        UiUpdate::Networks(NetworkView {
            wired: Some(cable),
            wifi: Some(wifi),
            ..Default::default()
        })
    };
    let told = |ui: &AppWindow| pairs(ui).into_iter().take(2).collect::<Vec<_>>();
    let both = |a: &str, b: &str, c: &str, d: &str| {
        vec![(a.to_owned(), b.to_owned()), (c.to_owned(), d.to_owned())]
    };
    refresh(&ui, &model, &network(None));
    let wifi = both("Wi-Fi", "Livebox-4F2A", "IP address", "192.168.1.27");
    assert_eq!(told(&ui), wifi);
    refresh(&ui, &model, &network(Some([192, 168, 1, 31])));
    let wired = both(
        "IP address",
        "192.168.1.31",
        "MAC address",
        "02:00:00:00:00:31",
    );
    assert_eq!(told(&ui), wired);

    touch(&ui, BACK);
    assert_eq!(ui.get_page(), Page::About);
    assert_eq!(network_asked(&sink), []);
    ui.invoke_back();
    ui.invoke_end_slide();
    rest(&ui);
    assert_eq!(
        network_asked(&sink),
        [NetworkCommand::Watch(Watch::Nothing)]
    );
    enter(Page::NetworkInfo);
    assert_eq!(network_asked(&sink), [NetworkCommand::Watch(Watch::State)]);
}

/// The list of licences, scrolled as little as shows `row` whole, and the middle of this row.
fn licence_row(ui: &AppWindow, row: usize) -> (f32, f32) {
    let top = 96.0 * row as f32;
    let scroll = (624.0 - 96.0 - top).min(0.0);
    ui.set_licences_scroll(scroll);
    rest(ui);
    (300.0, 96.0 + top + scroll + 48.0)
}

#[test]
fn each_licence_opens_its_text_and_back_returns_where_the_list_was() {
    let (ui, _model, _sink): Shown = alarms_with_sink("about");
    touch(&ui, LICENCES_ROW);
    assert_eq!(ui.get_page(), Page::Licences);
    assert_eq!(ui.get_licences().rows.row_count(), LICENCES.len());
    for (row, licence) in LICENCES.iter().enumerate() {
        let at = licence_row(&ui, row);
        let (kept, shot) = (ui.get_licences_scroll(), rest(&ui));
        touch(&ui, at);
        assert_eq!(ui.get_page(), Page::LicenceText, "{row}");
        let shown = ui.get_licence();
        assert_eq!(
            shown.title,
            ui.get_licences().rows.row_data(row).unwrap().name
        );
        assert_eq!(shown.lines.iter().collect::<Vec<_>>(), lines(licence.text));
        assert_eq!(ui.get_licence_scroll(), 0.0, "{row}");
        ui.set_licence_scroll(-500.0);
        rest(&ui);
        touch(&ui, BACK);
        assert_eq!(ui.get_page(), Page::Licences);
        assert_eq!(ui.get_licences_scroll(), kept);
        held_for(500);
        assert!(rest(&ui) == shot, "{row}");
    }
    touch(&ui, BACK);
    touch(&ui, LICENCES_ROW);
    assert_eq!(ui.get_licences_scroll(), 0.0, "from the top again");
}

/// Each page, and whether it follows the network.
const PAGES: [(&str, Page, bool); 4] = [
    ("about", Page::About, true),
    ("about-network-wifi", Page::NetworkInfo, true),
    ("licences-end", Page::Licences, false),
    ("licence-text-middle", Page::LicenceText, false),
];

#[test]
fn standby_and_the_night_find_the_clock_from_each_page() {
    for ambient in [
        AmbientView::DayClock,
        AmbientView::NightClock,
        AmbientView::OffDay,
        AmbientView::OffNight,
    ] {
        for (name, page, follows) in PAGES {
            let (ui, model, sink) = alarms_with_sink(name);
            assert_eq!(ui.get_page(), page, "{name}");
            shows(&ui, &model, ambient);
            assert_eq!(ui.get_page(), Page::Clock, "{name} {ambient:?}");
            let nothing = NetworkCommand::Watch(Watch::Nothing);
            let expected: Vec<_> = follows.then_some(nothing).into_iter().collect();
            assert_eq!(network_asked(&sink), expected, "{name} {ambient:?}");

            shows(&ui, &model, AmbientView::Awake);
            ui.invoke_back();
            ui.invoke_end_slide();
            assert_eq!(ui.get_page(), Page::Clock, "{name}: nothing is left below");
        }
    }
}

#[test]
fn an_alarm_covers_each_page_then_gives_it_back() {
    let ring = |on: bool| {
        UiUpdate::AlarmRinging(on.then(|| Ringing {
            id: "1".to_owned(),
            sound: RingSound::Server,
        }))
    };
    let mut rung = Vec::new();
    for (name, page, _) in PAGES {
        let (ui, model, sink) = alarms_with_sink(name);
        refresh(&ui, &model, &ring(false));
        let before = rest(&ui);
        refresh(&ui, &model, &ring(true));
        rung.push(rest(&ui));
        assert!(rung[0] == rung[rung.len() - 1], "{name}: only the alarm");
        tap(&ui, 360.0, 588.0);
        assert_eq!(*sink.sent.borrow(), [UiCommand::StopAlarm], "{name}");
        refresh(&ui, &model, &ring(false));
        assert_eq!(ui.get_page(), page, "{name}");
        assert!(rest(&ui) == before, "{name}: as it was");
    }
}

#[test]
fn a_row_that_is_not_in_the_list_opens_nothing() {
    let model = Model::new(Lang::En, "lms.local");
    assert!(model.licence_text(LICENCES.len()).is_none());
}

#[test]
fn a_long_text_slides_line_by_line_from_its_first_to_its_last() {
    let (ui, _model, _sink) = alarms_with_sink("licence-text");
    ui.set_has_backdrop(false);
    let count = ui.get_licence().lines.row_count();
    let last = 632.0 - 8.0 - 24.0 - PITCH * count as f32;
    let end = {
        scenes::scroll_to_end(&ui, 0.5);
        ui.get_licence_scroll()
    };
    assert!((end - last).abs() < 0.5, "{end} {last}");
    let at = |scroll: f32| {
        ui.set_licence_scroll(scroll);
        rest(&ui)
    };
    // Between two places a line apart, the picture moves by a line.
    for from in [0.0, -12.0, -PITCH * 400.0, end + PITCH] {
        let (before, after) = (at(from), at(from - PITCH));
        for y in 150..720 - PITCH as usize {
            let line = |shot: &[slint::Rgb8Pixel], y: usize| shot[y * 720..y * 720 + 700].to_vec();
            assert!(
                line(&before, y + PITCH as usize) == line(&after, y),
                "{from} {y}"
            );
        }
    }
}

#[test]
fn something_is_drawn_at_the_end_of_a_text_at_every_size() {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("licence-text-end");
    for (width, height) in squares() {
        show_scene(&ui, &scene, width, height).unwrap();
        ui.set_has_backdrop(false);
        let shot = render_capture(&ui, width, height).unwrap();
        let side = width.min(height);
        let scale = side as f32 / 720.0;
        let (left, top) = ((width - side) / 2, (height - side) / 2);
        let rows = |from: f32, to: f32| {
            let px = |v: f32| top + (v * scale) as u32;
            (px(from)..px(to)).any(|y| {
                let mut line = left + (40.0 * scale) as u32..left + (600.0 * scale) as u32;
                line.any(|x| shot.pixel(x, y) != shot.pixel(left + (8.0 * scale) as u32, y))
            })
        };
        assert!(rows(720.0 - 12.0 - PITCH, 708.0), "{width}x{height}");
        assert!(!rows(709.0, 719.0), "{width}x{height}");
    }
}

#[test]
fn the_fullest_lines_of_a_text_are_drawn_to_their_last_letter_at_every_size() {
    let ui = offscreen_window().unwrap();
    let scene = scene_named("licence-text");
    for (width, height) in squares() {
        show_scene(&ui, &scene, width, height).unwrap();
        ui.set_has_backdrop(false);
        // The list bounds its scroll once it knows its height.
        render_capture(&ui, width, height).unwrap();
        let side = width.min(height);
        let scale = side as f32 / 720.0;
        let px = |v: f32| (v * scale) as u32;
        let font = px(30.0);
        let beside = if ui.get_wide() { 0 } else { width - side };
        let (left, top) = (beside / 2, (height - side) / 2);
        let mut fullest: Vec<(i64, usize)> = (ui.get_licence().lines.iter().enumerate())
            .map(|(at, line)| (drawn_width(&line, font as i16), at))
            .collect();
        fullest.sort_unstable();
        for (drawn, at) in fullest.into_iter().rev().take(5) {
            ui.set_licence_scroll(-PITCH * at as f32 * scale);
            let shot = render_capture(&ui, width, height).unwrap();
            let end = (left..left + px(704.0)).rev().find(|x| {
                let mut line = top + px(112.0)..top + px(150.0);
                line.any(|y| shot.pixel(*x, y) != shot.pixel(left + px(8.0), y))
            });
            let place = left + px(32.0) + drawn as u32;
            let end = end.unwrap();
            assert!(
                (place - font / 4..=place).contains(&end),
                "{width}x{height} line {at}: ends at {end} and not {place}"
            );
            assert!(end <= left + px(688.0), "{width}x{height} line {at}");
        }
    }
}

/// What a reader finds in `shot`.
fn decoded(shot: &render::Capture) -> Vec<String> {
    let (width, height) = (shot.width as usize, shot.height as usize);
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
        (luma(shot.pixel(x as u32, y as u32)) / 3) as u8
    });
    let grids = image.detect_grids();
    grids.iter().map(|g| g.decode().unwrap().1).collect()
}

#[test]
fn the_code_of_the_page_reads_at_every_size() {
    let ui = offscreen_window().unwrap();
    for name in ["about", "about-desktop-fr"] {
        let scene = scene_named(name);
        for (width, height) in SIZES {
            let shot = capture_scene(&ui, &scene, width, height).unwrap();
            assert_eq!(
                decoded(&shot),
                ["https://github.com/raoulh/melosik"],
                "{name} {width}x{height}"
            );
        }
    }
}
