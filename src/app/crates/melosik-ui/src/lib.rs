//! Slint UI: theme, screens, the models bound to them, scale and layout choice.

pub mod art;
pub mod nav;
pub mod render;
pub mod scale;
pub mod scenes;
pub mod text;
pub mod view;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer};

// The code Slint generates unwraps internally; the workspace lints are for hand-written code.
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod generated {
    slint::include_modules!();
}
pub use generated::*;

pub use nav::Navigator;
pub use render::{Capture, CaptureError, offscreen_window, render_capture};
pub use scale::{Layout, ScreenInfo, layout_for, scale_for};
pub use text::Lang;
pub use view::{Model, WallClock};

/// Sets the theme scale for a screen; returns the layout and the scale.
pub fn set_screen(ui: &AppWindow, screen: ScreenInfo, forced: Option<f32>) -> (Layout, f32) {
    let scale = scale_for(screen, forced);
    ui.global::<Theme>().set_scale(scale);
    (layout_for(screen.width_px, screen.height_px), scale)
}

pub fn present(ui: &AppWindow, model: &Model, wall: &WallClock, at: Duration) {
    ui.set_clock(model.clock_view(wall, at));
    ui.set_now(model.now_view(at));
    ui.set_menu(model.menu_view());
}

/// Hands the window's navigation callbacks to `nav`, which then owns the page shown.
pub fn wire_navigation(ui: &AppWindow, nav: Navigator) {
    show_navigation(ui, &nav);
    let nav = Rc::new(RefCell::new(nav));
    let weak = ui.as_weak();
    let step = move |change: &dyn Fn(&mut Navigator) -> bool| {
        let mut nav = nav.borrow_mut();
        if let (true, Some(ui)) = (change(&mut nav), weak.upgrade()) {
            show_navigation(&ui, &nav);
        }
    };
    let s = step.clone();
    ui.on_open_menu(move || s(&Navigator::open_menu));
    let s = step.clone();
    ui.on_close_menu(move || s(&Navigator::close_menu));
    let s = step.clone();
    ui.on_back(move || s(&Navigator::back));
    let s = step.clone();
    ui.on_choose(move |page| s(&|n| n.choose(page)));
    let s = step.clone();
    ui.on_open(move |page| s(&|n| n.open(page)));
    ui.on_slide(move |page| step(&|n| n.slide(page)));
}

fn show_navigation(ui: &AppWindow, nav: &Navigator) {
    ui.set_page(nav.page());
    ui.set_menu_open(nav.menu_open());
}

/// The decoded cover of the current track, sized for the screen, and its backdrop.
pub type CoverSet = art::Derived;

/// Pixel sides of the playing cover and of the clock card cover at the current theme scale.
pub fn cover_sides(ui: &AppWindow) -> (u32, u32) {
    let theme = ui.global::<Theme>();
    let px = |l: f32| l.round().max(1.0) as u32;
    (px(theme.get_pl_cover()), px(theme.get_card_cover()))
}

/// The sizes a cover is prepared at for a window of `width`×`height` at the current scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoverSides {
    pub cover: u32,
    pub card: u32,
    /// Side of the square backdrop.
    pub viewport: u32,
}

pub fn cover_sizes(ui: &AppWindow, width: u32, height: u32) -> CoverSides {
    let (cover, card) = cover_sides(ui);
    CoverSides {
        cover,
        card,
        viewport: scale::viewport_side(width, height),
    }
}

/// A cover ready to show. The buffers are shared: handing them to the window copies nothing.
#[derive(Clone)]
pub struct CoverPixels {
    pub cover: SharedPixelBuffer<Rgb8Pixel>,
    pub card: SharedPixelBuffer<Rgb8Pixel>,
    pub backdrop: SharedPixelBuffer<Rgb8Pixel>,
}

impl From<&CoverSet> for CoverPixels {
    fn from(set: &CoverSet) -> Self {
        let buffer = |img: &art::RgbImage| {
            SharedPixelBuffer::clone_from_slice(&img.pixels, img.width, img.height)
        };
        Self {
            cover: buffer(&set.cover),
            card: buffer(&set.card),
            backdrop: buffer(&set.backdrop),
        }
    }
}

pub fn set_cover(ui: &AppWindow, covers: Option<&CoverSet>) {
    set_cover_pixels(ui, covers.map(CoverPixels::from).as_ref());
}

pub fn set_cover_pixels(ui: &AppWindow, covers: Option<&CoverPixels>) {
    match covers {
        Some(c) => {
            ui.set_cover(Image::from_rgb8(c.cover.clone()));
            ui.set_clock_cover(Image::from_rgb8(c.card.clone()));
            ui.set_backdrop(Image::from_rgb8(c.backdrop.clone()));
            ui.set_has_backdrop(true);
        }
        None => {
            ui.set_cover(Image::default());
            ui.set_clock_cover(Image::default());
            ui.set_backdrop(Image::default());
            ui.set_has_backdrop(false);
        }
    }
}

/// Puts a simulated scene on the window, sized for `width`×`height`.
pub fn show_scene(ui: &AppWindow, scene: &scenes::Scene, width: u32, height: u32) {
    let screen = ScreenInfo {
        width_px: width,
        height_px: height,
        diagonal_mm: None,
    };
    set_screen(ui, screen, None);
    let sides = cover_sizes(ui, width, height);
    let covers = scene
        .art
        .and_then(|a| art::derive(&a.render(600), sides.cover, sides.card, sides.viewport));
    set_cover(ui, covers.as_ref());
    present(ui, &scene.model, &scene.wall, scene.at);
    if let Some(menu) = &scene.menu_text {
        ui.set_menu(menu.clone());
    }
    wire_navigation(ui, Navigator::at(scene.page, scene.menu));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(u32, u32); 5] = [
        (720, 720),
        (480, 480),
        (1080, 1080),
        (1280, 400),
        (800, 480),
    ];

    fn luma(p: slint::Rgb8Pixel) -> u32 {
        u32::from(p.r) + u32::from(p.g) + u32::from(p.b)
    }

    /// Every scene renders at every size; the square viewport is centered and the bands
    /// around it stay black.
    #[test]
    fn every_scene_renders_at_every_size() {
        let ui = offscreen_window().unwrap();
        for scene in scenes::all() {
            for (w, h) in SIZES {
                show_scene(&ui, &scene, w, h);
                let cap = render_capture(&ui, w, h).unwrap();
                assert_eq!(cap.pixels.len(), (w * h) as usize);
                let side = w.min(h);
                let (x0, y0) = ((w - side) / 2, (h - side) / 2);
                let lit = cap.pixels.iter().filter(|p| luma(**p) > 0).count();
                assert!(lit > (side * side / 4) as usize, "{} {w}x{h}", scene.name);
                if x0 > 0 {
                    assert_eq!(luma(cap.pixel(x0 / 2, h / 2)), 0, "{} {w}x{h}", scene.name);
                }
                if y0 > 0 {
                    assert_eq!(luma(cap.pixel(w / 2, y0 / 2)), 0, "{} {w}x{h}", scene.name);
                }
            }
        }
    }

    #[test]
    fn screen_sets_the_theme_scale() {
        let ui = offscreen_window().unwrap();
        let screen = ScreenInfo {
            width_px: 1080,
            height_px: 1080,
            diagonal_mm: None,
        };
        assert_eq!(set_screen(&ui, screen, None), (Layout::Square, 1.5));
        assert_eq!(ui.global::<Theme>().get_scale(), 1.5);
        assert_eq!(set_screen(&ui, screen, Some(2.0)).1, 2.0);
    }

    #[test]
    fn covers_are_sized_for_the_scale() {
        let ui = offscreen_window().unwrap();
        ui.global::<Theme>().set_scale(1.5);
        assert_eq!(cover_sides(&ui), (450, 180));
        let sides = cover_sizes(&ui, 1280, 1080);
        assert_eq!((sides.cover, sides.card, sides.viewport), (450, 180, 1080));
        let set = art::derive(&scenes::Art::Dark.render(64), 450, 180, 1080).unwrap();
        assert_eq!(set.backdrop.width, 1080);
        assert_eq!(scenes::Art::Light.render(0).width, 1);
    }

    /// The page slides: the playing screen and the clock do not draw the same pixels.
    #[test]
    fn pages_differ() {
        let ui = offscreen_window().unwrap();
        let all = scenes::all();
        let day = all.iter().find(|s| s.name == "clock-day").unwrap();
        show_scene(&ui, day, 720, 720);
        let clock = render_capture(&ui, 720, 720).unwrap().pixels;
        ui.set_page(Page::NowPlaying);
        let now = render_capture(&ui, 720, 720).unwrap().pixels;
        assert_ne!(clock, now);
        set_cover(&ui, None);
        assert!(!ui.get_has_backdrop());
    }

    /// Taps on previous and play/pause; counts what reached the app.
    fn taps_through(name: &str) -> u32 {
        use slint::platform::{PointerEventButton, WindowEvent};
        use std::{cell::Cell, rc::Rc};
        let ui = offscreen_window().unwrap();
        let scene = scenes::all().into_iter().find(|s| s.name == name).unwrap();
        show_scene(&ui, &scene, 720, 720);
        render_capture(&ui, 720, 720).unwrap();
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        ui.on_toggle(move || h.set(h.get() + 1));
        let h = hits.clone();
        ui.on_previous(move || h.set(h.get() + 1));
        // Centers of the previous and play/pause controls at scale 1.
        for (x, y) in [(212.0, 620.0), (360.0, 620.0)] {
            let position = slint::LogicalPosition::new(x, y);
            let button = PointerEventButton::Left;
            ui.window()
                .dispatch_event(WindowEvent::PointerPressed { position, button });
            ui.window()
                .dispatch_event(WindowEvent::PointerReleased { position, button });
        }
        hits.get()
    }

    #[test]
    fn banner_and_volume_overlay_swallow_touches() {
        assert_eq!(taps_through("now-playing"), 2);
        assert_eq!(taps_through("now-network-down"), 0);
        assert_eq!(taps_through("now-playing-volume"), 0);
    }

    fn capture_of(ui: &AppWindow, name: &str) -> Vec<slint::Rgb8Pixel> {
        let scene = scenes::all().into_iter().find(|s| s.name == name).unwrap();
        show_scene(ui, &scene, 720, 720);
        render_capture(ui, 720, 720).unwrap().pixels
    }

    #[test]
    fn the_volume_banner_shows_on_every_page_and_over_the_menu() {
        let ui = offscreen_window().unwrap();
        assert_ne!(
            capture_of(&ui, "clock-day"),
            capture_of(&ui, "clock-volume")
        );
        assert_ne!(capture_of(&ui, "menu"), capture_of(&ui, "menu-volume"));
    }

    #[test]
    fn the_menu_title_follows_the_language() {
        let ui = offscreen_window().unwrap();
        capture_of(&ui, "menu-fr");
        assert_eq!(ui.get_menu().title, text::Lang::Fr.label(text::Label::Menu));
        assert_eq!(ui.get_menu().clock, "Horloge");
        assert!(ui.get_menu_open());
    }

    fn tap(ui: &AppWindow, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        ui.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    #[test]
    fn header_menu_opens_and_back_returns_to_the_page() {
        let ui = offscreen_window().unwrap();
        let scene = scenes::all()
            .into_iter()
            .find(|s| s.name == "now-playing")
            .unwrap();
        show_scene(&ui, &scene, 720, 720);
        let toggles = std::rc::Rc::new(std::cell::Cell::new(0));
        let t = toggles.clone();
        ui.on_toggle(move || t.set(t.get() + 1));
        // Renders between taps so the menu items exist before they are hit.
        let tap_at = |x: f32, y: f32| {
            render_capture(&ui, 720, 720).unwrap();
            tap(&ui, x, y);
        };
        tap_at(60.0, 44.0);
        assert!(ui.get_menu_open());
        // The Settings row lies over play/pause; it is not built, so the menu stays.
        tap_at(360.0, 620.0);
        assert!(ui.get_menu_open());
        assert_eq!(toggles.get(), 0, "the page under the menu took a tap");
        tap_at(660.0, 44.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);
        tap_at(660.0, 44.0);
        assert!(!ui.get_menu_open(), "the queue screen is not built yet");
        assert_eq!(ui.get_page(), Page::NowPlaying);

        tap_at(60.0, 44.0);
        tap_at(360.0, 150.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::Clock);
        tap_at(60.0, 44.0);
        assert!(ui.get_menu_open(), "the clock opens the menu too");
        tap_at(360.0, 253.0);
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);

        tap_at(60.0, 44.0);
        for y in [356.0, 459.0, 562.0] {
            tap_at(360.0, y);
            assert!(ui.get_menu_open(), "row at {y} is not built yet");
        }
        ui.invoke_back();
        assert!(!ui.get_menu_open());
        ui.invoke_back();
        assert!(!ui.get_menu_open());
        assert_eq!(ui.get_page(), Page::NowPlaying);
    }

    #[test]
    fn a_drag_slides_between_pages() {
        use slint::platform::{PointerEventButton, WindowEvent};
        let ui = offscreen_window().unwrap();
        let scene = scenes::all()
            .into_iter()
            .find(|s| s.name == "clock-day")
            .unwrap();
        show_scene(&ui, &scene, 720, 720);
        render_capture(&ui, 720, 720).unwrap();
        let button = PointerEventButton::Left;
        let drag = |from: f32, to: f32| {
            let at = |x: f32| slint::LogicalPosition::new(x, 360.0);
            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position: at(from),
                button,
            });
            for step in 1..=10_u8 {
                let x = from + (to - from) * f32::from(step) / 10.0;
                ui.window()
                    .dispatch_event(WindowEvent::PointerMoved { position: at(x) });
            }
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position: at(to),
                button,
            });
        };
        drag(600.0, 100.0);
        assert_eq!(ui.get_page(), Page::NowPlaying);
        drag(100.0, 600.0);
        assert_eq!(ui.get_page(), Page::Clock);
    }
}
