//! On-screen strings, English by default with the complete French translation (D-29).

use std::time::Duration;

use melosik_core::{
    AlarmDay, IdleDelay, Language, RingSound, SearchDay, ServerAddress, TimeFormat,
};

use crate::WrittenTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Fr,
}

impl From<Language> for Lang {
    fn from(language: Language) -> Self {
        match language {
            Language::English => Lang::En,
            Language::French => Lang::Fr,
        }
    }
}

/// A label of the Clock, Now Playing and Menu screens (SPEC §9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    NextAlarm,
    Playing,
    NoAlarm,
    NothingPlaying,
    ServerUnreachable,
    NoNetwork,
    WifiLost,
    WifiLostList,
    WifiLostBare,
    Loading,
    ChooseMusic,
    Browse,
    More,
    MoreFailed,
    SlowServer,
    Retry,
    Menu,
    Clock,
    NowPlaying,
    Queue,
    Alarms,
    Settings,
    Library,
    LibraryHint,
    Radios,
    RadiosHint,
    Favorites,
    Services,
    ServicesHint,
    Search,
    SearchHint,
    Unavailable,
    NoFavorites,
    AddFavorites,
    NothingHere,
    QueueEmpty,
    AddFromBrowse,
    CouldntLoad,
    CouldntPlay,
    CouldntAct,
    PlayNow,
    PlayTrack,
    PlayNext,
    AddToEnd,
    Remove,
    Move,
    SaveAsPlaylist,
    PlaylistName,
    PlaylistSaved,
    ReplacePlaylistAsk,
    Replace,
    NoPlaylistFolder,
    ScanRunning,
    ServerCannotWrite,
    NotSaved,
    ClearQueue,
    ClearQueueAsk,
    Clear,
    QueueChanged,
    AddedToEnd,
    PlaysNext,
    Saved,
    NoResponse,
    Alarm,
    Snooze,
    Stop,
    StopDetail,
    PressAndHold,
    AddAlarm,
    AlarmsEmpty,
    Once,
    Ok,
    Days,
    Volume,
    UseDefault,
    DefaultVolumeNote,
    Source,
    PickSource,
    BuiltInSound,
    BuiltInHint,
    CurrentPlaylist,
    CurrentPlaylistHint,
    Album,
    Playlist,
    Folder,
    PlayAll,
    ServerRequired,
    Playlists,
    Albums,
    Folders,
    SaveFailed,
    AlarmLeftOff,
    AlarmsNotTurnedOn,
    NextBuiltIn,
    RingBuiltIn,
    ChooseServer,
    DeleteAlarm,
    DeleteAsk,
    Cancel,
    Delete,
    NightTheme,
    Amber,
    DimmedWhite,
    DarkRed,
    NightPreview,
    UseTheme,
    ScreenGroup,
    SoundGroup,
    NetworkGroup,
    DeviceGroup,
    PlaybackWaveform,
    WaveformHint,
    LmsServer,
    Player,
    AlarmVolume,
    Language,
    LanguageNote,
    TurnOff,
    TurnOffWhenIdle,
    BatteryLevel,
    BatteryBar,
    BatteryBarHint,
    BatteryPercent,
    BatteryPercentHint,
    OnBattery,
    BatteryLow,
    BatteryNotResponding,
    PlugIn,
    CannotPlayTrack,
    OutputNotFound,
    NotKept,
    StorageUnavailable,
    StorageRepaired,
    SettingsMissing,
    SavedByNewer,
    PlayerName,
    PlayerNameHint,
    NameInLms,
    Recent,
    Saving,
    SavedHere,
    SavedHereHint,
    NameFixed,
    NameFixedNote,
    Space,
    Save,
    Connect,
    BadAddress,
    SearchingServers,
    EnterAddress,
    AutomaticSearch,
    FindServer,
    NotAnsweringHint,
    EditAddress,
    BackToAutomatic,
    NoServer,
    NoServerHint,
    SearchNow,
    SearchAgain,
    EnterServer,
    EnterServerWhere,
    ServerFixedNote,
    Network,
    Wired,
    WiredNetwork,
    NotConnected,
    Connected,
    ConnectedSeveral,
    OpenNetwork,
    OpenSeveral,
    SeveralProtections,
    NetworkUnsupported,
    Connecting,
    WrongPassword,
    CorrectIt,
    NetworkNotFound,
    NoAnswer,
    WifiUnavailable,
    WifiUnavailableNote,
    NetworkRefused,
    NetworkRefusedNote,
    NetworkNotSaved,
    SignalGood,
    SignalFair,
    SignalWeak,
    NoAddressYet,
    ForgetNetwork,
    Forget,
    ForgetNote,
    ForgetNotSaved,
    NotForgotten,
    NoCable,
    NoCableNote,
    SearchingNetworks,
    NoNetworkInRange,
    NoNetworkInRangeNote,
    ChooseNetwork,
    Skip,
    Playback,
    Repeat,
    Shuffle,
    Off,
    OneTrack,
    All,
    Tracks,
    Artists,
    SearchField,
    Searching,
    NoResult,
    CorrectSearch,
    LiveRadio,
    About,
    AboutHint,
    Licences,
    LicencesHint,
    WifiName,
    IpAddress,
    MacAddress,
    MusicServer,
    AlsaLibrary,
    CantarellFont,
    GnuCLibrary,
    Brightness,
    FollowRoomLight,
    UsesLightSensor,
    Day,
    Night,
    BrightRoom,
    DarkRoom,
    KnobHint,
    NightLevelShown,
    BetweenSetHours,
    WhenDark,
    Always,
    Never,
    DayNow,
    NightNow,
    RoomDark,
    RoomLit,
    NightAnyHour,
    NightOff,
    KeepsDayTheme,
    NightStarts,
    NightEnds,
    Done,
    DateAndTime,
    TimeZone,
    TimeFromNetwork,
    SetAutomatically,
    WaitingForNetwork,
    NetworkTimeOff,
    SetDateAndTime,
    TimeFormat,
    DateFormat,
    DateFormatNote,
    Africa,
    America,
    Asia,
    Atlantic,
    Australia,
    Europe,
    IndianOcean,
    Pacific,
}

/// The labels drawn at `Theme.fs-label`: that size carries only their glyphs (build.rs). Every
/// string drawn in the "Cantarell Label" family must be listed here, or it draws blank glyphs.
pub const AT_LABEL_SIZE: [Label; 2] = [Label::Snooze, Label::Stop];

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Fr];

    pub fn label(self, label: Label) -> &'static str {
        use Label::*;
        match (self, label) {
            (Lang::En, PlayerName) => "Player name",
            (Lang::Fr, PlayerName) => "Lecteur",
            (Lang::En, PlayerNameHint) => "Player name",
            (Lang::Fr, PlayerNameHint) => "Nom du lecteur",
            (Lang::En, NameInLms) => "Name shown in LMS",
            (Lang::Fr, NameInLms) => "Nom affiché dans LMS",
            (Lang::En, Recent) => "Recent",
            (Lang::Fr, Recent) => "Récentes",
            (Lang::En, Saving) => "Saving…",
            (Lang::Fr, Saving) => "Enregistrement…",
            (Lang::En, SavedHere) => "Saved on this player only",
            (Lang::Fr, SavedHere) => "Enregistré sur ce lecteur",
            (Lang::En, SavedHereHint) => "The server gets the name when it is back.",
            (Lang::Fr, SavedHereHint) => "Le serveur recevra le nom à son retour.",
            (Lang::En, NameFixed) => "Set at start-up",
            (Lang::Fr, NameFixed) => "Fixé au démarrage",
            (Lang::En, NameFixedNote) => {
                "This name was set at start-up. It cannot be changed here."
            }
            (Lang::Fr, NameFixedNote) => {
                "Ce nom a été fixé au démarrage. Il ne peut pas être changé ici."
            }
            (Lang::En, Space) => "space",
            (Lang::Fr, Space) => "espace",
            (Lang::En, Save) => "Save",
            (Lang::Fr, Save) => "Enregistrer",
            (Lang::En, Connect) => "Connect",
            (Lang::Fr, Connect) => "Connecter",
            (Lang::En, BadAddress) => "Not a valid address",
            (Lang::Fr, BadAddress) => "Adresse non valide",
            (Lang::En, SearchingServers) => "Searching for servers…",
            (Lang::Fr, SearchingServers) => "Recherche des serveurs…",
            (Lang::En, EnterAddress) => "Enter an address",
            (Lang::Fr, EnterAddress) => "Saisir une adresse",
            (Lang::En, AutomaticSearch) => "Automatic search",
            (Lang::Fr, AutomaticSearch) => "Recherche automatique",
            (Lang::En, FindServer) => "Find a server on the network",
            (Lang::Fr, FindServer) => "Chercher un serveur sur le réseau",
            (Lang::En, NotAnsweringHint) => "Check that the server is on and the address is right.",
            (Lang::Fr, NotAnsweringHint) => {
                "Vérifiez que le serveur est allumé et que l’adresse est bonne."
            }
            (Lang::En, EditAddress) => "Edit the address",
            (Lang::Fr, EditAddress) => "Modifier l’adresse",
            (Lang::En, BackToAutomatic) => "Back to automatic search",
            (Lang::Fr, BackToAutomatic) => "Revenir à la recherche auto",
            (Lang::En, NoServer) => "No server found",
            (Lang::Fr, NoServer) => "Aucun serveur trouvé",
            (Lang::En, NoServerHint) => "Check that LMS is running on this network.",
            (Lang::Fr, NoServerHint) => "Vérifiez que LMS tourne sur ce réseau.",
            (Lang::En, SearchNow) => "Search again",
            (Lang::Fr, SearchNow) => "Chercher encore",
            (Lang::En, SearchAgain) => "Search again",
            (Lang::Fr, SearchAgain) => "Chercher à nouveau",
            (Lang::En, EnterServer) => "Enter a server",
            (Lang::Fr, EnterServer) => "Saisir un serveur",
            (Lang::En, EnterServerWhere) => "Settings · LMS server",
            (Lang::Fr, EnterServerWhere) => "Réglages · Serveur LMS",
            (Lang::En, ServerFixedNote) => {
                "This server was set at start-up. It cannot be changed here."
            }
            (Lang::Fr, ServerFixedNote) => {
                "Ce serveur a été fixé au démarrage. Il ne peut pas être changé ici."
            }
            (Lang::En, NextAlarm) => "Next alarm",
            (Lang::Fr, NextAlarm) => "Prochain réveil",
            (Lang::En, Playing) => "Playing",
            (Lang::Fr, Playing) => "En lecture",
            (Lang::En, NoAlarm) => "No alarm",
            (Lang::Fr, NoAlarm) => "Aucun réveil",
            (Lang::En, NothingPlaying) => "Nothing playing",
            (Lang::Fr, NothingPlaying) => "Rien en lecture",
            (Lang::En, ServerUnreachable) => "Server unreachable",
            (Lang::Fr, ServerUnreachable) => "Serveur injoignable",
            (Lang::En, NoNetwork) => "No network",
            (Lang::Fr, NoNetwork) => "Pas de réseau",
            (Lang::En, WifiLost) => "Wi-Fi lost · the time stays displayed",
            (Lang::Fr, WifiLost) => "Wi-Fi perdu · l’heure reste affichée",
            (Lang::En, WifiLostList) => "Wi-Fi lost · the list stays displayed",
            (Lang::Fr, WifiLostList) => "Wi-Fi perdu · la liste reste affichée",
            (Lang::En, WifiLostBare) => "Wi-Fi lost",
            (Lang::Fr, WifiLostBare) => "Wi-Fi perdu",
            (Lang::En, Loading) => "Loading…",
            (Lang::Fr, Loading) => "Chargement…",
            (Lang::En, ChooseMusic) => "Choose music or a radio",
            (Lang::Fr, ChooseMusic) => "Choisissez une musique ou une radio",
            (Lang::En, Browse) => "Browse",
            (Lang::Fr, Browse) => "Parcourir",
            (Lang::En, More) => "More…",
            (Lang::Fr, More) => "Plus…",
            (Lang::En, MoreFailed) => "Couldn’t load · Retry",
            (Lang::Fr, MoreFailed) => "Échec du chargement · Réessayer",
            (Lang::En, SlowServer) => "The server is slow to answer",
            (Lang::Fr, SlowServer) => "Le serveur met du temps à répondre",
            (Lang::En, Retry) => "Retry",
            (Lang::Fr, Retry) => "Réessayer",
            (Lang::En, Menu) => "Menu",
            (Lang::Fr, Menu) => "Menu",
            (Lang::En, Clock) => "Clock",
            (Lang::Fr, Clock) => "Horloge",
            (Lang::En, NowPlaying) => "Now playing",
            (Lang::Fr, NowPlaying) => "Lecture en cours",
            (Lang::En, Queue) => "Queue",
            (Lang::Fr, Queue) => "File d’attente",
            (Lang::En, Alarms) => "Alarms",
            (Lang::Fr, Alarms) => "Réveils",
            (Lang::En, Settings) => "Settings",
            (Lang::Fr, Settings) => "Réglages",
            (Lang::En, Library) => "Library",
            (Lang::Fr, Library) => "Bibliothèque",
            (Lang::En, LibraryHint) => "Albums, artists, genres",
            (Lang::Fr, LibraryHint) => "Albums, artistes, genres",
            (Lang::En, Radios) => "Radios",
            (Lang::Fr, Radios) => "Radios",
            (Lang::En, RadiosHint) => "Internet radios",
            (Lang::Fr, RadiosHint) => "Radios Internet",
            (Lang::En, Favorites) => "Favorites",
            (Lang::Fr, Favorites) => "Favoris",
            (Lang::En, Services) => "Services",
            (Lang::Fr, Services) => "Services",
            (Lang::En, ServicesHint) => "Qobuz, Deezer…",
            (Lang::Fr, ServicesHint) => "Qobuz, Deezer…",
            (Lang::En, Search) => "Search",
            (Lang::Fr, Search) => "Rechercher",
            (Lang::En, SearchHint) => "Tracks, albums, artists",
            (Lang::Fr, SearchHint) => "Titres, albums, artistes",
            (Lang::En, Unavailable) => "Unavailable",
            (Lang::Fr, Unavailable) => "Indisponible",
            (Lang::En, NoFavorites) => "No favorites",
            (Lang::Fr, NoFavorites) => "Aucun favori",
            (Lang::En, AddFavorites) => "Add some from the server",
            (Lang::Fr, AddFavorites) => "Ajoutez-en depuis le serveur",
            (Lang::En, QueueEmpty) => "Queue is empty",
            (Lang::Fr, QueueEmpty) => "File vide",
            (Lang::En, AddFromBrowse) => "Add tracks from Browse",
            (Lang::Fr, AddFromBrowse) => "Ajoutez des titres depuis Parcourir",
            (Lang::En, NothingHere) => "Nothing here",
            (Lang::Fr, NothingHere) => "Rien ici",
            (Lang::En, CouldntLoad) => "Couldn’t load this list",
            (Lang::Fr, CouldntLoad) => "Impossible de charger cette liste",
            (Lang::En, CouldntPlay) => "Couldn’t play",
            (Lang::Fr, CouldntPlay) => "Lecture impossible",
            (Lang::En, CouldntAct) => "Couldn’t do that",
            (Lang::Fr, CouldntAct) => "Action impossible",
            (Lang::En, PlayNow) => "Play",
            (Lang::Fr, PlayNow) => "Lire",
            (Lang::En, PlayTrack) => "Play this track",
            (Lang::Fr, PlayTrack) => "Lire ce morceau",
            (Lang::En, PlayNext) => "Play Next",
            (Lang::Fr, PlayNext) => "Lire ensuite",
            (Lang::En, AddToEnd) => "Add to End",
            (Lang::Fr, AddToEnd) => "Ajouter à la fin",
            (Lang::En, Remove) => "Remove",
            (Lang::Fr, Remove) => "Retirer",
            (Lang::En, AddedToEnd) => "Added to end",
            (Lang::Fr, AddedToEnd) => "Ajouté à la fin de la liste",
            (Lang::En, PlaysNext) => "Plays next",
            (Lang::Fr, PlaysNext) => "Sera lu ensuite",
            (Lang::En, Saved) => "Saved",
            (Lang::Fr, Saved) => "Enregistré",
            (Lang::En, NoResponse) => "No response",
            (Lang::Fr, NoResponse) => "Pas de réponse",
            (Lang::En, Alarm) => "Alarm",
            (Lang::Fr, Alarm) => "Réveil",
            (Lang::En, Snooze) => "Snooze",
            (Lang::Fr, Snooze) => "Répéter",
            (Lang::En, Stop) => "Stop",
            (Lang::Fr, Stop) => "Arrêter",
            (Lang::En, StopDetail) => "Turns this alarm off",
            (Lang::En, PressAndHold) => "Press and hold",
            (Lang::Fr, StopDetail) => "Éteint ce réveil",
            (Lang::Fr, PressAndHold) => "Maintenir appuyé",
            (Lang::En, AddAlarm) => "Add an alarm",
            (Lang::Fr, AddAlarm) => "Ajouter un réveil",
            (Lang::En, AlarmsEmpty) => "Add one to wake up to",
            (Lang::Fr, AlarmsEmpty) => "Ajoutez-en un pour être réveillé",
            (Lang::En, Once) => "Once",
            (Lang::Fr, Once) => "Une fois",
            (Lang::En, Ok) => "OK",
            (Lang::Fr, Ok) => "OK",
            (Lang::En, Days) => "Days",
            (Lang::Fr, Days) => "Jours",
            (_, Volume) => "Volume",
            (Lang::En, UseDefault) => "Use default",
            (Lang::Fr, UseDefault) => "Volume par défaut",
            (Lang::En, DefaultVolumeNote) => "Default for new alarms and the built-in sound.",
            (Lang::Fr, DefaultVolumeNote) => "Valeur des nouveaux réveils et du son intégré.",
            (_, Source) => "Source",
            (Lang::En, PickSource) => "Pick a source",
            (Lang::Fr, PickSource) => "Choisir une source",
            (Lang::En, BuiltInSound) => "Built-in sound",
            (Lang::Fr, BuiltInSound) => "Son intégré",
            (Lang::En, BuiltInHint) => "Built-in, works without network",
            (Lang::Fr, BuiltInHint) => "Intégré, fonctionne sans réseau",
            (Lang::En, Album) => "Album",
            (Lang::Fr, Album) => "Album",
            (Lang::En, Playlist) => "Playlist",
            (Lang::Fr, Playlist) => "Liste de lecture",
            (Lang::En, Folder) => "Folder",
            (Lang::Fr, Folder) => "Dossier",
            (Lang::En, PlayAll) => "Play all",
            (Lang::Fr, PlayAll) => "Tout lire",
            (Lang::En, CurrentPlaylist) => "Current playlist",
            (Lang::Fr, CurrentPlaylist) => "Playlist en cours",
            (Lang::En, CurrentPlaylistHint) => "Whatever is queued when it rings",
            (Lang::Fr, CurrentPlaylistHint) => "La file au moment du réveil",
            (Lang::En, ServerRequired) => "Server required",
            (Lang::Fr, ServerRequired) => "Serveur nécessaire",
            (_, Playlists) => "Playlists",
            (_, Albums) => "Albums",
            (Lang::En, Folders) => "Folders",
            (Lang::Fr, Folders) => "Dossiers",
            (Lang::En, SaveFailed) => "Couldn't save the alarm",
            (Lang::Fr, SaveFailed) => "Impossible d'enregistrer le réveil",
            (Lang::En, AlarmLeftOff) => "Alarm saved, but off",
            (Lang::Fr, AlarmLeftOff) => "Réveil enregistré, mais éteint",
            (Lang::En, NextBuiltIn) => "Built-in",
            (Lang::Fr, NextBuiltIn) => "Son intégré",
            (Lang::En, RingBuiltIn) => "Its alarms ring with the built-in sound.",
            (Lang::Fr, RingBuiltIn) => "Ses réveils sonnent avec le son intégré.",
            (Lang::En, ChooseServer) => "Choose a server",
            (Lang::Fr, ChooseServer) => "Choisir un serveur",
            (Lang::En, AlarmsNotTurnedOn) => "LMS did not turn the alarms on",
            (Lang::Fr, AlarmsNotTurnedOn) => "LMS n'a pas réactivé les réveils",
            (Lang::En, DeleteAlarm) => "Delete alarm",
            (Lang::Fr, DeleteAlarm) => "Supprimer le réveil",
            (Lang::En, DeleteAsk) => "Delete this alarm?",
            (Lang::Fr, DeleteAsk) => "Supprimer ce réveil\u{a0}?",
            (Lang::En, Move) => "Move",
            (Lang::Fr, Move) => "Déplacer",
            (Lang::En, SaveAsPlaylist) => "Save as playlist",
            (Lang::Fr, SaveAsPlaylist) => "Enregistrer comme liste de lecture",
            (Lang::En, PlaylistName) => "Playlist name",
            (Lang::Fr, PlaylistName) => "Nom de la liste",
            (Lang::En, PlaylistSaved) => "Playlist saved",
            (Lang::Fr, PlaylistSaved) => "Liste enregistrée",
            (Lang::En, ReplacePlaylistAsk) => "Replace this playlist?",
            (Lang::Fr, ReplacePlaylistAsk) => "Remplacer cette liste\u{a0}?",
            (Lang::En, Replace) => "Replace",
            (Lang::Fr, Replace) => "Remplacer",
            (Lang::En, NoPlaylistFolder) => "No playlist folder",
            (Lang::Fr, NoPlaylistFolder) => "Aucun dossier de listes",
            (Lang::En, ScanRunning) => "Library scan running",
            (Lang::Fr, ScanRunning) => "Analyse en cours",
            (Lang::En, ServerCannotWrite) => "Server cannot write it",
            (Lang::Fr, ServerCannotWrite) => "Écriture impossible",
            (Lang::En, NotSaved) => "Not saved",
            (Lang::Fr, NotSaved) => "Non enregistrée",
            (Lang::En, ClearQueue) => "Clear queue",
            (Lang::Fr, ClearQueue) => "Vider la file",
            (Lang::En, ClearQueueAsk) => "Clear the queue?",
            (Lang::Fr, ClearQueueAsk) => "Vider la file d’attente\u{a0}?",
            (Lang::En, Clear) => "Clear",
            (Lang::Fr, Clear) => "Vider",
            (Lang::En, QueueChanged) => "The queue has changed",
            (Lang::Fr, QueueChanged) => "La file a changé",
            (Lang::En, Cancel) => "Cancel",
            (Lang::Fr, Cancel) => "Annuler",
            (Lang::En, Delete) => "Delete",
            (Lang::Fr, Delete) => "Supprimer",
            (Lang::En, NightTheme) => "Night theme",
            (Lang::Fr, NightTheme) => "Thème de nuit",
            (Lang::En, Amber) => "Amber",
            (Lang::Fr, Amber) => "Ambre",
            (Lang::En, DimmedWhite) => "Dimmed white",
            (Lang::Fr, DimmedWhite) => "Blanc atténué",
            (Lang::En, DarkRed) => "Dark red",
            (Lang::Fr, DarkRed) => "Rouge sombre",
            (Lang::En, NightPreview) => "Tap a theme to see it full screen.",
            (Lang::Fr, NightPreview) => "Touchez un thème pour le voir en plein écran.",
            (Lang::En, UseTheme) => "Use this theme",
            (Lang::Fr, UseTheme) => "Choisir ce thème",
            (Lang::En, ScreenGroup) => "Screen",
            (Lang::Fr, ScreenGroup) => "Écran",
            (Lang::En, SoundGroup) => "Sound and alarm",
            (Lang::Fr, SoundGroup) => "Son et réveil",
            (Lang::En, NetworkGroup) => "Network and server",
            (Lang::Fr, NetworkGroup) => "Réseau et serveur",
            (Lang::En, DeviceGroup) => "Device",
            (Lang::Fr, DeviceGroup) => "Appareil",
            (Lang::En, PlaybackWaveform) => "Playback waveform",
            (Lang::Fr, PlaybackWaveform) => "Onde de lecture",
            (Lang::En, WaveformHint) => "Plain bar when off",
            (Lang::Fr, WaveformHint) => "Barre simple si désactivée",
            (Lang::En, LmsServer) => "LMS server",
            (Lang::Fr, LmsServer) => "Serveur LMS",
            (Lang::En, Player) => "Player",
            (Lang::Fr, Player) => "Lecteur",
            (Lang::En, AlarmVolume) => "Alarm volume",
            (Lang::Fr, AlarmVolume) => "Volume du réveil",
            (Lang::En, Language) => "Language",
            (Lang::Fr, Language) => "Langue",
            (Lang::En, LanguageNote) => "Applies at once. The server is not restarted.",
            (Lang::Fr, LanguageNote) => "S’applique tout de suite. Le serveur ne redémarre pas.",
            (Lang::En, TurnOff) => "Turn off",
            (Lang::Fr, TurnOff) => "Éteindre",
            (Lang::En, TurnOffWhenIdle) => "Turn off when idle",
            (Lang::Fr, TurnOffWhenIdle) => "Éteindre au repos",
            (Lang::En, BatteryLevel) => "Battery level",
            (Lang::Fr, BatteryLevel) => "Niveau de batterie",
            (Lang::En, BatteryBar) => "Bar",
            (Lang::Fr, BatteryBar) => "Barre",
            (Lang::En, BatteryBarHint) => "Three segments",
            (Lang::Fr, BatteryBarHint) => "Trois segments",
            (Lang::En, BatteryPercent) => "Percentage",
            (Lang::Fr, BatteryPercent) => "Pourcentage",
            (Lang::En, BatteryPercentHint) => "Approximate, in steps of 10",
            (Lang::Fr, BatteryPercentHint) => "Environ, par pas de 10",
            (Lang::En, OnBattery) => "On battery",
            (Lang::Fr, OnBattery) => "Sur batterie",
            (Lang::En, BatteryLow) => "Battery low",
            (Lang::Fr, BatteryLow) => "Batterie faible",
            (Lang::En, BatteryNotResponding) => "Battery not responding",
            (Lang::Fr, BatteryNotResponding) => "Batterie sans réponse",
            (Lang::En, PlugIn) => "Plug in the device",
            (Lang::Fr, PlugIn) => "Branchez l’appareil",
            (Lang::En, CannotPlayTrack) => "Can’t play this track",
            (Lang::Fr, CannotPlayTrack) => "Impossible de lire ce morceau",
            (Lang::En, OutputNotFound) => "Sound output not found",
            (Lang::Fr, OutputNotFound) => "Sortie son introuvable",
            (Lang::En, NotKept) => "Settings won't be kept",
            (Lang::Fr, NotKept) => "Réglages non conservés",
            (Lang::En, StorageUnavailable) => "Storage unavailable",
            (Lang::Fr, StorageUnavailable) => "Stockage indisponible",
            (Lang::En, StorageRepaired) => "Storage repaired",
            (Lang::Fr, StorageRepaired) => "Stockage réparé",
            (Lang::En, SettingsMissing) => "Some settings may be missing",
            (Lang::Fr, SettingsMissing) => "Des réglages peuvent manquer",
            (Lang::En, SavedByNewer) => "Saved by a newer version",
            (Lang::Fr, SavedByNewer) => "Enregistrés par une version plus récente",
            (Lang::En, Network) => "Network",
            (Lang::Fr, Network) => "Réseau",
            (Lang::En, Wired) => "Wired",
            (Lang::Fr, Wired) => "Filaire",
            (Lang::En, WiredNetwork) => "Wired network",
            (Lang::Fr, WiredNetwork) => "Réseau filaire",
            (Lang::En, NotConnected) => "Not connected",
            (Lang::Fr, NotConnected) => "Non connecté",
            (Lang::En, Connected) => "Connected",
            (Lang::Fr, Connected) => "Connecté",
            (Lang::En, ConnectedSeveral) => "Connected · several protections",
            (Lang::Fr, ConnectedSeveral) => "Connecté · plusieurs protections",
            (Lang::En, OpenNetwork) => "Open network",
            (Lang::Fr, OpenNetwork) => "Réseau ouvert",
            (Lang::En, OpenSeveral) => "Open · several protections",
            (Lang::Fr, OpenSeveral) => "Ouvert · plusieurs protections",
            (Lang::En, SeveralProtections) => "Several protections",
            (Lang::Fr, SeveralProtections) => "Plusieurs protections",
            (Lang::En, NetworkUnsupported) => "Not supported",
            (Lang::Fr, NetworkUnsupported) => "Non pris en charge",
            (Lang::En, Connecting) => "Connecting…",
            (Lang::Fr, Connecting) => "Connexion…",
            (Lang::En, WrongPassword) => "Wrong password",
            (Lang::Fr, WrongPassword) => "Mot de passe refusé",
            (Lang::En, CorrectIt) => "Correct it",
            (Lang::Fr, CorrectIt) => "Corriger",
            (Lang::En, NetworkNotFound) => "Network not found",
            (Lang::Fr, NetworkNotFound) => "Réseau introuvable",
            (Lang::En, NoAnswer) => "No answer",
            (Lang::Fr, NoAnswer) => "Pas de réponse",
            (Lang::En, WifiUnavailable) => "Wi-Fi unavailable",
            (Lang::Fr, WifiUnavailable) => "Wi-Fi indisponible",
            (Lang::En, WifiUnavailableNote) => {
                "The Wi-Fi service does not answer. Try again in a moment."
            }
            (Lang::Fr, WifiUnavailableNote) => {
                "Le service Wi-Fi ne répond pas. Réessayez dans un instant."
            }
            (Lang::En, NetworkRefused) => "Cannot join this network",
            (Lang::Fr, NetworkRefused) => "Connexion impossible",
            (Lang::En, NetworkRefusedNote) => {
                "The Wi-Fi service did not accept this network or its password."
            }
            (Lang::Fr, NetworkRefusedNote) => {
                "Le service Wi-Fi n’accepte pas ce réseau ou son mot de passe."
            }
            (Lang::En, NetworkNotSaved) => {
                "It could not be saved: it will be lost at the next start."
            }
            (Lang::Fr, NetworkNotSaved) => {
                "Il n’a pas pu être enregistré\u{a0}: il sera oublié au prochain démarrage."
            }
            (Lang::En, SignalGood) => "Signal: good",
            (Lang::Fr, SignalGood) => "Signal\u{a0}: bon",
            (Lang::En, SignalFair) => "Signal: fair",
            (Lang::Fr, SignalFair) => "Signal\u{a0}: moyen",
            (Lang::En, SignalWeak) => "Signal: weak",
            (Lang::Fr, SignalWeak) => "Signal\u{a0}: faible",
            (Lang::En, NoAddressYet) => "No IP address yet",
            (Lang::Fr, NoAddressYet) => "Pas encore d’adresse IP",
            (Lang::En, ForgetNetwork) => "Forget this network",
            (Lang::Fr, ForgetNetwork) => "Oublier ce réseau",
            (Lang::En, Forget) => "Forget",
            (Lang::Fr, Forget) => "Oublier",
            (Lang::En, ForgetNote) => {
                "The password is erased. Without a cable, the player goes offline."
            }
            (Lang::Fr, ForgetNote) => {
                "Le mot de passe est effacé. Sans câble, le lecteur sera hors ligne."
            }
            (Lang::En, ForgetNotSaved) => "Not saved",
            (Lang::Fr, ForgetNotSaved) => "Non enregistré",
            (Lang::En, NotForgotten) => "Network not forgotten",
            (Lang::Fr, NotForgotten) => "Réseau non oublié",
            (Lang::En, NoCable) => "No cable plugged in",
            (Lang::Fr, NoCable) => "Aucun câble branché",
            (Lang::En, NoCableNote) => "Plug in a network cable.",
            (Lang::Fr, NoCableNote) => "Branchez un câble réseau.",
            (Lang::En, SearchingNetworks) => "Looking for networks…",
            (Lang::Fr, SearchingNetworks) => "Recherche des réseaux…",
            (Lang::En, NoNetworkInRange) => "No network in range",
            (Lang::Fr, NoNetworkInRange) => "Aucun réseau à portée",
            (Lang::En, NoNetworkInRangeNote) => "Check that the router is on and close enough.",
            (Lang::Fr, NoNetworkInRangeNote) => "Vérifiez que la box est allumée et assez proche.",
            (Lang::En, ChooseNetwork) => "Choose your network",
            (Lang::Fr, ChooseNetwork) => "Choisissez votre réseau",
            (Lang::En, Skip) => "Skip",
            (Lang::Fr, Skip) => "Passer",
            (Lang::En, Playback) => "Playback",
            (Lang::Fr, Playback) => "Lecture",
            (Lang::En, Repeat) => "Repeat",
            (Lang::Fr, Repeat) => "Répéter",
            (Lang::En, Shuffle) => "Shuffle",
            (Lang::Fr, Shuffle) => "Aléatoire",
            (Lang::En, Off) => "Off",
            (Lang::Fr, Off) => "Non",
            (Lang::En, OneTrack) => "One track",
            (Lang::Fr, OneTrack) => "Un titre",
            (Lang::En, All) => "All",
            (Lang::Fr, All) => "Tout",
            (Lang::En, Tracks) => "Tracks",
            (Lang::En, Artists) => "Artists",
            (Lang::Fr, Artists) => "Artistes",
            (Lang::En, SearchField) => "Search…",
            (Lang::Fr, SearchField) => "Rechercher…",
            (Lang::En, Searching) => "Searching…",
            (Lang::Fr, Searching) => "Recherche…",
            (Lang::En, NoResult) => "No result",
            (Lang::Fr, NoResult) => "Aucun résultat",
            (Lang::En, CorrectSearch) => "Touch the field to correct",
            (Lang::Fr, CorrectSearch) => "Toucher le champ pour corriger",
            (Lang::Fr, Tracks) => "Titres",
            (Lang::En, LiveRadio) => "Live radio",
            (Lang::Fr, LiveRadio) => "En direct",
            (Lang::En, About) => "About",
            (Lang::Fr, About) => "À propos",
            (Lang::En, AboutHint) => "Version, credits",
            (Lang::Fr, AboutHint) => "Version, crédits",
            (Lang::En, Licences) => "Licences",
            (Lang::Fr, Licences) => "Licences",
            (Lang::En, LicencesHint) => "GPL-3.0-or-later · libraries and fonts",
            (Lang::Fr, LicencesHint) => "GPL-3.0-or-later · bibliothèques et polices",
            (Lang::En, WifiName) => "Wi-Fi",
            (Lang::Fr, WifiName) => "Wi-Fi",
            (Lang::En, IpAddress) => "IP address",
            (Lang::Fr, IpAddress) => "Adresse IP",
            (Lang::En, MacAddress) => "MAC address",
            (Lang::Fr, MacAddress) => "Adresse MAC",
            (Lang::En, MusicServer) => "Music server",
            (Lang::Fr, MusicServer) => "Serveur de musique",
            (Lang::En, AlsaLibrary) => "ALSA library",
            (Lang::Fr, AlsaLibrary) => "Bibliothèque ALSA",
            (Lang::En, CantarellFont) => "Cantarell font",
            (Lang::Fr, CantarellFont) => "Police Cantarell",
            (Lang::En, GnuCLibrary) => "GNU C library",
            (Lang::Fr, GnuCLibrary) => "Bibliothèque C GNU",
            (Lang::En, Brightness) => "Brightness",
            (Lang::Fr, Brightness) => "Luminosité",
            (Lang::En, FollowRoomLight) => "Follow room light",
            (Lang::Fr, FollowRoomLight) => "Selon la pièce",
            (Lang::En, UsesLightSensor) => "Uses the light sensor",
            (Lang::Fr, UsesLightSensor) => "Capteur de lumière",
            (Lang::En, Day) => "Day",
            (Lang::Fr, Day) => "Jour",
            (Lang::En, Night) => "Night",
            (Lang::Fr, Night) => "Nuit",
            (Lang::En, BrightRoom) => "In a bright room",
            (Lang::Fr, BrightRoom) => "Pièce claire",
            (Lang::En, DarkRoom) => "In a dark room",
            (Lang::Fr, DarkRoom) => "Pièce sombre",
            (Lang::En, KnobHint) => "The knob moves the circled slider.",
            (Lang::Fr, KnobHint) => "Le bouton règle la barre entourée.",
            (Lang::En, NightLevelShown) => "Screen shows the night level",
            (Lang::Fr, NightLevelShown) => "L’écran montre le niveau de nuit",
            (Lang::En, BetweenSetHours) => "Between set hours",
            (Lang::Fr, BetweenSetHours) => "Aux heures choisies",
            (Lang::En, WhenDark) => "When the room is dark",
            (Lang::Fr, WhenDark) => "Quand la pièce est sombre",
            (Lang::En, Always) => "Always",
            (Lang::Fr, Always) => "Toujours",
            (Lang::En, Never) => "Never",
            (Lang::Fr, Never) => "Jamais",
            (Lang::En, DayNow) => "Day now",
            (Lang::Fr, DayNow) => "C’est le jour",
            (Lang::En, NightNow) => "Night now",
            (Lang::Fr, NightNow) => "C’est la nuit",
            (Lang::En, RoomDark) => "The room is dark",
            (Lang::Fr, RoomDark) => "La pièce est sombre",
            (Lang::En, RoomLit) => "The room is lit",
            (Lang::Fr, RoomLit) => "La pièce est éclairée",
            (Lang::En, NightAnyHour) => "Night at any hour",
            (Lang::Fr, NightAnyHour) => "La nuit à toute heure",
            (Lang::En, NightOff) => "Night is off",
            (Lang::Fr, NightOff) => "La nuit est désactivée",
            (Lang::En, KeepsDayTheme) => "The screen keeps the day theme",
            (Lang::Fr, KeepsDayTheme) => "L’écran garde le thème de jour",
            (Lang::En, NightStarts) => "Night starts at",
            (Lang::Fr, NightStarts) => "La nuit commence à",
            (Lang::En, NightEnds) => "Night ends at",
            (Lang::Fr, NightEnds) => "La nuit finit à",
            (Lang::En, Done) => "Done",
            (Lang::Fr, Done) => "Terminé",
            (Lang::En, DateAndTime) => "Date and time",
            (Lang::Fr, DateAndTime) => "Date et heure",
            (Lang::En, TimeZone) => "Time zone",
            (Lang::Fr, TimeZone) => "Fuseau horaire",
            (Lang::En, TimeFromNetwork) => "Time from network",
            (Lang::Fr, TimeFromNetwork) => "Heure du réseau",
            (Lang::En, SetAutomatically) => "Set automatically",
            (Lang::Fr, SetAutomatically) => "Réglée toute seule",
            (Lang::En, WaitingForNetwork) => "Waiting for the network",
            (Lang::Fr, WaitingForNetwork) => "En attente du réseau",
            (Lang::En, NetworkTimeOff) => "Off",
            (Lang::Fr, NetworkTimeOff) => "Désactivée",
            (Lang::En, SetDateAndTime) => "Set date and time",
            (Lang::Fr, SetDateAndTime) => "Régler la date et l’heure",
            (Lang::En, TimeFormat) => "Time format",
            (Lang::Fr, TimeFormat) => "Format de l’heure",
            (Lang::En, DateFormat) => "Date format",
            (Lang::Fr, DateFormat) => "Format de la date",
            (Lang::En, DateFormatNote) => "The Clock uses this format, day and night.",
            (Lang::Fr, DateFormatNote) => "L’horloge utilise ce format, de jour comme de nuit.",
            (Lang::En, Africa) => "Africa",
            (Lang::Fr, Africa) => "Afrique",
            (Lang::En, America) => "America",
            (Lang::Fr, America) => "Amérique",
            (Lang::En, Asia) => "Asia",
            (Lang::Fr, Asia) => "Asie",
            (Lang::En, Atlantic) => "Atlantic",
            (Lang::Fr, Atlantic) => "Atlantique",
            (Lang::En, Australia) => "Australia",
            (Lang::Fr, Australia) => "Australie",
            (Lang::En, Europe) => "Europe",
            (Lang::Fr, Europe) => "Europe",
            (Lang::En, IndianOcean) => "Indian Ocean",
            (Lang::Fr, IndianOcean) => "Océan Indien",
            (Lang::En, Pacific) => "Pacific",
            (Lang::Fr, Pacific) => "Pacifique",
        }
    }

    /// The language in itself, the same whatever the language of the screens.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Fr => "Français",
        }
    }

    /// "{host}:{port}", with no-break spaces around the colon in French.
    pub fn address(self, server: &ServerAddress) -> String {
        let ServerAddress { host, port } = server;
        format!("{host}{}", self.port_suffix(*port))
    }

    /// What follows the host in [`Self::address`].
    pub fn port_suffix(self, port: u16) -> String {
        match self {
            Lang::En => format!(":{port}"),
            Lang::Fr => format!("\u{a0}:\u{a0}{port}"),
        }
    }

    pub fn application(self, version: &str) -> String {
        // The same word in both languages.
        format!("Application {version}")
    }

    pub fn system(self, version: &str) -> String {
        match self {
            Lang::En => format!("System {version}"),
            Lang::Fr => format!("Système {version}"),
        }
    }

    pub fn by(self, author: &str) -> String {
        match self {
            Lang::En => format!("by {author}"),
            Lang::Fr => format!("par {author}"),
        }
    }

    /// The Player row just after a rename.
    pub fn saved(self, name: &str) -> String {
        match self {
            Lang::En => format!("{name} · Saved"),
            Lang::Fr => format!("{name} · Enregistré"),
        }
    }

    /// The source of an alarm whose place among the categories is not known.
    pub fn current_source(self, name: &str) -> String {
        match self {
            Lang::En => format!("Current: {name}"),
            Lang::Fr => format!("Actuelle\u{a0}: {name}"),
        }
    }

    /// What the empty field of a Wi-Fi password says.
    pub fn password_for(self, network: &str) -> String {
        match self {
            Lang::En => format!("Password for {network}"),
            Lang::Fr => format!("Mot de passe de {network}"),
        }
    }

    /// "{n} tracks", singular for one.
    pub fn tracks(self, n: u32) -> String {
        match (self, n) {
            (Lang::En, 1) => "1 track".to_owned(),
            (Lang::Fr, 0 | 1) => format!("{n} titre"),
            (Lang::En, _) => format!("{n} tracks"),
            (Lang::Fr, _) => format!("{n} titres"),
        }
    }

    /// The tracks of a list, and how long they play once that is known.
    pub fn tracks_playing(self, n: u32, length: Option<Duration>) -> String {
        match length {
            Some(length) => format!("{} · {}", self.tracks(n), rounded(length)),
            None => self.tracks(n),
        }
    }

    /// The key of the repeat mode on the queue.
    pub fn repeat_is(self, mode: melosik_core::Repeat) -> &'static str {
        use melosik_core::Repeat;
        match (self, mode) {
            (Lang::En, Repeat::Off) => "Repeat: off",
            (Lang::En, Repeat::One) => "Repeat: one",
            (Lang::En, Repeat::All) => "Repeat: all",
            (Lang::Fr, Repeat::Off) => "Répéter : non",
            (Lang::Fr, Repeat::One) => "Répéter : un",
            (Lang::Fr, Repeat::All) => "Répéter : tout",
        }
    }

    /// The key of the shuffle mode on the queue.
    pub fn shuffle_is(self, mode: melosik_core::Shuffle) -> &'static str {
        use melosik_core::Shuffle;
        match (self, mode) {
            (Lang::En, Shuffle::Off) => "Shuffle: off",
            (Lang::En, Shuffle::Tracks) => "Shuffle: tracks",
            (Lang::En, Shuffle::Albums) => "Shuffle: albums",
            (Lang::Fr, Shuffle::Off) => "Aléatoire : non",
            (Lang::Fr, Shuffle::Tracks) => "Aléatoire : titres",
            (Lang::Fr, Shuffle::Albums) => "Aléatoire : albums",
        }
    }

    /// The place, from 1, of the track playing in the queue.
    pub fn place_in_queue(self, place: u32, tracks: u32) -> String {
        match self {
            // The words leave no room for two numbers of four digits.
            _ if tracks >= 1000 => format!("{place}/{tracks}"),
            Lang::En => format!("{place} of {tracks}"),
            Lang::Fr => format!("{place} sur {tracks}"),
        }
    }

    /// "Queue, {n} tracks", over the menu of the queue.
    pub fn queue_of(self, n: u32) -> String {
        match self {
            Lang::En => format!("Queue, {}", self.tracks(n)),
            Lang::Fr => format!("File d’attente, {}", self.tracks(n)),
        }
    }

    /// What clearing a queue of `n` tracks does.
    pub fn clears(self, n: u32) -> String {
        match (self, n) {
            (Lang::En, _) => format!("{} will be removed and the music stops.", self.tracks(n)),
            (Lang::Fr, 1) => "1 titre sera retiré et la musique s’arrête.".to_owned(),
            (Lang::Fr, _) => format!("{} seront retirés et la musique s’arrête.", self.tracks(n)),
        }
    }

    /// The hint of a move.
    pub fn place_of(self, title: &str) -> String {
        match self {
            Lang::En => format!("Tap where to put {title}"),
            Lang::Fr => "Touchez la nouvelle place".to_owned(),
        }
    }

    /// "{n} items", the Favorites subtitle; singular for one.
    pub fn items(self, n: u32) -> String {
        match (self, n) {
            (Lang::En, 1) => "1 item".to_owned(),
            (Lang::Fr, 1) => "1 élément".to_owned(),
            (Lang::En, _) => format!("{n} items"),
            (Lang::Fr, _) => format!("{n} éléments"),
        }
    }

    /// "Tomorrow {time}": the day of an alarm and its time, without the source.
    pub fn alarm_when(self, day: AlarmDay, time: &WrittenTime) -> String {
        format!("{} {time}", self.day(day))
    }

    /// How long the player waits before it turns itself off.
    pub fn idle_delay(self, delay: IdleDelay) -> &'static str {
        match (delay, self) {
            (IdleDelay::OneMinute, _) => "1 minute",
            (IdleDelay::FiveMinutes, _) => "5 minutes",
            (IdleDelay::QuarterHour, _) => "15 minutes",
            (IdleDelay::HalfHour, _) => "30 minutes",
            (IdleDelay::OneHour, Lang::En) => "1 hour",
            (IdleDelay::OneHour, Lang::Fr) => "1 heure",
            (IdleDelay::Never, Lang::En) => "Never",
            (IdleDelay::Never, Lang::Fr) => "Jamais",
        }
    }

    /// The sound that is heard: "Alarm · {station}", or "Alarm" alone while the station is not
    /// known, when it is the server's.
    pub fn ringing_header(self, sound: RingSound, station: Option<&str>) -> String {
        let alarm = self.label(Label::Alarm);
        let text = match (sound, self) {
            (RingSound::Server, _) => {
                return match station {
                    Some(name) if !name.is_empty() => format!("{alarm} · {name}"),
                    _ => alarm.to_owned(),
                };
            }
            (RingSound::Unreachable, Lang::En) => "Server unreachable · built-in sound",
            (RingSound::Unreachable, Lang::Fr) => "Serveur injoignable · son intégré",
            (RingSound::BuiltIn, Lang::En) => "Alarm · Built-in sound",
            (RingSound::BuiltIn, Lang::Fr) => "Réveil · Son intégré",
        };
        text.to_owned()
    }

    /// "{n} min · resumes at {time}"
    pub fn snooze_detail(self, minutes: u32, time: &WrittenTime) -> String {
        match self {
            Lang::En => format!("{minutes} min · resumes at {time}"),
            Lang::Fr => format!("{minutes} min · reprend à {time}"),
        }
    }

    /// "Rings at {time} · in {n} min", the time alone when the minutes are not known.
    pub fn snooze_line(self, time: &WrittenTime, minutes: Option<u32>) -> String {
        let (rings, within) = match self {
            Lang::En => ("Rings at", "in"),
            Lang::Fr => ("Reprend à", "dans"),
        };
        match minutes {
            Some(n) => format!("{rings} {time} · {within} {n} min"),
            None => format!("{rings} {time}"),
        }
    }

    /// What the low banner says when an alarm is near.
    pub fn plug_in_or(self, time: &WrittenTime) -> String {
        match self {
            Lang::En => format!("Plug in, or the {time} alarm may not ring"),
            Lang::Fr => format!("Branchez : le réveil de {time} est menacé"),
        }
    }

    /// "{host} · retrying in {n} s"
    pub fn unreachable_host(self, host: &str, secs: u64) -> String {
        match self {
            Lang::En => format!("{host} · retrying in {secs} s"),
            Lang::Fr => format!("{host} · nouvelle tentative dans {secs} s"),
        }
    }

    /// "{server} cannot be found"
    pub fn not_found(self, server: &str) -> String {
        match self {
            Lang::En => format!("{server} cannot be found"),
            Lang::Fr => format!("{server} est introuvable"),
        }
    }

    /// "Cannot be edited without {server}"
    pub fn not_edited_without(self, server: &str) -> String {
        match self {
            Lang::En => format!("Cannot be edited without {server}"),
            Lang::Fr => format!("Modification impossible sans {server}"),
        }
    }

    /// "{time} · {days} · {station}", from the two texts of a row of the alarm list.
    pub fn alarm_line(time: &WrittenTime, label: &str) -> String {
        format!("{time} · {label}")
    }

    /// "No server found · searching again in {n} s"
    pub fn no_server(self, secs: u64) -> String {
        match self {
            Lang::En => format!("No server found · searching again in {secs} s"),
            Lang::Fr => format!("Aucun serveur trouvé · nouvelle recherche dans {secs} s"),
        }
    }

    /// "Next search in {n} s"
    pub fn next_search(self, secs: u64) -> String {
        match self {
            Lang::En => format!("Next search in {secs} s"),
            Lang::Fr => format!("Prochaine recherche dans {secs} s"),
        }
    }

    /// The server found by the automatic search; a server may give no name.
    pub fn current_server(self, name: &str, ip: &str) -> String {
        let shown = if name.is_empty() {
            ip.to_owned()
        } else {
            format!("{name} · {ip}")
        };
        match self {
            Lang::En => format!("Now: {shown}"),
            Lang::Fr => format!("Actuel : {shown}"),
        }
    }

    pub fn connecting_to(self, server: &ServerAddress) -> String {
        let address = self.address(server);
        match self {
            Lang::En => format!("Connecting to {address}…"),
            Lang::Fr => format!("Connexion à {address}…"),
        }
    }

    pub fn not_answering(self, server: &ServerAddress) -> String {
        let address = self.address(server);
        match self {
            Lang::En => format!("{address} is not answering"),
            Lang::Fr => format!("{address} ne répond pas"),
        }
    }

    pub fn connected_to(self, server: &str) -> String {
        match self {
            Lang::En => format!("Connected to {server}"),
            Lang::Fr => format!("Connecté à {server}"),
        }
    }

    pub fn connected_at(self, address: &std::net::IpAddr) -> String {
        match self {
            Lang::En => format!("Connected · {address}"),
            Lang::Fr => format!("Connecté · {address}"),
        }
    }

    pub fn ip_address(self, address: &std::net::IpAddr) -> String {
        match self {
            Lang::En => format!("IP address: {address}"),
            Lang::Fr => format!("Adresse IP\u{a0}: {address}"),
        }
    }

    pub fn password_refused(self, network: &str) -> String {
        match self {
            Lang::En => format!("{network} did not accept it. What you typed is kept."),
            Lang::Fr => format!("{network} ne l’a pas accepté. Votre saisie est conservée."),
        }
    }

    pub fn saved_password_refused(self, network: &str) -> String {
        match self {
            Lang::En => format!("{network} did not accept the saved password."),
            Lang::Fr => format!("{network} n’a pas accepté le mot de passe enregistré."),
        }
    }

    pub fn out_of_range(self, network: &str) -> String {
        match self {
            Lang::En => format!("{network} is no longer in range."),
            Lang::Fr => format!("{network} n’est plus à portée."),
        }
    }

    pub fn no_answer(self, network: &str) -> String {
        match self {
            Lang::En => format!("{network} is there but did not answer in time."),
            Lang::Fr => format!("{network} est là mais n’a pas répondu à temps."),
        }
    }

    pub fn unsupported(self, network: &str) -> String {
        match self {
            Lang::En => format!("{network} uses a protection the player cannot join."),
            Lang::Fr => format!("{network} utilise une protection que le lecteur ne gère pas."),
        }
    }

    pub fn forget_ask(self, network: &str) -> String {
        match self {
            Lang::En => format!("Forget {network}?"),
            Lang::Fr => format!("Oublier {network}\u{a0}?"),
        }
    }

    pub fn forget_not_saved(self, network: &str) -> String {
        match self {
            Lang::En => format!(
                "{network} is still stored on the player, with its password if it has one. \
                 It comes back at the next start."
            ),
            Lang::Fr => format!(
                "{network} est encore enregistré dans le lecteur, avec son mot de passe s’il en \
                 a un. Il reviendra au prochain démarrage."
            ),
        }
    }

    pub fn not_forgotten(self, network: &str) -> String {
        match self {
            Lang::En => format!("{network} may still be known: the Wi-Fi service did not answer."),
            Lang::Fr => format!(
                "{network} est peut-être encore connu\u{a0}: le service Wi-Fi n’a pas répondu."
            ),
        }
    }

    /// "Retrying in {n} s"
    pub fn retrying_in(self, secs: u64) -> String {
        match self {
            Lang::En => format!("Retrying in {secs} s"),
            Lang::Fr => format!("Nouvelle tentative dans {secs} s"),
        }
    }

    /// French puts a space before the percent sign: a no-break one, so that `%` never wraps
    /// alone. The font has no narrow no-break space (U+202F).
    pub fn percent(self, value: u8) -> String {
        match self {
            Lang::En => format!("{value}%"),
            Lang::Fr => format!("{value}\u{a0}%"),
        }
    }

    /// The Brightness row of Settings.
    pub fn light_levels(self, day: u8, night: u8) -> String {
        let (day, night) = (self.percent(day), self.percent(night));
        match self {
            Lang::En => format!("Day {day} · night {night}"),
            Lang::Fr => format!("Jour {day} · nuit {night}"),
        }
    }

    /// When the night starts and ends.
    pub fn night_hours(self, from: &WrittenTime, to: &WrittenTime) -> String {
        match self {
            Lang::En => format!("{from} to {to}"),
            Lang::Fr => format!("{from} à {to}"),
        }
    }

    pub fn night_starts_at(self, time: &WrittenTime) -> String {
        format!("{} {time}", self.label(Label::NightStarts))
    }

    pub fn night_until(self, time: &WrittenTime) -> String {
        match self {
            Lang::En => format!("Until {time}"),
            Lang::Fr => format!("Jusqu’à {time}"),
        }
    }

    /// Under a night that shows at any hour.
    pub fn night_shows_after(self, delay: Duration) -> String {
        let delay = self.wait(delay);
        match self {
            Lang::En => format!("Shows after {delay} without a touch"),
            Lang::Fr => format!("Vient après {delay} sans toucher"),
        }
    }

    /// At the bottom of the Night page.
    pub fn night_tip(self, delay: Duration) -> String {
        let delay = self.wait(delay);
        match self {
            Lang::En => format!("Night shows after {delay} without a touch."),
            Lang::Fr => format!("Le thème de nuit vient après {delay} sans toucher."),
        }
    }

    /// In minutes when they are whole, otherwise in seconds.
    fn wait(self, delay: Duration) -> String {
        let secs = delay.as_secs();
        let (n, unit) = match (secs % 60, self) {
            (0, _) => (secs / 60, "minute"),
            (_, Lang::En) => (secs, "second"),
            (_, Lang::Fr) => (secs, "seconde"),
        };
        format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
    }

    /// The Volume row of an alarm that follows the default volume.
    pub fn default_volume(self, value: u8) -> String {
        let default = match self {
            Lang::En => "Default",
            Lang::Fr => "Par défaut",
        };
        format!("{default} · {}", self.percent(value))
    }

    /// Under the "Use default" switch.
    pub fn same_as_settings(self, value: u8) -> String {
        let percent = self.percent(value);
        match self {
            Lang::En => format!("Same as Settings: {percent}"),
            Lang::Fr => format!("Comme dans Réglages\u{a0}: {percent}"),
        }
    }

    /// How many a search found, by its name when it is the only one.
    pub fn found(self, count: u32, name: Option<&str>) -> String {
        match (self, count, name) {
            (Lang::En, 1, Some(name)) => format!("1 result: {name}"),
            (Lang::En, 1, None) => "1 result".into(),
            (Lang::En, n, _) => format!("{n} results"),
            (Lang::Fr, 1, Some(name)) => format!("1 résultat\u{a0}: {name}"),
            (Lang::Fr, 1, None) => "1 résultat".into(),
            (Lang::Fr, n, _) => format!("{n} résultats"),
        }
    }

    /// Beside a recent search. Nothing for today: no screen shows a word for it.
    pub fn search_day(self, day: SearchDay) -> String {
        match day {
            SearchDay::Today => String::new(),
            SearchDay::Yesterday => match self {
                Lang::En => "Yesterday".into(),
                Lang::Fr => "Hier".into(),
            },
            SearchDay::Weekday(weekday) => self.weekday(weekday).into(),
            SearchDay::Date { day, month } => match self {
                Lang::En => format!("{day} {}", self.month(month)),
                Lang::Fr => format!("{day} {}", self.month(month).to_lowercase()),
            },
        }
    }

    /// 0 is Monday.
    pub(crate) fn weekday(self, weekday: u8) -> &'static str {
        const EN: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        const FR: [&str; 7] = [
            "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
        ];
        let i = usize::from(weekday % 7);
        match self {
            Lang::En => EN[i],
            Lang::Fr => FR[i],
        }
    }

    /// 1 is January.
    pub(crate) fn month(self, month: u8) -> &'static str {
        const EN: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const FR: [&str; 12] = [
            "Janvier",
            "Février",
            "Mars",
            "Avril",
            "Mai",
            "Juin",
            "Juillet",
            "Août",
            "Septembre",
            "Octobre",
            "Novembre",
            "Décembre",
        ];
        let i = usize::from(month.clamp(1, 12) - 1);
        match self {
            Lang::En => EN[i],
            Lang::Fr => FR[i],
        }
    }

    /// "Tomorrow · {source}", or the day alone for the local sound.
    pub fn alarm_label(self, day: AlarmDay, source: &str) -> String {
        let day = self.day(day);
        if source.is_empty() {
            day.to_owned()
        } else {
            format!("{day} · {source}")
        }
    }

    /// The short day names, Monday first.
    pub fn short_days(self) -> [&'static str; 7] {
        match self {
            Lang::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
            Lang::Fr => ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"],
        }
    }

    /// The days of an alarm row, Monday first: a run of two days or more is "Mon–Fri", the
    /// others are joined with ", ". `days` counts from 0 = Sunday, as LMS does.
    pub fn alarm_days(self, days: &[u8], repeat: bool) -> String {
        if !repeat {
            return self.label(Label::Once).to_owned();
        }
        let names = self.short_days();
        let mut set = [false; 7];
        for d in days.iter().filter(|d| **d < 7) {
            set[usize::from((d + 6) % 7)] = true;
        }
        let mut parts = Vec::new();
        let mut i = 0;
        while i < 7 {
            if !set[i] {
                i += 1;
                continue;
            }
            let start = i;
            while i + 1 < 7 && set[i + 1] {
                i += 1;
            }
            parts.push(if i > start {
                format!("{}–{}", names[start], names[i])
            } else {
                names[start].to_owned()
            });
            i += 1;
        }
        parts.join(", ")
    }

    /// "{days} · {station}", or whichever of the two is not empty.
    pub fn alarm_row_label(self, days: &[u8], repeat: bool, station: Option<&str>) -> String {
        let days = self.alarm_days(days, repeat);
        match station {
            Some(name) if !name.is_empty() && !days.is_empty() => format!("{days} · {name}"),
            Some(name) if !name.is_empty() => name.to_owned(),
            _ => days,
        }
    }

    fn day(self, day: AlarmDay) -> &'static str {
        match (self, day) {
            (Lang::En, AlarmDay::Today) => "Today",
            (Lang::Fr, AlarmDay::Today) => "Aujourd’hui",
            (Lang::En, AlarmDay::Tomorrow) => "Tomorrow",
            (Lang::Fr, AlarmDay::Tomorrow) => "Demain",
            (_, AlarmDay::Weekday(d)) => self.weekday(d),
        }
    }
}

/// The same in every language.
pub fn time_format(format: TimeFormat) -> &'static str {
    match format {
        TimeFormat::H24 => "24 h",
        TimeFormat::H12 => "12 h",
    }
}

/// m:ss, or h:mm:ss from one hour on.
pub fn duration(d: Duration) -> String {
    let s = d.as_secs();
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// To the nearest minute, "48 min" or "1 h 04", in both languages.
fn rounded(d: Duration) -> String {
    let minutes = (d.as_secs().saturating_add(30) / 60).max(1);
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::written::clock_time;

    fn h24(hour: u8, minute: u8) -> WrittenTime {
        clock_time(TimeFormat::H24, hour, minute)
    }

    #[test]
    fn a_list_says_how_long_it_plays_to_the_minute() {
        for (secs, expected) in [
            (0, "1 min"),
            (89, "1 min"),
            (90, "2 min"),
            (3569, "59 min"),
            (3570, "1 h 00"),
            (3840, "1 h 04"),
            (4440, "1 h 14"),
            (100 * 3600, "100 h 00"),
        ] {
            assert_eq!(rounded(Duration::from_secs(secs)), expected, "{secs}");
        }
        let hour = Some(Duration::from_secs(4440));
        assert_eq!(Lang::En.tracks_playing(13, hour), "13 tracks · 1 h 14");
        assert_eq!(Lang::Fr.tracks_playing(13, hour), "13 titres · 1 h 14");
        assert_eq!(Lang::En.tracks_playing(1, None), "1 track");
    }

    #[test]
    fn a_count_names_its_result_only_when_it_is_alone() {
        for (count, name, en, fr) in [
            (1, Some("Air"), "1 result: Air", "1 résultat\u{a0}: Air"),
            (1, None, "1 result", "1 résultat"),
            (4, Some("Air"), "4 results", "4 résultats"),
        ] {
            assert_eq!(Lang::En.found(count, name), en);
            assert_eq!(Lang::Fr.found(count, name), fr);
        }
    }

    #[test]
    fn a_past_search_says_its_day_unless_it_is_today() {
        for (day, en, fr) in [
            (SearchDay::Today, "", ""),
            (SearchDay::Yesterday, "Yesterday", "Hier"),
            (SearchDay::Weekday(0), "Monday", "Lundi"),
            (SearchDay::Weekday(6), "Sunday", "Dimanche"),
            (
                SearchDay::Date { day: 2, month: 11 },
                "2 November",
                "2 novembre",
            ),
            (
                SearchDay::Date { day: 1, month: 1 },
                "1 January",
                "1 janvier",
            ),
        ] {
            assert_eq!(Lang::En.search_day(day), en);
            assert_eq!(Lang::Fr.search_day(day), fr);
        }
    }

    const LABELS: &[Label] = &[
        Label::NextAlarm,
        Label::Playing,
        Label::NoAlarm,
        Label::NothingPlaying,
        Label::ServerUnreachable,
        Label::NoNetwork,
        Label::WifiLost,
        Label::WifiLostList,
        Label::WifiLostBare,
        Label::Loading,
        Label::ChooseMusic,
        Label::Browse,
        Label::More,
        Label::MoreFailed,
        Label::SlowServer,
        Label::Retry,
        Label::Menu,
        Label::Clock,
        Label::NowPlaying,
        Label::Queue,
        Label::Alarms,
        Label::Settings,
        Label::Library,
        Label::LibraryHint,
        Label::Radios,
        Label::RadiosHint,
        Label::Favorites,
        Label::Services,
        Label::ServicesHint,
        Label::Search,
        Label::SearchHint,
        Label::Unavailable,
        Label::NoFavorites,
        Label::AddFavorites,
        Label::NothingHere,
        Label::QueueEmpty,
        Label::AddFromBrowse,
        Label::CouldntLoad,
        Label::CouldntPlay,
        Label::CouldntAct,
        Label::Move,
        Label::SaveAsPlaylist,
        Label::PlaylistName,
        Label::PlaylistSaved,
        Label::ReplacePlaylistAsk,
        Label::Replace,
        Label::NoPlaylistFolder,
        Label::ScanRunning,
        Label::ServerCannotWrite,
        Label::NotSaved,
        Label::ClearQueue,
        Label::ClearQueueAsk,
        Label::Clear,
        Label::QueueChanged,
        Label::PlayNow,
        Label::PlayTrack,
        Label::PlayNext,
        Label::AddToEnd,
        Label::Remove,
        Label::AddedToEnd,
        Label::PlaysNext,
        Label::Saved,
        Label::NoResponse,
        Label::Alarm,
        Label::Snooze,
        Label::Stop,
        Label::StopDetail,
        Label::PressAndHold,
        Label::AddAlarm,
        Label::AlarmsEmpty,
        Label::Once,
        Label::Ok,
        Label::Days,
        Label::Volume,
        Label::UseDefault,
        Label::DefaultVolumeNote,
        Label::Source,
        Label::PickSource,
        Label::BuiltInSound,
        Label::BuiltInHint,
        Label::Album,
        Label::Playlist,
        Label::Folder,
        Label::PlayAll,
        Label::CurrentPlaylist,
        Label::CurrentPlaylistHint,
        Label::ServerRequired,
        Label::Playlists,
        Label::Albums,
        Label::Folders,
        Label::SaveFailed,
        Label::AlarmLeftOff,
        Label::AlarmsNotTurnedOn,
        Label::NextBuiltIn,
        Label::RingBuiltIn,
        Label::ChooseServer,
        Label::DeleteAlarm,
        Label::DeleteAsk,
        Label::Cancel,
        Label::Delete,
        Label::NightTheme,
        Label::Amber,
        Label::DimmedWhite,
        Label::DarkRed,
        Label::NightPreview,
        Label::UseTheme,
        Label::PlaybackWaveform,
        Label::WaveformHint,
        Label::ScreenGroup,
        Label::SoundGroup,
        Label::NetworkGroup,
        Label::DeviceGroup,
        Label::LmsServer,
        Label::Player,
        Label::AlarmVolume,
        Label::Language,
        Label::LanguageNote,
        Label::TurnOff,
        Label::TurnOffWhenIdle,
        Label::BatteryLevel,
        Label::BatteryBar,
        Label::BatteryBarHint,
        Label::BatteryPercent,
        Label::BatteryPercentHint,
        Label::OnBattery,
        Label::BatteryLow,
        Label::BatteryNotResponding,
        Label::PlugIn,
        Label::CannotPlayTrack,
        Label::OutputNotFound,
        Label::NotKept,
        Label::StorageUnavailable,
        Label::StorageRepaired,
        Label::SettingsMissing,
        Label::SavedByNewer,
        Label::PlayerName,
        Label::PlayerNameHint,
        Label::NameInLms,
        Label::Recent,
        Label::Saving,
        Label::SavedHere,
        Label::SavedHereHint,
        Label::NameFixed,
        Label::NameFixedNote,
        Label::Space,
        Label::Save,
        Label::Connect,
        Label::BadAddress,
        Label::SearchingServers,
        Label::EnterAddress,
        Label::AutomaticSearch,
        Label::FindServer,
        Label::NotAnsweringHint,
        Label::EditAddress,
        Label::BackToAutomatic,
        Label::NoServer,
        Label::NoServerHint,
        Label::SearchNow,
        Label::SearchAgain,
        Label::EnterServer,
        Label::EnterServerWhere,
        Label::ServerFixedNote,
        Label::Network,
        Label::Wired,
        Label::WiredNetwork,
        Label::NotConnected,
        Label::Connected,
        Label::ConnectedSeveral,
        Label::OpenNetwork,
        Label::OpenSeveral,
        Label::SeveralProtections,
        Label::NetworkUnsupported,
        Label::Connecting,
        Label::WrongPassword,
        Label::CorrectIt,
        Label::NetworkNotFound,
        Label::NoAnswer,
        Label::WifiUnavailable,
        Label::WifiUnavailableNote,
        Label::NetworkRefused,
        Label::NetworkRefusedNote,
        Label::NetworkNotSaved,
        Label::SignalGood,
        Label::SignalFair,
        Label::SignalWeak,
        Label::NoAddressYet,
        Label::ForgetNetwork,
        Label::Forget,
        Label::ForgetNote,
        Label::ForgetNotSaved,
        Label::NotForgotten,
        Label::NoCable,
        Label::NoCableNote,
        Label::SearchingNetworks,
        Label::NoNetworkInRange,
        Label::NoNetworkInRangeNote,
        Label::ChooseNetwork,
        Label::Skip,
        Label::Playback,
        Label::Repeat,
        Label::Shuffle,
        Label::Off,
        Label::OneTrack,
        Label::All,
        Label::Tracks,
        Label::Artists,
        Label::SearchField,
        Label::Searching,
        Label::NoResult,
        Label::CorrectSearch,
        Label::LiveRadio,
        Label::About,
        Label::AboutHint,
        Label::Licences,
        Label::LicencesHint,
        Label::WifiName,
        Label::IpAddress,
        Label::MacAddress,
        Label::MusicServer,
        Label::AlsaLibrary,
        Label::CantarellFont,
        Label::GnuCLibrary,
        Label::Brightness,
        Label::FollowRoomLight,
        Label::UsesLightSensor,
        Label::Day,
        Label::Night,
        Label::BrightRoom,
        Label::DarkRoom,
        Label::KnobHint,
        Label::NightLevelShown,
        Label::BetweenSetHours,
        Label::WhenDark,
        Label::Always,
        Label::Never,
        Label::DayNow,
        Label::NightNow,
        Label::RoomDark,
        Label::RoomLit,
        Label::NightAnyHour,
        Label::NightOff,
        Label::KeepsDayTheme,
        Label::NightStarts,
        Label::NightEnds,
        Label::Done,
        Label::DateAndTime,
        Label::TimeZone,
        Label::TimeFromNetwork,
        Label::SetAutomatically,
        Label::WaitingForNetwork,
        Label::NetworkTimeOff,
        Label::SetDateAndTime,
        Label::TimeFormat,
        Label::DateFormat,
        Label::DateFormatNote,
        Label::Africa,
        Label::America,
        Label::Asia,
        Label::Atlantic,
        Label::Australia,
        Label::Europe,
        Label::IndianOcean,
        Label::Pacific,
    ];

    #[test]
    fn every_label_is_translated() {
        for &label in LABELS {
            let en = Lang::En.label(label);
            let fr = Lang::Fr.label(label);
            assert!(!en.is_empty() && !fr.is_empty());
            // The SPEC keeps these words in French.
            if ![
                Label::Menu,
                Label::Album,
                Label::Radios,
                Label::Services,
                Label::Volume,
                Label::ServicesHint,
                Label::Ok,
                Label::Source,
                Label::Playlists,
                Label::Albums,
                Label::Licences,
                Label::WifiName,
                Label::Europe,
            ]
            .contains(&label)
            {
                assert_ne!(en, fr, "{label:?}");
            }
        }
        assert_eq!(Lang::default(), Lang::En);
        assert_eq!(
            Lang::Fr.label(Label::WifiLost),
            "Wi-Fi perdu · l’heure reste affichée"
        );
        assert_eq!(Lang::En.label(Label::Loading), "Loading…");
    }

    #[test]
    fn the_place_in_a_long_queue_is_told_without_words() {
        assert_eq!(Lang::En.place_in_queue(3, 12), "3 of 12");
        assert_eq!(Lang::Fr.place_in_queue(999, 999), "999 sur 999");
        for lang in [Lang::En, Lang::Fr] {
            assert_eq!(lang.place_in_queue(7, 1000), "7/1000");
        }
    }

    #[test]
    fn the_levels_and_the_night_are_told_in_both_languages() {
        let (en, fr) = (Lang::En, Lang::Fr);
        assert_eq!(en.light_levels(80, 15), "Day 80% · night 15%");
        assert_eq!(fr.light_levels(80, 15), "Jour 80\u{a0}% · nuit 15\u{a0}%");
        assert_eq!(en.night_hours(&h24(22, 0), &h24(7, 0)), "22:00 to 07:00");
        assert_eq!(fr.night_hours(&h24(22, 0), &h24(7, 0)), "22:00 à 07:00");
        assert_eq!(en.night_starts_at(&h24(22, 0)), "Night starts at 22:00");
        assert_eq!(fr.night_starts_at(&h24(22, 0)), "La nuit commence à 22:00");
        assert_eq!(en.night_until(&h24(7, 0)), "Until 07:00");
        assert_eq!(fr.night_until(&h24(7, 0)), "Jusqu’à 07:00");
        let wait = Duration::from_secs;
        assert_eq!(
            en.night_shows_after(wait(60)),
            "Shows after 1 minute without a touch"
        );
        assert_eq!(
            fr.night_shows_after(wait(120)),
            "Vient après 2 minutes sans toucher"
        );
        assert_eq!(
            en.night_tip(wait(90)),
            "Night shows after 90 seconds without a touch."
        );
        assert_eq!(
            fr.night_tip(wait(5)),
            "Le thème de nuit vient après 5 secondes sans toucher."
        );
        assert_eq!(
            fr.night_tip(wait(60)),
            "Le thème de nuit vient après 1 minute sans toucher."
        );
    }

    #[test]
    fn formatted_strings() {
        assert_eq!(
            Lang::En.unreachable_host("lms.local", 5),
            "lms.local · retrying in 5 s"
        );
        assert_eq!(
            Lang::Fr.unreachable_host("lms.local", 5),
            "lms.local · nouvelle tentative dans 5 s"
        );
        assert_eq!(Lang::En.queue_of(1), "Queue, 1 track");
        assert_eq!(Lang::Fr.queue_of(18), "File d’attente, 18 titres");
        assert_eq!(Lang::Fr.label(Label::Queue), "File d’attente");
        assert_eq!(
            Lang::Fr.label(Label::ClearQueueAsk),
            "Vider la file d’attente\u{a0}?"
        );
        assert_eq!(
            Lang::En.clears(18),
            "18 tracks will be removed and the music stops."
        );
        assert_eq!(
            Lang::Fr.clears(1),
            "1 titre sera retiré et la musique s’arrête."
        );
        assert_eq!(
            Lang::Fr.clears(2),
            "2 titres seront retirés et la musique s’arrête."
        );
        assert_eq!(Lang::En.place_of("Aline"), "Tap where to put Aline");
        assert_eq!(Lang::Fr.place_of("Aline"), "Touchez la nouvelle place");
        assert_eq!(Lang::En.retrying_in(12), "Retrying in 12 s");
        assert_eq!(Lang::Fr.retrying_in(12), "Nouvelle tentative dans 12 s");
        assert_eq!(
            Lang::En.no_server(28),
            "No server found · searching again in 28 s"
        );
        assert_eq!(
            Lang::Fr.no_server(28),
            "Aucun serveur trouvé · nouvelle recherche dans 28 s"
        );
        assert_eq!(Lang::En.next_search(28), "Next search in 28 s");
        assert_eq!(Lang::Fr.next_search(28), "Prochaine recherche dans 28 s");
        let wifi = std::net::IpAddr::from([192, 168, 1, 31]);
        assert_eq!(Lang::En.ip_address(&wifi), "IP address: 192.168.1.31");
        assert_eq!(Lang::Fr.ip_address(&wifi), "Adresse IP\u{a0}: 192.168.1.31");
        assert_eq!(Lang::Fr.connected_at(&wifi), "Connecté · 192.168.1.31");
        assert_eq!(Lang::Fr.forget_ask("Maison"), "Oublier Maison\u{a0}?");
        let ip = "192.168.1.20";
        assert_eq!(
            Lang::En.current_server("Living room", ip),
            "Now: Living room · 192.168.1.20"
        );
        assert_eq!(
            Lang::Fr.current_server("Salon", ip),
            "Actuel : Salon · 192.168.1.20"
        );
        assert_eq!(Lang::En.current_server("", ip), "Now: 192.168.1.20");
        let server = ServerAddress {
            host: ip.into(),
            port: 9000,
        };
        assert_eq!(
            Lang::En.connecting_to(&server),
            "Connecting to 192.168.1.20:9000…"
        );
        assert_eq!(
            Lang::Fr.connecting_to(&server),
            "Connexion à 192.168.1.20\u{a0}:\u{a0}9000…"
        );
        assert_eq!(
            Lang::En.not_answering(&server),
            "192.168.1.20:9000 is not answering"
        );
        assert_eq!(
            Lang::Fr.not_answering(&server),
            "192.168.1.20\u{a0}:\u{a0}9000 ne répond pas"
        );
        assert_eq!(Lang::En.connected_to("Attic"), "Connected to Attic");
        assert_eq!(Lang::Fr.connected_to("Grenier"), "Connecté à Grenier");
        assert_eq!(Lang::En.percent(35), "35%");
        assert_eq!(Lang::Fr.percent(35), "35\u{a0}%");
        let header = |lang: Lang, station| lang.ringing_header(RingSound::Server, station);
        assert_eq!(header(Lang::En, None), "Alarm");
        assert_eq!(header(Lang::Fr, Some("")), "Réveil");
        assert_eq!(header(Lang::Fr, Some("Radio Nova")), "Réveil · Radio Nova");
        for (lang, sound, text) in [
            (
                Lang::En,
                RingSound::Unreachable,
                "Server unreachable · built-in sound",
            ),
            (
                Lang::Fr,
                RingSound::Unreachable,
                "Serveur injoignable · son intégré",
            ),
            (Lang::En, RingSound::BuiltIn, "Alarm · Built-in sound"),
            (Lang::Fr, RingSound::BuiltIn, "Réveil · Son intégré"),
        ] {
            assert_eq!(lang.ringing_header(sound, Some("Radio Nova")), text);
        }
        for (lang, minutes, text) in [
            (Lang::En, Some(8), "Rings at 06:50 · in 8 min"),
            (Lang::Fr, Some(8), "Reprend à 06:50 · dans 8 min"),
            (Lang::En, None, "Rings at 06:50"),
            (Lang::Fr, None, "Reprend à 06:50"),
        ] {
            assert_eq!(lang.snooze_line(&h24(6, 50), minutes), text);
        }
        assert_eq!(Lang::En.default_volume(35), "Default · 35%");
        assert_eq!(Lang::Fr.default_volume(35), "Par défaut · 35\u{a0}%");
        assert_eq!(Lang::En.same_as_settings(35), "Same as Settings: 35%");
        assert_eq!(
            Lang::Fr.same_as_settings(35),
            "Comme dans Réglages\u{a0}: 35\u{a0}%"
        );
        let server = ServerAddress {
            host: "192.168.1.20".into(),
            port: 9000,
        };
        assert_eq!(Lang::En.address(&server), "192.168.1.20:9000");
        assert_eq!(Lang::Fr.address(&server), "192.168.1.20\u{a0}:\u{a0}9000");
        assert_eq!(Lang::from(Language::English).name(), "English");
        assert_eq!(Lang::from(Language::French).name(), "Français");
        assert_eq!(
            Lang::En.snooze_detail(9, &h24(6, 54)),
            "9 min · resumes at 06:54"
        );
        assert_eq!(
            Lang::Fr.snooze_detail(9, &h24(6, 54)),
            "9 min · reprend à 06:54"
        );
    }

    #[test]
    fn alarm_labels() {
        assert_eq!(
            Lang::En.alarm_label(AlarmDay::Tomorrow, "Radio Nova"),
            "Tomorrow · Radio Nova"
        );
        assert_eq!(
            Lang::Fr.alarm_label(AlarmDay::Tomorrow, "Radio Nova"),
            "Demain · Radio Nova"
        );
        assert_eq!(Lang::En.alarm_label(AlarmDay::Today, ""), "Today");
        assert_eq!(Lang::Fr.alarm_label(AlarmDay::Today, ""), "Aujourd’hui");
        assert_eq!(
            Lang::En.alarm_label(AlarmDay::Weekday(1), "FIP"),
            "Tuesday · FIP"
        );
        assert_eq!(
            Lang::Fr.alarm_label(AlarmDay::Weekday(4), "FIP"),
            "Vendredi · FIP"
        );
    }

    #[test]
    fn menu_subtitles() {
        assert_eq!(Lang::En.tracks(12), "12 tracks");
        assert_eq!(Lang::Fr.tracks(12), "12 titres");
        assert_eq!(Lang::Fr.tracks(0), "0 titre");
        assert_eq!(Lang::En.tracks(0), "0 tracks");
        assert_eq!(Lang::En.tracks(1), "1 track");
        assert_eq!(Lang::Fr.tracks(1), "1 titre");
        assert_eq!(Lang::En.current_source("FIP"), "Current: FIP");
        assert_eq!(Lang::Fr.current_source("FIP"), "Actuelle\u{a0}: FIP");
        assert_eq!(Lang::En.items(12), "12 items");
        assert_eq!(Lang::Fr.items(12), "12 éléments");
        assert_eq!(Lang::En.items(1), "1 item");
        assert_eq!(Lang::Fr.items(1), "1 élément");
        assert_eq!(
            Lang::En.alarm_when(AlarmDay::Tomorrow, &h24(7, 0)),
            "Tomorrow 07:00"
        );
        assert_eq!(
            Lang::Fr.alarm_when(AlarmDay::Today, &h24(6, 45)),
            "Aujourd’hui 06:45"
        );
        assert_eq!(
            Lang::Fr.alarm_when(AlarmDay::Weekday(2), &h24(8, 15)),
            "Mercredi 08:15"
        );
    }

    /// Glyphs are pre-rendered: a character missing from the glyph set is not drawn.
    #[test]
    fn every_string_has_its_glyphs() {
        let ui = crate::offscreen_window().unwrap();
        let set = ui.get_glyph_set();
        for lang in Lang::ALL {
            let h12 = clock_time(TimeFormat::H12, 23, 5);
            let mut all: Vec<String> = LABELS.iter().map(|l| lang.label(*l).into()).collect();
            all.push(lang.plug_in_or(&h12));
            all.push(lang.percent(35));
            all.push(lang.light_levels(80, 15));
            all.push(lang.night_hours(&h12, &h12));
            all.push(lang.night_starts_at(&h12));
            all.push(lang.night_until(&h12));
            for (weekday, month) in (0..7).flat_map(|w| (1..=12).map(move |m| (w, m))) {
                let at = crate::view::WallClock {
                    weekday,
                    day: 30,
                    month,
                    year: 2026,
                    ..Default::default()
                };
                let written =
                    melosik_core::DateFormat::ALL.map(|f| crate::written::date(f, lang, &at));
                all.extend(written);
            }
            for secs in [60, 90] {
                all.push(lang.night_shows_after(Duration::from_secs(secs)));
                all.push(lang.night_tip(Duration::from_secs(secs)));
            }
            all.push(lang.default_volume(35));
            all.push(lang.same_as_settings(35));
            all.push(lang.unreachable_host("lms", 5));
            all.push(lang.retrying_in(5));
            all.push(lang.no_server(5));
            all.push(lang.next_search(5));
            all.push(lang.current_server("x", "1.2.3.4"));
            all.push(lang.connected_to("x"));
            let ip = std::net::IpAddr::from([192, 168, 1, 31]);
            all.push(lang.connected_at(&ip));
            all.push(lang.ip_address(&ip));
            all.push(lang.password_refused("x"));
            all.push(lang.saved_password_refused("x"));
            all.push(lang.out_of_range("x"));
            all.push(lang.no_answer("x"));
            all.push(lang.unsupported("x"));
            all.push(lang.forget_ask("x"));
            all.push(lang.forget_not_saved("x"));
            all.push(lang.not_forgotten("x"));
            let server = ServerAddress {
                host: "1.2.3.4".into(),
                port: 9000,
            };
            all.push(lang.connecting_to(&server));
            all.push(lang.not_answering(&server));
            all.push(lang.tracks(1));
            all.push(lang.tracks(2));
            all.push(lang.items(1));
            all.push(lang.items(2));
            all.push(lang.current_source("FIP"));
            all.push(lang.alarm_when(AlarmDay::Today, &h12));
            for sound in [
                RingSound::Server,
                RingSound::Unreachable,
                RingSound::BuiltIn,
            ] {
                all.push(lang.ringing_header(sound, Some("x")));
            }
            all.push(lang.application("0.1.0"));
            all.push(lang.system("0.1.0"));
            all.push(lang.by("x"));
            all.push(lang.snooze_detail(9, &h12));
            all.push(lang.snooze_line(&h12, Some(9)));
            for i in 0..12 {
                all.push(lang.alarm_label(AlarmDay::Weekday(i), "x"));
            }
            all.push(lang.alarm_row_label(&[0, 1, 2, 3, 4, 5, 6], true, Some("x")));
            all.push(lang.alarm_row_label(&[1, 3], true, None));
            all.push(lang.alarm_days(&[], false));
            all.push(lang.alarm_label(AlarmDay::Today, "x"));
            all.push(lang.alarm_label(AlarmDay::Tomorrow, "x"));
            for c in all.concat().chars() {
                assert!(c.is_ascii() || set.contains(c), "{c:?} ({:?})", lang);
            }
        }
    }

    /// The labels set at `fs-label` are drawn from a subset: every glyph of every language is
    /// there with an image at each embedded size, and the subset holds nothing else.
    #[test]
    fn label_size_has_its_glyphs() {
        let font = &crate::fonts::LABEL;
        let map = font.character_map.as_slice();
        let mut wanted: Vec<char> = Lang::ALL
            .iter()
            .flat_map(|lang| AT_LABEL_SIZE.iter().flat_map(|l| lang.label(*l).chars()))
            // With the suffix of the time that rings.
            .chain("\u{2026}AMPM".chars())
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        assert_eq!(map, wanted.as_slice());
        assert_eq!(font.family_name.as_slice(), b"Cantarell Label");
        let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
        assert_eq!(sizes, [26, 32, 48, 72]);
        for size in font.glyphs.iter() {
            assert_eq!(size.glyph_data.len(), map.len());
            for (c, glyph) in map.iter().zip(size.glyph_data.iter()) {
                assert!(
                    c.is_whitespace() || !glyph.data.is_empty(),
                    "{c:?} at {} px",
                    size.pixel_size
                );
                assert!(glyph.x_advance > 0, "{c:?} at {} px", size.pixel_size);
            }
        }
    }

    #[test]
    fn alarm_days_run_from_monday() {
        let cases: [(&[u8], bool, &str, &str); 8] = [
            (&[1, 2, 3, 4, 5], false, "Once", "Une fois"),
            (&[1, 2, 3, 4, 5], true, "Mon–Fri", "Lun–Ven"),
            (&[6, 0], true, "Sat–Sun", "Sam–Dim"),
            (&[0, 1, 2, 3, 4, 5, 6], true, "Mon–Sun", "Lun–Dim"),
            (&[5, 1, 3], true, "Mon, Wed, Fri", "Lun, Mer, Ven"),
            (
                &[0, 1, 3, 4],
                true,
                "Mon, Wed–Thu, Sun",
                "Lun, Mer–Jeu, Dim",
            ),
            (&[2, 9], true, "Tue", "Mar"),
            (&[], true, "", ""),
        ];
        for (days, repeat, en, fr) in cases {
            assert_eq!(Lang::En.alarm_days(days, repeat), en, "{days:?}");
            assert_eq!(Lang::Fr.alarm_days(days, repeat), fr, "{days:?}");
        }
        assert_eq!(
            Lang::En.alarm_row_label(&[6, 0], true, Some("FIP")),
            "Sat–Sun · FIP"
        );
        assert_eq!(Lang::Fr.alarm_row_label(&[], false, Some("")), "Une fois");
        assert_eq!(Lang::En.alarm_row_label(&[1], true, None), "Mon");
        assert_eq!(Lang::En.alarm_row_label(&[], true, Some("FIP")), "FIP");
        assert_eq!(Lang::En.alarm_row_label(&[], true, None), "");
    }

    /// The match is exhaustive, so a new language needs a position here; `ALL` must list
    /// every position once, in order.
    #[test]
    fn every_language_is_listed() {
        let position = |lang: Lang| match lang {
            Lang::En => 0,
            Lang::Fr => 1,
        };
        let positions: Vec<usize> = Lang::ALL.iter().map(|lang| position(*lang)).collect();
        assert_eq!(positions, (0..=position(Lang::Fr)).collect::<Vec<_>>());
    }

    #[test]
    fn time_size_has_its_glyphs() {
        let font = &crate::fonts::TIME;
        let map = font.character_map.as_slice();
        assert_eq!(map.iter().collect::<String>(), "0123456789:\u{2026}");
        assert_eq!(font.family_name.as_slice(), b"Cantarell Time");
        let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
        assert_eq!(sizes, [31, 37, 56, 84]);
    }

    #[test]
    fn preview_size_has_its_glyphs() {
        let font = &crate::fonts::PREVIEW;
        let map = font.character_map.as_slice();
        assert_eq!(map.iter().collect::<String>(), "0123456789:\u{2026}");
        assert_eq!(font.family_name.as_slice(), b"Cantarell Preview");
        let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
        assert_eq!(sizes, [31, 37, 56, 84]);
    }

    #[test]
    fn off_size_has_its_glyphs() {
        let font = &crate::fonts::OFF;
        let map = font.character_map.as_slice();
        assert_eq!(map.iter().collect::<String>(), "0123456789:\u{2026}");
        assert_eq!(font.family_name.as_slice(), b"Cantarell Off");
        let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
        assert_eq!(sizes, [133, 160, 240, 360]);
    }

    #[test]
    fn sizes_between_the_off_view_and_the_clock_have_their_glyphs() {
        for (font, family, expected) in [
            (
                &crate::fonts::OFF_230,
                "Cantarell Off 230",
                [127, 153, 191, 230, 345],
            ),
            (
                &crate::fonts::OFF_220,
                "Cantarell Off 220",
                [122, 146, 183, 220, 330],
            ),
            (
                &crate::fonts::OFF_210,
                "Cantarell Off 210",
                [116, 140, 175, 210, 315],
            ),
        ] {
            let map = font.character_map.as_slice();
            assert_eq!(map.iter().collect::<String>(), "0123456789:\u{2026}");
            assert_eq!(font.family_name.as_slice(), family.as_bytes());
            let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
            assert_eq!(sizes, expected);
        }
    }

    #[test]
    fn the_clock_of_a_side_of_600_has_its_glyphs() {
        for (font, weight) in [
            (&crate::fonts::CLOCK, 600),
            (&crate::fonts::CLOCK_LIGHT, 200),
        ] {
            let map = font.character_map.as_slice();
            assert_eq!(map.iter().collect::<String>(), "0123456789:\u{2026}");
            assert_eq!(font.family_name.as_slice(), b"Cantarell Clock");
            assert_eq!(font.weight, weight);
            let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
            assert_eq!(sizes, [166]);
        }
    }

    #[test]
    fn menu_size_has_its_glyphs() {
        let font = &crate::fonts::MENU;
        let map = font.character_map.as_slice();
        assert_eq!(map.iter().collect::<String>(), "0123456789:\u{2026}");
        assert_eq!(font.family_name.as_slice(), b"Cantarell Menu");
        let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
        assert_eq!(sizes, [53, 64, 96, 144]);
    }

    #[test]
    fn digits_and_colon_sizes_have_their_glyphs() {
        for (font, family, chars, expected) in [
            (
                &crate::fonts::DIGITS,
                "Cantarell Digits",
                "0123456789\u{2026}",
                [44, 53, 80, 120],
            ),
            (
                &crate::fonts::COLON,
                "Cantarell Colon",
                ":\u{2026}",
                [53, 64, 96, 144],
            ),
        ] {
            let map = font.character_map.as_slice();
            assert_eq!(map.iter().collect::<String>(), chars);
            assert_eq!(font.family_name.as_slice(), family.as_bytes());
            let sizes: Vec<i16> = font.glyphs.iter().map(|g| g.pixel_size).collect();
            assert_eq!(sizes, expected);
        }
    }

    #[test]
    fn the_volume_and_its_keys_have_their_glyphs() {
        for (font, family, base) in [
            (&crate::fonts::VOLUME, "Cantarell Volume", 128_i16),
            (&crate::fonts::KEY, "Cantarell Key", 72),
            (&crate::fonts::KEYBOARD, "Cantarell Keyboard", 40),
            (&crate::fonts::PAD, "Cantarell Pad", 48),
            (&crate::fonts::NAME, "Cantarell Name", 56),
            (&crate::fonts::LICENCE, "Cantarell Licence", 30),
        ] {
            assert_eq!(font.family_name.as_slice(), family.as_bytes());
            assert!(font.glyphs.iter().any(|g| g.pixel_size == base));
        }
    }

    /// Width in pixels of `text` drawn from a subset at one of its sizes; the bitmap fonts
    /// have no kerning, so it is the sum of the advances.
    pub(crate) fn subset_width(
        font: &slint::private_unstable_api::re_exports::BitmapFont,
        size: &slint::private_unstable_api::re_exports::BitmapGlyphs,
        text: &str,
    ) -> f32 {
        let map = font.character_map.as_slice();
        text.chars()
            .map(|c| {
                let i = map
                    .iter()
                    .position(|m| *m == c)
                    .unwrap_or_else(|| panic!("{c:?} not in the subset"));
                f32::from(size.glyph_data.as_slice()[i].x_advance) / 64.0
            })
            .sum()
    }

    /// Each string drawn at a subset size fits the width its layout gives it, at every embedded
    /// size and in every language: these are drawn without wrapping.
    #[test]
    fn subset_strings_fit_their_width() {
        let times: Vec<String> = (0..24)
            .flat_map(|h| (0..60).map(move |m| h24(h, m).to_string()))
            .collect();
        let labels: Vec<String> = Lang::ALL
            .iter()
            .flat_map(|lang| AT_LABEL_SIZE.iter().map(|l| lang.label(*l).to_owned()))
            .collect();
        let two_digits: Vec<String> = (0..60).map(|n| format!("{n:02}")).collect();
        let colon = vec![":".to_owned()];
        let volumes: Vec<String> = Lang::ALL
            .iter()
            .flat_map(|lang| (0..=100).map(|v| lang.percent(v)))
            .collect();
        let keys = vec!["\u{2212}".to_owned(), "+".to_owned()];
        let months: Vec<String> = Lang::ALL
            .iter()
            .flat_map(|lang| (1..=12).map(|m| lang.month(m).to_owned()))
            .collect();
        let days_and_years: Vec<String> = (1..=31)
            .chain(2000..2100)
            .map(|n: u16| n.to_string())
            .chain(keys.clone())
            .collect();
        // Widths of the layout at scale 1 (al-time-w, nt-tile-w, rg-text-w, ed-col-w,
        // ed-colon-w, av-w, av-key-w, ts-col-w, ts-colon-w, dt-col-w, dt-colon-w, dt-month-w, the
        // whole width, mn-tile-w less its padding, and the same of the wide menu where it is the
        // narrowest), at the sizes of scale 1 (fs-time, fs-label, fs-digits, fs-colon, fs-volume,
        // fs-key, fs-date-set, fs-off, fs-mn-time, fs-mn-wide-time).
        for (font, strings, width, base) in [
            (&crate::fonts::TIME, &times, 200.0, 56_i16),
            (&crate::fonts::PREVIEW, &times, 200.0, 56),
            (&crate::fonts::LABEL, &labels, 520.0, 48),
            (&crate::fonts::DIGITS, &two_digits, 200.0, 80),
            (&crate::fonts::COLON, &colon, 60.0, 96),
            (&crate::fonts::VOLUME, &volumes, 528.0, 128),
            (&crate::fonts::KEY, &keys, 160.0, 72),
            (&crate::fonts::KEY, &two_digits, 160.0, 72),
            (&crate::fonts::KEY, &colon, 80.0, 72),
            (&crate::fonts::DATE, &days_and_years, 160.0, 40),
            (&crate::fonts::DATE, &months, 240.0, 40),
            (&crate::fonts::OFF, &times, 720.0, 240),
            (&crate::fonts::MENU, &times, 304.0, 96),
            (&crate::fonts::VOLUME, &times, 536.0, 128),
        ] {
            assert!(
                font.glyphs.iter().any(|g| g.pixel_size == base),
                "{base} px"
            );
            for size in font.glyphs.as_slice() {
                let scale = f32::from(size.pixel_size) / f32::from(base);
                for text in strings {
                    let w = subset_width(font, size, text);
                    assert!(
                        w <= width * scale,
                        "{text:?} at {} px: {w} > {}",
                        size.pixel_size,
                        width * scale
                    );
                }
            }
        }
    }

    #[test]
    fn scripts_are_in_the_glyph_set() {
        let ui = crate::offscreen_window().unwrap();
        let set = ui.get_glyph_set();
        let samples = [
            "Łódź Őrség Ğ ș ț Ž ű Ŋ Ǎ",
            "Μουσική Ελληνικά ΩΣ ά ώ ΐ",
            "Мультфильмы Ёлка Їжак Ђ Џ Ґ Ә Ө",
        ];
        for c in samples
            .concat()
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_ascii())
        {
            assert!(set.contains(c), "{c:?}");
        }
        // Per block: a character dropped from the set shows here, not only on a screenshot.
        for (range, count) in [
            (0x100..=0x17f, 124),
            (0x180..=0x24f, 78),
            (0x370..=0x3ff, 74),
            (0x400..=0x4ff, 178),
        ] {
            let distinct: std::collections::BTreeSet<char> = set.chars().collect();
            let n = distinct
                .iter()
                .filter(|c| range.contains(&(**c as u32)))
                .count();
            assert_eq!(n, count, "{range:?}");
        }
        // Still outside the set: CJK, Arabic, Hebrew, polytonic Greek.
        for c in ['日', 'ع', 'א', 'ἀ'] {
            assert!(!set.contains(c), "{c:?}");
        }
    }

    #[test]
    fn times() {
        assert_eq!(duration(Duration::from_secs(80)), "1:20");
        assert_eq!(duration(Duration::from_secs(245)), "4:05");
        assert_eq!(duration(Duration::from_millis(59_999)), "0:59");
        assert_eq!(duration(Duration::from_secs(3600 + 62)), "1:01:02");
    }
}
