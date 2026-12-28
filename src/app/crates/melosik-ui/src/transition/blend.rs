//! The background between two tracks. It is mixed ahead, off the UI thread: a translucent image
//! over the whole window costs the drawing thread several times an opaque one.

use std::sync::Arc;

use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

use crate::CoverPixels;

type Buffer = SharedPixelBuffer<Rgb8Pixel>;

/// `Theme.base`, which a page without a background image shows.
const PAGE: Rgb8Pixel = Rgb8Pixel {
    r: 0x1a,
    g: 0x12,
    b: 0x14,
};

/// The way from the background shown before to the one of a [`CoverPixels`]. One image only: each
/// redraws the whole window, and takes as much memory as the background itself.
#[derive(Clone, Debug)]
pub struct Blend {
    /// `None` for a page without a background image.
    pub from: Option<Buffer>,
    /// Shared, so that who mixed it can tell when the fade has let it go.
    pub half: Arc<Buffer>,
}

impl CoverPixels {
    /// Mixes the background of a fade from `before`, the one on the window. Costly: call it off
    /// the UI thread.
    #[must_use]
    pub fn over(self, before: Option<Buffer>) -> Self {
        if let Some(before) = &before {
            if (before.width(), before.height()) != (self.backdrop.width(), self.backdrop.height())
            {
                return self;
            }
            // The tracks of an album: with the very buffer shown, nothing is drawn again.
            if before.as_bytes() == self.backdrop.as_bytes() {
                return Self {
                    backdrop: before.clone(),
                    ..self
                };
            }
        }
        let half = Arc::new(mix(before.as_ref(), &self.backdrop));
        Self {
            blend: Some(Blend { from: before, half }),
            ..self
        }
    }
}

/// Half of each, rounded up.
fn half(a: Rgb8Pixel, b: Rgb8Pixel) -> Rgb8Pixel {
    let half = |a: u8, b: u8| ((u16::from(a) + u16::from(b) + 1) >> 1) as u8;
    Rgb8Pixel::new(half(a.r, b.r), half(a.g, b.g), half(a.b, b.b))
}

fn mix(from: Option<&Buffer>, to: &Buffer) -> Buffer {
    let Some(from) = from else {
        return half_to_page(to);
    };
    let mut mixed = Buffer::new(to.width(), to.height());
    let sources = from.as_slice().iter().zip(to.as_slice());
    for (pixel, (from, to)) in mixed.make_mut_slice().iter_mut().zip(sources) {
        *pixel = half(*from, *to);
    }
    mixed
}

/// Half way between `background` and the page without one, in either direction. The UI thread
/// runs it: the loop has neither a table nor a branch, so that it stays easy to vectorize.
#[must_use]
pub fn half_to_page(background: &Buffer) -> Buffer {
    let mut mixed = Buffer::new(background.width(), background.height());
    let pixels = mixed.make_mut_slice().iter_mut();
    for (pixel, shown) in pixels.zip(background.as_slice()) {
        *pixel = half(*shown, PAGE);
    }
    mixed
}

/// Whether `fade` still shows the mixed background.
fn half_way(fade: f32) -> bool {
    fade <= 0.5
}

/// The background at `fade` on the way from `from` to `to`, `None` for the plain page.
pub(crate) fn between(from: Option<&Buffer>, to: Option<&Buffer>, fade: f32) -> Option<Image> {
    let shown = match (from, to) {
        (from, Some(to)) if half_way(fade) => mix(from, to),
        (Some(from), None) if half_way(fade) => half_to_page(from),
        _ => to?.clone(),
    };
    Some(Image::from_rgb8(shown))
}

/// The backgrounds of the fade in progress.
#[derive(Clone, Debug)]
pub(super) struct Mixed {
    half: Arc<Buffer>,
    /// `None` for the plain page.
    last: Option<Buffer>,
}

impl Mixed {
    /// Towards a page without a background, mixed here from the one `shown`: `None` without one.
    pub(super) fn to_page(shown: &Image) -> Option<Self> {
        let half = Arc::new(half_to_page(&shown.to_rgb8()?));
        Some(Self { half, last: None })
    }

    /// `None` unless `covers` were mixed from the very background `shown` on the window: from
    /// another one, the first step would be a jump.
    pub(super) fn new(covers: &CoverPixels, shown: &Image) -> Option<Self> {
        let blend = covers.blend.as_ref()?;
        let at = |buffer: Option<&Buffer>| buffer.map(|b| b.as_bytes().as_ptr());
        (at(blend.from.as_ref()) == at(shown.to_rgb8().as_ref())).then(|| Self {
            half: blend.half.clone(),
            last: Some(covers.backdrop.clone()),
        })
    }

    /// `None` for the plain page.
    pub(super) fn at(&self, fade: f32) -> Option<Image> {
        let shown = if half_way(fade) {
            Some(&*self.half)
        } else {
            self.last.as_ref()
        };
        shown.cloned().map(Image::from_rgb8)
    }
}

#[cfg(test)]
mod tests {
    use slint::ComponentHandle;

    use super::*;
    use crate::Theme;
    use crate::render::offscreen_window;

    fn plain(side: u32, gray: u8) -> Buffer {
        let mut buffer = Buffer::new(side, side);
        buffer
            .make_mut_slice()
            .fill(Rgb8Pixel::new(gray, gray, gray));
        buffer
    }

    fn covers(gray: u8) -> CoverPixels {
        CoverPixels {
            cover: plain(2, gray),
            card: plain(1, gray),
            tile: plain(1, gray),
            backdrop: plain(4, gray),
            blend: None,
            of: None,
        }
    }

    fn first(image: &Image) -> Rgb8Pixel {
        image.to_rgb8().unwrap().as_slice()[0]
    }

    #[test]
    fn the_background_goes_half_way_from_the_one_before_first() {
        let before = plain(4, 200);
        let shown = Image::from_rgb8(before.clone());
        let mixed = Mixed::new(&covers(50).over(Some(before)), &shown).unwrap();
        let steps = (1..=8).map(|step| first(&mixed.at(step as f32 / 8.0).unwrap()).r);
        assert_eq!(
            steps.collect::<Vec<_>>(),
            [125, 125, 125, 125, 50, 50, 50, 50]
        );
    }

    #[test]
    fn without_a_background_before_it_starts_from_the_color_of_the_page() {
        let ui = offscreen_window().unwrap();
        let base = ui.global::<Theme>().get_base();
        assert_eq!(
            (base.red(), base.green(), base.blue()),
            (PAGE.r, PAGE.g, PAGE.b)
        );
        let mixed = Mixed::new(&covers(0x80).over(None), &Image::default()).unwrap();
        assert_eq!(
            first(&mixed.at(0.1).unwrap()),
            Rgb8Pixel::new(0x4d, 0x49, 0x4a)
        );
    }

    #[test]
    fn towards_no_background_it_goes_through_the_same_half_then_the_page() {
        let mixed = Mixed::to_page(&Image::from_rgb8(plain(4, 0x80))).unwrap();
        for fade in [0.125, 0.5] {
            let half = mixed.at(fade).unwrap().to_rgb8().unwrap();
            assert_eq!((half.width(), half.height()), (4, 4));
            assert!(
                half.as_slice()
                    .iter()
                    .all(|p| *p == Rgb8Pixel::new(0x4d, 0x49, 0x4a))
            );
        }
        assert!(mixed.at(0.625).is_none());
        assert!(mixed.at(1.0).is_none());
        assert!(Mixed::to_page(&Image::default()).is_none());
    }

    #[test]
    fn a_background_mixed_from_another_than_the_one_shown_is_not_used() {
        let covers = covers(50).over(Some(plain(4, 200)));
        assert!(Mixed::new(&covers, &Image::from_rgb8(plain(4, 200))).is_none());
        assert!(Mixed::new(&covers, &Image::default()).is_none());
        let unmixed = CoverPixels {
            blend: None,
            ..covers
        };
        assert!(Mixed::new(&unmixed, &Image::default()).is_none());
    }

    #[test]
    fn a_background_of_another_size_or_the_same_one_is_not_mixed() {
        assert!(covers(50).over(Some(plain(3, 200))).blend.is_none());
        let before = plain(4, 50);
        let same = covers(50).over(Some(before.clone()));
        assert!(same.blend.is_none());
        assert_eq!(
            same.backdrop.as_bytes().as_ptr(),
            before.as_bytes().as_ptr()
        );
    }
}
