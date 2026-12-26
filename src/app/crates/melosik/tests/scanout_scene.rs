//! A Slint scene drawn into a kept frame and copied by rectangles to three screen buffers, as
//! on a DRM display: each buffer shown must equal a whole redraw, and only what moves is drawn.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use melosik_scanout::{Rect, Scanout, Screen};
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PhysicalRegion, PremultipliedRgbaColor, RepaintBufferType, Rgb565Pixel,
    TargetPixel,
};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, PlatformError};

slint::slint! {
    #[edition = "1.19"]
    export component Scene inherits Window {
        in property <length> item-x: 10px;
        in property <bool> badge-shown;
        in property <float> veil: 0;
        background: #204060;
        Rectangle { x: 0; y: 60px; width: 100%; height: 60px; background: #806010; }
        Rectangle { x: root.item-x; y: 40px; width: 30px; height: 40px; background: #c02040; }
        Rectangle {
            x: 90px; y: 50px; width: 50px; height: 24px; background: #ffffff;
            opacity: root.veil;
        }
        // Last on purpose: when an item leaves, Slint also redraws the siblings declared after it.
        if root.badge-shown: Rectangle {
            x: 100px; y: 10px; width: 20px; height: 20px; background: #20e080;
        }
    }
}

const WIDTH: usize = 160;
const HEIGHT: usize = 120;
const PADDING: u8 = 0xEE;
const PADDING_BYTES: usize = 32;

/// Gives each component the window prepared for it.
struct Windows(Rc<RefCell<VecDeque<Rc<MinimalSoftwareWindow>>>>);

impl Platform for Windows {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.borrow_mut().pop_front().unwrap())
    }
}

fn rects(region: &PhysicalRegion) -> Vec<Rect> {
    region
        .iter()
        .map(|(origin, size)| Rect {
            x: origin.x as usize,
            y: origin.y as usize,
            width: size.width as usize,
            height: size.height as usize,
        })
        .collect()
}

struct Bench {
    kept: (Scene, Rc<MinimalSoftwareWindow>),
    redrawn: (Scene, Rc<MinimalSoftwareWindow>),
    scanout: Scanout,
    buffers: VecDeque<(Vec<u8>, u8)>,
}

impl Bench {
    fn new(queue: &RefCell<VecDeque<Rc<MinimalSoftwareWindow>>>, bytes_per_pixel: usize) -> Self {
        let scene = || {
            let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            queue.borrow_mut().push_back(window.clone());
            let scene = Scene::new().unwrap();
            window.set_size(PhysicalSize::new(WIDTH as u32, HEIGHT as u32));
            scene.show().unwrap();
            (scene, window)
        };
        let pitch = WIDTH * bytes_per_pixel + PADDING_BYTES;
        Self {
            kept: scene(),
            redrawn: scene(),
            scanout: Scanout::default(),
            buffers: (0..3).map(|_| (vec![PADDING; pitch * HEIGHT], 0)).collect(),
        }
    }

    /// Changes both scenes, shows the next buffer and compares it with the whole redraw.
    /// Returns the pixels drawn and the bytes copied.
    fn show<P: TargetPixel + bytemuck::Pod>(
        &mut self,
        what: &str,
        change: impl Fn(&Scene),
    ) -> (usize, usize) {
        change(&self.kept.0);
        change(&self.redrawn.0);

        let bytes_per_pixel = size_of::<P>();
        let screen = Screen {
            width: WIDTH,
            height: HEIGHT,
            bytes_per_pixel,
            rotated: false,
        };
        let (mut buffer, age) = self.buffers.pop_front().unwrap();
        let mut drawn = 0;
        let mut copied = 0;
        self.kept.1.request_redraw();
        self.kept.1.draw_if_needed(|renderer| {
            let draw = |pixels: &mut [u8], kept| {
                renderer.set_repaint_buffer_type(if kept {
                    RepaintBufferType::ReusedBuffer
                } else {
                    RepaintBufferType::NewBuffer
                });
                let rects =
                    rects(&renderer.render(bytemuck::cast_slice_mut::<_, P>(pixels), WIDTH));
                drawn = rects.iter().map(|rect| rect.width * rect.height).sum();
                Ok::<_, PlatformError>(rects)
            };
            copied = self.scanout.frame(screen, age, &mut buffer, draw).unwrap();
        });
        self.scanout.shown();
        for (_, age) in &mut self.buffers {
            *age += u8::from(*age != 0);
        }

        let mut expected = vec![<P as bytemuck::Zeroable>::zeroed(); WIDTH * HEIGHT];
        self.redrawn.1.request_redraw();
        assert!(self.redrawn.1.draw_if_needed(|renderer| {
            renderer.render(&mut expected, WIDTH);
        }));
        let expected: &[u8] = bytemuck::cast_slice(&expected);
        let row_bytes = WIDTH * bytes_per_pixel;
        for (y, row) in buffer.chunks(row_bytes + PADDING_BYTES).enumerate() {
            let (pixels, padding) = row.split_at(row_bytes);
            assert!(
                pixels == &expected[y * row_bytes..][..row_bytes],
                "{what}: row {y} is stale"
            );
            assert!(
                padding.iter().all(|byte| *byte == PADDING),
                "{what}: padding of row {y}"
            );
        }
        self.buffers.push_back((buffer, 1));
        (drawn, copied)
    }

    fn settle<P: TargetPixel + bytemuck::Pod>(&mut self) {
        for _ in 0..6 {
            self.show::<P>("settling", |_| {});
        }
        assert_eq!(self.show::<P>("settled", |_| {}), (0, 0));
    }

    fn run<P: TargetPixel + bytemuck::Pod>(&mut self) {
        let bytes = size_of::<P>();
        self.settle::<P>();

        const ITEM: usize = 30 * 40;
        for step in 1..=20_usize {
            let (drawn, copied) = self.show::<P>(&format!("move {step}"), |scene| {
                scene.set_item_x(10.0 + 5.0 * step as f32);
            });
            // Where the item was and where it is; two more steps for the frames missed.
            assert!(
                (ITEM..=2 * ITEM).contains(&drawn),
                "move {step}: {drawn} pixels"
            );
            assert!(
                copied <= (30 + 3 * 5) * 40 * bytes,
                "move {step}: {copied} bytes"
            );
        }
        self.settle::<P>();

        const BADGE: usize = 20 * 20;
        for shown in [true, false, true] {
            let (drawn, copied) = self.show::<P>("badge", |scene| scene.set_badge_shown(shown));
            assert_eq!(
                (drawn, copied),
                (BADGE, BADGE * bytes),
                "badge shown: {shown}"
            );
        }
        self.settle::<P>();

        const VEIL: usize = 50 * 24;
        for step in 1..=16_u8 {
            let (drawn, copied) = self.show::<P>(&format!("fade {step}"), |scene| {
                scene.set_veil(f32::from(step) / 16.0);
            });
            assert_eq!((drawn, copied), (VEIL, VEIL * bytes), "fade {step}");
        }
        self.settle::<P>();
    }
}

#[test]
fn shown_buffers_equal_whole_redraws_and_only_the_items_are_drawn() {
    let queue = Rc::default();
    slint::platform::set_platform(Box::new(Windows(Rc::clone(&queue)))).unwrap();
    Bench::new(&queue, size_of::<PremultipliedRgbaColor>()).run::<PremultipliedRgbaColor>();
    Bench::new(&queue, size_of::<Rgb565Pixel>()).run::<Rgb565Pixel>();
}
