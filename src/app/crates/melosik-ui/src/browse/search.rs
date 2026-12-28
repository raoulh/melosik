//! Searching from Browse: the page of the field, what a search of the library finds by
//! category, and the results a search of the server's menus opens. The rules are in
//! docs/software/ui.md, "Search".

use melosik_core::{
    Found, LmsAction, LmsFailure, MenuCommand, SearchCategory, TAGGED_INPUT, UiCommand, Words,
};

use super::{Browse, Fetch, Status, Style, Want};
use crate::text::Label;

/// What stands under the field of a level opened by a search.
pub(super) enum Stage {
    /// The page the text is typed on, and the command it goes to; none searches the library.
    Page(Option<MenuCommand>),
    /// What the library holds, counted one category after the other.
    Counts(Vec<(SearchCategory, Found)>),
    /// The rows of the level itself.
    Rows,
}

pub(super) struct Search {
    /// What the row that led here is called; none for the one of the home.
    name: Option<String>,
    min_len: u32,
    stage: Stage,
}

/// The field over a page of a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchField<'a> {
    pub words: &'a Words,
    pub name: Option<&'a str>,
    pub min_len: u32,
}

impl SearchField<'_> {
    pub fn takes(&self, words: &str) -> bool {
        words.trim().chars().count() >= self.min_len.max(1) as usize
    }
}

impl Search {
    /// The next category to count; none once all are, or where nothing is counted.
    pub(super) fn uncounted(&self) -> Option<SearchCategory> {
        let Stage::Counts(counts) = &self.stage else {
            return None;
        };
        SearchCategory::ALL
            .into_iter()
            .find(|category| counts.iter().all(|(counted, _)| counted != category))
    }

    /// None where the level has rows of its own to tell.
    pub(super) fn status(&self, failure: Option<&LmsFailure>) -> Option<Status> {
        let counts = match &self.stage {
            Stage::Page(_) => return Some(Status::Ready),
            Stage::Counts(counts) => counts,
            Stage::Rows => return None,
        };
        Some(if counts.iter().any(|(_, found)| found.count > 0) {
            Status::Ready
        } else if let Some(failure) = failure {
            Status::Error(failure.clone())
        } else if self.uncounted().is_none() {
            Status::Empty
        } else {
            Status::Loading
        })
    }
}

/// The list a category opens: the server's own, as its menus ask it.
fn list_of(category: SearchCategory) -> MenuCommand {
    let mode = match category {
        SearchCategory::Artists => "artists",
        SearchCategory::Albums => "albums",
        SearchCategory::Tracks => "tracks",
        SearchCategory::Playlists => "playlists",
    };
    let param = |key: &str, value: &str| (key.to_owned(), value.to_owned());
    MenuCommand {
        cmd: vec!["browselibrary".into(), "items".into()],
        params: vec![
            param("mode", mode),
            param("search", TAGGED_INPUT),
            param("menu", "1"),
        ],
        paged: true,
        next_window: None,
    }
}

pub fn category_label(category: SearchCategory) -> Label {
    match category {
        SearchCategory::Artists => Label::Artists,
        SearchCategory::Albums => Label::Albums,
        SearchCategory::Tracks => Label::Tracks,
        SearchCategory::Playlists => Label::Playlists,
    }
}

impl Browse {
    /// Opens the page of a search; nothing is asked before something is typed.
    pub(super) fn push_search(
        &mut self,
        title: String,
        name: Option<String>,
        min_len: u32,
        command: Option<MenuCommand>,
    ) {
        self.push(title, None, Style::List);
        self.set_search(Search {
            name,
            min_len,
            stage: Stage::Page(command),
        });
    }

    fn set_search(&mut self, search: Search) {
        if let Some(level) = self.levels.last_mut() {
            level.search = Some(search);
        }
    }

    /// The field at the top of the level shown, if a search led to it.
    pub fn search_field(&self) -> Option<SearchField<'_>> {
        let level = self.levels.last()?;
        let search = level.search.as_ref()?;
        Some(SearchField {
            words: &level.words,
            name: search.name.as_deref(),
            min_len: search.min_len,
        })
    }

    /// Whether the page shown is that of the field, under which the past searches stand.
    pub fn searches(&self) -> bool {
        self.levels
            .last()
            .and_then(|l| l.search.as_ref())
            .is_some_and(|s| matches!(s.stage, Stage::Page(_)))
    }

    /// Searches `words` from the page of the field, the results of an earlier search closed.
    /// False when no such page is left or it takes no text this short. What to ask comes from
    /// `next_command`.
    pub fn search(&mut self, words: &Words) -> bool {
        let page = self.levels.iter().enumerate().rev().find_map(|(at, l)| {
            let search = l.search.as_ref()?;
            let Stage::Page(command) = &search.stage else {
                return None;
            };
            Some((
                at,
                l.title.clone(),
                search.name.clone(),
                search.min_len,
                command.clone(),
            ))
        });
        let Some((at, title, name, min_len, command)) = page else {
            return false;
        };
        let field = SearchField {
            words,
            name: name.as_deref(),
            min_len,
        };
        if !field.takes(words) {
            return false;
        }
        if matches!(self.pending, Some((_, Want::Fetch(_)))) {
            self.abandon();
        }
        self.levels.truncate(at + 1);
        if let Some(page) = self.levels.last_mut() {
            page.words = words.clone();
        }
        let stage = if command.is_some() {
            Stage::Rows
        } else {
            Stage::Counts(Vec::new())
        };
        self.push(title, command, Style::List);
        self.set_search(Search {
            name,
            min_len,
            stage,
        });
        if let Some(results) = self.levels.last_mut() {
            results.words = words.clone();
        }
        true
    }

    /// While the text is typed nothing is asked: a server that answers one request at a time
    /// would start the next search behind the rest of this one.
    pub fn set_typing(&mut self, typing: bool) {
        self.typing = typing;
        if typing && matches!(self.pending, Some((_, Want::Fetch(_)))) {
            self.abandon();
        }
    }

    pub(super) fn next_count(&mut self) -> Option<UiCommand> {
        let level = self.levels.last().filter(|l| l.failure.is_none())?;
        let category = level.search.as_ref()?.uncounted()?;
        let want = Want::Fetch(Fetch::Found {
            level: level.id,
            category,
        });
        let words = level.words.clone();
        Some(self.send(want, LmsAction::Found { category, words }))
    }

    pub(super) fn counted(&mut self, level: u64, category: SearchCategory, found: Found) -> bool {
        let level = self.levels.iter_mut().find(|l| l.id == level);
        let Some(level) = level else {
            return false;
        };
        level.retries = 0;
        if let Some(Search {
            stage: Stage::Counts(counts),
            ..
        }) = &mut level.search
        {
            counts.push((category, found));
        }
        true
    }

    /// The categories with a result, in the order they are counted.
    pub fn found(&self) -> Vec<(SearchCategory, &Found)> {
        match self.levels.last().and_then(|l| l.search.as_ref()) {
            Some(Search {
                stage: Stage::Counts(counts),
                ..
            }) => counts
                .iter()
                .filter(|(_, found)| found.count > 0)
                .map(|(category, found)| (*category, found))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Opens the category at `index` of `found`.
    pub fn open_found(&mut self, index: usize) -> Option<UiCommand> {
        let (category, _) = *self.found().get(index)?;
        let words = self.levels.last()?.words.clone();
        let title = self.lang.label(category_label(category)).to_owned();
        let command = list_of(category);
        let id = self.push_list(title, command.clone());
        let list = self.choice.is_none();
        if let Some(level) = self.levels.last_mut() {
            level.words = words;
            if list {
                level.style = Style::List;
            }
        }
        Some(self.first_page(id, &command))
    }
}
