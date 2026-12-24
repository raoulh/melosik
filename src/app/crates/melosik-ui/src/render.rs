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
