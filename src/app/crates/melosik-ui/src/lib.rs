//! Slint UI: theme, screens, the models bound to them, scale and layout choice.

pub mod art;
pub mod render;
pub mod scale;
pub mod scenes;
pub mod text;
pub mod view;

use std::time::Duration;

// The code Slint generates unwraps internally; the workspace lints are for hand-written code.
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod generated {
    slint::include_modules!();
}
pub use generated::*;

pub use render::{Capture, CaptureError, offscreen_window, render_capture};
pub use scale::{Layout, ScreenInfo, layout_for, scale_for};
pub use text::Lang;
pub use view::{Model, WallClock};

/// SPEC sizes of the cover art, scaled with the theme.
const COVER_SIDE: f32 = 300.0;
const CARD_COVER_SIDE: f32 = 120.0;

/// Sets the theme scale for a screen; returns the layout and the scale.
pub fn set_screen(ui: &AppWindow, screen: ScreenInfo, forced: Option<f32>) -> (Layout, f32) {
    let scale = scale_for(screen, forced);
    ui.global::<Theme>().set_scale(scale);
    (layout_for(screen.width_px, screen.height_px), scale)
}

pub fn present(ui: &AppWindow, model: &Model, wall: &WallClock, at: Duration) {
    ui.set_clock(model.clock_view(wall, at));
    ui.set_now(model.now_view(at));
}

/// The decoded cover of the current track, sized for the screen, and its backdrop.
pub struct CoverSet {
    pub cover: art::RgbImage,
    pub card: art::RgbImage,
    pub backdrop: art::RgbImage,
}

impl CoverSet {
    pub fn new(source: &art::RgbImage, scale: f32, viewport: u32) -> Self {
        let side = |s: f32| (s * scale).round().max(1.0) as u32;
        Self {
            cover: art::resize(source, side(COVER_SIDE), side(COVER_SIDE)),
            card: art::resize(source, side(CARD_COVER_SIDE), side(CARD_COVER_SIDE)),
            backdrop: art::backdrop(source, viewport),
        }
    }
}

pub fn set_cover(ui: &AppWindow, covers: Option<&CoverSet>) {
    match covers {
        Some(c) => {
            ui.set_cover(c.cover.to_slint());
            ui.set_clock_cover(c.card.to_slint());
            ui.set_backdrop(c.backdrop.to_slint());
            ui.set_has_backdrop(true);
        }
        None => {
            ui.set_cover(slint::Image::default());
            ui.set_clock_cover(slint::Image::default());
            ui.set_backdrop(slint::Image::default());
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
    let (_, scale) = set_screen(ui, screen, None);
    let covers = scene
        .art
        .map(|a| CoverSet::new(&a.render(600), scale, scale::viewport_side(width, height)));
    set_cover(ui, covers.as_ref());
    present(ui, &scene.model, &scene.wall, scene.at);
    ui.set_page(scene.page);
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
        let set = CoverSet::new(&scenes::Art::Dark.render(64), 1.5, 1080);
        assert_eq!(set.cover.width, 450);
        assert_eq!(set.card.width, 180);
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
}
