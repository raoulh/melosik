//! Drawing straight into a DRM dumb buffer is slow: its memory is write-combined, so every
//! blended pixel is read back uncached, and with three buffers in turn the renderer has to draw
//! everything again. Here the renderer draws into one frame of ordinary memory that is never
//! swapped, and each screen buffer then receives only the rectangles it misses.

use std::collections::VecDeque;

pub mod frames;

/// Oldest screen buffer that is still updated by rectangles; an older one gets a whole copy.
pub const MAX_AGE: usize = 4;

/// Area in pixels, in the frame of reference of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: usize,
    pub height: usize,
    pub bytes_per_pixel: usize,
    /// Every copy is then a whole one, whatever rectangles the renderer reports.
    pub rotated: bool,
}

impl Screen {
    fn row_bytes(&self) -> usize {
        self.width * self.bytes_per_pixel
    }

    fn whole(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    fn clip(&self, rect: Rect) -> Rect {
        let x = rect.x.min(self.width);
        let y = rect.y.min(self.height);
        Rect {
            x,
            y,
            width: rect.width.min(self.width - x),
            height: rect.height.min(self.height - y),
        }
    }
}

/// The kept frame, and what the last shown frames changed in it.
#[derive(Default)]
pub struct Scanout {
    screen: Option<Screen>,
    /// `u32` for the alignment the renderer's pixel types need.
    pixels: Vec<u32>,
    /// Changes of the last frames, oldest first. Empty: the kept frame cannot be trusted, or
    /// what the screen buffers hold is unknown.
    history: VecDeque<Vec<Rect>>,
    shown: bool,
}

impl Scanout {
    /// Draws a frame, then brings `buffer` up to date with it. `age` is the number of frames
    /// since `buffer` was last drawn, 0 when its content is unknown; the length of a row,
    /// padding included, comes from the length of `buffer`.
    ///
    /// `draw` receives the kept frame, without padding, and whether it still holds the last
    /// one; if not, everything must be drawn. It returns what it changed.
    ///
    /// Returns the number of bytes copied. Without a call to [`Self::shown`] before the next
    /// frame, this one counts as never displayed.
    pub fn frame<R, E>(
        &mut self,
        screen: Screen,
        age: u8,
        buffer: &mut [u8],
        draw: impl FnOnce(&mut [u8], bool) -> Result<R, E>,
    ) -> Result<usize, E>
    where
        R: IntoIterator<Item = Rect>,
    {
        // Put back at the end only: a drawing that fails leaves nothing to trust.
        let mut history = std::mem::take(&mut self.history);
        let shown = std::mem::replace(&mut self.shown, false);
        let len = screen.row_bytes() * screen.height;
        if self.screen != Some(screen) {
            self.screen = Some(screen);
            self.pixels = vec![0; len.div_ceil(4)];
            history.clear();
        }
        if !shown {
            history.clear();
        }

        let kept = !history.is_empty();
        let pixels = &mut bytemuck::cast_slice_mut(&mut self.pixels)[..len];
        let mut changed: Vec<Rect> = draw(pixels, kept)?
            .into_iter()
            .map(|rect| screen.clip(rect))
            .collect();
        // Remembered as a change of everything, a whole copy also reaches the other buffers,
        // whether or not their ages advanced with the frame that was not shown.
        if !kept || screen.rotated {
            changed = vec![screen.whole()];
        }
        history.push_back(changed);
        if history.len() > MAX_AGE {
            history.pop_front();
        }

        let age = usize::from(age);
        let mut missing = if age == 0 || age > history.len() {
            vec![screen.whole()]
        } else {
            history.iter().rev().take(age).flatten().copied().collect()
        };
        self.history = history;
        Ok(copy(screen, &mut missing, pixels, buffer))
    }

    /// The last frame reached the display.
    pub fn shown(&mut self) {
        self.shown = true;
    }
}

/// Copies the union of `rects`, each pixel once: consecutive frames often change the same
/// place, and writing to the screen buffer is the slow part.
fn copy(screen: Screen, rects: &mut [Rect], pixels: &[u8], buffer: &mut [u8]) -> usize {
    let row_bytes = screen.row_bytes();
    let pitch = buffer.len() / screen.height.max(1);
    // A shorter row would spill onto the next one without a panic.
    debug_assert!(screen.height == 0 || pitch >= row_bytes);
    rects.sort_unstable_by_key(|rect| rect.x);
    let mut edges: Vec<usize> = rects
        .iter()
        .flat_map(|rect| [rect.y, rect.y + rect.height])
        .collect();
    edges.sort_unstable();
    edges.dedup();

    let mut copied = 0;
    for (&top, &bottom) in edges.iter().zip(edges.iter().skip(1)) {
        let mut done = 0;
        for rect in rects
            .iter()
            .filter(|r| r.y <= top && bottom <= r.y + r.height)
        {
            let from = done.max(rect.x);
            let to = rect.x + rect.width;
            if from >= to {
                continue;
            }
            done = to;
            let bytes = from * screen.bytes_per_pixel..to * screen.bytes_per_pixel;
            for y in top..bottom {
                buffer[y * pitch..][bytes.clone()]
                    .copy_from_slice(&pixels[y * row_bytes..][bytes.clone()]);
            }
            copied += bytes.len() * (bottom - top);
        }
    }
    copied
}

#[cfg(test)]
mod tests;
