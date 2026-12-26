use std::time::Duration;

use crate::{ActionKind, CoverRef, LmsAction, MenuCommand, MenuItem};

/// A list that can be read whole: every row of it is a track, or a folder of tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpenedKind {
    Album,
    Playlist,
    Folder,
}

/// What a list keeps of the row that opened it: LMS gives none of it in the answer of the list,
/// only its rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub kind: OpenedKind,
    pub name: String,
    pub artist: Option<String>,
    pub cover: Option<CoverRef>,
    /// The commands of the row, which name the list by its id: they hold while the list is
    /// shown, whatever its own rows become.
    pub play: MenuCommand,
    pub add: Option<MenuCommand>,
}

/// One page of the answer to [`LmsAction::Durations`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Durations {
    /// The rows of the whole list.
    pub total: u32,
    /// The rows of this page.
    pub read: u32,
    /// None when one of them is no track, or LMS does not know how long it plays.
    pub sum: Option<Duration>,
}

impl Opened {
    /// LMS gives no duration with the rows of a list: they are asked with what names it in the
    /// command that plays it.
    pub fn durations(&self, start: u32, count: u32) -> LmsAction {
        let of = self.play.params.iter();
        LmsAction::Durations {
            kind: self.kind,
            of: of
                .filter(|(key, _)| !matches!(key.as_str(), "menu" | "cmd"))
                .cloned()
                .collect(),
            start,
            count,
        }
    }
}

fn param<'a>(command: &'a MenuCommand, key: &str) -> Option<&'a str> {
    let found = command.params.iter().find(|(k, _)| k == key);
    found
        .map(|(_, value)| value.as_str())
        .filter(|v| !v.is_empty())
}

fn is_command(command: &MenuCommand, words: &[&str]) -> bool {
    command
        .cmd
        .iter()
        .map(String::as_str)
        .eq(words.iter().copied())
}

impl OpenedKind {
    /// Told from both commands: "All Songs" of an artist opens like an album, and only its play
    /// command shows that no album is behind it.
    fn of(go: &MenuCommand, play: &MenuCommand) -> Option<Self> {
        if !go.paged || !is_command(go, &["browselibrary", "items"]) {
            return None;
        }
        if !is_command(play, &["playlistcontrol"]) || param(play, "cmd") != Some("load") {
            return None;
        }
        let (kind, id) = match param(go, "mode")? {
            "tracks" => (Self::Album, "album_id"),
            "playlistTracks" => (Self::Playlist, "playlist_id"),
            "bmf" => (Self::Folder, "folder_id"),
            _ => return None,
        };
        param(play, id).map(|_| kind)
    }
}

impl MenuItem {
    fn command(&self, kind: ActionKind) -> Option<&MenuCommand> {
        let found = self.actions.iter().find(|(k, _)| *k == kind);
        found.map(|(_, command)| command)
    }

    /// The header of the list this row opens; None for one that is not played as a whole.
    pub fn opened(&self) -> Option<Opened> {
        if self.track || self.input.is_some() {
            return None;
        }
        let play = self.command(ActionKind::Play)?;
        let kind = OpenedKind::of(self.command(ActionKind::Go)?, play)?;
        let mut lines = self.text.lines();
        let name = lines.next().unwrap_or_default().to_owned();
        let artist = lines.next().filter(|line| !line.is_empty());
        Some(Opened {
            kind,
            name,
            artist: artist
                .filter(|_| kind == OpenedKind::Album)
                .map(str::to_owned),
            // LMS gives a folder a generic picture, not its cover.
            cover: self.icon.clone().filter(|_| kind != OpenedKind::Folder),
            play: play.clone(),
            add: self.command(ActionKind::Add).cloned(),
        })
    }
}
