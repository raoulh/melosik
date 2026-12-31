//! The strip form of the pages that have one: screens of the other forms, drawn on a strip.

use super::Scene;
use super::battery::over;
use super::queue::{Kind, QueueScene};
use super::settings::posted;
use crate::text::Lang;
use crate::view::Slider;
use crate::{Model, Page};
use melosik_core::{Language, NightTheme, SettingsView, UiUpdate};

/// The mockup's own, then the narrowest and the longest a strip can be.
pub(crate) const STRIP_SIZES: [(u32, u32); 3] = [(1280, 400), (1120, 400), (1440, 400)];

static SHOWN: [(&str, &str); 610] = [
    ("strip-clock", "clock-day"),
    ("strip-clock-fr", "clock-fr"),
    ("strip-clock-12h", "clock-12h"),
    ("strip-clock-12h-widest-fr", "clock-12h-widest-fr"),
    ("strip-clock-date-longest", "clock-date-longest"),
    ("strip-clock-date-longest-fr", "clock-date-longest-fr"),
    ("strip-clock-no-alarm", "clock-no-alarm"),
    ("strip-clock-built-in", "clock-alarm-built-in"),
    ("strip-clock-built-in-fr", "clock-alarm-built-in-fr"),
    ("strip-clock-network-down", "clock-network-down"),
    ("strip-clock-network-down-fr", "clock-network-down-fr"),
    ("strip-clock-unreachable", "clock-unreachable"),
    ("strip-clock-no-server", "clock-no-server"),
    ("strip-clock-no-server-fr", "clock-no-server-fr"),
    ("strip-clock-server-search", "clock-server-search"),
    ("strip-clock-server-search-fr", "clock-server-search-fr"),
    ("strip-clock-snooze", "clock-snooze"),
    ("strip-clock-snooze-fr", "clock-snooze-fr"),
    ("strip-clock-snooze-widest-fr", "clock-12h-widest-snooze-fr"),
    ("strip-clock-snooze-network", "clock-snooze-network-down"),
    (
        "strip-clock-snooze-network-fr",
        "clock-snooze-network-down-fr",
    ),
    ("strip-clock-snooze-no-server", "clock-snooze-no-server"),
    (
        "strip-clock-snooze-no-server-fr",
        "clock-snooze-no-server-fr",
    ),
    ("strip-clock-volume", "clock-volume"),
    ("strip-battery-clock", "battery-clock"),
    ("strip-battery-clock-percent-fr", "battery-clock-percent-fr"),
    ("strip-battery-clock-low", "battery-clock-low-no-alarm"),
    ("strip-battery-clock-silent", "battery-clock-silent"),
    ("strip-battery-clock-silent-fr", "battery-clock-silent-fr"),
    ("strip-battery-clock-snooze", "battery-clock-snooze"),
    (
        "strip-battery-clock-low-snooze-fr",
        "battery-clock-low-snooze-fr",
    ),
    (
        "strip-battery-clock-low-network-fr",
        "battery-clock-low-network-down-fr",
    ),
    (
        "strip-battery-clock-low-no-server-fr",
        "battery-clock-low-no-server-fr",
    ),
    ("strip-track-error-clock", "track-error-clock"),
    ("strip-track-error-clock-fr", "track-error-clock-fr"),
    ("strip-no-output-clock", "no-output-clock"),
    ("strip-no-output-clock-fr", "no-output-clock-fr"),
    ("strip-night-amber", "night-amber"),
    ("strip-night-white-fr", "night-white-fr"),
    ("strip-night-red", "night-red"),
    ("strip-night-no-alarm-fr", "night-amber-no-alarm-fr"),
    ("strip-night-12h-widest", "night-12h-widest"),
    ("strip-night-snooze", "night-amber-snooze"),
    ("strip-night-snooze-fr", "night-white-snooze-fr"),
    ("strip-night-snooze-asked", "night-amber-snooze-asked"),
    ("strip-night-snooze-asked-fr", "night-red-snooze-asked-fr"),
    ("strip-night-volume", "volume-night-amber"),
    ("strip-night-track-error", "track-error-night"),
    ("strip-night-battery-low-fr", "battery-night-red-low-fr"),
    ("strip-menu", "menu"),
    ("strip-menu-fr", "menu-fr"),
    ("strip-menu-clock", "menu-clock"),
    ("strip-menu-12h-widest-fr", "menu-12h-widest-fr"),
    ("strip-menu-long", "menu-long"),
    ("strip-menu-nothing", "menu-nothing"),
    ("strip-menu-nothing-fr", "menu-nothing-fr"),
    ("strip-menu-radio", "menu-radio"),
    ("strip-menu-unreachable", "menu-unreachable"),
    ("strip-menu-unreachable-fr", "menu-unreachable-fr"),
    ("strip-menu-network-down-fr", "menu-network-down-fr"),
    ("strip-menu-long-title", "menu-long-title"),
    ("strip-menu-no-alarm-fr", "menu-no-alarm-fr"),
    ("strip-menu-volume", "menu-volume"),
    ("strip-battery-menu", "battery-menu"),
    ("strip-battery-menu-low-fr", "battery-menu-low-fr"),
    ("strip-track-error-menu", "track-error-menu"),
    ("strip-track-error-menu-fr", "track-error-menu-fr"),
    ("strip-now", "now-playing"),
    ("strip-now-fr", "now-playing-fr"),
    ("strip-now-long", "now-playing-long"),
    ("strip-now-no-cover", "now-playing-no-cover"),
    ("strip-now-light", "now-playing-light"),
    ("strip-now-volume", "now-playing-volume"),
    ("strip-now-waveform", "now-waveform-dark"),
    ("strip-now-waveform-fr", "now-waveform-dark-fr"),
    ("strip-now-waveform-light", "now-waveform-light"),
    ("strip-now-hours", "now-waveform-hours"),
    ("strip-now-radio", "now-radio"),
    ("strip-now-radio-fr", "now-radio-fr"),
    ("strip-now-loading", "now-loading"),
    ("strip-now-slow", "now-loading"),
    ("strip-now-nothing", "now-nothing"),
    ("strip-now-unreachable", "now-unreachable"),
    ("strip-now-no-server", "now-no-server"),
    ("strip-now-no-server-fr", "now-no-server-fr"),
    ("strip-now-network-down", "now-network-down"),
    ("strip-now-network-down-loading", "now-network-down-loading"),
    (
        "strip-now-network-down-fr",
        "now-network-down-unreachable-fr",
    ),
    ("strip-now-key-refused-fr", "now-key-refused-fr"),
    ("strip-now-key-unreachable-fr", "now-key-unreachable-fr"),
    ("strip-now-modes", "now-modes-tracks"),
    ("strip-now-modes-far-fr", "now-modes-far-fr"),
    ("strip-now-queue-long", "now-playing"),
    ("strip-now-queue-end", "now-playing"),
    ("strip-now-queue-loading", "now-playing"),
    ("strip-now-queue-slow-fr", "now-playing-fr"),
    ("strip-now-queue-empty", "now-radio"),
    ("strip-now-queue-empty-fr", "now-radio-fr"),
    ("strip-now-queue-refused", "now-playing"),
    ("strip-now-queue-refused-fr", "now-playing-fr"),
    ("strip-now-queue-down", "now-playing"),
    ("strip-now-queue-down-fr", "now-playing-fr"),
    ("strip-now-queue-play-refused", "now-playing"),
    ("strip-battery-now", "battery-now"),
    ("strip-battery-now-low", "battery-now-low-fr"),
    ("strip-battery-now-unreachable", "battery-now-unreachable"),
    ("strip-track-error-now", "track-error-now"),
    ("strip-track-error-now-fr", "track-error-now-fr"),
    ("strip-ringing", "ringing"),
    ("strip-ringing-fr", "ringing-fr"),
    ("strip-ringing-long", "ringing-long"),
    ("strip-ringing-built-in-30", "ringing-built-in-30"),
    ("strip-ringing-unreachable-fr", "ringing-unreachable-fr"),
    ("strip-ringing-over-menu", "ringing-over-menu"),
    ("strip-ringing-over-editor", "ringing-over-editor"),
    ("strip-ringing-12h", "ringing-12h"),
    ("strip-ringing-12h-fr", "ringing-12h-fr"),
    ("strip-ringing-12h-night-fr", "ringing-12h-night-fr"),
    ("strip-night-amber-ringing", "night-amber-ringing"),
    ("strip-night-white-ringing", "night-white-ringing"),
    ("strip-night-red-ringing-fr", "night-red-ringing-fr"),
    ("strip-off-day", "off-day"),
    ("strip-off-day-fr", "off-day-fr"),
    ("strip-off-day-no-alarm", "off-day-no-alarm"),
    ("strip-off-day-no-alarm-fr", "off-day-no-alarm-fr"),
    ("strip-off-day-long-date-fr", "off-day-long-date-fr"),
    ("strip-off-12h-widest", "off-12h-widest"),
    ("strip-off-12h-widest-fr", "off-12h-widest-fr"),
    ("strip-off-night-amber", "off-night-amber"),
    ("strip-off-night-white", "off-night-white"),
    ("strip-off-night-red-fr", "off-night-red-fr"),
    ("strip-off-night-red-ringing", "off-night-red-ringing"),
    ("strip-battery-off", "battery-off"),
    ("strip-battery-off-low-no-alarm", "battery-off-low-no-alarm"),
    ("strip-battery-off-low-fr", "battery-off-low-fr"),
    ("strip-battery-off-silent", "battery-off-silent"),
    ("strip-battery-off-night", "battery-off-night"),
    ("strip-battery-off-night-low-fr", "battery-off-night-low-fr"),
    ("strip-battery-off-percent", "battery-off-percent"),
    ("strip-wake-60", "wake-60"),
    ("strip-wake-120", "wake-120"),
    ("strip-wake-200", "wake-200"),
    ("strip-wake-300", "wake-300"),
    ("strip-wake-400", "wake-400"),
    ("strip-wake-no-alarm-200", "wake-no-alarm-200"),
    ("strip-wake-night-200", "wake-night-200"),
    ("strip-wake-battery-60", "wake-battery-60"),
    ("strip-wake-battery-340", "wake-battery-340"),
    ("strip-wake-low-60", "wake-low-60"),
    ("strip-wake-low-340", "wake-low-340"),
    ("strip-turn-off-0", "turn-off-0"),
    ("strip-turn-off-50", "turn-off-50"),
    ("strip-turn-off-100", "turn-off-100"),
    ("strip-turn-off-150", "turn-off-150"),
    ("strip-turn-off-200", "turn-off-200"),
    ("strip-turn-off-250", "turn-off-250"),
    ("strip-turn-off-night-200", "turn-off-night-200"),
    ("strip-turn-off-battery-0", "turn-off-battery-0"),
    ("strip-turn-off-battery-50", "turn-off-battery-50"),
    ("strip-turn-off-battery-200", "turn-off-battery-200"),
    ("strip-turn-off-low-0", "turn-off-low-0"),
    ("strip-turn-off-low-50", "turn-off-low-50"),
    ("strip-sheet-album", "album-menu"),
    ("strip-sheet-album-fr", "album-menu-fr"),
    ("strip-sheet-album-long", "album-menu-long"),
    ("strip-sheet-many", "album-menu-many"),
    ("strip-sheet-many-end-fr", "album-menu-many-end-fr"),
    ("strip-sheet-more", "album-menu-more"),
    ("strip-sheet-more-waiting-fr", "album-menu-more-waiting-fr"),
    ("strip-sheet-more-failed-fr", "album-menu-more-failed-fr"),
    ("strip-sheet-now-fr", "now-menu-fr"),
    ("strip-sheet-now-more-fr", "now-menu-more-fr"),
    ("strip-sheet-over-menu", "tile-menu"),
    ("strip-sheet-waiting", "sheet-waiting"),
    ("strip-sheet-empty-fr", "sheet-empty-fr"),
    ("strip-sheet-unreachable", "sheet-unreachable"),
    ("strip-sheet-unreachable-long", "sheet-unreachable-long"),
    ("strip-sheet-queue-track-fr", "queue-track-menu-fr"),
    ("strip-sheet-queue-track-long", "queue-track-menu-long"),
    ("strip-sheet-queue-playing", "queue-playing-menu"),
    ("strip-sheet-queue", "queue-menu"),
    ("strip-sheet-queue-fr", "queue-menu-fr"),
    ("strip-sheet-queue-long", "queue-menu-long"),
    ("strip-sheet-modes", "playback-sheet"),
    ("strip-sheet-modes-fr", "playback-sheet-fr"),
    ("strip-sheet-modes-off-fr", "playback-sheet-off-fr"),
    ("strip-sheet-modes-waiting", "playback-sheet-waiting"),
    ("strip-sheet-modes-refused-fr", "playback-sheet-refused-fr"),
    ("strip-sheet-modes-saved", "playback-sheet-saved"),
    ("strip-sheet-modes-long", "playback-sheet-long"),
    ("strip-sheet-added-fr", "added-to-end-fr"),
    ("strip-sheet-added-long", "added-to-end-long"),
    ("strip-sheet-refused", "action-refused"),
    ("strip-question-delete", "delete"),
    ("strip-question-delete-fr", "delete-fr"),
    ("strip-question-delete-30", "delete-30"),
    ("strip-question-refused", "delete-refused"),
    ("strip-question-refused-fr", "delete-refused-fr"),
    ("strip-question-offline", "delete-offline"),
    ("strip-question-clear", "queue-clear"),
    ("strip-question-clear-fr", "queue-clear-fr"),
    ("strip-question-clear-long", "queue-clear-long"),
    ("strip-question-clear-waiting", "queue-clear-waiting"),
    ("strip-question-replace", "playlist-replace"),
    ("strip-question-replace-fr", "playlist-replace-fr"),
    ("strip-keyboard-name", "name"),
    ("strip-keyboard-name-fr", "name-fr"),
    ("strip-keyboard-name-empty", "name-empty"),
    ("strip-keyboard-name-words", "name-words"),
    ("strip-keyboard-name-long-word", "name-long-word"),
    ("strip-keyboard-password-empty", "password-empty"),
    ("strip-keyboard-password-empty-fr", "password-empty-fr"),
    ("strip-keyboard-password-masked", "password-masked"),
    ("strip-keyboard-password-shift", "password-shift"),
    ("strip-keyboard-password-fr", "password-fr"),
    ("strip-keyboard-password-digits", "password-digits"),
    ("strip-keyboard-password-digits-fr", "password-digits-fr"),
    ("strip-keyboard-password-signs", "password-signs"),
    ("strip-keyboard-password-signs-fr", "password-signs-fr"),
    ("strip-keyboard-password-63", "password-63"),
    ("strip-keyboard-password-63-masked", "password-63-masked"),
    ("strip-keyboard-address", "address"),
    ("strip-keyboard-address-fr", "address-fr"),
    ("strip-keyboard-address-invalid", "address-invalid"),
    ("strip-keyboard-address-invalid-fr", "address-invalid-fr"),
    (
        "strip-keyboard-address-invalid-long-fr",
        "address-invalid-long-fr",
    ),
    ("strip-keyboard-address-host", "address-host"),
    ("strip-search-keyboard", "search-keyboard"),
    ("strip-search-keyboard-fr", "search-keyboard-fr"),
    ("strip-search-keyboard-empty", "search-keyboard-empty"),
    ("strip-search-keyboard-empty-fr", "search-keyboard-empty-fr"),
    ("strip-search-keyboard-digits", "search-keyboard-digits"),
    ("strip-search-keyboard-long", "search-keyboard-long"),
    ("strip-keyboard-playlist-empty", "playlist-empty"),
    ("strip-keyboard-playlist-empty-fr", "playlist-empty-fr"),
    ("strip-keyboard-playlist-filled", "playlist-filled"),
    (
        "strip-keyboard-playlist-filled-long",
        "playlist-filled-long",
    ),
    ("strip-keyboard-playlist-waiting", "playlist-waiting"),
    ("strip-keyboard-playlist-waiting-fr", "playlist-waiting-fr"),
    ("strip-keyboard-playlist-no-folder", "playlist-no-folder"),
    (
        "strip-keyboard-playlist-no-folder-long-fr",
        "playlist-no-folder-long-fr",
    ),
    (
        "strip-keyboard-playlist-scanning-fr",
        "playlist-scanning-fr",
    ),
    (
        "strip-keyboard-playlist-not-written-fr",
        "playlist-not-written-fr",
    ),
    (
        "strip-keyboard-playlist-server-down",
        "playlist-server-down",
    ),
    (
        "strip-keyboard-playlist-server-down-fr",
        "playlist-server-down-fr",
    ),
    ("strip-keyboard-playlist-refused-fr", "playlist-refused-fr"),
    ("strip-editor", "alarm-edit"),
    ("strip-editor-fr", "alarm-edit-fr"),
    ("strip-editor-12h", "alarm-edit-12h"),
    ("strip-editor-12h-fr", "alarm-edit-12h-fr"),
    ("strip-editor-new", "alarm-edit"),
    ("strip-editor-new-fr", "alarm-edit-fr"),
    ("strip-editor-every-day", "alarm-edit"),
    ("strip-editor-every-day-fr", "alarm-edit-fr"),
    ("strip-editor-once", "alarm-edit"),
    ("strip-editor-once-fr", "alarm-edit-fr"),
    ("strip-editor-long-source", "alarm-edit"),
    ("strip-editor-long-source-fr", "alarm-edit-fr"),
    ("strip-editor-30", "alarm-edit-30"),
    ("strip-editor-built-in", "alarm-edit-built-in"),
    ("strip-editor-built-in-fr", "alarm-edit-built-in-fr"),
    ("strip-editor-saving", "alarm-edit-saving"),
    ("strip-editor-saving-fr", "alarm-edit-saving-fr"),
    ("strip-editor-no-day", "alarm-edit-no-day"),
    ("strip-editor-no-day-fr", "alarm-edit-no-day-fr"),
    ("strip-editor-error", "alarm-edit-error"),
    ("strip-editor-error-fr", "alarm-edit-error-fr"),
    ("strip-editor-network-down", "alarm-edit-network-down"),
    ("strip-editor-network-down-fr", "alarm-edit-network-down-fr"),
    ("strip-editor-battery-fr", "battery-editor-fr"),
    ("strip-editor-low-battery", "battery-editor-low"),
    ("strip-editor-low-battery-fr", "battery-editor-low-fr"),
    ("strip-editor-low-battery-error", "battery-editor-low"),
    ("strip-editor-low-battery-error-fr", "battery-editor-low-fr"),
    ("strip-browse", "browse"),
    ("strip-browse-fr", "browse-fr"),
    ("strip-browse-long", "browse-long"),
    ("strip-browse-albums-list", "browse-albums-list"),
    ("strip-browse-albums-list-fr", "browse-albums-list-fr"),
    ("strip-browse-albums-list-long", "browse-albums-list-long"),
    (
        "strip-browse-albums-list-down-end",
        "browse-albums-list-down-end",
    ),
    ("strip-browse-loading", "browse-loading"),
    ("strip-browse-slow-fr", "browse-slow-fr"),
    ("strip-browse-empty-favorites", "browse-empty-favorites"),
    ("strip-browse-error", "browse-error"),
    ("strip-browse-error-fr", "browse-error-fr"),
    ("strip-browse-refused-fr", "browse-refused-fr"),
    ("strip-browse-network-down-fr", "browse-network-down-fr"),
    ("strip-browse-network-down-list", "browse-network-down-list"),
    ("strip-search-found", "search-found"),
    ("strip-search-found-fr", "search-found-fr"),
    ("strip-search-found-long", "search-found-long"),
    ("strip-search-first", "search-first"),
    ("strip-search-none", "search-none"),
    ("strip-search-slow", "search-slow"),
    ("strip-battery-list", "battery-list"),
    ("strip-battery-search-low", "battery-search-low"),
    ("strip-track-error-list", "track-error-list"),
    ("strip-pick-source", "pick-source"),
    ("strip-pick-source-fr", "pick-source-fr"),
    ("strip-pick-source-favorite-fr", "pick-source-favorite-fr"),
    (
        "strip-pick-source-favorite-network-down",
        "pick-source-favorite-network-down",
    ),
    ("strip-pick-source-no-server-fr", "pick-source-no-server-fr"),
    ("strip-pick-source-playlist", "pick-source-playlist"),
    ("strip-pick-source-unknown-fr", "pick-source-unknown-fr"),
    ("strip-pick-favorites", "pick-favorites"),
    ("strip-pick-favorites-fr", "pick-favorites-fr"),
    (
        "strip-pick-favorites-network-down",
        "pick-favorites-network-down",
    ),
    ("strip-pick-slow", "pick-slow"),
    ("strip-queue", "queue"),
    ("strip-queue-fr", "queue-fr"),
    ("strip-queue-modes", "queue-modes"),
    ("strip-queue-modes-fr", "queue-modes-fr"),
    ("strip-queue-modes-waiting", "queue-modes-waiting"),
    ("strip-queue-long-text", "queue-long-text"),
    ("strip-queue-long-text-fr", "queue-long-text-fr"),
    ("strip-queue-empty", "queue-empty"),
    ("strip-queue-empty-fr", "queue-empty-fr"),
    ("strip-queue-loading", "queue-loading"),
    ("strip-queue-slow-fr", "queue-slow-fr"),
    ("strip-queue-error", "queue-error"),
    ("strip-queue-error-fr", "queue-error-fr"),
    ("strip-queue-refused-fr", "queue-refused-fr"),
    ("strip-queue-network-down-fr", "queue-network-down-fr"),
    ("strip-queue-network-down-end", "queue-network-down-end"),
    ("strip-queue-move", "queue-move"),
    ("strip-queue-move-fr", "queue-move-fr"),
    ("strip-queue-move-end", "queue-move-end"),
    ("strip-queue-swiped", "queue-swiped"),
    ("strip-queue-swiped-fr", "queue-swiped-fr"),
    ("strip-queue-play-refused-fr", "queue-play-refused-fr"),
    ("strip-track-error-queue", "track-error-queue"),
    ("strip-alarms", "alarms"),
    ("strip-alarms-fr", "alarms-fr"),
    ("strip-alarms-12h-fr", "alarms-12h-fr"),
    ("strip-alarms-six", "alarms-six"),
    ("strip-alarms-long", "alarms-long"),
    ("strip-alarms-long-fr", "alarms-long-fr"),
    ("strip-alarms-swipe", "alarms-swipe"),
    ("strip-alarms-swipe-fr", "alarms-swipe-fr"),
    ("strip-alarms-left-off-fr", "alarms-left-off-fr"),
    ("strip-alarms-unreachable", "alarms-unreachable"),
    ("strip-alarms-unreachable-fr", "alarms-unreachable-fr"),
    ("strip-alarms-network-down-fr", "alarms-network-down-fr"),
    ("strip-alarms-absent", "alarms-absent"),
    ("strip-alarms-absent-fr", "alarms-absent-fr"),
    ("strip-alarms-absent-locked-fr", "alarms-absent-locked-fr"),
    ("strip-alarms-absent-empty-fr", "alarms-absent-empty-fr"),
    ("strip-alarms-empty", "alarms-empty"),
    ("strip-alarms-empty-fr", "alarms-empty-fr"),
    (
        "strip-alarms-empty-network-down-fr",
        "alarms-empty-network-down-fr",
    ),
    ("strip-battery-alarms-fr", "battery-alarms-fr"),
    ("strip-battery-alarms-low", "battery-alarms-low"),
    ("strip-track-error-alarms-fr", "track-error-alarms-fr"),
    ("strip-queue-many", "queue"),
    ("strip-queue-many-end", "queue-network-down-end"),
    ("strip-alarms-many", "alarms"),
    ("strip-alarms-many-low", "battery-alarms-low"),
    ("strip-browse-albums-grid", "browse-albums-grid"),
    ("strip-browse-albums-grid-fr", "browse-albums-grid-fr"),
    ("strip-browse-grid-long", "browse-grid-long"),
    (
        "strip-browse-albums-grid-down-end",
        "browse-albums-grid-down-end",
    ),
    (
        "strip-browse-albums-grid-down-end-fr",
        "browse-albums-grid-down-end-fr",
    ),
    ("strip-browse-loading-fr", "browse-loading-fr"),
    ("strip-browse-network-down", "browse-network-down"),
    ("strip-battery-grid-low", "battery-list-low"),
    ("strip-pressed-grid-cell", "pressed-grid-cell"),
    ("strip-opened-album", "opened-album"),
    ("strip-opened-album-fr", "opened-album-fr"),
    ("strip-opened-album-menus", "opened-album"),
    ("strip-opened-bare-album", "opened-bare-album"),
    ("strip-opened-bare-album-fr", "opened-bare-album-fr"),
    ("strip-opened-playlist", "opened-playlist"),
    ("strip-opened-playlist-fr", "opened-playlist-fr"),
    ("strip-opened-playlist-grid", "opened-playlist-grid"),
    ("strip-opened-playlist-grid-fr", "opened-playlist-grid-fr"),
    ("strip-opened-folder", "opened-folder"),
    ("strip-opened-folder-fr", "opened-folder-fr"),
    ("strip-opened-folders", "opened-folders"),
    ("strip-opened-folders-fr", "opened-folders-fr"),
    ("strip-opened-long", "opened-long"),
    ("strip-opened-long-fr", "opened-long-fr"),
    ("strip-opened-long-scrolled", "opened-long-scrolled"),
    ("strip-opened-scrolled", "opened-scrolled"),
    ("strip-opened-counted-fr", "opened-counted-fr"),
    ("strip-opened-loading", "opened-loading"),
    ("strip-opened-loading-fr", "opened-loading-fr"),
    ("strip-opened-slow", "opened-slow"),
    ("strip-opened-slow-fr", "opened-slow-fr"),
    ("strip-opened-waiting", "opened-waiting"),
    ("strip-opened-waiting-fr", "opened-waiting-fr"),
    ("strip-opened-empty", "opened-empty"),
    ("strip-opened-empty-fr", "opened-empty-fr"),
    ("strip-opened-error", "opened-error"),
    ("strip-opened-error-fr", "opened-error-fr"),
    ("strip-opened-network-down", "opened-network-down"),
    ("strip-opened-network-down-fr", "opened-network-down-fr"),
    ("strip-opened-added", "opened-added"),
    ("strip-opened-added-fr", "opened-added-fr"),
    ("strip-opened-refused", "opened-refused"),
    ("strip-opened-refused-fr", "opened-refused-fr"),
    ("strip-opened-album-low", "opened-album"),
    (
        "strip-opened-album-low-network-fr",
        "opened-network-down-fr",
    ),
    ("strip-opened-playlist-grid-low", "opened-playlist-grid"),
    ("strip-settings", "settings"),
    ("strip-settings-fr", "settings-fr"),
    ("strip-settings-30", "settings-30"),
    ("strip-settings-30-end", "settings-30-end"),
    ("strip-settings-end", "settings-end"),
    ("strip-settings-end-fr", "settings-end-fr"),
    ("strip-settings-light", "settings-light"),
    (
        "strip-settings-newer-version-fr",
        "settings-newer-version-fr",
    ),
    ("strip-settings-not-kept-end-fr", "settings-not-kept-end-fr"),
    ("strip-settings-repaired-fr", "settings-repaired-fr"),
    ("strip-settings-unreachable", "settings-unreachable"),
    ("strip-settings-waveform-off", "settings-waveform-off"),
    ("strip-settings-network", "settings-network"),
    ("strip-settings-network-fr", "settings-network-fr"),
    ("strip-settings-network-end", "settings-network-end"),
    ("strip-settings-server-fixed", "settings-server-fixed"),
    ("strip-settings-server-fixed-fr", "settings-server-fixed-fr"),
    ("strip-settings-name-fixed-fr", "settings-name-fixed-fr"),
    ("strip-battery-settings-light", "battery-settings-light"),
    (
        "strip-battery-settings-light-fr",
        "battery-settings-light-fr",
    ),
    ("strip-settings-clock-end-fr", "settings-clock-end-fr"),
    ("strip-settings-empty", "settings-empty"),
    ("strip-idle", "idle"),
    ("strip-idle-fr", "idle-fr"),
    ("strip-idle-never-fr", "idle-never-fr"),
    ("strip-idle-30", "idle-30"),
    ("strip-language", "language"),
    ("strip-language-fr", "language-fr"),
    ("strip-battery-level", "battery-level"),
    ("strip-battery-level-percent", "battery-level-percent"),
    ("strip-battery-level-fr", "battery-level-fr"),
    ("strip-brightness", "brightness"),
    ("strip-brightness-fr", "brightness-fr"),
    ("strip-brightness-follow", "brightness-follow"),
    ("strip-brightness-follow-fr", "brightness-follow-fr"),
    ("strip-brightness-no-sensor-fr", "brightness-no-sensor-fr"),
    ("strip-brightness-no-knob", "brightness-no-knob"),
    ("strip-brightness-preview", "brightness-preview"),
    ("strip-brightness-preview-fr", "brightness-preview-fr"),
    ("strip-brightness-30", "brightness-30"),
    ("strip-battery-brightness-low", "battery-brightness-low"),
    (
        "strip-battery-brightness-low-fr",
        "battery-brightness-low-fr",
    ),
    ("strip-network-connected", "network-connected"),
    ("strip-network-connected-fr", "network-connected-fr"),
    ("strip-network-connecting", "network-connecting"),
    ("strip-network-connecting-fr", "network-connecting-fr"),
    ("strip-network-details", "network-details"),
    ("strip-network-details-fr", "network-details-fr"),
    ("strip-network-first-start-fr", "network-first-start-fr"),
    ("strip-network-forget", "network-forget"),
    ("strip-network-forget-widest-fr", "network-forget-widest-fr"),
    ("strip-network-list", "network-list"),
    ("strip-network-list-fr", "network-list-fr"),
    ("strip-network-list-many", "network-list-many"),
    ("strip-network-list-no-cable-fr", "network-list-no-cable-fr"),
    ("strip-network-no-answer-fr", "network-no-answer-fr"),
    ("strip-network-none", "network-none"),
    ("strip-network-none-fr", "network-none-fr"),
    ("strip-network-no-service-fr", "network-no-service-fr"),
    ("strip-network-not-forgotten-fr", "network-not-forgotten-fr"),
    ("strip-network-not-found-fr", "network-not-found-fr"),
    ("strip-network-not-saved-fr", "network-not-saved-fr"),
    ("strip-network-refused-fr", "network-refused-fr"),
    ("strip-network-searching", "network-searching"),
    ("strip-network-unavailable-fr", "network-unavailable-fr"),
    ("strip-network-unplugged-fr", "network-unplugged-fr"),
    ("strip-network-unsupported-fr", "network-unsupported-fr"),
    ("strip-network-wrong-password", "network-wrong-password"),
    (
        "strip-network-wrong-password-fr",
        "network-wrong-password-fr",
    ),
    ("strip-settings-wired", "settings-wired"),
    ("strip-settings-wired-fr", "settings-wired-fr"),
    ("strip-server-connected", "server-connected"),
    ("strip-server-connected-fr", "server-connected-fr"),
    ("strip-server-connecting", "server-connecting"),
    ("strip-server-connecting-fr", "server-connecting-fr"),
    ("strip-server-fixed", "server-fixed"),
    ("strip-server-fixed-fr", "server-fixed-fr"),
    ("strip-server-list", "server-list"),
    ("strip-server-list-fr", "server-list-fr"),
    ("strip-server-long-host-fr", "server-long-host-fr"),
    ("strip-server-none", "server-none"),
    ("strip-server-none-fr", "server-none-fr"),
    ("strip-server-not-answering-fr", "server-not-answering-fr"),
    ("strip-server-searching", "server-searching"),
    ("strip-server-searching-fr", "server-searching-fr"),
    ("strip-date-time", "date-time"),
    ("strip-date-time-fr", "date-time-fr"),
    ("strip-date-time-30", "date-time-30"),
    ("strip-date-time-asked", "date-time-asked"),
    ("strip-date-time-by-hand", "date-time-by-hand"),
    ("strip-date-time-failed-fr", "date-time-failed-fr"),
    ("strip-date-time-long-zone-fr", "date-time-long-zone-fr"),
    ("strip-date-time-other-zone", "date-time-other-zone"),
    ("strip-date-time-waiting", "date-time-waiting"),
    ("strip-set-clock", "set-clock"),
    ("strip-set-clock-fr", "set-clock-fr"),
    ("strip-set-clock-failed-fr", "set-clock-failed-fr"),
    ("strip-set-clock-longest", "set-clock-longest"),
    ("strip-date-format", "date-format"),
    ("strip-date-format-fr", "date-format-fr"),
    ("strip-time-zone", "time-zone"),
    ("strip-time-zone-fr", "time-zone-fr"),
    ("strip-time-zone-failed-fr", "time-zone-failed-fr"),
    ("strip-time-zone-none-fr", "time-zone-none-fr"),
    ("strip-time-zone-utc", "time-zone-utc"),
    ("strip-cities-europe", "cities-europe"),
    ("strip-cities-europe-fr", "cities-europe-fr"),
    ("strip-cities-america", "cities-america"),
    ("strip-cities-failed-fr", "cities-failed-fr"),
    ("strip-cities-longest", "cities-longest"),
    ("strip-cities-other-region", "cities-other-region"),
    ("strip-battery-time-zone-low", "battery-time-zone-low"),
    ("strip-battery-cities-low", "battery-cities-low"),
    ("strip-battery-cities-low-fr", "battery-cities-low-fr"),
    ("strip-battery-date-time-low", "battery-date-time-low"),
    ("strip-about", "about"),
    ("strip-about-fr", "about-fr"),
    ("strip-about-network-widest-fr", "about-network-widest-fr"),
    ("strip-about-network-wifi", "about-network-wifi"),
    ("strip-about-network-none-fr", "about-network-none-fr"),
    ("strip-about-widest-fr", "about-widest-fr"),
    ("strip-about-no-network", "about-no-network"),
    ("strip-licences", "licences"),
    ("strip-licences-fr", "licences-fr"),
    ("strip-licences-end", "licences-end"),
    ("strip-licence-text", "licence-text"),
    ("strip-licence-text-fr", "licence-text-fr"),
    ("strip-name-fixed", "name-fixed"),
    ("strip-name-fixed-fr", "name-fixed-fr"),
    ("strip-name-local", "name-local"),
    ("strip-name-local-fr", "name-local-fr"),
    ("strip-night-page", "night-page"),
    ("strip-night-page-fr", "night-page-fr"),
    ("strip-night-page-30", "night-page-30"),
    ("strip-night-page-always-fr", "night-page-always-fr"),
    ("strip-night-page-12h", "night-page-12h"),
    ("strip-night-page-12h-fr", "night-page-12h-fr"),
    ("strip-night-page-no-sensor-fr", "night-page-no-sensor-fr"),
    ("strip-night-page-never", "night-page-never"),
    ("strip-night-page-dark-fr", "night-page-dark-fr"),
    ("strip-night-page-lit", "night-page-lit"),
    ("strip-night-page-night", "night-page-night"),
    ("strip-battery-night-page-low", "battery-night-page-low"),
    (
        "strip-battery-night-page-low-fr",
        "battery-night-page-low-fr",
    ),
    ("strip-night-sheet", "night-sheet"),
    ("strip-night-sheet-fr", "night-sheet-fr"),
    ("strip-night-sheet-12h", "night-sheet-12h"),
    ("strip-night-sheet-12h-end-fr", "night-sheet-12h-end-fr"),
    ("strip-night-sheet-30", "night-sheet-30"),
    ("strip-battery-night-sheet-low", "battery-night-sheet-low"),
    (
        "strip-battery-night-sheet-low-fr",
        "battery-night-sheet-low-fr",
    ),
    ("strip-brightness-ends", "brightness"),
    ("strip-brightness-ends-fr", "brightness-fr"),
    ("strip-battery-settings-end", "battery-settings-light"),
    ("strip-battery-settings-end-fr", "battery-settings-light-fr"),
    ("strip-theme-amber", "night-theme"),
    ("strip-theme-amber-fr", "night-theme-fr"),
    ("strip-theme-30", "night-theme-30"),
    ("strip-theme-white", "night-theme"),
    ("strip-theme-red-fr", "night-theme-fr"),
    ("strip-theme-low-battery", "night-theme"),
    ("strip-theme-low-battery-fr", "night-theme-fr"),
    ("strip-preview-amber", "night-preview-amber"),
    ("strip-preview-amber-fr", "night-preview-amber-fr"),
    ("strip-preview-white", "night-preview-white"),
    ("strip-preview-white-fr", "night-preview-white-fr"),
    ("strip-preview-red", "night-preview-red"),
    ("strip-preview-red-fr", "night-preview-red-fr"),
    ("strip-preview-30", "night-preview-30"),
    ("strip-preview-no-alarm", "night-preview-amber-no-alarm"),
    ("strip-preview-12h", "night-12h-preview"),
    ("strip-preview-12h-fr", "night-12h-preview-fr"),
    ("strip-preview-low-battery", "night-preview-amber"),
    ("strip-preview-knob", "volume-night-preview-amber"),
    ("strip-volume-own", "alarm-volume-own"),
    ("strip-volume-own-fr", "alarm-volume-own-fr"),
    ("strip-volume-own-30", "alarm-volume-own-30"),
    ("strip-volume-default", "alarm-volume-default"),
    ("strip-volume-default-fr", "alarm-volume-default-fr"),
    ("strip-volume-default-30", "alarm-volume-default-30"),
    ("strip-volume-full-fr", "alarm-volume-full-fr"),
    ("strip-volume-empty", "alarm-volume-empty"),
    ("strip-volume-min", "alarm-volume-min"),
    ("strip-volume-under-min", "alarm-volume-under-min"),
    ("strip-volume-network-down", "alarm-volume-network-down"),
    ("strip-volume-settings", "alarm-volume-settings"),
    ("strip-volume-settings-fr", "alarm-volume-settings-fr"),
    ("strip-volume-settings-30", "alarm-volume-settings-30"),
    ("strip-volume-settings-empty", "alarm-volume-settings-empty"),
    ("strip-volume-settings-min", "alarm-volume-settings-min"),
    ("strip-volume-settings-half", "alarm-volume-settings"),
    ("strip-volume-settings-full", "alarm-volume-settings-full"),
    ("strip-volume-unreachable", "alarm-volume-unreachable"),
    ("strip-volume-unreachable-fr", "alarm-volume-unreachable-fr"),
    ("strip-volume-own-low-battery", "alarm-volume-own"),
    ("strip-volume-own-low-battery-fr", "alarm-volume-own-fr"),
    ("strip-volume-settings-low-battery", "alarm-volume-settings"),
    (
        "strip-volume-settings-low-battery-fr",
        "alarm-volume-settings-fr",
    ),
    (
        "strip-volume-unreachable-low-battery",
        "alarm-volume-unreachable",
    ),
    (
        "strip-volume-unreachable-low-battery-fr",
        "alarm-volume-unreachable-fr",
    ),
    ("strip-night-battery-amber", "battery-night-amber"),
    ("strip-night-battery-white-low", "battery-night-white-low"),
    ("strip-night-battery-red-silent", "battery-night-red-silent"),
    ("strip-night-battery-percent-fr", "battery-night-percent-fr"),
    ("strip-night-battery-snooze", "battery-night-snooze"),
    ("strip-night-battery-12h-low", "night-12h-battery-low"),
];

/// Only the header of a strip shows the name of the player: the screens drawn have none.
fn player(name: &str) -> Option<SettingsView> {
    match name {
        "strip-clock" => Some(posted(Language::English)),
        "strip-clock-fr" => Some(SettingsView {
            player_name: "Chambre des parents, côté jardin".into(),
            ..posted(Language::French)
        }),
        _ => None,
    }
}

/// What the pane beside Now playing shows. The scenes drawn hold no queue: elsewhere the page has
/// none in sight.
fn pane(name: &str) -> Option<QueueScene> {
    let of = name
        .strip_prefix("strip-")?
        .trim_start_matches("battery-")
        .trim_start_matches("track-error-")
        .strip_prefix("now")?;
    let (of, lang) = match of.strip_suffix("-fr") {
        Some(of) => (of, Lang::Fr),
        None => (of, Lang::En),
    };
    let kind = match of {
        "-queue-long" => Kind::LongText,
        "-queue-loading" | "-loading" => Kind::Loading,
        "-queue-slow" | "-slow" => Kind::Slow,
        "-queue-empty" | "-nothing" => Kind::Empty,
        "-queue-refused" => Kind::Refused,
        "-queue-down" | "-unreachable" => Kind::ServerDown,
        "-queue-play-refused" => Kind::PlayRefused,
        _ if of.starts_with("-network-down") => Kind::NetworkDown,
        _ => Kind::Tracks,
    };
    Some(QueueScene {
        lang,
        to_end: of == "-queue-end",
        beside: true,
        ..QueueScene::new(kind)
    })
}

/// The states of the editor that only the strip draws.
fn edited(name: &str, model: &mut Model) {
    let Some(state) = name.strip_prefix("strip-editor-") else {
        return;
    };
    match state.trim_end_matches("-fr") {
        "new" => model.editor_new(),
        "every-day" => (5..7).for_each(|day| model.editor_day(day)),
        "once" => model.editor_once(),
        "long-source" => {
            let name = "Radio France Internationale, le journal de sept heures en direct";
            model.editor_source(Some("https://example.org/rfi".into()), Some(name.into()));
        }
        "low-battery-error" => {
            model.editor_ok();
            model.editor_refused();
        }
        _ => {}
    }
}

/// The states of the night theme and of the alarm volume that only the strip draws.
fn night_or_volume(scene: &mut Scene) {
    let name = scene.name.trim_end_matches("-fr");
    if !["strip-theme-", "strip-preview-", "strip-volume-"]
        .iter()
        .any(|page| name.starts_with(page))
    {
        return;
    }
    if name.ends_with("-low-battery") {
        low_battery(scene);
    }
    let theme = match name {
        "strip-theme-amber" => NightTheme::Amber,
        "strip-theme-white" => NightTheme::White,
        "strip-theme-red" => NightTheme::Red,
        "strip-volume-settings-half" => {
            let half = UiUpdate::AlarmDefaultVolume(Some(50));
            scene.model.apply(&half, scene.at);
            return;
        }
        _ => return,
    };
    let language = if scene.name.ends_with("-fr") {
        Language::French
    } else {
        Language::English
    };
    let settings = SettingsView {
        night_theme: theme,
        ..posted(language)
    };
    scene.model.apply(&UiUpdate::Settings(settings), scene.at);
}

/// The queue and the alarms of the other forms fit in a strip: nothing scrolls there.
fn lengthen(scene: &mut Scene) {
    match scene.name {
        "strip-queue-many" | "strip-queue-many-end" => {
            if let Some(queue) = &mut scene.queue {
                queue.rounds = 3;
            }
        }
        "strip-alarms-many" | "strip-alarms-many-low" => {
            let alarms = (5..20)
                .map(|hour| super::local_alarm(&hour.to_string(), hour, 30, &[1, 2, 3], "FIP"))
                .collect();
            scene.model.apply(&UiUpdate::Alarms(alarms), scene.at);
        }
        "strip-opened-album-low"
        | "strip-opened-playlist-grid-low"
        | "strip-opened-album-low-network-fr" => {
            low_battery(scene);
        }
        "strip-opened-album-menus" => {
            if let Some(opened) = &mut scene.opened {
                opened.menus = true;
            }
        }
        "strip-brightness-ends" | "strip-brightness-ends-fr" => {
            for (slider, at_width) in [(Slider::Day, 1.0), (Slider::Night, 0.0)] {
                scene.model.light_press(slider, at_width);
                scene.model.light_release();
            }
        }
        "strip-battery-settings-end" | "strip-battery-settings-end-fr" => {
            scene.settings_end = true;
        }
        _ => {}
    }
}

fn low_battery(scene: &mut Scene) {
    let low = Some(super::battery::LOW);
    scene.model.apply(&UiUpdate::Battery(low), scene.at);
}

pub(super) fn all(from: &[Scene]) -> Vec<Scene> {
    SHOWN
        .into_iter()
        .filter_map(|(name, source)| {
            let mut scene = over(from, source, name)?;
            scene.strip = true;
            // Over the Clock: the scenes they come from show them over their own page.
            if name.starts_with("strip-sheet-") || name.starts_with("strip-question-") {
                scene.page = Page::Clock;
                scene.menu = name.ends_with("-over-menu");
            }
            lengthen(&mut scene);
            if let Some(settings) = player(name) {
                scene.model.apply(&UiUpdate::Settings(settings), scene.at);
            }
            if let Some(queue) = pane(name) {
                scene.queue = Some(queue);
            }
            edited(name, &mut scene.model);
            night_or_volume(&mut scene);
            Some(scene)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_strip_scene_finds_the_screen_it_draws() {
        let scenes = super::super::all();
        let strips = scenes.iter().filter(|scene| scene.strip).count();
        assert_eq!(strips, SHOWN.len());
    }
}
