# LMS controller

The app plays both roles of SqueezePlay on the Squeezebox Radio (D-17):

- **player**, which speaks SlimProto to the server and plays the stream ([audio.md](audio.md));
- **controller**, which drives that player through Lyrion Music Server (LMS, formerly Logitech
  Media Server) over JSON-RPC and Cometd. This document describes that role.

The controller does not command the local player directly: it goes through the server, which
is authoritative for playback state, the queue, the volume and the alarms. The only exception
is the local alarm sound when the server does not answer ([alarm.md](alarm.md)).

The commands and formats below are to be checked against the CLI documentation that LMS serves
itself (Help > Technical Information > Command Line Interface, path `/html/docs/cli-api.html`,
to be checked) and against a real server in a container.

## Transport

- **JSON-RPC**: `POST http://<server>:9000/jsonrpc.js`, body
  `{"id":1,"method":"slim.request","params":["<playerid>",["<cmd>","<arg>",…]]}`. The result
  is the `result` object. The playerid is `""` or `"-"` for a server command (to be checked).
- **Cometd** (Bayeux long polling) on `/cometd`: handshake, connect, then subscriptions
  through the `/slim/subscribe` channel. This is how the Radio received the player state
  without polling the server in a loop (to be checked in the SqueezePlay and LMS code).
- No maintained Cometd library is picked: a minimal client (handshake, connect, subscribe,
  reconnect) is to be written and tested against the container.

## Server discovery

- Proposed: the app discovers servers by UDP broadcast on port 3483 (reply with the name and
  the HTTP port, format to be checked), offers the choice in the settings and saves it in the
  changeable settings. A command-line option or the config can force it.
- The player and the controller use the same server: there is no squeezelite left to pass the
  address to.

## Player identity

- The LMS playerid is the MAC address that the built-in player announces to the server. It
  must not change between Ethernet and Wi-Fi. Both routes are kept: set by the config or
  `-m`, otherwise drawn at the first start and kept in `identity.toml`
  ([architecture.md](architecture.md#persistent-data)).
- The player name comes from the config or `-n`, and a rename from LMS persists in
  `identity.toml`.
- The controller uses this same identifier in every command: it always targets the local
  player.

## SlimBrowse menus

The menus come from the server, as on the Radio: plugins (radios, Qobuz, Spotify…) appear
without specific code.

- Home menu: `menu` command with `direct:1` (to be checked). Each entry carries its actions
  (`go`, `play`, `add`…) with the command and the parameters to send; an entry can refer to
  the base actions of its parent.
- The client follows these actions without knowing the plugins. It hard-codes only access to
  the alarms, the settings and the queue.
- Long lists: pagination by `<start> <count>`, loaded on scroll.
- Cover art: `/music/<coverid>/cover.jpg`, with a server-side resize suffix
  (`cover_<W>x<H>_o`, to be checked) so as not to decode large images on the board. The
  requested size follows the UI scale ([ui.md](ui.md)). External plugin images: through the
  LMS image proxy (`/imageproxy/…`, to be checked).

## Commands per screen (to be checked)

| Screen | Commands |
|---|---|
| Clock | player `status` (mode, current title); `alarms` for the next alarm |
| Now playing | `status` subscription; `pause`, `play`, `playlist index +1` / `-1`, `time` |
| Volume | `mixer volume +N` / `-N` at each notch; value received through the subscription |
| Browse | `menu`, then the actions of the SlimBrowse entries |
| Queue | `status <start> <count>` with the title, artist and cover art tags; `playlist index <n>` |
| Alarms | `alarms`, `alarm add`, `alarm update id:<id>`, `alarm delete id:<id>`; player alarm preferences |
| Settings | `serverstatus`, `players`, `playerpref`, player rename |

The tags requested in `status` must stay short: each useless field costs network and CPU in
JSON decoding.

## Expected behavior

- At start: show the clock without waiting for the server, then connect.
- Server unreachable: SPEC states (full-screen "Réessayer", or a banner if the screen is
  full). Reconnect with a growing, capped delay.
- After a Cometd reconnect, resubscribe and reread the full state: events may have been lost.
- The alarms read from the server are copied to the local alarm ([alarm.md](alarm.md)).

## Tests

- On the host, without a board: LMS in a container (community image, exact name to be checked,
  for example `lmscommunity/lyrionmusicserver`) and a small library of free files as a
  fixture. A connected player is needed: until SQ-20, a reference squeezelite with null
  output; afterwards, the app's player, with squeezelite remaining for sync tests.
- Contract tests: JSON responses recorded from this server and replayed, so the unit tests do
  not depend on the container.
- On the board: manual protocol (play, pause, volume, a plugin menu, network loss and return),
  described in the task file.
