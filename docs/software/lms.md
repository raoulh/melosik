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
  once and on every change; `serverstatus … subscribe:60` gives the server version.
- No maintained Cometd library is picked: `melosik-lms` has a minimal client (handshake,
  connect, subscribe, reconnect). The [LMS bench](tests.md#lms-bench) proves it against LMS
  9.1.2: connection, state and volume events, and reconnection after an LMS restart.

## Server discovery

- Proposed: the app discovers servers by UDP broadcast on port 3483, offers the choice in the
  settings and saves it in the changeable settings. A command-line option or the config can
  force it. Request: `e` followed by TLVs (4-byte tag, 1-byte length, value), here `NAME`,
  `IPAD`, `JSON` (HTTP port), `VERS`, `UUID` with length 0; reply: `E` followed by the same
  TLVs filled. An empty `IPAD` means the sender's address.
- The player and the controller use the same server: there is no squeezelite left to pass the
  address to.

## Player identity

- The LMS playerid is the MAC address that the built-in player announces to the server. It
  must not change between Ethernet and Wi-Fi. Both routes are kept: set by the config or
  `-m`, otherwise drawn at the first start and kept in `identity.toml`
  ([architecture.md](architecture.md#persistent-data)).
- The player name, first found wins: `-n`, a rename from LMS (saved in `identity.toml` at
  once), `player.name`, the host name, `Melosik`.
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
- Long lists: pagination by `<start> <count>`, loaded on scroll.
- Cover art: `/music/<coverid>/cover_<W>x<H>_m`, resized by the server (`_m`: fit inside,
  keep the ratio) so as not to decode large images on the board. The requested size follows
  the UI scale ([ui.md](ui.md)). External plugin images: `/imageproxy/<url-encoded
  url>/image_<W>x<H>_m`; server icons: the suffix `_<W>x<H>_m` before the extension.

## Commands per screen

| Screen | Commands |
|---|---|
| Clock | player `status` (mode, current title); `alarms` for the next alarm |
| Now playing | `status` subscription; `pause 1`, `play`, `playlist index +1`, `button jump_rew`, `time` |
| Volume | `mixer volume +N` / `-N` at each notch; value received through the subscription |
| Browse | `menu`, then the actions of the SlimBrowse entries |
| Queue | `status <start> <count>` with the title, artist and cover art tags; `playlist index <n>` |
| Alarms | `alarms`, `alarm add`, `alarm update id:<id>`, `alarm delete id:<id>`; player alarm preferences |
| Settings (to be checked) | `serverstatus`, `players`, `playerpref`, player rename |

The tags requested in `status` must stay short: each useless field costs network and CPU in
JSON decoding.

## Expected behavior

- At start: show the clock without waiting for the server, then connect.
- Server unreachable: SPEC states (full-screen "Réessayer", or a banner if the screen is
  full). Reconnect with a growing, capped delay.
- After a Cometd reconnect, resubscribe and reread the full state: events may have been lost.
- The alarms read from the server are copied to the local alarm ([alarm.md](alarm.md)).

## Alarms

- The list comes from `alarms 0 100 filter:all`, then `playerpref alarmsEnabled ?` (player
  command, `_p2` in the result): only an explicit `0` disables all the player's alarms; an
  empty or missing answer leaves them as they are.
- Répéter and Arrêter during a ring send `jivealarm snooze:1` or `jivealarm stop:1` (player
  commands, as Jive does). They act on the alarm the server is ringing and do nothing without
  one. They are sent without waiting, with a 3 s timeout; a failure is logged at WARN and never
  delays the local stop.
- The fixtures `alarms_enabled_*.json` and `jivealarm_stop.json` are shaped from the LMS
  source, not recorded from the bench server yet.

## Tests

- On the host, without a board: LMS in a container
  (`lmscommunity/lyrionmusicserver:9.1.2`, pinned by digest, run as the caller's uid) and a
  small generated library of tagged FLAC files as a fixture. A connected player is needed: until SQ-29, a reference squeezelite with null
  output; afterwards, the app's player, with squeezelite remaining for sync tests.
- Contract tests: JSON responses recorded from this server and replayed, so the unit tests do
  not depend on the container.
- On the board: manual protocol (play, pause, volume, a plugin menu, network loss and return),
  described in the task file.
