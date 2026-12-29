//! Scale and layout choice from the screen geometry (architecture.md, "Adaptable UI").

/// Side of the SPEC screen, in pixels.
pub const REFERENCE_SIDE: f32 = 720.0;
/// Diagonal of the SPEC screen: 4".
const REFERENCE_DIAGONAL_MM: f32 = 101.6;
const MIN_SCALE: f32 = 0.5;
const MAX_SCALE: f32 = 3.0;
/// From 16:10 to 16:9, and a little on both sides: 1366×768 is a hair wider than 16:9. Narrower,
/// the columns of the wide pages no longer hold their words.
const WIDE_RATIOS: std::ops::RangeInclusive<f32> = 1.59..=1.8;
/// Height of the SPEC-strip screen, in units of 0.1 mm: 59.4 mm.
pub const STRIP_HEIGHT: f32 = 594.0;
const STRIP_RATIOS: std::ops::RangeInclusive<f32> = 2.8..=3.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenInfo {
    pub width_px: u32,
    pub height_px: u32,
    pub diagonal_mm: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Square,
    /// The whole window; a page without a wide form is drawn in the centered square.
    Wide,
    /// The whole window, on its own canvas: see `strip_scale`.
    Strip,
    CenteredSquare,
}

/// Side of the square a page is drawn into, unless it has a form for the layout.
pub fn viewport_side(width_px: u32, height_px: u32) -> u32 {
    width_px.min(height_px)
}

/// A forced scale wins. A diagonal gives the scale that keeps the physical size of a touch
/// target, capped so the square layout still fits the short side. Otherwise the short side
/// over 720.
pub fn scale_for(screen: ScreenInfo, forced: Option<f32>) -> f32 {
    let fit = viewport_side(screen.width_px, screen.height_px) as f32 / REFERENCE_SIDE;
    let scale = match (forced, screen.diagonal_mm) {
        (Some(forced), _) if forced.is_finite() && forced > 0.0 => forced,
        (_, Some(diagonal)) if diagonal.is_finite() && diagonal > 0.0 => {
            let w = screen.width_px as f32;
            let h = screen.height_px as f32;
            let density = w.hypot(h) / diagonal;
            let reference = REFERENCE_SIDE * std::f32::consts::SQRT_2 / REFERENCE_DIAGONAL_MM;
            (density / reference).min(fit)
        }
        _ => fit,
    };
    scale.clamp(MIN_SCALE, MAX_SCALE)
}

/// Whether the strip pages can be drawn on this screen.
pub fn fits_strip(width_px: u32, height_px: u32) -> bool {
    height_px > 0 && STRIP_RATIOS.contains(&(width_px as f32 / height_px as f32))
}

/// The strip pages fill the height to the unit: neither a diagonal nor a forced scale can
/// enlarge their keys.
pub fn strip_scale(height_px: u32) -> f32 {
    (height_px as f32 / STRIP_HEIGHT).clamp(MIN_SCALE, MAX_SCALE)
}

/// A strip screen gets the centered square, though `Layout::Strip` exists: a window has one
/// scale, and a page in its square needs 720 units of height where a strip page has 594. The two
/// cannot stand side by side, so the strip is chosen here once every page has its form.
pub fn layout_for(width_px: u32, height_px: u32) -> Layout {
    if height_px == 0 {
        return Layout::CenteredSquare;
    }
    let r = width_px as f32 / height_px as f32;
    if (0.8..=1.25).contains(&r) {
        Layout::Square
    } else if WIDE_RATIOS.contains(&r) {
        Layout::Wide
    } else {
        Layout::CenteredSquare
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(w: u32, h: u32, diagonal_mm: Option<f32>) -> ScreenInfo {
        ScreenInfo {
            width_px: w,
            height_px: h,
            diagonal_mm,
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn short_side_sets_the_scale_of_the_five_sizes() {
        let cases = [
            ((720, 720), 1.0),
            ((480, 480), 480.0 / 720.0),
            ((1080, 1080), 1.5),
            ((1280, 400), 400.0 / 720.0),
            ((800, 480), 480.0 / 720.0),
        ];
        for ((w, h), want) in cases {
            assert!(close(scale_for(screen(w, h, None), None), want), "{w}x{h}");
        }
    }

    #[test]
    fn layout_follows_the_aspect_ratio() {
        assert_eq!(layout_for(720, 720), Layout::Square);
        assert_eq!(layout_for(480, 480), Layout::Square);
        assert_eq!(layout_for(1080, 1080), Layout::Square);
        assert_eq!(layout_for(800, 720), Layout::Square);
        assert_eq!(layout_for(720, 900), Layout::Square);
        assert_eq!(layout_for(901, 720), Layout::CenteredSquare);
        assert_eq!(layout_for(1280, 400), Layout::CenteredSquare);
        assert_eq!(layout_for(400, 1280), Layout::CenteredSquare);
        assert_eq!(layout_for(720, 0), Layout::CenteredSquare);
        assert_eq!(viewport_side(1280, 400), 400);
        assert_eq!(viewport_side(480, 800), 480);
    }

    #[test]
    fn a_landscape_screen_from_16_10_to_16_9_is_wide() {
        let wide = [
            (1280, 720),
            (1024, 600),
            (800, 480),
            (1280, 800),
            (1920, 1200),
            (1366, 768),
            (1590, 1000),
            (1800, 1000),
        ];
        for (w, h) in wide {
            assert_eq!(layout_for(w, h), Layout::Wide, "{w}x{h}");
            assert_ne!(layout_for(h, w), Layout::Wide, "{h}x{w}");
        }
        assert_eq!(layout_for(1250, 1000), Layout::Square);
        for (w, h) in [
            (1440, 960),
            (1024, 768),
            (800, 600),
            (1251, 1000),
            (1589, 1000),
            (1801, 1000),
            (1280, 400),
            (1120, 400),
            (1440, 400),
            (0, 0),
        ] {
            assert_eq!(layout_for(w, h), Layout::CenteredSquare, "{w}x{h}");
        }
    }

    #[test]
    fn a_wide_screen_is_scaled_by_its_height() {
        let cases = [
            ((1280, 720), 1.0),
            ((1024, 600), 600.0 / 720.0),
            ((800, 480), 480.0 / 720.0),
            ((1280, 800), 800.0 / 720.0),
        ];
        for ((w, h), fit) in cases {
            assert!(close(scale_for(screen(w, h, None), None), fit), "{w}x{h}");
            // A dense small screen would ask for more than its height holds.
            assert!(
                close(scale_for(screen(w, h, Some(50.0)), None), fit),
                "{w}x{h}"
            );
            assert!(scale_for(screen(w, h, Some(300.0)), None) < fit, "{w}x{h}");
            assert!(
                close(scale_for(screen(w, h, Some(50.0)), Some(1.5)), 1.5),
                "{w}x{h}"
            );
        }
    }

    #[test]
    fn a_strip_goes_from_2_8_to_3_6() {
        for (w, h) in [(1120, 400), (1280, 400), (1440, 400), (1920, 600)] {
            assert!(fits_strip(w, h), "{w}x{h}");
            assert!(!fits_strip(h, w), "{h}x{w}");
        }
        for (w, h) in [
            (1119, 400),
            (1441, 400),
            (1280, 720),
            (720, 720),
            (1280, 0),
            (0, 400),
            (0, 0),
        ] {
            assert!(!fits_strip(w, h), "{w}x{h}");
        }
    }

    #[test]
    fn a_strip_is_594_units_high() {
        assert!(close(strip_scale(400), 400.0 / 594.0));
        assert!(close(strip_scale(594), 1.0));
        assert!(close(strip_scale(600), 600.0 / 594.0));
        assert!(close(strip_scale(0), 0.5));
        assert!(close(strip_scale(4000), 3.0));
    }

    #[test]
    fn forced_scale_wins_and_is_clamped() {
        let s = screen(720, 720, Some(50.0));
        assert!(close(scale_for(s, Some(1.25)), 1.25));
        assert!(close(scale_for(s, Some(9.0)), 3.0));
        assert!(close(scale_for(s, Some(0.1)), 0.5));
        assert!(close(scale_for(s, Some(-1.0)), 1.0));
        assert!(close(scale_for(s, Some(f32::NAN)), 1.0));
    }

    #[test]
    fn diagonal_keeps_the_physical_size() {
        // The reference screen gives 1; the same pixels on 5.08" give 0.8.
        assert!(close(scale_for(screen(720, 720, Some(101.6)), None), 1.0));
        assert!(close(scale_for(screen(720, 720, Some(127.0)), None), 0.8));
        // A denser small screen would need more than its short side allows.
        assert!(close(scale_for(screen(720, 720, Some(80.0)), None), 1.0));
        assert!(close(scale_for(screen(720, 720, Some(0.0)), None), 1.0));
        assert!(close(scale_for(screen(200, 200, None), None), 0.5));
        assert!(close(scale_for(screen(4000, 4000, None), None), 3.0));
    }
}
