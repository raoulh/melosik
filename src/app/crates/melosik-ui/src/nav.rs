//! Page navigation: a stack of pages, with the full-screen menu above it.

use crate::Page;

#[derive(Clone, Debug)]
pub struct Navigator {
    /// Never empty: the bottom is the page a menu entry chose.
    stack: Vec<Page>,
    menu_open: bool,
}

impl Default for Navigator {
    fn default() -> Self {
        Self::at(Page::Clock, false)
    }
}

impl Navigator {
    pub fn at(page: Page, menu_open: bool) -> Self {
        Self {
            stack: vec![page],
            menu_open,
        }
    }

    pub fn page(&self) -> Page {
        self.stack.last().copied().unwrap_or(Page::Clock)
    }

    pub fn menu_open(&self) -> bool {
        self.menu_open
    }

    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// Whether a page has its screen. A menu entry or a link to a page without one does
    /// nothing, so the entry can be shown before its screen exists.
    pub fn built(page: Page) -> bool {
        matches!(
            page,
            Page::Clock | Page::NowPlaying | Page::Queue | Page::Browse | Page::Alarms
        )
    }

    pub fn open_menu(&mut self) -> bool {
        !std::mem::replace(&mut self.menu_open, true)
    }

    pub fn close_menu(&mut self) -> bool {
        std::mem::replace(&mut self.menu_open, false)
    }

    /// A menu entry: the page becomes the only one on the stack, or, for a page whose header
    /// has back instead of the menu, goes over the root page so that back has a page to return to.
    pub fn choose(&mut self, page: Page) -> bool {
        if !Self::built(page) {
            return false;
        }
        self.stack = if matches!(page, Page::Alarms) {
            let root = self
                .stack
                .first()
                .copied()
                .filter(|p| matches!(p, Page::Clock | Page::NowPlaying))
                .unwrap_or(Page::Clock);
            vec![root, page]
        } else {
            vec![page]
        };
        self.menu_open = false;
        true
    }

    /// A link from the current page to a page under it, which back leaves.
    pub fn open(&mut self, page: Page) -> bool {
        if !Self::built(page) || page == self.page() {
            return false;
        }
        self.stack.push(page);
        self.menu_open = false;
        true
    }

    pub fn back(&mut self) -> bool {
        if self.close_menu() {
            return true;
        }
        if self.stack.len() > 1 {
            self.stack.pop();
            return true;
        }
        false
    }

    /// The touch slide between the two top-level pages that sit side by side.
    pub fn slide(&mut self, to: Page) -> bool {
        let side_by_side = |p: Page| matches!(p, Page::Clock | Page::NowPlaying);
        if self.menu_open || self.stack.len() != 1 || !side_by_side(to) || to == self.page() {
            return false;
        }
        if !side_by_side(self.page()) {
            return false;
        }
        self.stack = vec![to];
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Page; 6] = [
        Page::Clock,
        Page::NowPlaying,
        Page::Queue,
        Page::Browse,
        Page::Alarms,
        Page::Settings,
    ];

    #[test]
    fn starts_on_the_clock_without_the_menu() {
        let nav = Navigator::default();
        assert_eq!(nav.page(), Page::Clock);
        assert!(!nav.menu_open());
        assert_eq!(nav.depth(), 1);
    }

    #[test]
    fn a_menu_entry_replaces_the_stack_and_closes_the_menu() {
        let mut nav = Navigator::at(Page::Clock, false);
        assert!(nav.open(Page::NowPlaying));
        assert_eq!(nav.depth(), 2);
        assert!(nav.open_menu());
        assert!(nav.choose(Page::Clock));
        assert_eq!(
            (nav.page(), nav.depth(), nav.menu_open()),
            (Page::Clock, 1, false)
        );
        nav.open_menu();
        assert!(nav.choose(Page::NowPlaying));
        assert_eq!(
            (nav.page(), nav.depth(), nav.menu_open()),
            (Page::NowPlaying, 1, false)
        );
    }

    #[test]
    fn an_entry_without_its_screen_does_nothing() {
        for page in [Page::Settings] {
            assert!(!Navigator::built(page));
            let mut nav = Navigator::at(Page::NowPlaying, true);
            assert!(!nav.choose(page));
            assert!(!nav.open(page));
            assert_eq!(
                (nav.page(), nav.depth(), nav.menu_open()),
                (Page::NowPlaying, 1, true)
            );
        }
        assert!(Navigator::built(Page::Clock));
        assert!(Navigator::built(Page::NowPlaying));
        assert!(Navigator::built(Page::Queue));
        assert!(Navigator::built(Page::Browse));
        assert!(Navigator::built(Page::Alarms));
        let mut nav = Navigator::at(Page::NowPlaying, true);
        assert!(nav.choose(Page::Browse));
        assert_eq!(
            (nav.page(), nav.depth(), nav.menu_open()),
            (Page::Browse, 1, false)
        );
    }

    #[test]
    fn the_queue_opens_from_the_menu_alone_or_over_now_playing() {
        let mut nav = Navigator::at(Page::NowPlaying, true);
        assert!(nav.choose(Page::Queue));
        assert_eq!((nav.page(), nav.depth()), (Page::Queue, 1));
        let mut nav = Navigator::at(Page::NowPlaying, false);
        assert!(nav.open(Page::Queue));
        assert_eq!((nav.page(), nav.depth()), (Page::Queue, 2));
        assert!(nav.back());
        assert_eq!((nav.page(), nav.depth()), (Page::NowPlaying, 1));
    }

    #[test]
    fn the_alarms_entry_goes_over_the_root_page_that_back_returns_to() {
        for (from, root) in [
            (Page::NowPlaying, Page::NowPlaying),
            (Page::Clock, Page::Clock),
            (Page::Alarms, Page::Clock),
        ] {
            let mut nav = Navigator::at(from, true);
            assert!(nav.choose(Page::Alarms));
            assert_eq!(
                (nav.page(), nav.depth(), nav.menu_open()),
                (Page::Alarms, 2, false)
            );
            assert!(!nav.slide(Page::Clock));
            assert!(nav.back());
            assert_eq!((nav.page(), nav.depth()), (root, 1));
        }
        let mut nav = Navigator::at(Page::Clock, false);
        nav.open(Page::NowPlaying);
        nav.choose(Page::Alarms);
        nav.back();
        assert_eq!(
            nav.page(),
            Page::Clock,
            "the page opened over the root is left"
        );
    }

    #[test]
    fn the_menu_opens_from_every_page_and_keeps_the_stack() {
        for page in ALL {
            let mut nav = Navigator::at(page, false);
            assert!(nav.open_menu());
            assert!(!nav.open_menu());
            assert_eq!((nav.page(), nav.depth()), (page, 1));
            assert!(nav.close_menu());
            assert!(!nav.close_menu());
            assert_eq!(nav.page(), page);
        }
    }

    #[test]
    fn back_closes_the_menu_then_pops_and_never_empties_the_stack() {
        let mut nav = Navigator::at(Page::Clock, false);
        nav.open(Page::NowPlaying);
        assert!(!nav.open(Page::NowPlaying), "the page is already shown");
        nav.open_menu();
        assert!(nav.back());
        assert_eq!((nav.page(), nav.menu_open()), (Page::NowPlaying, false));
        assert!(nav.back());
        assert_eq!((nav.page(), nav.depth()), (Page::Clock, 1));
        assert!(!nav.back());
        assert!(!nav.back());
        assert_eq!((nav.page(), nav.depth()), (Page::Clock, 1));
    }

    #[test]
    fn the_slide_moves_between_clock_and_now_playing_only() {
        let mut nav = Navigator::default();
        assert!(!nav.slide(Page::Clock), "already there");
        assert!(nav.slide(Page::NowPlaying));
        assert_eq!((nav.page(), nav.depth()), (Page::NowPlaying, 1));
        assert!(nav.slide(Page::Clock));
        assert_eq!(nav.page(), Page::Clock);
        for page in [Page::Queue, Page::Browse, Page::Alarms, Page::Settings] {
            assert!(!nav.slide(page));
            assert!(!Navigator::at(page, false).slide(Page::Clock));
        }
        nav.open_menu();
        assert!(!nav.slide(Page::NowPlaying), "the menu covers the pages");
        nav.close_menu();
        nav.open(Page::NowPlaying);
        assert!(
            !nav.slide(Page::Clock),
            "back leaves a page that was opened"
        );
        assert_eq!(nav.depth(), 2);
    }
}
