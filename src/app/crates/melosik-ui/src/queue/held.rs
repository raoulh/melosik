//! The track that a sheet, a swiped row or a move works on, found again when the queue changes
//! under it.

use melosik_core::{MENU_PAGE, Track};

/// Pages read to find a track again. In a longer queue it counts as lost: nothing tells whether
/// it is there twice without reading them all.
const SEARCHED: u32 = 20;

/// What became of the track held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldChange {
    /// The queue changed: its index is unknown until the pages are read again.
    Searching,
    /// It is in the queue once, at this index.
    Found(u32),
    /// The queue is the same, the current track is another one.
    Marked,
    /// It is no longer in the queue, or it is there twice.
    Lost,
}

pub(super) struct Held {
    id: i64,
    /// As it was read last: a track found far from the rows shown is not among those kept.
    track: Track,
    pub(super) index: u32,
    search: Option<Search>,
}

struct Search {
    /// The pages still to read, the closest to the last index known first.
    pages: Vec<u32>,
    found: Option<u32>,
}

impl Held {
    /// `None` for a track without an id: it could not be found again.
    pub(super) fn new(track: &Track, index: u32) -> Option<Self> {
        Some(Self {
            id: track.id?,
            track: track.clone(),
            index,
            search: None,
        })
    }

    pub(super) fn track(&self) -> &Track {
        &self.track
    }

    pub(super) fn searching(&self) -> bool {
        self.search.is_some()
    }

    /// The queue changed, and has `total` tracks now.
    pub(super) fn queue_changed(&mut self, total: u32) -> HeldChange {
        let count = total.div_ceil(MENU_PAGE);
        if count == 0 || count > SEARCHED {
            return HeldChange::Lost;
        }
        let near = self.index / MENU_PAGE;
        let mut pages: Vec<u32> = (0..count).collect();
        pages.sort_by_key(|page| page.abs_diff(near));
        self.search = Some(Search { pages, found: None });
        HeldChange::Searching
    }

    /// The next page to read to find the track.
    pub(super) fn wanted(&self) -> Option<u32> {
        self.search.as_ref()?.pages.first().copied()
    }

    /// The page `page` of the queue came, its first track at `offset`.
    pub(super) fn read(&mut self, page: u32, offset: u32, items: &[Track]) -> Option<HeldChange> {
        let search = self.search.as_mut()?;
        let asked = search.pages.iter().position(|p| *p == page)?;
        search.pages.remove(asked);
        for (index, track) in (offset..)
            .zip(items)
            .filter(|(_, track)| track.id == Some(self.id))
        {
            if search.found.replace(index).is_some() {
                return Some(HeldChange::Lost);
            }
            self.track = track.clone();
        }
        if !search.pages.is_empty() {
            return None;
        }
        let found = search.found;
        self.search = None;
        Some(match found {
            Some(index) => {
                self.index = index;
                HeldChange::Found(index)
            }
            None => HeldChange::Lost,
        })
    }
}
