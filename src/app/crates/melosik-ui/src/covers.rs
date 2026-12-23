//! Covers of a list screen: the set in view asked off the UI thread, the images of the rows
//! in its window.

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
}

impl Covers {
    pub fn new(thumbs: Option<Rc<dyn Thumbnails>>) -> Self {
        Self {
            thumbs,
            shown: false,
            wanted: (Vec::new(), 0),
            images: HashMap::new(),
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
        self.images.clear();
        self.ask(Vec::new(), 0);
    }

    pub fn want(&mut self, covers: Vec<CoverRef>, side: u32) {
        if !self.shown || (self.wanted.0 == covers && self.wanted.1 == side) {
            return;
        }
        self.ask(covers, side);
    }

    /// Drops the images of the rows that left the window.
    pub fn keep(&mut self, window: &[CoverRef]) {
        self.images.retain(|c, _| window.contains(c));
    }

    pub fn clear(&mut self) {
        self.images.clear();
        // The next rows may show the same covers: they are asked again for their images.
        self.wanted = (Vec::new(), 0);
    }

    pub fn get(&self, cover: &CoverRef) -> Option<&Image> {
        self.images.get(cover)
    }

    /// Takes the covers prepared since the last call, but those no longer wanted; returns
    /// whether one is to be drawn.
    pub fn arrived(&mut self, arrived: Vec<Arrived>) -> bool {
        let (covers, side) = &self.wanted;
        let mut changed = false;
        for (cover, at, pixels) in arrived {
            if let (true, Some(pixels)) = (at == *side && covers.contains(&cover), pixels) {
                self.images.insert(cover, Image::from_rgb8(pixels));
                changed = true;
            }
        }
        changed
    }

    fn ask(&mut self, covers: Vec<CoverRef>, side: u32) {
        self.wanted = (covers.clone(), side);
        let Some(thumbs) = &self.thumbs else {
            return;
        };
        for (cover, pixels) in thumbs.want(covers, side) {
            if let Some(pixels) = pixels {
                self.images.insert(cover, Image::from_rgb8(pixels));
            }
        }
    }
}
