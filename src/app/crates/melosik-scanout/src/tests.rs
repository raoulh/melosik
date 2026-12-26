use std::convert::Infallible;

use super::*;

const PADDING: u8 = 0xEE;

/// xorshift: the sequences are the same at every run.
struct Random(u32);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % bound
    }

    fn rect(&mut self, screen: Screen) -> Rect {
        let (x, y) = (self.below(screen.width), self.below(screen.height));
        Rect {
            x,
            y,
            width: 1 + self.below(screen.width - x),
            height: 1 + self.below(screen.height - y),
        }
    }
}

fn screen(bytes_per_pixel: usize) -> Screen {
    Screen {
        width: 23,
        height: 17,
        bytes_per_pixel,
        rotated: false,
    }
}

fn fill(screen: Screen, pixels: &mut [u8], rect: Rect, color: u8) {
    for y in rect.y..rect.y + rect.height {
        let row = &mut pixels[y * screen.row_bytes()..][..screen.row_bytes()];
        row[rect.x * screen.bytes_per_pixel..][..rect.width * screen.bytes_per_pixel].fill(color);
    }
}

/// The buffers of a display that turns them over, with the ages the DRM backend gives them: 0
/// until a buffer has been drawn once, then the number of buffers.
struct Display {
    screen: Screen,
    pitch: usize,
    back_to_front: VecDeque<(Vec<u8>, u8)>,
    scanout: Scanout,
    /// What a whole redraw of the current frame gives.
    expected: Vec<u8>,
}

impl Display {
    fn new(screen: Screen, buffers: usize, padding: usize) -> Self {
        let pitch = screen.row_bytes() + padding;
        Self {
            screen,
            pitch,
            back_to_front: (0..buffers)
                .map(|_| (vec![PADDING; pitch * screen.height], 0))
                .collect(),
            scanout: Scanout::default(),
            expected: vec![0; screen.row_bytes() * screen.height],
        }
    }

    /// Paints `rects` and copies the frame; returns the bytes copied and whether the frame
    /// before had been kept.
    fn draw(&mut self, rects: &[(Rect, u8)]) -> (usize, bool) {
        let screen = self.screen;
        for (rect, color) in rects {
            fill(screen, &mut self.expected, *rect, *color);
        }
        let expected = &self.expected;
        let (buffer, age) = &mut self.back_to_front[0];
        let mut was_kept = false;
        let Ok(copied) = self.scanout.frame(screen, *age, buffer, |pixels, kept| {
            assert_eq!(pixels.len(), screen.row_bytes() * screen.height);
            was_kept = kept;
            if kept {
                rects
                    .iter()
                    .for_each(|(rect, color)| fill(screen, pixels, *rect, *color));
            } else {
                pixels.copy_from_slice(expected);
            }
            Ok::<_, Infallible>(rects.iter().map(|(rect, _)| *rect).collect::<Vec<_>>())
        });
        (copied, was_kept)
    }

    fn turn_over(&mut self) {
        let (buffer, _) = self.back_to_front.pop_front().unwrap();
        for (_, age) in &mut self.back_to_front {
            *age += u8::from(*age != 0);
        }
        self.back_to_front.push_back((buffer, 1));
    }

    fn assert_front_is_whole_redraw(&self, context: &str) {
        let front = &self.back_to_front[self.back_to_front.len() - 1].0;
        for (y, row) in front.chunks(self.pitch).enumerate() {
            let (pixels, padding) = row.split_at(self.screen.row_bytes());
            let expected = &self.expected[y * self.screen.row_bytes()..][..pixels.len()];
            assert_eq!(pixels, expected, "{context}, row {y}");
            assert!(
                padding.iter().all(|byte| *byte == PADDING),
                "{context}, padding of row {y}"
            );
        }
    }

    fn show(&mut self, rects: &[(Rect, u8)], context: &str) -> usize {
        let (copied, _) = self.draw(rects);
        self.turn_over();
        self.scanout.shown();
        self.assert_front_is_whole_redraw(context);
        copied
    }

    /// Unchanged frames, until every buffer has the age of its turn.
    fn settle(&mut self) {
        for _ in 0..2 * self.back_to_front.len() {
            self.show(&[], "settling");
        }
    }

    fn whole(&self) -> usize {
        self.expected.len()
    }
}

#[test]
fn every_shown_buffer_equals_a_whole_redraw() {
    // Five buffers: older than what is remembered.
    for buffers in 1..=5 {
        for bytes_per_pixel in [2, 4] {
            for padding in [0, 12] {
                let screen = screen(bytes_per_pixel);
                let mut random = Random(0x5EED + buffers as u32);
                let mut display = Display::new(screen, buffers, padding);
                for frame in 0..200 {
                    let rects: Vec<_> = (0..random.below(4))
                        .map(|_| (random.rect(screen), random.below(256) as u8))
                        .collect();
                    let context = format!(
                        "{buffers} buffers, {bytes_per_pixel} bytes, padding {padding}, frame {frame}"
                    );
                    display.show(&rects, &context);
                }
            }
        }
    }
}

#[test]
fn an_age_that_changes_still_gives_a_whole_redraw() {
    let screen = screen(4);
    let mut random = Random(0xA6E);
    // A single buffer, replaced before each frame by what was shown `age` frames earlier.
    let mut display = Display::new(screen, 1, 12);
    let mut past = VecDeque::new();
    // Ages from within what is remembered to beyond it.
    let ages = [2, 4, 1, MAX_AGE + 1, 3, MAX_AGE + 2, 1, 2];
    for (frame, &age) in ages.iter().cycle().take(20 * ages.len()).enumerate() {
        if let Some(shown) = past.get(age - 1) {
            display.back_to_front[0] = (Vec::clone(shown), age as u8);
        }
        let rects = [(random.rect(screen), random.below(256) as u8)];
        display.show(&rects, &format!("age {age}, frame {frame}"));
        past.push_front(display.back_to_front[0].0.clone());
    }
}

#[test]
fn an_old_buffer_gets_a_whole_copy() {
    let mut display = Display::new(screen(4), MAX_AGE, 0);
    display.settle();
    assert_eq!(display.show(&[], "remembered"), 0);

    let mut display = Display::new(screen(4), MAX_AGE + 1, 0);
    display.settle();
    assert_eq!(display.show(&[], "forgotten"), display.whole());
}

#[test]
fn a_small_change_copies_its_rectangles_once() {
    for bytes_per_pixel in [2, 4] {
        let mut display = Display::new(screen(bytes_per_pixel), 3, 8);
        display.settle();
        let left = Rect {
            x: 2,
            y: 3,
            width: 6,
            height: 5,
        };
        let right = Rect {
            x: 5,
            y: 6,
            width: 6,
            height: 5,
        };
        assert_eq!(display.show(&[(left, 1)], "left"), 30 * bytes_per_pixel);
        // The two share 3×2 pixels.
        assert_eq!(display.show(&[(right, 2)], "both"), 54 * bytes_per_pixel);
        assert_eq!(display.show(&[], "both, late"), 54 * bytes_per_pixel);
        assert_eq!(display.show(&[], "right, late"), 30 * bytes_per_pixel);
        assert_eq!(display.show(&[], "nothing left"), 0);
    }
}

#[test]
fn whole_copies_until_each_buffer_has_been_drawn() {
    let mut display = Display::new(screen(4), 3, 0);
    let (copied, kept) = display.draw(&[]);
    assert_eq!((copied, kept), (display.whole(), false));
    display.turn_over();
    display.scanout.shown();
    let (copied, kept) = display.draw(&[]);
    assert_eq!((copied, kept), (display.whole(), true));
    display.turn_over();
    display.scanout.shown();
    assert_eq!(display.show(&[], "third"), display.whole());
    assert_eq!(display.show(&[], "fourth"), 0);
}

#[test]
fn a_new_size_starts_again() {
    let mut display = Display::new(screen(4), 1, 0);
    display.settle();
    assert_eq!(display.show(&[], "before"), 0);

    let larger = Screen {
        width: 40,
        height: 30,
        ..screen(4)
    };
    let scanout = std::mem::take(&mut display.scanout);
    display = Display {
        scanout,
        ..Display::new(larger, 1, 0)
    };
    // A stale age must not hide the change of size.
    display.back_to_front[0].1 = 1;
    let (copied, kept) = display.draw(&[]);
    assert_eq!((copied, kept), (display.whole(), false));
    display.turn_over();
    display.scanout.shown();
    display.assert_front_is_whole_redraw("resized");
    assert_eq!(display.show(&[], "after"), 0);
}

#[test]
fn a_rotated_screen_always_gets_whole_copies() {
    let rotated = Screen {
        rotated: true,
        ..screen(4)
    };
    let mut display = Display::new(rotated, 3, 0);
    display.settle();
    let (copied, kept) = display.draw(&[]);
    assert_eq!((copied, kept), (display.whole(), true));
}

#[test]
fn a_frame_that_was_not_shown_is_followed_by_whole_copies() {
    let rect = Rect {
        x: 1,
        y: 1,
        width: 4,
        height: 4,
    };
    // Whether the buffers had turned over before the failure.
    for turned_over in [false, true] {
        let mut display = Display::new(screen(4), 3, 0);
        display.settle();
        display.draw(&[(rect, 7)]);
        if turned_over {
            display.turn_over();
        }
        for frame in 0..3 {
            assert_eq!(
                display.show(&[], &format!("after, {frame}")),
                display.whole()
            );
        }
        assert_eq!(display.show(&[(rect, 8)], "partial again"), 16 * 4);
    }
}

#[test]
fn a_failed_drawing_is_drawn_again() {
    let mut display = Display::new(screen(4), 3, 0);
    display.settle();
    let failed = display.scanout.frame(
        display.screen,
        3,
        &mut display.back_to_front[0].0,
        |pixels, _| {
            pixels.fill(0x55);
            Err::<Vec<Rect>, _>("half drawn")
        },
    );
    assert_eq!(failed, Err("half drawn"));
    // Even a caller that ignores the error gets a whole frame.
    display.scanout.shown();
    let (copied, kept) = display.draw(&[]);
    assert_eq!((copied, kept), (display.whole(), false));
    display.turn_over();
    display.scanout.shown();
    display.assert_front_is_whole_redraw("after the failure");
}

#[test]
fn rectangles_outside_the_screen_are_clipped() {
    let mut display = Display::new(screen(4), 1, 4);
    display.settle();
    let (screen, buffer) = (display.screen, &mut display.back_to_front[0].0);
    let mut copied = |rect| {
        let Ok(copied) = display
            .scanout
            .frame(screen, 1, buffer, |_, _| Ok::<_, Infallible>([rect]));
        display.scanout.shown();
        copied
    };
    assert_eq!(
        copied(Rect {
            x: 20,
            y: 15,
            width: 100,
            height: 100
        }),
        3 * 2 * 4
    );
    assert_eq!(
        copied(Rect {
            x: 100,
            y: 100,
            width: 5,
            height: 5
        }),
        0
    );
}
