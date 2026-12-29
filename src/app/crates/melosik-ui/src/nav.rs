//! Page navigation: a stack of pages, with the full-screen menu above it.

use crate::Page;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    page: Page,
    /// Chosen in the menu, which back then shows again; opened by a link otherwise.
    from_menu: bool,
}

/// Back undoes the last step. A linked page always sits right above the page holding the link.
#[derive(Clone, Debug)]
pub struct Navigator {
    /// The page the others are opened over: Clock or Now playing.
    root: Page,
    /// The pages opened over the root, each at most once.
    over: Vec<Step>,
    menu_open: bool,
    /// Whether the last page shown came over the one before, rather than back under it.
    forward: bool,
}

impl Default for Navigator {
    fn default() -> Self {
        Self::at(Page::Clock, false)
    }
}

impl Navigator {
    /// On `page`, as if the menu of the Clock had opened it.
    pub fn at(page: Page, menu_open: bool) -> Self {
        let mut nav = Self {
            root: Page::Clock,
            over: Vec::new(),
            menu_open: false,
            forward: true,
        };
        nav.choose(page);
        nav.menu_open = menu_open;
        nav
    }

    pub fn page(&self) -> Page {
        self.over.last().map_or(self.root, |s| s.page)
    }

    pub fn menu_open(&self) -> bool {
        self.menu_open
    }

    /// Whether back leads to the page holding the link to this one, not to the menu.
    pub fn linked(&self) -> bool {
        self.over.last().is_some_and(|s| !s.from_menu)
    }

    pub fn forward(&self) -> bool {
        self.forward
    }

    pub fn depth(&self) -> usize {
        self.over.len() + 1
    }

    pub fn open_menu(&mut self) -> bool {
        !std::mem::replace(&mut self.menu_open, true)
    }

    pub fn close_menu(&mut self) -> bool {
        std::mem::replace(&mut self.menu_open, false)
    }

    /// A menu entry.
    pub fn choose(&mut self, page: Page) -> bool {
        self.go(page, true);
        true
    }

    /// A link from the current page.
    pub fn open(&mut self, page: Page) -> bool {
        if page == self.page() {
            return false;
        }
        self.go(page, false);
        true
    }

    fn go(&mut self, page: Page, from_menu: bool) {
        self.menu_open = false;
        if is_root(page) {
            // Now playing sits to the right of the Clock.
            self.forward = self.over.is_empty() && page == Page::NowPlaying;
            self.root = page;
            self.over.clear();
            return;
        }
        if let Some(at) = self.over.iter().position(|s| s.page == page) {
            // The pages linked from the one that moves go with it: their back leads to it.
            let links = self.over[at + 1..].iter().take_while(|s| !s.from_menu);
            let end = at + 1 + links.count();
            if !from_menu && end == self.over.len() {
                // A link back to a page the current one was opened from.
                self.over.truncate(at + 1);
                self.forward = false;
                return;
            }
            self.over.drain(at..end);
        }
        self.over.push(Step { page, from_menu });
        self.forward = true;
    }

    pub fn back(&mut self) -> bool {
        if self.close_menu() {
            return true;
        }
        match self.over.pop() {
            Some(step) => {
                self.menu_open = step.from_menu;
                self.forward = false;
                true
            }
            None => false,
        }
    }

    /// The touch slide between the two top-level pages that sit side by side.
    pub fn slide(&mut self, to: Page) -> bool {
        if self.menu_open || !self.over.is_empty() || !is_root(to) || to == self.root {
            return false;
        }
        self.root = to;
        self.forward = to == Page::NowPlaying;
        true
    }
}

fn is_root(page: Page) -> bool {
    matches!(page, Page::Clock | Page::NowPlaying)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Page; 28] = [
        Page::Clock,
        Page::NowPlaying,
        Page::Brightness,
        Page::Night,
        Page::Queue,
        Page::Browse,
        Page::Alarms,
        Page::Settings,
        Page::Language,
        Page::NightTheme,
        Page::NightPreview,
        Page::AlarmVolume,
        Page::PlayerName,
        Page::Server,
        Page::Network,
        Page::PlaylistName,
        Page::Search,
        Page::About,
        Page::NetworkInfo,
        Page::Licences,
        Page::LicenceText,
        Page::IdleDelay,
        Page::BatteryLevel,
        Page::DateTime,
        Page::DateFormat,
        Page::TimeZone,
        Page::ZoneCities,
        Page::SetClock,
    ];

    fn seen(nav: &Navigator) -> (Page, bool) {
        (nav.page(), nav.menu_open())
    }

    #[test]
    fn starts_on_the_clock_without_the_menu() {
        let nav = Navigator::default();
        assert_eq!(seen(&nav), (Page::Clock, false));
        assert_eq!(nav.depth(), 1);
        assert!(!nav.linked());
    }

    #[test]
    fn clock_and_now_playing_replace_every_page() {
        for page in [Page::Clock, Page::NowPlaying] {
            let mut nav = Navigator::at(Page::Settings, false);
            nav.open(Page::Language);
            nav.open_menu();
            assert!(nav.choose(page));
            assert_eq!((seen(&nav), nav.depth()), ((page, false), 1));
            nav.open(Page::Browse);
            assert!(nav.open(page));
            assert_eq!((seen(&nav), nav.depth()), ((page, false), 1));
            assert!(!nav.back());
        }
    }

    #[test]
    fn a_page_chosen_in_the_menu_goes_back_to_the_menu_over_the_page_under_it() {
        for root in [Page::Clock, Page::NowPlaying] {
            for page in &ALL[2..] {
                let mut nav = Navigator::at(root, true);
                assert!(nav.choose(*page));
                assert_eq!(seen(&nav), (*page, false));
                assert!(!nav.linked());
                assert!(!nav.slide(Page::Clock) && !nav.slide(Page::NowPlaying));
                assert!(nav.back());
                assert_eq!(seen(&nav), (root, true));
                assert!(nav.close_menu());
                assert_eq!((seen(&nav), nav.depth()), ((root, false), 1));
            }
        }
        let mut nav = Navigator::at(Page::NowPlaying, false);
        nav.open(Page::Queue);
        nav.open_menu();
        nav.choose(Page::Alarms);
        nav.back();
        assert_eq!(seen(&nav), (Page::Queue, true));
        nav.close_menu();
        assert!(nav.linked());
        nav.back();
        assert_eq!(seen(&nav), (Page::NowPlaying, false));
    }

    #[test]
    fn a_linked_page_goes_back_to_the_page_holding_the_link() {
        for (from, page) in [
            (Page::Clock, Page::Alarms),
            (Page::NowPlaying, Page::Queue),
            (Page::NowPlaying, Page::Browse),
            (Page::Queue, Page::Browse),
            (Page::Settings, Page::Language),
            (Page::Settings, Page::Night),
            (Page::Night, Page::NightTheme),
            (Page::Settings, Page::AlarmVolume),
            (Page::Settings, Page::DateTime),
            (Page::DateTime, Page::TimeZone),
            (Page::DateTime, Page::DateFormat),
            (Page::DateTime, Page::SetClock),
            (Page::TimeZone, Page::ZoneCities),
        ] {
            let mut nav = Navigator::at(from, false);
            assert!(nav.open(page));
            assert!(!nav.open(page), "the page is already shown");
            assert_eq!(seen(&nav), (page, false));
            assert!(nav.linked());
            assert!(nav.back());
            assert_eq!(seen(&nav), (from, false));
        }
    }

    #[test]
    fn a_page_opened_again_moves_with_the_pages_linked_from_it() {
        let mut nav = Navigator::at(Page::Browse, false);
        nav.choose(Page::Queue);
        nav.open(Page::Browse);
        assert_eq!(nav.depth(), 3);
        nav.back();
        assert_eq!(seen(&nav), (Page::Queue, false));
        nav.back();
        assert_eq!(seen(&nav), (Page::Clock, true), "Browse has moved");

        let mut nav = Navigator::at(Page::Settings, false);
        nav.open(Page::Language);
        nav.choose(Page::Alarms);
        nav.choose(Page::Settings);
        nav.back();
        assert_eq!(seen(&nav), (Page::Alarms, true));
        nav.close_menu();
        nav.back();
        assert_eq!(seen(&nav), (Page::Clock, true), "Language has no Settings");

        let mut nav = Navigator::at(Page::Settings, false);
        nav.open(Page::Language);
        nav.open(Page::Settings);
        assert_eq!((seen(&nav), nav.depth()), ((Page::Settings, false), 2));
        nav.back();
        assert_eq!(seen(&nav), (Page::Clock, true), "still from the menu");
    }

    #[test]
    fn the_menu_opens_from_every_page_and_keeps_the_stack() {
        for page in ALL {
            let mut nav = Navigator::at(page, false);
            let depth = nav.depth();
            assert!(nav.open_menu());
            assert!(!nav.open_menu());
            assert_eq!((nav.page(), nav.depth()), (page, depth));
            assert!(nav.back(), "back closes it");
            assert!(!nav.close_menu());
            assert_eq!((nav.page(), nav.depth()), (page, depth));
        }
    }

    #[test]
    fn every_walk_goes_back_to_a_root_page_and_shows_no_page_twice() {
        let mut seed: u32 = 1;
        let mut draw = |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % n
        };
        let mut nav = Navigator::default();
        for _ in 0..20_000 {
            let page = ALL[draw(ALL.len())];
            match draw(6) {
                0 => nav.open_menu(),
                1 => nav.close_menu(),
                2 => nav.choose(page),
                3 => nav.open(page),
                4 => nav.back(),
                _ => nav.slide(page),
            };
            assert!(is_root(nav.root), "{nav:?}");
            for (i, step) in nav.over.iter().enumerate() {
                assert!(!is_root(step.page), "{nav:?}");
                assert!(
                    !nav.over[..i].iter().any(|s| s.page == step.page),
                    "{nav:?}"
                );
            }
            let mut home = nav.clone();
            let mut steps = 0;
            while home.back() {
                steps += 1;
                assert!(steps <= 2 * ALL.len(), "{nav:?}");
            }
            assert_eq!((seen(&home), home.depth()), ((nav.root, false), 1));
        }
    }

    #[test]
    fn the_slide_moves_between_clock_and_now_playing_only() {
        let mut nav = Navigator::default();
        assert!(!nav.slide(Page::Clock), "already there");
        assert!(nav.slide(Page::NowPlaying));
        assert_eq!((nav.page(), nav.depth()), (Page::NowPlaying, 1));
        assert!(nav.slide(Page::Clock));
        assert_eq!(nav.page(), Page::Clock);
        for page in &ALL[2..] {
            let page = *page;
            assert!(!nav.slide(page));
            assert!(!Navigator::at(page, false).slide(Page::NowPlaying));
        }
        nav.open_menu();
        assert!(!nav.slide(Page::NowPlaying), "the menu covers the pages");
    }
}
