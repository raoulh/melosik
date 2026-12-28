//! Screenless rendering with the software renderer: the screenshots and the UI tests.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel};

use crate::AppWindow;

/// Long enough for every page slide and fade to end before the frame is taken.
const SETTLE: Duration = Duration::from_secs(10);

thread_local! {
    static WINDOW: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
    static NOW: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

struct Offscreen;

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WINDOW.with(|w| *w.borrow_mut() = Some(window.clone()));
        Ok(window)
    }

    fn duration_since_start(&self) -> Duration {
        NOW.with(Cell::get)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("offscreen platform: {0}")]
    Platform(#[from] PlatformError),
    #[error("the window was not created by the offscreen platform")]
    NoWindow,
}

pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Rgb8Pixel>,
}

impl Capture {
    pub fn pixel(&self, x: u32, y: u32) -> Rgb8Pixel {
        self.pixels[(y * self.width + x) as usize]
    }
}

/// A window drawn into memory. Slint keeps one platform per thread: the first call on a
/// thread installs it, the next ones reuse it.
pub fn offscreen_window() -> Result<AppWindow, CaptureError> {
    // Already set on this thread: the window below still comes from it, or from another
    // platform, which render_capture reports as NoWindow.
    let _ = slint::platform::set_platform(Box::new(Offscreen));
    Ok(crate::new_window()?)
}

/// Moves the clock of this thread's offscreen platform and runs the timers it makes due.
pub fn advance_clock(by: Duration) {
    NOW.with(|n| n.set(n.get() + by));
    slint::platform::update_timers_and_animations();
}

/// Whether the last window created on this thread draws anything `by` later.
#[cfg(test)]
pub(crate) fn redrawn(by: Duration) -> bool {
    advance_clock(by);
    let window = WINDOW.with(|w| w.borrow().clone()).expect("a window");
    let size = window.size();
    let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
    window.draw_if_needed(|r| {
        r.render(&mut pixels, size.width as usize);
    })
}

/// A rectangle of physical pixels.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The last window created on this thread, redrawn into the same buffer: each frame paints
/// only what changed, as on the board, and says where. One per window: a second one would stay
/// black where nothing changes.
#[cfg(test)]
pub(crate) struct Partial {
    window: Rc<MinimalSoftwareWindow>,
    width: usize,
    pub pixels: Vec<Rgb8Pixel>,
}

#[cfg(test)]
impl Partial {
    pub fn new(ui: &impl ComponentHandle, width: u32, height: u32) -> Self {
        render_capture(ui, width, height).expect("a capture");
        let window = WINDOW.with(|w| w.borrow().clone()).expect("a window");
        let mut partial = Self {
            window,
            width: width as usize,
            pixels: vec![Rgb8Pixel::default(); width as usize * height as usize],
        };
        partial.window.request_redraw();
        partial.frame(Duration::ZERO);
        partial
    }

    /// The area painted `by` later, `None` when nothing changed.
    pub fn frame(&mut self, by: Duration) -> Option<Area> {
        advance_clock(by);
        let mut area = None;
        self.window.draw_if_needed(|r| {
            r.set_repaint_buffer_type(RepaintBufferType::ReusedBuffer);
            let region = r.render(&mut self.pixels, self.width);
            let (at, size) = (region.bounding_box_origin(), region.bounding_box_size());
            if size.width > 0 && size.height > 0 {
                area = Some(Area {
                    x: at.x,
                    y: at.y,
                    width: size.width,
                    height: size.height,
                });
            }
        });
        area
    }

    /// All the pixels once settled, drawn from nothing. The next frame paints everything again.
    pub fn settled(&self) -> Vec<Rgb8Pixel> {
        advance_clock(SETTLE);
        let mut pixels = vec![Rgb8Pixel::default(); self.pixels.len()];
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
            r.render(&mut pixels, self.width);
        });
        pixels
    }
}

/// The areas (x, y, width, height) of the last window created on this thread that `act` makes
/// drawn again, on a screen that keeps its previous frame.
#[cfg(test)]
pub(crate) fn damage(act: impl FnOnce()) -> Vec<(i32, i32, i32, i32)> {
    let window = WINDOW.with(|w| w.borrow().clone()).expect("a window");
    let size = window.size();
    let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
    window.request_redraw();
    window.draw_if_needed(|r| {
        // The renderer only knows what changed since a frame drawn in this mode.
        r.set_repaint_buffer_type(RepaintBufferType::ReusedBuffer);
        r.render(&mut pixels, size.width as usize);
    });
    act();
    let mut areas = Vec::new();
    window.draw_if_needed(|r| {
        let region = r.render(&mut pixels, size.width as usize);
        areas = region
            .iter()
            .map(|(at, size)| {
                (
                    at.x,
                    at.y,
                    size.width.cast_signed(),
                    size.height.cast_signed(),
                )
            })
            .collect();
    });
    areas
}

/// Renders the last window created on this thread at `width`×`height`, once at rest.
pub fn render_capture(
    ui: &impl ComponentHandle,
    width: u32,
    height: u32,
) -> Result<Capture, CaptureError> {
    render_after(ui, width, height, SETTLE)
}

/// The same `by` later: a page still sliding is drawn where it is.
pub(crate) fn render_after(
    ui: &impl ComponentHandle,
    width: u32,
    height: u32,
    by: Duration,
) -> Result<Capture, CaptureError> {
    let window = WINDOW
        .with(|w| w.borrow().clone())
        .ok_or(CaptureError::NoWindow)?;
    window.set_size(PhysicalSize::new(width, height));
    ui.show()?;
    advance_clock(by);
    window.request_redraw();
    let mut pixels = vec![Rgb8Pixel::default(); width as usize * height as usize];
    window.draw_if_needed(|r| {
        r.render(&mut pixels, width as usize);
    });
    Ok(Capture {
        width,
        height,
        pixels,
    })
}
