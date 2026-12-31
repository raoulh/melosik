# LMS controller

The app plays both roles of SqueezePlay on the Squeezebox Radio (D-17):

- **player**, which speaks SlimProto to the server and plays the stream ([audio.md](audio.md);
  the `replay_gain` field of `strm 's'` and the fields of `audg` are described in
  [Track boundaries and replay gain](audio.md#track-boundaries-and-replay-gain));
- **controller**, which drives that player through Lyrion Music Server (LMS, formerly Logitech
  Media Server) over JSON-RPC and Cometd. This document describes that role.

The controller does not command the local player directly: it goes through the server, which
is authoritative for playback state, the queue, the volume and the alarms. The only exception
is the local alarm sound when the server does not answer ([alarm.md](alarm.md)).

The transport, discovery, menu and cover formats below were checked against LMS 9.1.2 in a
container and the slimserver sources (`public/9.2`, commit `c209ec45e615`, files
`Slim/Web/Cometd.pm`, `Slim/Web/JSONRPC.pm`, `Slim/Networking/Discovery.pm`,
`Slim/Control/Commands.pm`, `Slim/Web/ImageProxy.pm`) and SqueezePlay (`758bc110e16d`,
`jive/net/Comet.lua`, `SlimBrowserApplet.lua`). The commands of the settings screen remain to be checked.

## Transport

- **JSON-RPC**: `POST http://<server>:9000/jsonrpc.js`, body
  `{"id":1,"method":"slim.request","params":["<playerid>",["<cmd>","<arg>",…]]}`. The result
  is the `result` object. The playerid is `""` for a server command. A rejected command does
not answer with a JSON error: LMS closes the socket with an empty reply.
- **Cometd** (Bayeux long polling) on `/cometd`: handshake, connect, then subscriptions
  through the `/slim/subscribe` channel (`data: {request: [playerid, [cmd…]], response:
  "/<clientId>/…"}`). The handshake advises a 60 s timeout: a `connect` is held up to 60 s,
  and LMS forgets a client that sends no `connect` for 180 s. An unknown `clientId` answers
  `successful: false` with `advice.reconnect: handshake`; the subscriptions are then lost and
  must be sent again. A `status … subscribe:0` subscription answers with the full state at
  once and on every change; `serverstatus 0 0 subscribe:60` gives the server version. Asked for no
  player, LMS leaves out their list and answers at the same moments (`serverstatusQuery`,
  `Slim/Control/Queries.pm`, 9.1.2).
- No maintained Cometd library is picked: `melosik-lms` has a minimal client (handshake,
  connect, subscribe, reconnect). The [LMS bench](tests.md#lms-bench) proves it against LMS
  9.1.2: connection, state and volume events, and reconnection after an LMS restart.

## Server discovery

The app looks for servers by UDP broadcast on port 3483. Request: `e` followed by TLVs (4-byte
tag, 1-byte length, value), here `NAME`, `IPAD`, `JSON` (HTTP port), `VERS`, `UUID` with length
0; reply: `E` followed by the same TLVs filled. An empty `IPAD` means the sender's address. `UUID` is the
`uuid` of `serverstatus` (`Slim/Networking/Discovery.pm`, `Slim/Control/Queries.pm`, 9.1.2): it tells
a server from another whatever its address, and so whose the alarms are
([alarm.md](alarm.md#the-usual-server)).

Anything on the network can answer. A reply that announces something else than an IPv4 address
is dropped, a control character in a name becomes a space, and the list keeps 32 servers, 4 at
most from one sender. A read error ends the search: the servers already found are listed, and it
is a failure only when there is none.

The player and the controller always use the same server (`ServerTarget`, one channel read by
the player, the controller, the covers, the thumbnails and the alarm). Which one, in this order:

1. `server.host`, from the options or the config: it cannot be changed on the screen;
2. the server chosen on the [LMS server page](ui.md#lms-server), kept in `settings.toml`;
3. automatic: the first server that answers the search.

**Automatic search.** An unanswered search is started again after a delay that doubles from 0.5 s
to 30 s. A server switched on later is joined at the next search, without a touch. "Search
again" starts one at once and does not reset the delay. Between two searches nothing runs. The
HTTP port is `server.http_port`: the one a found server announces only serves the list of the
page.

| State | When | Shown |
|---|---|---|
| No server | automatic search, and no server has spoken since the start or since the last choice | "No server found", with the delay before the next search |
| Server unreachable | a server is known (configured, chosen, or joined once) and does not answer | "Server unreachable", with the delay before the next attempt |
| No network | no network, or no route to the server | "No network", before the two others |

**Choosing a server** (`melosik/src/server.rs`). The server is asked its version over HTTP, for
10 s at most. The choice is written and used only once it has answered; a server that stays
silent, a search that finds nothing and "Cancel" leave the server in use as it is. A server
that answers at the very moment of "Cancel" can still be taken: the page then shows it as the
current one. A "Cancel" that finds the command queue full is sent again until it is taken, or
until another server is chosen. Automatic search looks for a server at once, and keeps the one in use when it is
still there.

**Changing server** needs no restart. The player and the controller leave the old server and
join the new one, which receives the name of the player like the first. What belonged to the
old one goes:

- the stream being played, the queue, the state, the menus, and the levels of the waveform. The
  order that empties the engine is kept when its queue is full, and goes before any order of the
  new server;
- the covers and the thumbnails, in flight, in memory and on disk: a cover may be named after a
  track number, which means another track on another server. The cover folder names its server
  (host and port) in the file `.server`: it is checked each time a server is joined, and the
  folder is emptied when it names another one or none, so a change made while the power was off
  counts too;
- the commands not sent yet: they are answered as refused, never sent to the new server;
- the alarm being edited, with the source picked for it, and the question before a deletion: they
  close, nothing is saved. A default alarm volume moved but not sent yet is dropped;
- the orders of a ring to the server (stop, snooze, pause) and to its stream, when they are still
  on their way or due to be sent again, and the answer to a ring kept for the server while it was
  away. The same server lost and back keeps them, and so does a server found by the search for
  the answer to a ring: it waits for the usual server.

The copy of the alarms belongs to [the usual server](alarm.md#the-usual-server). A server found by
the search never replaces it, whatever its list. One chosen by hand does, once it has given a
complete list; the copy rings as without a server before that. As long as the copy is not that of
the server joined, the Alarms page shows it without letting it be changed ([ui.md](ui.md#alarms-screen)): its ids mean nothing to the new server, which answers
"success" to an id it does not know. A ring or a snooze already begun outlives the change and runs
to its end, unknown to the new server ([alarm.md](alarm.md#ring-kept-when-the-server-changes)).

## Player identity

- The LMS playerid is the MAC address that the built-in player announces to the server. It
  must not change between Ethernet and Wi-Fi. Both routes are kept: set by the config or
  `-m`, otherwise drawn at the first start and kept in `identity.toml`
  ([architecture.md](architecture.md#persistent-data)).
- The player name, first found wins: `-n`, a rename from LMS or from the screen (saved in
  `identity.toml` at once), `player.name`, the host name, `Melosik`.
- A rename from the screen goes to the player, then into the command queue as the `name`
  command, which changes the name in LMS at once. The file is written without waiting for the
  server. The write and the command run on their own: nothing says which one ends first. A
  write the disk refuses shows the storage banner and is tried again.
- LMS 9.1.2 also asks the player its name each time it connects, and a name that is not empty
  replaces the one LMS had (`Slim/Player/Squeezebox2.pm`). A rename made while the server was
  away reaches it at the next connection. A rename made in LMS while the player was off is
  replaced by the name of the player.
- LMS sends each new name back to the player. After two renames in a row on a slow LMS, the
  first name can come back after the second was chosen. It stays if the second command fails.
- LMS ignores the command `name 0` (`nameCommand` in `Slim/Control/Commands.pm`): a player
  named "0" gets that name in LMS at its next connection only.
- `-n` sets the name at startup, and the screen does not offer to change it. A rename made in
  LMS while the player runs is taken, as squeezelite does, until the restart.
- The controller uses this same identifier in every command: it always targets the local
  player.

## SlimBrowse menus

The menus come from the server, as on the Radio: plugins (radios, Qobuz, Spotify…) appear
without specific code.

- Home menu: `menu <start> <count> direct:1` on the player. Each entry carries its actions
  (`go`, `play`, `add`…) with the command and the parameters to send; an entry can refer to
  the base actions of its parent.
- The client follows these actions without knowing the plugins. It hard-codes only access to
  the alarms, the settings and the queue.
- Long lists: pagination by `<start> <count>`, loaded on scroll, one page at a time
  ([ui.md](ui.md#browse-model)).
- A source LMS cannot reach is answered with `networkerror`, no entry and no error. Such a page
  is a failure, not an empty list, the first page or a next one; with entries along the error, the
  entries are kept.
- Cover art: `/music/<coverid>/cover_<W>x<H>_m`, resized by the server (`_m`: fit inside,
  keep the ratio) so as not to decode large images on the board. The requested size follows
  the UI scale ([ui.md](ui.md)). External plugin images: `/imageproxy/<url-encoded
  url>/image_<W>x<H>_m`; server icons: the suffix `_<W>x<H>_m` before the extension.

### Page size

A page is `MENU_PAGE` = 100 entries (`melosik-core/src/lms.rs`). Its bound is the JSON-RPC
reply size, `MAX_REPLY` = 4 MiB (`melosik-net/src/transport.rs`): a larger reply is refused,
and the page with it.

Measured on the bench LMS 9.1.2 (`browses_the_albums_by_pages_under_the_reply_bound`,
2026-12-20), on the albums level of a library of 244 albums whose titles are long and
accented: the largest page of 100 entries is 61,742 bytes, 617 bytes per entry. The bound
holds 67 such pages, about 6,800 entries of that weight. The test fails if a page passes an
eighth of the bound, which leaves room for entries eight times heavier than the bench's
(plugin entries carrying long image URLs and several actions) before a page is refused.

The page is not larger because the screen shows at most a few dozen rows, and the time to
read and parse a page on the single board core grows with it; nor smaller, because each page
is one round trip and a fast scroll would wait on more of them. Not yet measured on the
board, nor on a plugin level (Qobuz, radios) of a real server.

## Search

An entry whose `input` has a `len` and whose command carries `__TAGGEDINPUT__` is a search field:
the text typed takes the place of that marker, wherever it stands in the parameters. `len` is the
shortest text it takes. An entry with an input of any other form stays inert.

| Entry | Node | What it is |
|---|---|---|
| Search | `globalSearch` | the services and apps: the app does not run it, its home row searches the library instead |
| My Music, Search | `myMusicSearch` in `myMusic` | no input: it opens a level of rows that have one, Artists, Albums, Works, Songs, Playlists |
| Search TuneIn | `opmlsearch` in `radios` | an input |

**Search of the library.** LMS 9.1.2 has no single command for it. Two are used per category:

| Category | Count and first name | List opened |
|---|---|---|
| Artists | `artists 0 1 search:<text>` | `browselibrary items <start> <n> mode:artists search:<text> menu:1` |
| Albums | `albums 0 1 search:<text>` | the same, `mode:albums` |
| Songs | `titles 0 1 search:<text>` | the same, `mode:tracks` |
| Playlists | `playlists 0 1 search:<text>` | the same, `mode:playlists` |

The `count` of `browselibrary items` is not used: it includes the row "All Songs" that LMS adds
to a list of songs or albums. The counts are asked one after the other on the Browse lane, since
LMS answers one request at a time and a tap must not wait behind four of them. When no playlist
matches, `playlists` answers without any `count`: that is none, where the other three send 0.
On the bench, `a_home_search_counts_what_its_lists_hold` compares each count with the list it
opens, with accents, spaces, quotes and a text that finds nothing.

LMS searches its full-text index, which it fills at a scan. A playlist saved from the queue
(`playlist save`) is in the list of playlists at once, but a search finds it only after the next
scan, or once it is renamed.

LMS never sends an empty list: a search that finds nothing gives one row, "Empty" in the language
of the server, with `action: none` and the parameters of the base actions set to null. A row with
`action: none` has no action, whatever the base says. In a search of the library that row counts as "No result".
A service is left as it is, since its lone row may be a message, such as an account to sign in to.

LMS copies the text searched into the commands of the rows it gives. So the log keeps only the
name of a request that carries parameters.

## Menu of an item

What LMS offers for one track, album, artist, playlist, favourite or radio: play it, play it
next, add it to the end, then the entries of the server and its plugins. The model is
`ItemMenu` (`melosik-core/src/item_menu.rs`), decoded by `melosik-lms/src/item_menu.rs`. Read
off LMS 9.1.2 (`Slim/Menu/*.pm`, `Slim/Control/XMLBrowser.pm`, `Slim/Control/Jive.pm`,
`Slim/Player/StreamingController.pm`, `Slim/Player/Playlist.pm`).

**Asking.** One page of `MENU_PAGE` entries, always with `xmlBrowseInterimCM:1`.

| Item | Command |
|---|---|
| a Browse row | its `more` action, most often `<kind>info items 0 100 menu:1 …`; a row without `more` has no menu (`MenuItem::menu` is None) |
| a track of the queue, the current one included | `trackinfo items 0 100 menu:1 track_id:<id> context:playlist playlist_index:<n>`; the id of a remote track is negative |

Without `xmlBrowseInterimCM:1` the menu of a favourite or a radio holds only lines of text,
no play and no add; and LMS **plays** a row it marks `touchToPlay` instead of answering its
menu. A `more` command is therefore never sent as a plain Browse command
(`LmsAction::Menu`), only as `LmsAction::ItemMenu`.

The three actions below are known without a request, from the actions of the row or of its page
(`base.actions` with `itemsParams` and `commonParams`); for a track of the queue, the one playing
included, they are built from its index (`ItemMenu::queued`), with the omissions listed below.
The sheet shows them at once, and the menu is asked only when "More…" is touched. A row with an
unknown action has none known: its whole menu is asked as soon as the sheet opens. A menu request
waits 90 s for its answer (`ITEM_MENU_WAIT`), every other request 10 s (`LMS_TIMEOUT`). With
known actions, those LMS gives again in its answer are not shown twice, and an entry that names
an index of the queue is left out.

**Known actions.** They are told by their command: the text is in the server's language.

| Action | From Browse | From the queue |
|---|---|---|
| `Play` | `playlistcontrol cmd:load`, `<query> playlist play` | `playlist jump <n>` |
| `PlayNext` | `playlistcontrol cmd:insert`, `<query> playlist insert` | `playlist move <n> <to>` |
| `AddToEnd` | `playlistcontrol cmd:add`, `<query> playlist add` | not offered |
| `Remove` | not offered | `playlist delete <n>` |

In the queue LMS leaves out `Play` for the track that is playing, and `PlayNext` for the
current track, for the one after it and in a queue of one track. An action left out is absent
from `ItemMenu::known`. In the queue a known action is `playlist jump`, `move` or `delete` on the
index the menu was asked for; any other command stays an entry.

**Other entries**, in LMS order. In a menu `go` acts more often than it opens: an entry has
the same command under `go`, `play` and `add`.

- A command ending in `items` opens a list: it goes to Browse, which pages it. With
  `nextWindow` `parent` or `grandparent` it acts instead: it goes back once run.
- `jivefavorites delete` and `jiveplaylists delete` open a list too: LMS answers "Cancel" and
  the deletion itself. This confirmation is kept. Its two rows act, though
  Browse reads their `go` as opening a page: they are run like an entry, below. They carry
  `nextWindow` `parent` and `grandparent`.
- `jivefavorites add` answers the same kind of list. Adding loses nothing, so the command
  held by that list, `favorites add` with the same parameters, is sent at once. The screens
  draw that entry apart: `ItemEntry::saves_favorite`.
- Anything else acts. A plugin command that answers a list without ending in `items` is
  therefore run, and its list ignored.
- Left out, with a debug log: an entry without text or command, one that asks for an input,
  and "Show Artwork". A row whose `more` action asks for an input has no menu.

"Rescan Album" acts when it is opened and nothing in the entry tells it apart: it is given as
opening a list.

**Running an entry.** `ItemMenuRequests::run` sends it through the command path, with a
ticket, without page numbers: a command that acts would take them for arguments. LMS answers a
source it cannot reach with `networkerror`, no entry and no error: it comes back as a failure,
for the menu as for an entry, its text cut to 200 characters. A run that gets no answer within
the timeout may still have been performed by LMS: the screen says there was no response.
A `playlistcontrol` on an album that has left the library is
answered as a success with nothing loaded; it is not told apart.

**Late answers.** `ItemMenuRequests` holds the menu open, one at a time for the whole app.
Opening another one or closing it makes the answer still in flight stale, and `answer` gives
None for it. The request runs beside the queue of commands. One is out at a time (`ItemMenus`):
LMS works on a menu to its end even when nobody waits for it any more, and does nothing else
meanwhile. The same item asked again waits for the request already out. Another item waits its
turn, and its 90 s start once it is sent; the one that loses its place is answered `Expired`.
Closing the menu takes its turn away: [Dropped requests](ui.md#dropped-requests). The entries run have
their own lane, so that closing the menu does not hide the
failure of the entry just pressed. The last 10 runs are awaited, so that a second one does not
hide the failure of the first; a run the command queue refuses is taken back with `refused`.
When the session ends, each run still pending is answered with a failure, which is shown; only
the answer of a ticket no longer awaited is ignored.

**Indexes of the queue.** They count from 0.

| Command | Effect |
|---|---|
| `playlist move <from> <to>` (`QueueMove`) | `<to>` is the index the track has **after** the move, upward and downward alike; the current track stays current, its index follows |
| `playlist delete <n>` (`QueueRemove`), before the current track | the current track plays on, its index is one lower |
| the same, at the current track | the next track takes its index and plays if the removed one was playing; the last track of the queue is replaced by the one before it |
| the same, at the current track while paused | the next track takes its index and playback stops |
| the same, the only track | the queue is empty, playback stops |
| the same, after the current track | nothing else changes |
| `playlist clear` (`QueueClear`) | playback stops, the queue is empty |
| `playlist shuffle <n>` (`SetShuffle`) | the queue is in another order, playback goes on ([modes](#repeat-and-shuffle)) |

With shuffle on, `status` lists the queue in playing order and every index, those of
`playlist jump` and `delete` and of `trackinfo` included, counts in that order.

An index out of range is answered as a success and changes nothing. An index is only good for
the queue it was read from: the menu is asked with the index of the moment, and its commands
are not kept after the queue has changed: `playlist_timestamp` in `status` is the signal.

The fixtures `item_menu_*.json` and `browse_favorites.json` are recorded from the bench server
(LMS 9.1.2), the `_fr` ones with the server set to French.

## Playing a whole list

Checked on the bench LMS 9.1.2 and in `Slim/Control/Commands.pm` (`playlistcontrolCommand`,
`playlistShuffleCommand`, `playlistXtracksCommand`) and `Slim/Menu/BrowseLibrary.pm`.

**What a level is made of.** The answer to an opened list holds its rows and their `count`, and nothing
about the list itself. The row that opened it does: its text (`Album\nArtist` for an album), its cover,
and its `play` and `add` actions, which take the whole list. `MenuItem::opened`
(`melosik-core/src/opened.rs`) reads that row and tells the lists that can be played whole:

| List | `go` of its row | `play` and `add` of its row |
|---|---|---|
| album | `browselibrary items mode:tracks album_id:<id>` | `playlistcontrol cmd:load\|add album_id:<id>` |
| playlist | `… mode:playlistTracks playlist_id:<id>` | `… playlist_id:<id>` |
| folder | `… mode:bmf item_id:<position>` | `… folder_id:<id>` |

Any other row gives nothing: artists, genres, radios, favorites, apps, a search, and "All Songs" of an
artist, which opens tracks but names no album.

- **`cmd:load`** replaces the queue and plays. It leaves the shuffle mode as it is: with shuffle on,
  LMS shuffles the list it loads, and the first track is drawn. A folder is taken with its subfolders.
- **A saved playlist starts where it was left**: with shuffle off, LMS resumes a playlist loaded whole at
  the track it had reached (`#CURTRACK` in the file). `play_index:0` would prevent it, but with shuffle
  on it would always play the first track of the list; the command of the row is sent as it is, as "Play
  now" of its menu does.
- **`cmd:add`** adds at the end of the queue and leaves playback alone.

**Shuffled.** `playlist shuffle 1`, then the `play` of the row. In this order the list is shuffled as it is
loaded and the first track that plays is drawn. In the other order the list starts with its own first
track, which the shuffle then keeps in front. Ten runs of each on an album, a playlist and a folder: a
drawn track every time in one order, the first of the list every time in the other.

The whole action (shuffle, load, order read back) is bounded at 24 s from the touch
(`SHUFFLED_BY`), under the 25 s after which the queue stops waiting (`ANSWER_LOST`); a
compile-time check keeps this order. A time out before the load is answered fails the action
(`TimedOut`); after it, the list plays and only its order is not known. When the load fails after
the shuffle, shuffle stays on and the queue being played is already reordered. It is not undone:
the former order is lost.

**How long it plays.** The rows have no duration, and `albums` has no tag for one. The tracks are read
again by pages, `count` coming with each, and added up (`melosik-lms/src/durations.rs`):

| List | Request | Duration of a track |
|---|---|---|
| album | `titles <start> <n> album_id:<id> tags:d` | `titles_loop[].duration`, seconds |
| playlist | `playlists tracks <start> <n> playlist_id:<id> tags:d` | `playlisttracks_loop[].duration`, seconds |
| folder | `mediafolder <start> <n> folder_id:<id> tags:d` | `folder_loop[].duration`, as text `m:ss`, with no hours |

An entry of a folder that is not a track, or a track without a duration, leaves the sum unknown. An id LMS
does not know answers `count: 0`, not an error.

**A track tapped in a list.** The server preference `playtrackalbum` ("play other songs in album", on by
default) decides. When it is on, the row of an album or of a playlist plays the whole list from that
track: `playlistcontrol cmd:load … play_index:<n>`. The row of a folder carries `browselibrary playlist
play … item_id:<position> touchToPlay:<position>`, which loads that track alone: a track tapped in a
folder plays alone, even with the preference on.

## Saving the queue as a playlist

`playlist save <name> silent:1`, sent to the player, writes the queue in `<playlistdir>/<name>.m3u`
(`playlistSaveCommand`, `Slim/Control/Commands.pm`, 9.1.2). `silent:1` keeps LMS from showing its own
message on the player. LMS says little of what it did, so `QueueSave` surrounds it with questions:

1. `pref playlistdir ?`: empty, there is no folder and LMS would refuse the command without a
   reason (`NoFolder`). It is the case of a server where nobody chose one.
2. Unless a replacement was agreed to, `serverstatus`: a scan hides the playlists it has not read
   back yet, so during one nothing is written (`Scanning`). A scan that starts between this
   question and the save is not seen: a playlist of the same name can then be replaced unasked.
   Then `playlists <start> <count> tags:u`. LMS replaces a
   playlist of the same file without a word, so the file name of each URL is compared with the one
   it would write, and so is each title: a file named by another program can have a name that is not
   UTF-8. Either match is `Exists`, case left out (Unicode, `to_lowercase`): two names that only
   differ by it are the same playlist for the listener. "Replace" saves the name as typed. A list
   that cannot be read to its end saves nothing, nor does one whose `count` changes from a page to
   the next, or a row without its `url`, which LMS always gives. A server without any playlist
   answers without a `count`; so does a range past the end, which then means the list got shorter
   while it was read.
3. The save. `writeError: 1` in the answer means nothing was written.
4. `serverstatus` after a `writeError`: `rescan` tells a library scan, during which LMS saves
   nothing (`Scanning`), from a file it could not write (`NotWritten`).

- **The name LMS keeps** (`playlist_file_name`, after `cleanupFilename` of `Slim/Utils/Misc.pm`): `/`,
  `\`, `:` and the control characters become a space, a row of them a single one, then a leading dot is
  cut. The title of the playlist is this name too. Accents, emoji and case are kept.
- A name equal to the "Untitled" of the server's language is announced as saved, but LMS writes no
  file for it (`scheduleWriteOfPlaylist`) and sets no `writeError`.
- An `.m3u` file put in the folder and not scanned yet is in no answer of `playlists`: it is
  overwritten without a question.
- The order saved with shuffle on follows the server setting `saveShuffled`.
- LMS creates the playlist in its database before it writes the file: after a `NotWritten`, the name can
  be taken by a playlist whose file does not exist, and the next try asks to replace it.
- Another controller can save the same name between the questions and the save: LMS has no command that
  refuses to replace.
- Setting `playlistdir` starts a scan of the playlists.
- LMS 9.1.2 keeps the folder it knew until it restarts, or until `mediadirs` or `ignoreInAudioScan` is
  written (`getPlaylistDir`, `Slim/Utils/Misc.pm`, checked on a server). After a first folder is
  chosen, `pref playlistdir ?` gives it but the save is refused, by a connection closed without an
  answer: the screen says "Not saved". After a change of folder, the save goes in the old one.

## Commands per screen

| Screen | Commands |
|---|---|
| Clock | player `status` (mode, current title); `alarms` for the next alarm |
| Now playing | `status` subscription, which asks for the current track and the next one, for its cover; `pause 1`, `play`, `playlist index +1`, `button jump_rew`, `time`; `playlist repeat <n>`, `playlist shuffle <n>` ([modes](#repeat-and-shuffle)) |
| Standby button | `power 0`, `power 1` ([power](#power)) |
| Standby, first touch | `power 1 1`, without resuming ([power](#power)) |
| Volume | `mixer volume <0–100>`, the value shown ([knob](#knob-volume)); value received through the subscription |
| Browse | `menu`, then the actions of the SlimBrowse entries; the counts and the lists of a [search](#search) |
| Queue | `status <start> <count>` with the title, artist and cover art tags; `playlist index <n>`; `playlist move`, `playlist delete`, `playlist clear` ([indexes](#menu-of-an-item)); `playlist repeat <n>`, `playlist shuffle <n>` ([modes](#repeat-and-shuffle)); `playlist save` ([above](#saving-the-queue-as-a-playlist)) |
| Menu of an item | the `more` action of the row, or `trackinfo items` in the queue ([Menu of an item](#menu-of-an-item)) |
| Alarms | `alarms`, `alarm add`, `alarm update id:<id>`, `alarm delete id:<id>`; player alarm preferences |
| Player name | `name <new name>` |
| Settings (to be checked) | `serverstatus`, `players`, `playerpref` |

The tags requested in `status` must stay short: each useless field costs network and CPU in
JSON decoding.

## Tracks LMS cannot open

LMS opens the file or the address of a track itself. When it cannot, no status says so: LMS shows a
message on its players, and that is all. Read in `Slim/Player/StreamingController.pm` and recorded
from LMS 9.1.2.

- **Subscription**: `displaystatus subscribe:showbriefly` for the player, last in the batch of the
  Cometd session, so again after each handshake. Without another argument it gives every message of
  the player: what plays, "Adding to playlist", the errors. A server that refuses it costs a log line.
- **An error** has `display.type` `popupplay`, and `display.text` holds the words of the error, then
  the title. Other messages have this type too, "Adding to playlist" for one. Only the words tell.
- **The words** are in the language of the server. `getstring` gives, in the same batch, the text of
  `PROBLEM_OPENING`, `PROBLEM_CONVERT_FILE` and the other names LMS uses at this place
  (`ERROR_STRINGS` in `melosik-lms/src/cometd.rs`). A message whose first line is not exactly one of
  them is dropped. A name LMS does not know answers an empty text, and never matches: an error
  missed is better than an ordinary message shown as one.
- **The title** is in the title format of the LMS settings. A track without one has its address there:
  it is dropped, and the error has no title.
- LMS may show the same message twice at once, for a file that does not exist. The second is
  dropped.
- The log has one line per error, with the words of LMS and without the title.
- **Limit**: the words are read once per session. When the language of the server changes, errors are
  no longer recognised until the next connection.

What the queue does then depends on the track, not on the player: recorded the same with Melosik and
the reference squeezelite.

| Track that fails | What LMS does |
|---|---|
| a file that does not exist, in the middle of the queue | plays the next one |
| tracks at the start of the queue | plays the first one that opens |
| a track of a `.cue` file that LMS cannot convert ("cur"), in the middle | stops at the end of the current track |

A queue that ends goes back to its first track, stopped (`playerStopped`), whether that track could be
opened or not.

## A player without its sound output

LMS is not told that the output of the player is missing: SlimProto has no message for it, and
`STMn` makes LMS take the next track (`_StopNextIfMore` and `_SyncStopNext` in
`Slim/Player/StreamingController.pm`, LMS 9.1.2), hence a queue run through in silence.

- The player holds the track and goes on with `STMt`, the elapsed time still. A track that never
  started has no `STMs`: LMS stays in its buffering state on it, for as long as it takes, unless the
  player received it in full: LMS then says that it plays, at 0 s (`EndOfStream` in BUFFERING).
- After 10 s the app sends `pause 1`, then `stop` when `mode` still says `play`. In its buffering
  state LMS ignores the pause and takes the stop.
- Not in a sync group, where a pause stops every room. `status` has `sync_master` only for a
  player in a group, and is asked at that moment. The player then reads the track in silence and
  sends its `STMs` at the usual time: LMS takes it from one member for the whole group.
- The player knows a group by the start time of its unpause, late or not. An unpause without a time
  while it plays changes nothing to that: LMS sends one to every member when a short track is streamed
  in full before its start is reported (`_AutoStart`). After a pause, it means a player on its own.

The rules and their limits: [audio.md](audio.md#a-sound-output-that-goes-away).

## Expected behavior

- At start: show the clock without waiting for the server, then connect.
- LMS serves one request at a time, those of its players included: a slow one makes everything
  wait. Measured on 2026-12-26 on an LMS 9.2.0 with a library of about 18 000 artists,
  `trackinfo items 0 100 menu:1 track_id:…` took 57 to 59 s; "All artists" took 0.12 s alone, and
  56 s asked one second after a `trackinfo`. The cause inside LMS is not known. Hence no
  `trackinfo` unless "More…" is touched.
- Server unreachable: SPEC states (full-screen "Réessayer", or a banner if the screen is
  full). Reconnect with a growing, capped delay.
- After a Cometd reconnect, resubscribe and reread the full state: events may have been lost.
- The binary's controller runs on the io thread. It follows `server.host` when set, else the
  server the player joined, and is replaced only when the player joins a different one. The
  Cometd transport's timeout is the 60 s hold plus 10 s; commands keep 10 s, menus of an item
  excepted ([Menu of an item](#menu-of-an-item)). The name lookup
  is bounded at 5 s and shared between concurrent requests; an IP address skips it. Only a
  connection that fails with "network unreachable" or "network down" shows the "network down"
  banner. "Host unreachable" is a LAN server that is off (no ARP answer) while the Wi-Fi
  works, so it counts as the server, like a refused connection: a retry toward the "server
  unreachable" screen. A failed or timed-out name lookup asks the kernel for a route out (a
  UDP `connect` to a documentation address, nothing sent): no route, "network unreachable",
  is the "network down" banner; a route is a DNS fault, so "server unreachable". On a LAN
  with no default route, a lookup failure therefore shows "network down".
- A `status` read started on connection is dropped if a Cometd event came after it began:
  the older state never replaces the newer one. A read that fails while the connection holds
  is asked again after 0.5 s, then at a growing delay up to 5 s, until a read or a Cometd
  event brings the state.
- Strings from LMS are NFC-normalised on the io thread, before the update is posted to the
  UI: a file tagged in NFD (macOS) shows precomposed letters with the embedded glyphs, and a
  string already in NFC is not copied.
- Covers are asked at the side the screen shows them (720 before the first layout), cached
  in `paths.cache_dir/covers` within `cover_cache_mb` and a quarter of the filesystem,
  oldest removed first ([config.md](config.md#paths)). A `.part` in flight is neither
  counted nor evicted; one left by a cut write is removed at start, and the folder trimmed.
  An undecodable entry is fetched again: a JPEG without its end marker, a PNG without its
  `IEND` chunk. A cover over 8 MiB is refused as soon as its body passes 8 MiB, before the
  art thread sees it; a body of no length never reserves past the bound. A write started is
  finished and the folder trimmed even when the cover is no longer wanted. A cover that
  cannot be cached is still shown. When the layout changes the cover side, the current cover
  is asked again at the new side; the one shown stays, rescaled, until it comes, and stays
  if it does not.
- A JSON-RPC or Cometd reply over 4 MiB is an error: the transport stops reading at the
  bound.
- The knob sends the volume the banner shows, never a step: see [Knob volume](#knob-volume).
- Screen commands go through `Client::perform`. Orders run one at a time and in order. The pages of
  the lists (one per screen), the durations of a list and the menu of an item are sent after the
  order before them, then run beside the next ones. While the connection is down, all are answered
  `NotConnected` at once. `perform` returns
  `melosik_core::LmsReply`, re-exported as `melosik_lms::Reply`, so the answer reaches the
  screen unchanged ([ui.md](ui.md#command-path)).
- The alarms read from the server are copied to the local alarm ([alarm.md](alarm.md)).

### Knob volume

The controller session sends `mixer volume <n>`, the absolute value the banner shows: a
relative step counted from what LMS holds would differ from the banner at 0 and 100, and a sum
of late steps could jump by up to 100 points.

- One command in flight; only the latest value waits behind it.
- The gain of a notch is heard at once where the player knows it, see
  [below](#a-notch-heard-before-lms-answers). A volume heard that way is kept and sent again: the
  next two bullets, on a failed command and on a lost connection, drop only the others.
- A command that fails, times out (10 s) or is still unanswered 2.5 s after the last notch
  drops what waited, and its connection is reset (TCP RST), so that a request not yet
  received by LMS is not sent again when the network comes back. LMS may have applied it all
  the same: the notches do nothing until a status read after the failure tells the volume,
  and the banner goes back to it. A pushed status shows but does not count for that, and a
  dropped notch has the read sent at once.
- A lost connection drops what waited and forgets the volume: LMS tells it again.
- When the knob is let go, the status is read once more: LMS pushes no status that equals the
  last one it pushed, for example a volume set elsewhere then set back.
- LMS gives a muted player a negative volume: it is read as 0. `mixer volume <n>` unmutes it.
- While an alarm plays from the server, the knob does not go under 10 %, and the built-in sound of
  an alarm sends nothing here ([alarm.md](alarm.md#volume-of-a-ring)). Right after a ring, LMS may
  still tell the level of the ring: a notch counts from the volume owed to the music.
- A player without volume control has no `mixer volume` in its status (LMS 9.1.2,
  `Slim/Control/Queries.pm`): nothing is counted or shown for it.

Limits: a request already received by LMS, or by its kernel, may still be applied late. It is
one value the banner showed, never a sum. A volume set by another controller less than about
1.3 s before the first notch is not known yet: that notch counts from the value before.

#### A notch heard before LMS answers

The gain of a volume comes from LMS (`audg`), one round trip later, or never on a bad network. The
app therefore plays the gain LMS would send, through the queue of the engine that `audg` takes too,
then sends the volume as above. The gain LMS sends stays the one in force once it has answered.

**The curve** (`lms_gain`, `melosik-player/src/volume.rs`). LMS 9.1.2 serves Melosik with
`Slim::Player::SqueezePlay`: the class is chosen from the device id 12 of the `HELO`
(`Slim/Networking/Slimproto.pm`), and `Model=squeezelite` only sets the name. Its volume goes from
-74 dB to 0 with a change of slope at 25 (`getVolumeParameters`), and `dBToFixed` of `Squeezebox2.pm`
rounds to 8 bits from -30 dB up, to 16 below. The 101 gains received from a real LMS are kept in the
tests and equal the curve. 0 is silence; 39 is louder than 40 by 2/65536, as in LMS.

**When it is used.** Only while the last `audg` received is exactly the gain of the last volume LMS
told, on both channels, with its number (below). A balance, a mute, a fixed volume (`adjust` = 0),
another curve or a server that numbers nothing leave the notches to LMS, as above.

**Order of the answers.** LMS may send several `audg` for one volume. The command carries a number
(`mixer volume 42 seq_no:7`) that LMS puts at the end of the `audg` it causes: an answer to an earlier
notch is not played, it would be heard as a step back. The number of the last notch settles: its gain
is played, whatever it is, and one off the curve ends the gains played ahead. A gain of LMS that
waited behind a slow socket is dropped when a notch was heard meanwhile. One that the engine did not
take, its queue being full, is offered again every second while LMS is connected; without a
connection it waits for the next one.

**When LMS does not answer**, connection lost included, the notches go on being heard and shown. The
last volume is kept for one minute after the last notch (`KNOB_KEEP`), and LMS decides as soon as it
tells a volume:

| LMS tells | Then |
|---|---|
| the volume from before the turn, or one sent since | the last volume is sent again |
| the last volume | nothing more to send |
| another one | someone chose it: it is shown and its gain played |
| anything, after the minute | the volume of LMS wins |

After the minute nothing moves by itself: what is heard stays, then the first volume or gain of LMS
is taken. Another server forgets it all. A command LMS refuses is not sent in a loop:
it goes out again at most once per rest of the knob (2.5 s), within the same minute.

**Limits.**

- After a volume chosen elsewhere, its gain comes before the status that tells it, about 1.3 s
  later: the notches in between are heard when LMS answers.
- 0 and 100 have the same gain on any curve: a wrong one is noticed at the first answer only.
- Another controller that numbers its own commands lengthens the `audg` it causes. It is read as
  without a number, and the next notches wait for LMS.
- A volume chosen elsewhere during the silence that is exactly one of ours cannot be told from it.
- The number is established on LMS 9.1.2 only.

### A pause while the track loads

LMS 9.1.2 answers a `pause` without error and ignores it until the first sound, or until the
player has received the whole track, although it already says `mode: play` (`_NoOp` in BUFFERING and
WAITING_TO_SYNC, `Slim/Player/StreamingController.pm`).
Its `status` tells that wait with `waitingToPlay: 1` (`Slim/Control/Queries.pm`), in a sync group too.

- `melosik/src/kept_pause.rs` keeps the pause, shows it as taken, and sends it again at the first
  status without `waitingToPlay`: the music may be heard for an instant.
- A second `pause` could resume a player that took the first one: it leaves only after a status read
  since the answer says that LMS still plays.
- Play only forgets it, as LMS would start the track again. It is also forgotten when something else
  that may play is asked, when LMS stops, pauses or changes track, when an alarm rings or the server
  changes, and after 30 s.
- No pause leaves while the alarm rings here, not even one asked just before that has not left yet: the
  command would end the server's alarm. It is dropped and answered as done. An LMS alarm that does not
  ring here can be paused.

A status shows neither the same track started again by another controller, nor why LMS moved on: a
track skipped because it failed forgets the pause as a Next does. The pause of
[a missing sound output](audio.md#a-sound-output-that-goes-away) does not wait: it stops a track that
has not started.

One gap is left with an alarm: when LMS starts it between the status that says the track plays and
the arrival of the pause, the app cannot know, and that pause ends the alarm. The gap lasts one round
trip to the server. It is the same for the first pause of music that already plays, not only for a
kept pause.

### Power

Every `status` holds `power`, 0 or 1. The app shows [standby](ui.md#standby) while it is 0, and the
standby button sends `power 0` or `power 1`, never the toggle LMS also has: a command repeated or
late would invert the power.

- LMS has the last word, with one exception: a press it has not answered, or has just taken. A
  status read before the press would otherwise light the screen again for a second. LMS pushes its
  status about 1.3 s after the command, and none when it already had that power: 2.5 s after the
  answer, the status is read once more and believed.
- A command that fails is not sent again on the same connection: the status is read, and says
  whether LMS did it.
- No press leaves while the alarm rings here, on or off: the command would end the server's alarm,
  and leave only the local sound. The last press leaves when the ring stops or is snoozed. Only
  Play in standby turns the power on during the ring.
- Otherwise `power 0` leaves at once, even over a command not answered yet. When that command may
  start the music (Play, a track, a menu), it could turn the power on again after the press:
  `power 0` is sent a second time once it ends. LMS ignores it when the power is already off.
- After a command that turns the power on by itself, the status is read at once: a press just after
  it would otherwise ask again for the power on.
- While LMS is away the button works and its last press is kept, however long. Without a press, the
  power LMS then tells wins.
  - An "on" is sent as `power 1 1` when LMS comes back: the player is on, and no music starts long
    after the press.
  - An "off" also waits for the end of a snooze here, as the command would end the server's alarm.
    Pressed during a snooze with LMS there, it leaves at once.
- A touch or a notch in standby asks for an "on" without resuming, `power 1 1`: a touch never
  starts the music. It is otherwise a press like those of the button. Play pressed after it is sent
  as Play in standby is.
- The power off of a player [that nobody uses](ui.md#turn-off-when-idle) gives way to everything:
  - It is not asked while some music plays or is asked for, nor sent once an alarm rings or is
    snoozed here: the start of the alarm drops it, and the player is on.
  - Any press, touch or music asked before it leaves replaces it.
  - While LMS is away the screen goes off and the command is kept. It leaves only when LMS is back
    and says that nothing plays; when something plays it is dropped, and the player shows on.
- A `status` without `power` changes nothing.
- When LMS puts the power on, it plays again only what the power off had paused (`powerOnResume`,
  `Slim/Player/Player.pm`, 9.1.2).

What a command does with the power off, on LMS 9.1.2 (`lms_bench`,
`what_starts_the_music_in_standby`):

| Command | Alone | Sent by the app |
|---|---|---|
| `play` | power on, but the track starts again from its beginning | `power 1 1`, then `play`: the track goes on from where it was |
| `playlist index +1`, `playlist index <n>` | power on, plays | the same |
| `button jump_rew` | power on, plays the previous track; after `power 1 1` it would stay paused | the same |
| `time <s>` | moves the position; the power stays off and nothing plays | the same |
| `playlistcontrol cmd:load` (Play of a menu), also after `playlist shuffle 1` | power on, plays the new queue from its first track | the same |

`power 1 1` is `power 1` without resuming: the command that follows says what plays.
The other actions of a menu are sent as they are, and LMS decides.

The `power` command always ends an LMS alarm, even a snoozed one (`Slim/Utils/Alarm.pm`). When it
comes from the app, the ring or the snooze kept here goes on:
[alarm.md](alarm.md#physical-controls).

The power off and on of the outputs (`aude`, sent by LMS with it) asks nothing of the player: LMS
pauses or stops the stream first, and the output is then silent.

## Alarms

- The list comes from `alarms 0 100 filter:all`, then `playerpref alarmsEnabled ?` (player
  command, `_p2` in the result): only an explicit `0` means that none of the player's
  alarms rings; an empty or missing answer means on. `alarms` ignores this switch: `enabled` is
  the alarm's own state ([alarm.md](alarm.md#the-players-switch)).
- `LmsAction::AlarmTurnOn`, and `AlarmAdd` of an alarm that is on, send
  `playerpref alarmsEnabled 1` after LMS took the alarm, whatever the local copy says of the
  switch, which may have moved since. LMS does it by itself only for the first alarm of a player
  (9.1.2, `Slim/Utils/Alarm.pm`). When this second command fails, the answer is
  `AlarmsLeftOff`: the alarm is saved, and may not ring. `AlarmUpdate` and `AlarmReplace` leave
  the switch as it is. Checked on the bench by `lms_bench`.
- Volume of an alarm (LMS 9.1.2, `Slim/Control/Queries.pm`, `Slim/Control/Commands.pm`,
  `Slim/Utils/Alarm.pm`; checked on the bench by `lms_bench`):
  - `playerpref alarmDefaultVolume ?` gives the player's default (`_p2`), read with the
    alarms; `alarm defaultvolume volume:<0–100>` sets it.
  - `volume` in the `alarms` list is what the alarm rings at, its own volume or the default. No
    field tells which, and no command removes an own volume.
  - `alarm add` without `volume` follows the default; `alarm update` without `volume` leaves
    the volume as it is. The app sends `volume` only when the user changed it, otherwise a new
    time would freeze the default of the day in the alarm. An alarm whose own volume equals
    the default is shown as following it.
  - An update of an alarm LMS no longer has succeeds, but its reply has no `id`: the app takes
    every such reply as an error (`UnknownAlarm`).
- `LmsAction::AlarmReplace` puts an alarm back on the default, or finishes a replacement that
  left two alarms. It takes the alarm, the copy an earlier try left if any, the fields to
  write, and the default when it is known:
  - The alarm goes: the copy is updated, or added without one, with every field `alarms`
    returned (time, days, repeat, enabled, URL, shuffle mode). An added copy carries a volume
    only when the user chose one, else it follows the default. An updated copy may have its own
    volume from an earlier try, so it always gets one: the user's, else the value of the
    default, which it then keeps when the default moves. Then `alarm delete` of the old alarm,
    once the reply gave an id. Without a copy, the `alarms` list is read first and an alarm it
    does not have is an error (`UnknownAlarm`): LMS answers "success" to the delete of an
    unknown id, so the add would bring back an alarm deleted elsewhere.
  - The alarm stays, when the local alarm needs its id
    ([alarm.md](alarm.md#sources-of-truth)): `alarm update` with the volume the user chose, else
    the default, then `alarm delete` of the copy if there is one. The controller decides it when
    the command leaves the queue, not when it is queued.
  - When an alarm must get the value of the default and the app does not know it, nothing is
    sent and the answer is an error (`NoDefaultVolume`).
  - When the delete fails, the answer names the copy (`AlarmLeft`), to be given back with the
    next try, so that no third alarm is added.
- The alarms are read again after a failed alarm command, and after one whose session was cut
  before its answer: LMS may have applied it.
- Répéter and Arrêter during a ring send `jivealarm snooze:1` or `jivealarm stop:1` (player
  commands, as Jive does). They act on the alarm the server is ringing and do nothing without
  one. They are sent without waiting, with a 3 s timeout; a failure is logged at WARN and never
  delays the local stop. LMS ends its alarm without silencing the music, so a ring that is
  stopped also sends `stop` ([alarm.md](alarm.md#stop)).
- The `status` subscription asks `alarmData:1` (LMS 9.1.2, `Slim/Control/Queries.pm`,
  `statusQuery`). LMS pushes a status after every `alarm` notification of the player and every
  change of `alarmSnoozeSeconds`, about 1 s later. It adds:

  | Field | Value |
  |---|---|
  | `alarm_state` | `active` (rings), `snooze`, `set` (one due within 24 h), `none` |
  | `alarm_next` | epoch of the alarm due within 24 h; 0 while one rings or is snoozed |
  | `alarm_next2` | epoch of the next alarm, however far; absent without one |
  | `alarm_snooze_seconds` | snooze duration of the player, 540 by default |
  | `alarm_timeout_seconds` | after which LMS ends its alarm; not used |

  None of them names the alarm that rings. An alarm whose sound is a `cli://` command never
  goes `active`. What the local alarm does with them: [alarm.md](alarm.md#answer-given-on-the-server).
- A `cli://` alarm URL is a command, its words split at `__` (LMS 9.1.2, `Slim/Utils/Alarm.pm`,
  `sound`): LMS runs it instead of ringing, sends no notification, and sets neither power nor
  volume. An unknown command is refused, with a line at INFO only, and the alarm keeps its URL
  and its repeat. "Built-in sound" is such a URL
  ([alarm.md](alarm.md#built-in-sound-as-a-source)).
- The URL an alarm can store for a menu entry is `presetParams.favorites_url`
  (`Slim/Control/XMLBrowser.pm`), the one a favorite would keep: `db:…` for an album,
  `file://…` for a track or a saved playlist, the stream for a radio. LMS gives it only to an
  entry that plays; a folder of the music library has none. `alarm add` and `alarm update` store
  any `url` without a check.
- The alarm fixtures (`cometd_alarm_*.json`, `alarms_enabled_*.json`, `jivealarm_*.json`) are
  recorded from LMS 9.1.2; only the Cometd `clientId` was replaced by that of
  `cometd_handshake.json`.
- `alarms` gives an alarm's sound as a URL only. Its name comes from `alarm playlists <start>
  <count>` (player command, a flat `item_loop` of `category`, `title` and `url`), read by
  pages of 100, ten at most; an entry without a URL ("Use Current Playlist") is skipped. When it
  is read, and which name wins: [alarm.md](alarm.md#sources-of-truth).
  Each page is bounded like every reply, at 4 MiB (`MAX_REPLY`, `melosik-net/src/transport.rs`).
  An alarm URL longer than 4096 bytes is not kept in the local copy, with a WARN: such an alarm
  still rings, and the editor shows "Current playlist" for it. An edit that does not pick a source
  leaves `url` out, so LMS keeps the one it has: `url:0` is sent only when the current playlist is
  picked, and by `alarm add` without a source. Replacing the alarm ("Use default", which adds it
  again) reads its source from LMS first. The screen does not offer such a source
  (`MAX_ALARM_URL`, `melosik-core`).
  The fixture `alarm_playlists.json` is recorded from the bench server (LMS 9.1.2).

## Repeat and shuffle

Read off LMS 9.1.2 (`Slim/Control/Commands.pm`, `Slim/Control/Queries.pm`, `Slim/Player/Playlist.pm`)
and measured on the bench.

| Mode | `status` | Set by | Values |
|---|---|---|---|
| repeat | `playlist repeat` | `playlist repeat <n>` | 0 off, 1 the track, 2 the queue |
| shuffle | `playlist shuffle` | `playlist shuffle <n>` | 0 off, 1 by track, 2 by album |

Both are numbers, in every `status` of a known player, stopped or with an empty queue included. Only the
answer for a player that is gone lacks them.

- **The number is always sent**: without one, LMS moves to its next value, which is not the one the
  screen showed if another controller was faster.
- **`playlist shuffle` changes the queue**: every index may change (by track, the current one comes first;
  off gives the first order back), and `playlist_timestamp` moves even when the value or the order stays
  the same. `playlist repeat` changes neither.
- **A shuffle accepted and not applied**: while Random Play runs, or a plugin inhibits it, `status` keeps
  saying 0 although the command succeeds and the timestamp moves.
- **LMS may shuffle by itself**: at the end of a queue repeated and shuffled, if its preference
  `reshuffleOnRepeat` is set. The new timestamp tells it.
- **Sync group**: the modes are those of the group. A mode set from one member is read back on every
  member, and LMS pushes it to each of them, about 500 ms after the command on the bench.

**Radio or track.** `duration` is 0 or absent for a stream without an end. A remote track, whose id is
negative, has one as soon as LMS knows it. The rule is `Track::is_live` (`melosik-core/src/lms.rs`), the
one LMS uses for an Internet radio. Fixtures: `status_*.json`.

## Radios: ICY metadata and dropped streams

Read off LMS 9.1.2 (`Slim/Player/Squeezebox2.pm`, `Slim/Player/Protocols/HTTP.pm`,
`Slim/Player/StreamingController.pm`) and squeezelite 1.9.x (`stream.c`, `slimproto.c`), then
measured on the bench.

- Who asks for metadata: on `strm 's'` with autostart `'2'` or `'3'` (direct stream), the
  HTTP request LMS hands the player asks for `Icy-MetaData: 1`; the player parses the
  response headers itself. LMS then sends `cont` with the metaint it found in the `RESP`
  headers, or 0.
  A direct stream reads no body before `cont`, as in squeezelite. Melosik then takes
  `icy-metaint` from the response headers when present, otherwise the value of `cont`;
  without either the body passes through untouched. In a proxied stream (autostart
  `'0'`/`'1'`) LMS takes the metadata out itself.
- De-interleaving: after every `metaint` audio bytes come a length byte `L` and `16·L`
  bytes (at most 4080). `L = 0` means "unchanged". Only audio bytes reach the buffer and
  count in `STAT` bytes received; a block may be split anywhere across reads.
- `META`: each non-empty block is sent to LMS as is (NUL padding included); LMS reads
  `StreamTitle='…';` and shows it as artist and title in `status`. squeezelite sends every
  non-empty block, even a repeated one; Melosik sends a title once until it changes or a new
  stream starts, which LMS shows the same way.
- Dropped connection: squeezelite sends `DSCO 0` at body EOF, plays out its buffer and sends
  `STMd` when the decoder runs dry. LMS (`_RetryOrNext`) then requests the same remote stream
  again if it has played for more than 10 s, with growing delays up to 300 s. The player never
  reconnects on its own. Melosik does the same: the bench cuts the radio after about 16 s,
  and both players are asked for the stream again within the bench's timing precision
  (15.7 to 15.9 s for both, from the `playlist play`) and play on.
- Missing `cont`: a direct stream reads no body and does not start playing before `cont`,
  even when the response headers already gave the metaint, so a radio queued behind a
  playing track is not heard before it. squeezelite waits for it forever; Melosik waits at
  most 10 s (`CONT_TIMEOUT`) on both paths, then closes with `DSCO 4` (timeout). Nothing of
  the radio is playing yet, so LMS failing the stream is the honest outcome.
- Silent connection: a radio that stops sending while keeping its connection open starves the
  player, which sends `STMo`; LMS (`Player.pm`, `rebuffer`) then shows the player as
  rebuffering and, after 30 s without recovery, restarts the stream itself with a new GET.
  squeezelite has no read limit and relies on that. Melosik also gives up a body read that
  gets no byte for 30 s (`BODY_SILENCE`) and closes with `DSCO 0`, as if the server had
  closed: by then LMS is usually in its buffering state, where `DSCO 4` makes it stop
  (`failedDirectStream`) but `DSCO 0` leads it to request the radio again. A full ring is not
  read, so a long pause never counts as silence. On the bench the radio goes quiet about 16 s
  after the play and closes 60 s later: LMS asks Melosik for it again at 45.7 s and the
  reference at 52.2 s, and both play on. With `DSCO 4` Melosik got no new GET in 150 s.
- Stream dropped by the player: the engine closes it and the player sends `DSCO 1`, which LMS
  takes for a failed stream: it starts the next track. This is not wanted when an alarm drops a
  stream, at the end of a ring with another server or when the player changes server during a
  ring: `PlayerCommand::Discard` drops it as `Stop` does, without any `DSCO`
  ([alarm.md](alarm.md#the-usual-server)).
- An endless stream sends no `STMd` while it is alive ([audio.md](audio.md#endless-streams)).
- Bench: `bin/test <wt> lms_bench` plays a paced MP3 radio with titles and a cut to both
  players. LMS shows the title for both within 0.3 s; Melosik's capture repeats the source
  loop exactly over 10 s, so no metadata byte reached its decoder.

## Group sync

A touch on a device that is off, member of a group that plays, makes it join the music: LMS restarts
the group when one of its members becomes active, and the `noplay` of `power 1 1` does not prevent it
(read in `Slim/Player/StreamingController.pm`, not tried on the bench).

LMS keeps the members of a sync group together by timing their commands; the player only
executes them and reports where it is. Fields read off squeezelite 1.9.9 (`slimproto.c`,
`output.c`) and `melosik-slimproto`; Melosik does the same unless stated.

- Jiffies: a monotonic clock in ms since the player started, a `u32` that wraps after about
  49.7 days. `STAT` carries it with every status, and `STMt` echoes the server timestamp of
  `strm 't'`, so LMS can relate its clock to the player's.
- `strm 'u'` (unpause): the 4-byte `replay_gain` field is the jiffies at which the first frame
  must be heard; 0 is at once. The target is compared as a signed distance: a target behind
  the clock, or more than 10 s ahead (`START_AHEAD_MS`, squeezelite's limit), starts at once,
  so a late command never waits a wrap-around. `STMr` is sent as for an untimed unpause.
  Melosik writes silence first, as many frames as the target is ahead minus the output delay and
  `audio.output_delay_ms`.
- `strm 'p'` (pause) with `replay_gain` = N ms, N > 0: N ms of silence, then play on. No
  `STMp`, and LMS awaits none. N = 0 is the normal pause, answered with `STMp`. A timed pause
  sent to a paused player resumes it after the silence.
- `strm 'a'` (skip ahead) with `replay_gain` = N ms: the next N ms of the track are dropped
  and counted as played. Nothing is sent back.
- A timed pause or skip longer than 10 s is bounded to 10 s, with a warning: LMS corrects a
  member by at most 10 s (`MAX_DEVIATION_ADJUST` in `Slim/Player/StreamingController.pm`), so
  a longer one is a bad command, and unbounded it would silence the player or drain its stream
  for as long as it says.
- Each `strm` `u`, `p` or `a` replaces the wait, silence or skip still pending, as in
  squeezelite: a resume ends a timed pause, a skip ends it too, and two timed pauses in a row
  do not add up.
- `STAT` elapsed (`elapsed_seconds`, `elapsed_milliseconds`): the frames of the track heard, that is
  written minus the output delay (`delay_frames` of the output adapter, plus
  [`audio.output_delay_ms`](audio.md#output-delay)), without the silence written
  for a timed start or pause, and with the skipped frames once the point where they were dropped is
  heard. It never goes back within a track, so a delay that grows does not move it backwards. While
  the frame heard is audio of this track, the time since the last chunk is added, as squeezelite
  does, up to the end of this track's audio already in the output: a stalled engine or a stuck write
  stops it there instead of running it on and sending it back at the next chunk. It goes on over the
  audio still heard after a pause, silence, a skip or the alarm sound, so the `STMp` of a pause,
  built before the engine stops, is never ahead of the `STAT`s after it; it stands still once
  silence, a skip, the alarm sound or the end of the previous track is heard, or while a growing
  output delay holds the position at its floor. A chunk that lands below what a `STAT` already sent,
  because the output drained slower than the clock (a slow crystal, a delay read by period, alarm
  frames written behind the stream), holds it there until the audio catches up, then runs on from
  there. An alarm sound in another format than the stream closes the output: the stream audio still
  buffered there is lost although elapsed already counted it, and elapsed goes on from there without
  going back. A chunk whose output delay cannot be read (ALSA around an xrun) leaves it where it
  was: taken as 0, the delay would count the whole output as heard. The position and the
  time it was taken are stored as one word, so a `STAT` never pairs the position of one chunk with
  the time of another.
- `serv`: after the 4-byte address, a payload of exactly 10 ASCII letters or digits is the
  sync group id; the player gives it back in the capabilities of the one `HELO` that follows,
  as `,SyncgroupID=<id>`, so that the new server puts it back in its group, then forgets it
  as squeezelite does: a later reconnect does not rejoin a group left meanwhile. An empty
  payload leaves the group; any other is ignored with a warning, since it is copied into the
  capabilities.
- The timed commands are turned into frames on the audio thread once the output is open, at
  its rate and net of its delay; nothing waits there.
- Drift: an output whose crystal runs off the system clock reports the frames it has played, net of
  its delay, so LMS sees the drift and corrects it. A host test
  (`melosik-player/src/tests/sync_drift.rs`) plays a member 1 % and 0.1 % fast or slow for three
  minutes, with an output delay that varies: each `STAT` stays within 2 ms of the frame heard (a
  delay read by period adds up to one period), plus the drift since the last chunk written, since
  the player only has the system clock between two chunks; past a silence or a skip heard between
  two chunks, it waits at that point for the next chunk. LMS checks every 0.95 s and corrects a
  member off by at least max(10 ms, `minSyncAdjust`): its timed pauses and skips move it by the
  correction asked, once, and a pause with a timed resume keeps it on the frames played. The drift
  of a real output is not measured yet.
- `AccuratePlayPoints=1` in the `HELO` capabilities, as squeezelite sends it. Without it LMS
  (`Slim/Player/SqueezePlay.pm:280`) only publishes a play point once 8 `STAT`s in a row agree
  within 15 ms (`Slim/Networking/Slimproto.pm:865-877`, `Slim/Player/Player.pm:998-1028`): on the
  bench it had none for Melosik for 8 to 10 s after a resume or a play delay change, and made no
  check meanwhile. With it, `SqueezePlay::playPoint` (`SqueezePlay.pm:282-288`) calls
  `Squeezebox2::playPoint` (`Slim/Player/Squeezebox2.pm:1072-1091`), which takes the jiffies and
  elapsed of the last `STAT` alone (`Slimproto.pm:881-884`): the status time is the jiffies on
  LMS's clock (`Player.pm:987-996`, the epoch tracked from each `STAT`'s arrival,
  `Player.pm:932-985`), the apparent start is that time minus elapsed, and an elapsed of 0 gives
  no play point. Its readers act on that one `STAT`: `_CheckSync`
  (`Slim/Player/StreamingController.pm:485-560`) compares the apparent starts plus `playDelay`
  and moves the members behind the most advanced one, and `_Resume` (same file, 1620-1655)
  delays a member's start by its elapsed minus the position paused at. The player therefore
  commits to two things in every `STAT`: jiffies read when it is sent, and elapsed equal to the
  audio heard at those jiffies. Melosik takes both at one instant (`Session::stat`), and elapsed
  is the frames heard (above): it runs on over the audio still in the output after a pause and
  holds once it is heard, holds during a timed start, jumps over a skip once it is heard, stops
  at the end of the audio written when the engine or the output stalls, holds while the alarm
  sounds, and does not move when there is no output, since nothing is written. A write whose
  delay cannot be read leaves elapsed where it was rather than count the whole output as heard.
  Host tests: `sync_pause.rs` (each `STAT` and the `STMp` across a pause and a resume, timed or
  not, against the frames heard; the failed delay read), with `sync_elapsed.rs`,
  `sync_edges.rs` and `sync_drift.rs` for the stall, skip, alarm and drift cases.
- Offset between two members, measured on stamped captures against the reference squeezelite ([group
  offset](tests.md#group-offset)): Melosik plays 0.2 to 2.2 ms ahead at the start of a group, under
  the 6 ms threshold. A group resume restarts both members at the same time, and Melosik about
  45 ms ahead; LMS corrects it at its first check, 2.3 s after the resume, and it then plays
  within 1 ms. Why it restarts ahead and squeezelite does not is not settled: the lead is how
  each counts the audio still in its output at the pause, not yet measured on the board. A play
  delay of 50 ms set on Melosik makes LMS skip it 50 ms ahead 1.6 s later; set back to 0, the
  reference skips the same amount. LMS corrects no offset under max(10 ms, `minSyncAdjust`),
  so that floor bounds what a check can fix. `minSyncAdjust` defaults to 10 ms for Melosik and
  squeezelite in LMS 9.1.2: `Slim/Player/Squeezebox2.pm:50` overrides the 30 ms of
  `Slim/Player/Player.pm:68`, and `Slim/Player/SqueezePlay.pm` inherits from Squeezebox2. The
  pref ranges from 5 to 1000 ms (`Slim/Utils/Prefs.pm:327`). Bench: `bin/test <wt> lms_bench`, long run `bin/test <wt> lms_long`;
  the group is undone even when a test fails.

## Stream formats

The player's HELO lists `alc,aac,ogg,flc,mp3,pcm` after `Model`, `ModelName` and
`MaxSampleRate`, and `strm` names the format of each stream with one letter: `f`, `m`, `p`,
`a` (AAC and HE-AAC, in MP4 or ADTS), `l` (ALAC in MP4) and `o` (Vorbis in Ogg). Any other letter
answers `STMf` then `STMn`, and no stream is opened. LMS sends a file as is when its format
is listed and transcodes it otherwise, so a file in a format missing from the list still
plays if the server has a converter for it. The order matters: LMS prefers the capability
named like the file type, and otherwise takes the first listed format it has a rule for. An
AAC file in MP4 has type `mp4`, which matches no capability, so `aac` comes before `flc`;
with `flc` first, LMS 9.1.2 transcodes it to FLAC. Its `convert.conf` has no rule from
another type to `alc`, `aac` or `ogg`, except `sls aac`: an `sls` file is now sent as `aac`
instead of `flc`. The other types still go to `flc` first. What each
format decodes, and the MP4 files LMS transcodes anyway: [audio.md](audio.md#formats).

- Bench: `bin/test <wt> lms_bench` plays the AAC (MP4 and ADTS), HE-AAC (MP4), ALAC and Vorbis
  fixtures
  through LMS, one request each. The player's log shows each one opened as sent, in its own
  container, and the capture holds each track's 440 Hz / 660 Hz sine, at its level and
  length. Queued in one playlist, these quarter-second tracks are too short for LMS to send
  the next stream before the output drains: the player starves between them and LMS fades
  the volume back in, so gapless playback is checked on longer tracks only. This starvation
  is not measured against the reference squeezelite.

## Tests

- On the host, without a board: LMS in a container (`lmscommunity/lyrionmusicserver:9.1.2`, pinned
  by digest, run as the caller's uid) and a small generated library of tagged FLAC files as a
  fixture. A connected player is needed: until SQ-29, a reference squeezelite with null output;
  afterwards, the app's player, with squeezelite remaining for sync tests.
- Contract tests: JSON responses recorded from this server and replayed, so the unit tests do
  not depend on the container.
- Browse: `melosik/tests/browse.rs` drives the Browse model with the recorded home, albums,
  tracks and radios replies; the bench pages the albums level by `MENU_PAGE`, measures the
  largest reply ([Page size](#page-size)) and plays an album from its entry.
- On the board: manual protocol (play, pause, volume, a plugin menu, network loss and return),
  described in the task file.
