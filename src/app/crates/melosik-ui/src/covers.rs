//! Covers of a list screen: the set in view asked off the UI thread, the images of the rows
//! in its window and of the header over them.

use std::collections::HashMap;
use std::rc::Rc;

use melosik_core::CoverRef;
use slint::Image;

use crate::browse_screen::{ThumbPixels, Thumbnails};

/// A thumbnail prepared, or `None` when it cannot be, with the side it was asked at.
pub type Arrived = (CoverRef, u32, Option<ThumbPixels>);

/// The thumbnail path holds one wanted set for every screen: a hidden screen asking would
/// replace the covers of the one shown, so nothing is asked until `enter`.
pub(crate) struct Covers {
    thumbs: Option<Rc<dyn Thumbnails>>,
    shown: bool,
    wanted: (Vec<CoverRef>, u32),
    images: HashMap<CoverRef, Image>,
    /// The cover of the header, larger than the one of a row.
    head: Option<(CoverRef, u32)>,
    head_image: Option<Image>,
    held: bool,
}

impl Covers {
    pub fn new(thumbs: Option<Rc<dyn Thumbnails>>) -> Self {
        Self {
            thumbs,
            shown: false,
            wanted: (Vec::new(), 0),
            images: HashMap::new(),
            head: None,
            head_image: None,
            held: false,
        }
    }

    /// Whether the screen that owns them is the page shown.
    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn enter(&mut self) {
        self.shown = true;
    }

    pub fn leave(&mut self) {
        self.shown = false;
        self.clear();
        self.ask();
    }

    pub fn want(&mut self, covers: Vec<CoverRef>, side: u32) {
        self.want_under(None, covers, side);
    }

    /// The covers of the rows, at `side`, and the one of the header over them, at its own.
    pub fn want_under(&mut self, head: Option<(CoverRef, u32)>, covers: Vec<CoverRef>, side: u32) {
        let wanted = (covers, side);
        if !self.shown || (self.wanted == wanted && self.head == head) {
            return;
        }
        let cover = |head: &Option<(CoverRef, u32)>| head.as_ref().map(|(c, _)| c.clone());
        if cover(&self.head) != cover(&head) {
            self.head_image = None;
        }
        self.head = head;
        self.wanted = wanted;
        self.held = false;
        self.ask();
    }

    /// Asks for nothing until covers are wanted again, as the page shows an error. A header
    /// that has its cover keeps it.
    pub fn hold(&mut self) {
        if !self.shown || self.held {
            return;
        }
        if self.head_image.is_none() {
            self.head = None;
        }
        self.wanted = (Vec::new(), 0);
        self.held = true;
        if let Some(thumbs) = &self.thumbs {
            thumbs.want(Vec::new());
        }
    }

    /// Drops the images of the rows that left the window.
    pub fn keep(&mut self, window: &[CoverRef]) {
        self.images.retain(|c, _| window.contains(c));
    }

    pub fn clear(&mut self) {
        self.images.clear();
        self.head = None;
        self.head_image = None;
        // The next rows may show the same covers: they are asked again for their images.
        self.wanted = (Vec::new(), 0);
        self.held = false;
    }

    pub fn get(&self, cover: &CoverRef) -> Option<&Image> {
        self.images.get(cover)
    }

    pub fn head(&self) -> Option<&Image> {
        self.head_image.as_ref()
    }

    /// Takes the covers prepared since the last call, but those no longer wanted; returns
    /// whether one is to be drawn.
    pub fn arrived(&mut self, arrived: Vec<Arrived>) -> bool {
        let mut changed = false;
        for (cover, at, pixels) in arrived {
            let Some(pixels) = pixels else {
                continue;
            };
            let heads = self
                .head
                .as_ref()
                .is_some_and(|h| h.0 == cover && h.1 == at);
            let in_rows = at == self.wanted.1 && self.wanted.0.contains(&cover);
            if !heads && !in_rows {
                continue;
            }
            let image = Image::from_rgb8(pixels);
            if heads {
                self.head_image = Some(image.clone());
            }
            if in_rows {
                self.images.insert(cover, image);
            }
            changed = true;
        }
        changed
    }

    fn ask(&mut self) {
        let Some(thumbs) = &self.thumbs else {
            return;
        };
        let (covers, side) = &self.wanted;
        let rows = covers.iter().map(|c| (c.clone(), *side));
        // The header first: it is the largest thing missing on the page.
        let ready = thumbs.want(self.head.iter().cloned().chain(rows).collect());
        self.arrived(ready);
    }
}
