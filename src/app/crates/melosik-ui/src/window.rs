//! Rows read page by page around the visible window, for the Browse and Queue screens. The
//! rules are in docs/software/ui.md, "Browse".

use std::collections::BTreeMap;

use melosik_core::MENU_PAGE;

/// Repeater instances before the first window is reported.
pub const FIRST_WINDOW: u32 = 8;

struct Page<T> {
    items: Vec<T>,
    /// Shown until the list, which changed, is read again.
    stale: bool,
}

impl<T> From<Vec<T>> for Page<T> {
    fn from(items: Vec<T>) -> Self {
        Self {
            items,
            stale: false,
        }
    }
}

/// The rows of one list, `MENU_PAGE` per page, only some pages held.
pub struct Paged<T> {
    total: Option<u32>,
    pages: BTreeMap<u32, Page<T>>,
    /// First and last page to keep loaded.
    wanted: (u32, u32),
    /// False for a list held whole, whose pages are never dropped.
    bounded: bool,
}

impl<T> Paged<T> {
    /// A list read around its window.
    pub fn bounded() -> Self {
        Self::with(true)
    }

    /// A list given whole, filed with `insert`.
    pub fn whole() -> Self {
        Self::with(false)
    }

    fn with(bounded: bool) -> Self {
        Self {
            total: None,
            pages: BTreeMap::new(),
            wanted: (0, 0),
            bounded,
        }
    }

    pub fn total(&self) -> Option<u32> {
        self.total
    }

    pub fn set_total(&mut self, total: u32) {
        self.total = Some(total);
        self.pages.retain(|p, _| p * MENU_PAGE < total);
    }

    /// Drops every page; the window and the total are kept.
    pub fn clear(&mut self) {
        self.pages.clear();
    }

    /// Has the wanted pages read again, their rows kept until then; the others are dropped.
    pub fn reread(&mut self) {
        let (lo, hi) = self.wanted;
        self.pages.retain(|p, _| (lo..=hi).contains(p));
        for page in self.pages.values_mut() {
            page.stale = true;
        }
    }

    /// The rows shown, `first` to `first + count`: pages around them are wanted, those far
    /// from them are dropped. Returns false when the wanted pages did not change.
    pub fn set_window(&mut self, first: u32, count: u32) -> bool {
        let half = MENU_PAGE / 2;
        let wanted = (
            first.saturating_sub(half) / MENU_PAGE,
            first.saturating_add(count).saturating_add(half) / MENU_PAGE,
        );
        if wanted == self.wanted {
            return false;
        }
        self.wanted = wanted;
        if self.bounded {
            let (lo, hi) = wanted;
            self.pages.retain(|p, _| *p + 1 >= lo && *p <= hi + 1);
        }
        true
    }

    /// The first wanted page not held or to read again; the first page while the total is
    /// unknown.
    pub fn missing(&self) -> Option<u32> {
        let last = match self.total {
            None => return Some(self.wanted.0),
            Some(0) => return None,
            Some(total) => (total - 1) / MENU_PAGE,
        };
        (self.wanted.0..=self.wanted.1.min(last)).find(|p| !self.fresh(*p))
    }

    fn fresh(&self, page: u32) -> bool {
        self.pages.get(&page).is_some_and(|p| !p.stale)
    }

    /// Whether a page answered now would be held.
    pub fn keeps(&self, page: u32) -> bool {
        !self.bounded || (page + 1 >= self.wanted.0 && page <= self.wanted.1 + 1)
    }

    pub fn insert(&mut self, page: u32, items: Vec<T>) {
        self.pages.insert(page, items.into());
    }

    /// Files a page asked as page `index`, where the server says it starts, and keeps it as
    /// long as it is: a short page leaves its last rows unavailable, the rows after it keep
    /// their place. Returns the page it was filed at, if it was held.
    pub fn file(&mut self, index: u32, offset: u32, total: u32, mut items: Vec<T>) -> Option<u32> {
        let at = if offset.is_multiple_of(MENU_PAGE) {
            offset / MENU_PAGE
        } else {
            index
        };
        let held = self.keeps(at).then(|| {
            items.truncate(MENU_PAGE as usize);
            self.pages.insert(at, items.into());
            at
        });
        // Asked and not served: answered, so it is not asked again.
        if at != index && self.keeps(index) && !self.fresh(index) {
            self.pages.insert(index, Vec::new().into());
        }
        self.set_total(total);
        held
    }

    pub fn get(&self, index: u32) -> Option<&T> {
        self.pages
            .get(&(index / MENU_PAGE))?
            .items
            .get((index % MENU_PAGE) as usize)
    }

    /// The page of `index` was answered, with the row or without it.
    pub fn answered(&self, index: u32) -> bool {
        self.fresh(index / MENU_PAGE)
    }

    pub fn holds_none(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn loaded_pages(&self) -> Vec<u32> {
        self.pages.keys().copied().collect()
    }

    /// The page holding `index`, if held.
    pub fn page(&self, page: u32) -> Option<&[T]> {
        self.pages.get(&page).map(|p| p.items.as_slice())
    }
}

/// The repeater's rows for the visible rows `(first, count)`: a screen above and below them,
/// as `(first row, length)`. The length only changes with the total.
pub fn rows_around(visible: (u32, u32), total: u32) -> (u32, u32) {
    let (vis_first, vis_count) = visible;
    let len = vis_count.saturating_mul(3).min(total);
    let first = vis_first.saturating_sub(vis_count).min(total - len);
    (first, len)
}
