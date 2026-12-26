//! Scale and layout choice from the screen geometry (architecture.md, "Adaptable UI").

/// Side of the SPEC screen, in pixels.
pub const REFERENCE_SIDE: f32 = 720.0;
/// Diagonal of the SPEC screen: 4".
const REFERENCE_DIAGONAL_MM: f32 = 101.6;
const MIN_SCALE: f32 = 0.5;
const MAX_SCALE: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenInfo {
    pub width_px: u32,
    pub height_px: u32,
    pub diagonal_mm: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Square,
    Strip,
    CenteredSquare,
}

/// Side of the square every layout draws into for now.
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

/// Factor of the volume banner over the screen scale. A wide screen keeps it 480 px wide or
/// more, though its square is smaller than the reference, as long as the screen holds it.
pub fn banner_fit(screen: ScreenInfo, scale: f32) -> f32 {
    let wide = screen.width_px > screen.height_px
        && layout_for(screen.width_px, screen.height_px) != Layout::Square;
    if wide {
        scale.max(1.0).min(screen.width_px as f32 / 480.0) / scale
    } else {
        1.0
    }
}

/// The strip layout is not specified yet: a strip screen gets the centered square.
pub fn layout_for(width_px: u32, height_px: u32) -> Layout {
    if height_px == 0 {
        return Layout::CenteredSquare;
    }
    let r = width_px as f32 / height_px as f32;
    if (0.8..=1.25).contains(&r) {
        Layout::Square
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
        assert_eq!(layout_for(800, 480), Layout::CenteredSquare);
        assert_eq!(layout_for(1280, 400), Layout::CenteredSquare);
        assert_eq!(layout_for(400, 1280), Layout::CenteredSquare);
        assert_eq!(layout_for(720, 0), Layout::CenteredSquare);
        assert_eq!(viewport_side(1280, 400), 400);
        assert_eq!(viewport_side(480, 800), 480);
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

    #[test]
    fn the_banner_scales_with_a_square_screen_and_keeps_its_width_on_a_wide_one() {
        let cases = [
            ((720, 720), 1.0),
            ((480, 480), 480.0 / 720.0),
            ((1080, 1080), 1.5),
            ((1280, 400), 1.0),
            ((800, 480), 1.0),
            ((320, 240), 320.0 / 480.0),
        ];
        for ((w, h), want) in cases {
            let screen = screen(w, h, None);
            let scale = scale_for(screen, None);
            let got = banner_fit(screen, scale) * scale;
            assert!(close(got, want), "{w}x{h}: {got}");
        }
    }
}
