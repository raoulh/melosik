//! From the covers of a strip to an album and back, and the covers asked for on the way.

use super::*;
use crate::scenes::strip::STRIP_SIZES;

const LINE: f32 = 292.0;
const ROW: f32 = 101.0;

/// A rig whose window is a strip, touched in the pixels of its own canvas.
struct Strip {
    sized: Sized,
}

fn album(i: u32) -> MenuItem {
    MenuItem {
        icon: Some(CoverRef::Artwork(format!("cover {i}"))),
        ..row(OpenedKind::Album, true)
    }
}

fn albums(start: u32, total: u32) -> MenuPage {
    MenuPage {
        items: (start..total.min(start + MENU_PAGE)).map(album).collect(),
        ..page(start, total)
    }
}

impl Strip {
    fn new(size: (u32, u32)) -> Self {
        let rig = Rig::new();
        let strip = Self {
            sized: Sized { rig, size },
        };
        strip.turn(size);
        strip
    }

    fn turn(&self, (width_px, height_px): (u32, u32)) {
        let screen = crate::ScreenInfo {
            width_px,
            height_px,
            diagonal_mm: None,
        };
        assert!(crate::set_strip(&self.sized.rig.ui, screen));
        self.sized.draw();
    }

    fn unit(&self) -> f32 {
        self.sized.size.1 as f32 / 594.0
    }

    fn width(&self) -> f32 {
        self.sized.size.0 as f32 / self.unit()
    }

    fn finger(&self, path: &[(f32, f32)]) {
        let unit = self.unit();
        let path: Vec<_> = path.iter().map(|(x, y)| (x * unit, y * unit)).collect();
        crate::tests::delete::finger(&self.sized.rig.ui, 100, &path);
        crate::render::advance_clock(std::time::Duration::from_secs(2));
        self.sized.draw();
        self.sized.draw();
    }

    /// Answers with `total` albums, thirty tracks in each.
    fn serve(&self, total: u32) {
        let mut done = 0;
        loop {
            self.sized.draw();
            let sent = self.sized.rig.sink.sent.borrow()[done..].to_vec();
            if sent.is_empty() {
                return;
            }
            done += sent.len();
            for cmd in sent {
                let UiCommand::Lms(request) = &cmd else {
                    continue;
                };
                let LmsAction::Menu { start, .. } = request.action else {
                    continue;
                };
                let level = if param(&cmd, "mode").is_some() {
                    tracks(start, 30)
                } else {
                    albums(start, total)
                };
                self.sized.rig.reply(&cmd, Ok(LmsReply::Menu(level)));
            }
        }
    }

    /// The covers of `total` albums.
    fn grid(&self, total: u32) {
        let ui = &self.sized.rig.ui;
        self.sized.rig.home();
        ui.invoke_browse_open_home(1);
        self.serve(total);
        if !self.sized.rig.data().grid {
            ui.invoke_browse_toggle();
        }
        self.serve(total);
        assert!(self.sized.rig.data().grid);
    }

    fn scroll(&self, x: f32, by: f32) {
        self.finger(&[(x, 540.0), (x, 540.0 - by), (x, 540.0 - by)]);
    }

    /// The pixels of a box of the canvas.
    fn part(&self, [left, top, right, bottom]: [f32; 4]) -> Vec<slint::Rgb8Pixel> {
        let unit = self.unit();
        let shot = self.sized.draw();
        let px = |l: f32| (l * unit).round() as u32;
        (px(top)..px(bottom))
            .flat_map(|y| (px(left)..px(right)).map(move |x| (x, y)))
            .map(|(x, y)| shot.pixel(x, y))
            .collect()
    }

    fn last_asked(&self) -> Vec<(CoverRef, u32)> {
        self.sized.rig.thumbs.last.borrow().clone()
    }
}

#[test]
fn the_covers_are_where_they_were_left_when_an_album_closes() {
    for size in STRIP_SIZES {
        let strip = Strip::new(size);
        strip.grid(300);
        let x = strip.width() / 2.0;
        for _ in 0..3 {
            strip.scroll(x, 1.4 * LINE);
            strip.serve(300);
        }
        let whole = [0.0, 0.0, strip.width(), 594.0];
        let left = strip.part(whole);
        let depth = strip.sized.depth();
        strip.finger(&[(128.0, 330.0)]);
        strip.serve(300);
        assert_eq!(strip.sized.depth(), depth + 1, "{size:?}");
        assert!(head(&strip.sized.rig).shown, "{size:?}");
        strip.scroll(800.0, 3.0 * ROW);
        assert!(strip.part(whole) != left, "{size:?}");
        strip.finger(&[(60.0, 44.0)]);
        assert_eq!(strip.sized.depth(), depth, "{size:?}");
        assert!(strip.part(whole) == left, "{size:?}: moved");
    }
}

#[test]
fn the_covers_of_a_strip_are_asked_at_the_size_they_are_shown() {
    for (size, columns) in STRIP_SIZES.into_iter().zip([8, 7, 9]) {
        let strip = Strip::new(size);
        strip.grid(300);
        let asked = strip.last_asked();
        // Two lines are in sight, the one under them is read ahead.
        assert!(asked.len() >= 2 * columns, "{size:?}: {}", asked.len());
        assert!(asked.len() <= 3 * columns, "{size:?}: {}", asked.len());
        assert!(asked.iter().all(|(_, side)| *side == 140), "{size:?}");

        strip.finger(&[(128.0, 200.0)]);
        strip.serve(300);
        let asked = strip.last_asked();
        let shown = CoverRef::Artwork("cover 0".into());
        assert_eq!(asked[0], (shown, 242), "{size:?}");
        assert!(asked[1..].iter().all(|(_, side)| *side == 140), "{size:?}");
    }
}

#[test]
fn the_left_of_a_strip_stays_when_the_list_cannot_be_read() {
    for size in STRIP_SIZES {
        for (kind, covered) in [
            (OpenedKind::Album, true),
            (OpenedKind::Album, false),
            (OpenedKind::Playlist, true),
            (OpenedKind::Folder, false),
        ] {
            let what = format!("{size:?} {kind:?} {covered}");
            let strip = Strip::new(size);
            let rig = &strip.sized.rig;
            let asked = rig.opening(row(kind, covered));
            let over = [0.0, 0.0, 540.0, 490.0];
            let keys = [0.0, 490.0, 540.0, 594.0];
            let loading = [strip.part(over), strip.part(keys)];
            rig.reply(&asked, Err(LmsFailure::Failed("no".into())));
            assert_eq!(rig.data().state, BrowseState::Error, "{what}");
            let failed = [strip.part(over), strip.part(keys)];
            assert!(failed[0] == loading[0], "{what}: moved");
            assert!(failed[1] != loading[1], "{what}: not greyed");

            let sent = strip.sized.sent();
            let middle = (546.0 + strip.width() - 24.0) / 2.0;
            let retry = (100..590_u16).step_by(20).find(|y| {
                strip.finger(&[(middle, f32::from(*y))]);
                strip.sized.sent() > sent
            });
            assert!(retry.is_some(), "{what}: no key to try again");
            assert_eq!(rig.data().state, BrowseState::Loading, "{what}");
            let again = [strip.part(over), strip.part(keys)];
            assert!(again == loading, "{what}: read again");
        }
    }
}
