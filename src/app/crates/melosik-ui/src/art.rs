//! Cover art resizing and the blurred, shaded backdrop of the screens (kit.css `.bg` and
//! `.shade`). Computed once per track and size, off the UI thread.

use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

/// Side the cover is reduced to before the blur: the blur then costs the same at any size.
const BLUR_SIDE: u32 = 120;
/// Three box passes approach the CSS gaussian; 6 px at 120 is about 48 px at 720.
const BLUR_RADIUS: usize = 6;
const BLUR_PASSES: usize = 3;
/// `.bg` overflows the screen by 90 px on each side of 720: its blurred edges are not seen.
const CROP: f32 = 0.8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    /// Packed RGB, row by row.
    pub pixels: Vec<u8>,
}

impl RgbImage {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        (pixels.len() == width as usize * height as usize * 3 && width > 0 && height > 0).then_some(
            Self {
                width,
                height,
                pixels,
            },
        )
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = (y as usize * self.width as usize + x as usize) * 3;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    pub fn to_slint(&self) -> Image {
        Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
            &self.pixels,
            self.width,
            self.height,
        ))
    }
}

/// Weights of a triangle filter widened by the reduction ratio: averages on the way down,
/// interpolates on the way up.
fn weights(src: u32, dst: u32) -> Vec<(usize, Vec<f32>)> {
    let ratio = src as f32 / dst as f32;
    let support = ratio.max(1.0);
    (0..dst)
        .map(|o| {
            let center = (o as f32 + 0.5) * ratio - 0.5;
            let first = (center - support).floor().max(0.0) as usize;
            let last = ((center + support).ceil() as usize).min(src as usize - 1);
            let mut w: Vec<f32> = (first..=last)
                .map(|i| (1.0 - (i as f32 - center).abs() / support).max(0.0))
                .collect();
            let sum: f32 = w.iter().sum();
            if sum > 0.0 {
                w.iter_mut().for_each(|v| *v /= sum);
            } else {
                // Upscaling past the last source pixel: take it.
                w.iter_mut().for_each(|v| *v = 0.0);
                if let Some(v) = w.last_mut() {
                    *v = 1.0;
                }
            }
            (first, w)
        })
        .collect()
}

fn resample(src: &[f32], sw: usize, sh: usize, dw: u32, dh: u32) -> Vec<f32> {
    let (dw, dh) = (dw as usize, dh as usize);
    let wx = weights(sw as u32, dw as u32);
    let wy = weights(sh as u32, dh as u32);
    let mut tmp = vec![0.0; dw * sh * 3];
    for y in 0..sh {
        for (x, (first, w)) in wx.iter().enumerate() {
            for c in 0..3 {
                tmp[(y * dw + x) * 3 + c] = w
                    .iter()
                    .enumerate()
                    .map(|(k, wk)| wk * src[(y * sw + first + k) * 3 + c])
                    .sum();
            }
        }
    }
    let mut out = vec![0.0; dw * dh * 3];
    for (y, (first, w)) in wy.iter().enumerate() {
        for x in 0..dw {
            for c in 0..3 {
                out[(y * dw + x) * 3 + c] = w
                    .iter()
                    .enumerate()
                    .map(|(k, wk)| wk * tmp[((first + k) * dw + x) * 3 + c])
                    .sum();
            }
        }
    }
    out
}

fn to_f32(img: &RgbImage) -> Vec<f32> {
    img.pixels.iter().map(|&v| f32::from(v)).collect()
}

fn to_u8(width: u32, height: u32, data: &[f32]) -> RgbImage {
    RgbImage {
        width,
        height,
        pixels: data
            .iter()
            .map(|v| v.round().clamp(0.0, 255.0) as u8)
            .collect(),
    }
}

pub fn resize(img: &RgbImage, width: u32, height: u32) -> RgbImage {
    let width = width.max(1);
    let height = height.max(1);
    let out = resample(
        &to_f32(img),
        img.width as usize,
        img.height as usize,
        width,
        height,
    );
    to_u8(width, height, &out)
}

/// One horizontal box pass, edges clamped, written transposed so the next call blurs the
/// other axis.
fn box_pass_transposed(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut out = vec![0.0; w * h * 3];
    let n = (2 * r + 1) as f32;
    for y in 0..h {
        let row = |x: isize, c: usize| src[(y * w + x.clamp(0, w as isize - 1) as usize) * 3 + c];
        for c in 0..3 {
            let mut acc: f32 = (-(r as isize)..=r as isize).map(|x| row(x, c)).sum();
            for x in 0..w {
                out[(x * h + y) * 3 + c] = acc / n;
                acc += row(x as isize + r as isize + 1, c) - row(x as isize - r as isize, c);
            }
        }
    }
    out
}

pub fn blur(img: &RgbImage, radius: usize, passes: usize) -> RgbImage {
    let (mut w, mut h) = (img.width as usize, img.height as usize);
    let mut data = to_f32(img);
    for _ in 0..passes * 2 {
        data = box_pass_transposed(&data, w, h, radius);
        std::mem::swap(&mut w, &mut h);
    }
    to_u8(img.width, img.height, &data)
}

fn crop_center(img: &RgbImage, keep: f32) -> RgbImage {
    let cw = ((img.width as f32 * keep).round() as u32).clamp(1, img.width);
    let ch = ((img.height as f32 * keep).round() as u32).clamp(1, img.height);
    let (x0, y0) = ((img.width - cw) / 2, (img.height - ch) / 2);
    let mut pixels = Vec::with_capacity(cw as usize * ch as usize * 3);
    for y in y0..y0 + ch {
        let start = (y as usize * img.width as usize + x0 as usize) * 3;
        pixels.extend_from_slice(&img.pixels[start..start + cw as usize * 3]);
    }
    RgbImage {
        width: cw,
        height: ch,
        pixels,
    }
}

/// `.shade`: black at 60 % over everything, then a radial vignette, 78 % ellipse centered at
/// 50 % 46 %, transparent up to 28 % and black at 55 % at its edge.
fn shade(img: &mut RgbImage) {
    let (w, h) = (img.width as f32, img.height as f32);
    let (cx, cy, rx, ry) = (0.5 * w, 0.46 * h, 0.78 * w, 0.78 * h);
    for y in 0..img.height {
        for x in 0..img.width {
            let dx = (x as f32 + 0.5 - cx) / rx;
            let dy = (y as f32 + 0.5 - cy) / ry;
            let d = dx.hypot(dy);
            let vignette = 0.55 * ((d - 0.28) / 0.72).clamp(0.0, 1.0);
            let k = 0.4 * (1.0 - vignette);
            let i = (y as usize * img.width as usize + x as usize) * 3;
            for v in &mut img.pixels[i..i + 3] {
                *v = (f32::from(*v) * k).round() as u8;
            }
        }
    }
}

/// The backdrop of a square viewport of `side` pixels.
pub fn backdrop(cover: &RgbImage, side: u32) -> RgbImage {
    let small = resize(cover, BLUR_SIDE, BLUR_SIDE);
    let blurred = blur(&small, BLUR_RADIUS, BLUR_PASSES);
    let mut out = resize(&crop_center(&blurred, CROP), side, side);
    shade(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, rgb: [u8; 3]) -> RgbImage {
        RgbImage::new(w, h, rgb.repeat((w * h) as usize)).unwrap()
    }

    fn halves(w: u32, h: u32) -> RgbImage {
        let mut px = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                px.extend_from_slice(if x < w / 2 {
                    &[0, 0, 0]
                } else {
                    &[255, 255, 255]
                });
            }
        }
        RgbImage::new(w, h, px).unwrap()
    }

    #[test]
    fn rejects_a_buffer_of_the_wrong_size() {
        assert!(RgbImage::new(2, 2, vec![0; 11]).is_none());
        assert!(RgbImage::new(0, 2, vec![]).is_none());
        assert!(RgbImage::new(2, 2, vec![0; 12]).is_some());
    }

    #[test]
    fn resize_keeps_a_solid_color_both_ways() {
        let img = solid(50, 30, [200, 100, 50]);
        for (w, h) in [(10, 7), (120, 120), (1, 1), (720, 3)] {
            let out = resize(&img, w, h);
            assert_eq!((out.width, out.height), (w, h));
            assert!(out.pixels.chunks(3).all(|p| p == [200, 100, 50]), "{w}x{h}");
        }
        assert_eq!(resize(&img, 0, 0).width, 1);
    }

    #[test]
    fn resize_down_averages_and_up_interpolates() {
        // The triangle reaches half into the other side: each output stays dominated by its own.
        let down = resize(&halves(100, 10), 2, 1);
        let (left, right) = (down.pixel(0, 0)[0], down.pixel(1, 0)[0]);
        assert!(
            left > 0 && left < 64 && right > 191 && right < 255,
            "{left} {right}"
        );
        let up = resize(&halves(2, 1), 9, 1);
        let row: Vec<u8> = (0..9).map(|x| up.pixel(x, 0)[0]).collect();
        assert_eq!(row[0], 0);
        assert_eq!(row[8], 255);
        assert!(row.windows(2).all(|p| p[0] <= p[1]), "{row:?}");
        assert!(row[4] > 50 && row[4] < 205, "{row:?}");
    }

    #[test]
    fn blur_spreads_an_edge_and_keeps_a_solid_color() {
        let img = solid(20, 12, [10, 20, 30]);
        assert_eq!(blur(&img, 3, 2), img);
        let out = blur(&halves(40, 4), 2, 1);
        assert_eq!(out.pixel(0, 0)[0], 0);
        assert_eq!(out.pixel(39, 3)[0], 255);
        let mid = out.pixel(20, 2)[0];
        assert!(mid > 0 && mid < 255);
        assert_eq!(out.pixel(20, 0), out.pixel(20, 3));
    }

    #[test]
    fn crop_keeps_the_center() {
        let out = crop_center(&halves(10, 10), 0.8);
        assert_eq!((out.width, out.height), (8, 8));
        assert_eq!(out.pixel(0, 0)[0], 0);
        assert_eq!(out.pixel(7, 7)[0], 255);
        let one = crop_center(&solid(1, 1, [1, 2, 3]), 0.1);
        assert_eq!((one.width, one.height), (1, 1));
    }

    #[test]
    fn backdrop_is_darkened_more_at_the_edges() {
        for side in [400, 480, 720] {
            let out = backdrop(&solid(300, 300, [250, 250, 250]), side);
            assert_eq!((out.width, out.height), (side, side));
            let center = out.pixel(side / 2, side * 46 / 100)[0];
            let corner = out.pixel(0, 0)[0];
            assert_eq!(center, 100, "center keeps 40 %");
            assert!(corner < 70 && corner > 40, "corner {corner}");
            assert!(out.pixel(side / 2, side - 1)[0] < center);
        }
    }

    #[test]
    fn converts_to_a_slint_image() {
        let image = solid(4, 3, [1, 2, 3]).to_slint();
        assert_eq!((image.size().width, image.size().height), (4, 3));
    }
}
