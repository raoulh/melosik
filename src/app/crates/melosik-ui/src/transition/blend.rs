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
fn mix(from: Option<&Buffer>, to: &Buffer) -> Buffer {
    let from = from.map(SharedPixelBuffer::as_slice);
    let half = |a: u8, b: u8| (u16::from(a) + u16::from(b)).div_ceil(2) as u8;
    let mut mixed = Buffer::new(to.width(), to.height());
    let pixels = mixed.make_mut_slice().iter_mut().zip(to.as_slice());
    for (i, (pixel, to)) in pixels.enumerate() {
        let from = from.map_or(PAGE, |from| from[i]);
        *pixel = Rgb8Pixel::new(half(from.r, to.r), half(from.g, to.g), half(from.b, to.b));
    }
    mixed
}

/// Whether `fade` still shows the mixed background.
fn half_way(fade: f32) -> bool {
    fade <= 0.5
}

/// The background at `fade` on the way from `from` to `to`.
pub(crate) fn between(from: Option<&Buffer>, to: &Buffer, fade: f32) -> Image {
    Image::from_rgb8(if half_way(fade) {
        mix(from, to)
    } else {
        to.clone()
    })
}

/// The backgrounds of the fade in progress.
#[derive(Clone, Debug)]
pub(super) struct Mixed {
    half: Arc<Buffer>,
    last: Buffer,
}

impl Mixed {
    /// `None` unless `covers` were mixed from the very background `shown` on the window: from
    /// another one, the first step would be a jump.
    pub(super) fn new(covers: &CoverPixels, shown: &Image) -> Option<Self> {
        let blend = covers.blend.as_ref()?;
        let at = |buffer: Option<&Buffer>| buffer.map(|b| b.as_bytes().as_ptr());
        (at(blend.from.as_ref()) == at(shown.to_rgb8().as_ref())).then(|| Self {
            half: blend.half.clone(),
            last: covers.backdrop.clone(),
        })
    }

    pub(super) fn at(&self, fade: f32) -> Image {
        let shown = if half_way(fade) {
            &*self.half
        } else {
            &self.last
        };
        Image::from_rgb8(shown.clone())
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
        let steps = (1..=8).map(|step| first(&mixed.at(step as f32 / 8.0)).r);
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
        assert_eq!(first(&mixed.at(0.1)), Rgb8Pixel::new(0x4d, 0x49, 0x4a));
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
