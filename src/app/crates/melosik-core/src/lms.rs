use std::time::Duration;

use crate::{MenuOf, OpenedKind, SearchCategory, Words};

/// What the UI asks of LMS. Every command targets the local player: none carries a player id.
#[derive(Clone, Debug, PartialEq)]
pub enum LmsAction {
    Play,
    Pause,
    Next,
    Previous,
    /// Absolute volume, 0 to 100.
    SetVolume(u8),
    Seek(Duration),
    QueuePlay(u32),
    /// `to` is the index the track has once moved, up or down.
    QueueMove {
        from: u32,
        to: u32,
    },
    QueueRemove(u32),
    /// Stops and empties the queue.
    QueueClear,
    /// Saves the queue as a playlist under `name`. Without `replace`, a playlist that already
    /// has that file name is reported and left as it is.
    QueueSave {
        name: String,
        replace: bool,
    },
    QueuePage {
        start: u32,
        count: u32,
    },
    /// Root menu of the player, one page.
    RootMenu {
        start: u32,
        count: u32,
    },
    /// Runs an action of a menu entry; `input` fills the entry's text input, if any.
    Menu {
        command: MenuCommand,
        input: Option<Words>,
        start: u32,
        count: u32,
    },
    /// How many entries of the library match.
    Found {
        category: SearchCategory,
        words: Words,
    },
    /// The menu of an item, bounded to its first page.
    ItemMenu(MenuOf),
    Alarms,
    /// Added on, an alarm turns the player's switch for all its alarms on.
    AlarmAdd(AlarmSpec),
    /// Leaves the player's switch as it is, even for an alarm that is on.
    AlarmUpdate {
        id: String,
        spec: AlarmSpec,
    },
    /// An update that turns the alarm on, and the player's switch with it.
    AlarmTurnOn {
        id: String,
        spec: AlarmSpec,
    },
    /// Turns the alarm off, whatever else it has become since it was read.
    AlarmTurnOff {
        id: String,
    },
    AlarmDelete {
        id: String,
    },
    /// The player's default alarm volume, 0 to 100.
    AlarmDefaultVolume(u8),
    /// The name LMS shows for the player.
    Rename(String),
    /// Replaces alarm `id` by a new one: LMS has no command to unset a volume, only an alarm
    /// added without one follows the default.
    AlarmReplace {
        id: String,
        /// The alarm added by a previous try that could not delete `id`.
        copy: Option<String>,
        /// `volume: None` follows the default.
        spec: AlarmSpec,
        /// The default volume when it is known; needed by an update without a volume, so with
        /// `keep` or a `copy`.
        default: Option<u8>,
        /// `id` is updated instead, with the default as its own volume, and `copy` is deleted.
        /// Only the controller knows when the command leaves its queue: false from a screen.
        keep: bool,
    },
    SetRepeat(Repeat),
    /// Puts the queue in another order: every index changes with it.
    SetShuffle(Shuffle),
    /// Shuffles by tracks, then runs the command, which replaces the queue by a whole list.
    PlayShuffled(MenuCommand),
    /// How long the tracks of a list play, from the one at `start`; `of` names the list.
    Durations {
        kind: OpenedKind,
        of: Vec<(String, String)>,
        start: u32,
        count: u32,
    },
}

impl LmsAction {
    /// What the play/pause key asks when LMS last told `mode`.
    pub fn toggle(mode: Option<PlayMode>) -> Self {
        match mode {
            Some(PlayMode::Play) => Self::Pause,
            _ => Self::Play,
        }
    }

    /// Whether what plays afterwards may be what was asked here.
    pub fn may_play(&self) -> bool {
        match self {
            Self::Play
            | Self::Next
            | Self::Previous
            | Self::Seek(_)
            | Self::QueuePlay(_)
            | Self::PlayShuffled(_) => true,
            // Opening a list or reading its next page asks for no music.
            Self::Menu { command, .. } => !command.paged,
            _ => false,
        }
    }
}

/// How the server took [`LmsAction::QueueSave`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueSaved {
    Saved,
    /// Nothing was written: saving again replaces that playlist.
    Exists,
    /// The server has no playlist folder.
    NoFolder,
    /// The server is scanning its library and writes no playlist meanwhile.
    Scanning,
    NotWritten,
}

/// The name LMS gives the file of a playlist saved as `name`: it makes one space of each run
/// of separators and control characters, then drops one leading dot.
pub fn playlist_file_name(name: &str) -> String {
    let mut kept = String::with_capacity(name.len());
    let mut run = false;
    for c in name.chars() {
        let cut = matches!(c, ':' | '/' | '\\' | '\0'..='\u{1f}');
        if !cut {
            kept.push(c);
        } else if !run {
            kept.push(' ');
        }
        run = cut;
    }
    match kept.strip_prefix('.') {
        Some(rest) => rest.to_owned(),
        None => kept,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected {
        version: String,
    },
    /// Next attempt after `delay`; `attempt` counts the failures since the last success.
    Retrying {
        attempt: u32,
        delay: Duration,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PlayMode {
    Play,
    Pause,
    #[default]
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    One,
    All,
}

impl Repeat {
    /// The one a key that goes through them all sets after this one.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::One,
            Self::One => Self::All,
            Self::All => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shuffle {
    Off,
    Tracks,
    Albums,
}

impl Shuffle {
    /// The one a key that goes through them all sets after this one.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Tracks,
            Self::Tracks => Self::Albums,
            Self::Albums => Self::Off,
        }
    }
}

/// Where the cover art of a track or a menu entry comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CoverRef {
    /// LMS artwork id (`coverid` or a track id).
    Artwork(String),
    /// Remote URL, fetched through the LMS image proxy.
    Remote(String),
    /// Path served by LMS, e.g. a plugin icon.
    Server(String),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Track {
    /// LMS track id, negative for a remote track.
    pub id: Option<i64>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
    /// As LMS has it: `file:` for a library file.
    pub url: Option<String>,
    pub cover: Option<CoverRef>,
}

impl Track {
    /// A stream without an end, which nothing repeats or shuffles. A remote track with a duration
    /// ends like a file; a file whose duration LMS does not know is still a file.
    pub fn is_live(&self) -> bool {
        self.id.is_some_and(|id| id < 0) && self.duration.is_none_or(|d| d.is_zero())
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct NowPlaying {
    pub player_name: String,
    pub player_connected: bool,
    /// None when LMS does not tell.
    pub power: Option<bool>,
    pub mode: PlayMode,
    /// No sound yet: LMS says that it plays, but the track is loading or its group is not ready.
    pub waiting: bool,
    /// LMS rings its alarm on this player.
    pub rings: bool,
    pub volume: Option<u8>,
    /// The volume is 0 only for as long as LMS mutes the player.
    pub muted: bool,
    pub elapsed: Duration,
    pub index: Option<u32>,
    pub tracks: u32,
    /// Changes whenever the playlist does, its length kept or not.
    pub playlist_timestamp: Option<f64>,
    pub track: Option<Track>,
    /// Cover of the track the queue has after this one, as far as LMS tells: a queue that
    /// repeats has none on its last track.
    pub next_cover: Option<CoverRef>,
    /// None when LMS gives none, or one not known here.
    pub repeat: Option<Repeat>,
    pub shuffle: Option<Shuffle>,
}

/// Where the text typed by the user goes in a command.
pub const INPUT: &str = "__INPUT__";
pub const TAGGED_INPUT: &str = "__TAGGEDINPUT__";

/// A command of a SlimBrowse entry, base actions already merged.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MenuCommand {
    pub cmd: Vec<String>,
    /// `key:value` parameters; values may hold the `__INPUT__` or `__TAGGEDINPUT__` markers.
    pub params: Vec<(String, String)>,
    /// `go` and `more` open a page and take `start count`; `do`, `play` and `add` do not.
    pub paged: bool,
    pub next_window: Option<String>,
}

impl MenuCommand {
    /// Cannot be sent as it is: it holds the place of a text to type.
    pub fn needs_input(&self) -> bool {
        let marker = |v: &String| v == INPUT || v == TAGGED_INPUT;
        self.cmd.iter().any(marker) || self.params.iter().any(|(_, v)| marker(v))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionKind {
    Go,
    Do,
    Play,
    Add,
    /// Plays next; LMS names it `add-hold`.
    Insert,
    More,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MenuInput {
    pub title: Option<String>,
    pub initial: Option<String>,
    pub min_len: u32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MenuItem {
    pub id: Option<String>,
    pub text: String,
    /// Parent node in the root menu; entries of a browse page have none.
    pub node: Option<String>,
    pub is_node: bool,
    pub icon: Option<CoverRef>,
    pub input: Option<MenuInput>,
    pub actions: Vec<(ActionKind, MenuCommand)>,
    /// An entry the parser could not decode, kept so the entries after it keep their index.
    pub unreadable: bool,
    /// A track (`type: audio`): its `go` may open a context menu or track info, but a tap
    /// plays it, as on the Squeezebox Radio.
    pub track: bool,
    /// What an alarm plays for this entry (`favorites_url`); none on an entry that only opens.
    pub url: Option<String>,
}

impl MenuItem {
    /// What an entry that searches asks, and the command the text goes to. Another entry with
    /// an input (a time, an address, a name) has no such command.
    pub fn search(&self) -> Option<(&MenuInput, &MenuCommand)> {
        let input = self.input.as_ref()?;
        let (_, go) = self.actions.iter().find(|(k, _)| *k == ActionKind::Go)?;
        let typed = |(key, value): &(String, String)| {
            key == "search" && (value == INPUT || value == TAGGED_INPUT)
        };
        (go.paged && go.params.iter().any(typed)).then_some((input, go))
    }
}

/// Entries asked per SlimBrowse page: sized against the JSON-RPC reply bound in
/// docs/software/lms.md, "Page size".
pub const MENU_PAGE: u32 = 100;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MenuPage {
    pub title: Option<String>,
    pub offset: u32,
    pub total: u32,
    pub items: Vec<MenuItem>,
}

impl MenuPage {
    /// LMS never sends an empty list: it puts one row in it that says so, in the language of
    /// the server, and that does nothing.
    pub fn says_empty(&self) -> bool {
        match self.items.as_slice() {
            [only] => {
                self.total == 1
                    && !only.unreadable
                    && only.input.is_none()
                    && only.actions.is_empty()
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct QueuePage {
    pub offset: u32,
    pub total: u32,
    pub current: Option<u32>,
    /// That of the queue this page was read from; an empty queue has none.
    pub timestamp: Option<f64>,
    pub items: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverImages {
    pub cover: CoverRef,
    pub size: u32,
    /// Encoded image as served by LMS (JPEG or PNG).
    pub bytes: Vec<u8>,
}

/// Source of an alarm that rings with the sound of the device. LMS runs a `cli://` source as a
/// command instead of playing it, and this command does not exist: the server does nothing.
pub const BUILT_IN_SOUND: &str = "cli://melosik__builtin";

/// The `url` LMS takes for the current playlist; it never gives it back.
pub const CURRENT_PLAYLIST: &str = "0";
/// Longest `url` of an alarm the local copy keeps, in bytes: its file is written again at each
/// change.
pub const MAX_ALARM_URL: usize = 4096;
/// Longest name of a source picked for an alarm, in bytes: it goes to the same file.
pub const MAX_ALARM_NAME: usize = 256;

/// An LMS alarm. Days: 0 = Sunday to 6; `time` from midnight.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AlarmSpec {
    pub time: Duration,
    pub days: Vec<u8>,
    pub enabled: bool,
    pub repeat: bool,
    /// Read: the volume it sounds at, LMS not telling an alarm's own volume from the default.
    /// Sent: None leaves it as it is, and gives a new alarm the default.
    pub volume: Option<u8>,
    /// Read: None is the current playlist. Sent: None leaves the source as it is, and gives a
    /// new alarm the current playlist, which `CURRENT_PLAYLIST` sets back.
    pub url: Option<String>,
    /// Name of the `url` just chosen on this device, for the local copy: LMS neither takes it
    /// nor gives it back, and its list of names has no album.
    pub picked: Option<String>,
    /// LMS `shufflemode`, 0 to 2. Sent: None leaves it as it is.
    pub shuffle: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LmsAlarm {
    pub id: String,
    /// Display name of `spec.url`, which LMS does not give with the alarm; never sent back.
    pub station: Option<String>,
    pub spec: AlarmSpec,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_file_is_named_the_way_lms_cleans_it() {
        for (name, file) in [
            ("Dimanche", "Dimanche"),
            ("AC/DC", "AC DC"),
            ("a:/\\b", "a b"),
            ("a / b", "a   b"),
            ("a\tb\u{1f}c", "a b c"),
            ("a\u{7f}b", "a\u{7f}b"),
            (".hidden", "hidden"),
            ("..two", ".two"),
            ("/.x", " .x"),
            ("Été \u{1f3b5}", "Été \u{1f3b5}"),
            ("/", " "),
            (".", ""),
            ("", ""),
        ] {
            assert_eq!(playlist_file_name(name), file, "{name:?}");
        }
    }

    #[test]
    fn only_the_actions_that_start_music_may_play() {
        let command = |paged| MenuCommand {
            cmd: vec!["playlist".into(), "play".into()],
            params: Vec::new(),
            paged,
            next_window: None,
        };
        let menu = |paged| LmsAction::Menu {
            command: command(paged),
            input: None,
            start: 0,
            count: 1,
        };
        for action in [
            LmsAction::Play,
            LmsAction::Next,
            LmsAction::Previous,
            LmsAction::Seek(Duration::ZERO),
            LmsAction::QueuePlay(0),
            LmsAction::PlayShuffled(command(false)),
            menu(false),
        ] {
            assert!(action.may_play(), "{action:?}");
        }
        for action in [
            LmsAction::Pause,
            LmsAction::SetVolume(10),
            LmsAction::QueueClear,
            LmsAction::QueueRemove(0),
            LmsAction::Alarms,
            LmsAction::SetRepeat(Repeat::All),
            LmsAction::SetShuffle(Shuffle::Tracks),
            menu(true),
            LmsAction::Durations {
                kind: OpenedKind::Album,
                of: Vec::new(),
                start: 0,
                count: 100,
            },
        ] {
            assert!(!action.may_play(), "{action:?}");
        }
    }

    #[test]
    fn the_play_pause_key_pauses_only_what_plays() {
        assert_eq!(LmsAction::toggle(Some(PlayMode::Play)), LmsAction::Pause);
        for other in [None, Some(PlayMode::Pause), Some(PlayMode::Stop)] {
            assert_eq!(LmsAction::toggle(other), LmsAction::Play);
        }
    }

    #[test]
    fn a_mode_goes_through_every_value_and_back() {
        let mut repeats = vec![Repeat::Off];
        let mut shuffles = vec![Shuffle::Off];
        for _ in 0..3 {
            repeats.push(repeats[repeats.len() - 1].next());
            shuffles.push(shuffles[shuffles.len() - 1].next());
        }
        assert_eq!(
            repeats,
            [Repeat::Off, Repeat::One, Repeat::All, Repeat::Off]
        );
        assert_eq!(
            shuffles,
            [Shuffle::Off, Shuffle::Tracks, Shuffle::Albums, Shuffle::Off]
        );
    }

    #[test]
    fn only_a_remote_track_without_an_end_is_live() {
        let track = |id, seconds: Option<u64>| Track {
            id,
            duration: seconds.map(Duration::from_secs),
            ..Default::default()
        };
        assert!(track(Some(-3), None).is_live());
        assert!(track(Some(-3), Some(0)).is_live());
        assert!(!track(Some(-3), Some(20)).is_live());
        assert!(!track(Some(3), None).is_live());
        assert!(!track(Some(3), Some(0)).is_live());
        assert!(!track(None, None).is_live());
    }
}
