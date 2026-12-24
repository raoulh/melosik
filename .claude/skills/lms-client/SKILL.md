---
name: lms-client
description: Use to write, review or test the LMS part of the Melosik app, player and controller (SlimProto, streaming, JSON-RPC, Cometd, SlimBrowse menus, cover art, alarms, player identity, discovery, test LMS in a container, reference squeezelite).
---

# LMS player and controller: rules and pitfalls

Principle: the app replaces squeezelite and Jive (D-17). It is a **player** (SlimProto) and a
**controller** (JSON-RPC, Cometd), like SqueezePlay on the Radio. Everything is proven on the
host, against a real LMS in a container and with recorded exchanges; the board is not needed.

References: [lms.md](../../../docs/software/lms.md), [audio.md](../../../docs/software/audio.md),
[architecture.md](../../../docs/software/architecture.md). Every command, tag or message
used is checked against a source before it is coded, never from memory:
- controller: the CLI doc served by LMS (`/html/docs/cli-api.html`, path to be checked);
- player: `Slim/Networking/Slimproto.pm` in the LMS sources (server side) and `slimproto.c`
  in those of squeezelite (player side). The version read is noted in the PR.

## Two protocols, two roles

| | Player (SQ-20, SQ-21) | Controller (SQ-6) |
|---|---|---|
| Protocol | SlimProto, TCP 3483, binary | JSON-RPC and Cometd, HTTP 9000 |
| Data | audio stream over HTTP, requested by the server | menus, state, cover art, alarms |
| Crates | `melosik-slimproto`, `melosik-player` | `melosik-lms` |

- The controller never drives the local player directly: it goes through LMS, which drives
  the player by SlimProto. The only exception is the local fallback alarm sound (rust-app
  skill).
- The two roles share the discovered server and the playerid; they do not share a connection.

## SlimProto (player)

- Message encoding lives in a crate without input/output: bytes in, typed messages out, and
  the reverse. Tests with recorded frames against the container.
- Names, fields, sizes and byte order: read off `Slimproto.pm` and `slimproto.c`, with one
  test per message. A field whose meaning is uncertain is marked "to be checked".
- The SlimProto connection, the HTTP stream and the audio thread are separate: a slow server
  never blocks the ALSA output, and the buffer absorbs network jitter.
- Connection loss: reconnect with a growing, capped delay; what happens to the current
  playback follows squeezelite, checked by a test.

## Controller: transport and Cometd

- JSON-RPC: `POST /jsonrpc.js`, method `slim.request`, `params: [playerid, [command, …]]`.
  A command error does not always raise an HTTP error: check the shape of the `result`.
- Cometd on `/cometd`, long polling: handshake, connect, subscriptions via
  `/slim/subscribe`. No maintained Cometd client to pick up: a minimal client, tested.
- After a new handshake, the `clientId` changes and the subscriptions are lost: resubscribe,
  then reread the full state. Events were missed.
- A `status` subscription returns the full state on every change: compare before pushing to
  the UI. Unsubscribe cleanly on close.
- Short timeout on every request; no network request on the UI thread.

## SlimBrowse and cover art

- Server menus (`menu` with `direct:1`, to be checked). The client runs the actions of each
  entry (`go`, `play`, `add`…), including those inherited from the parent through `base`. No
  plugin hard-coded. Test with at least one radio plugin in addition to the local library.
- Pagination `<start> <count>` on scroll; never a whole list.
- Cover art resized on the server side (resize suffix, to be checked) to the UI sizes at the
  current scale; plugin images through the LMS image proxy (to be checked). No cover art:
  the `.cover.none` state of the SPEC, not an error.

## Identity and discovery

- The playerid is the MAC announced by the built-in player. Set by the config or an option,
  or derived at first start and then kept: SQ-1 decides. Never guessed from the active
  network interface at each launch, otherwise LMS sees a new player.
- The name comes from the config and can change from LMS: read it, keep it, do not freeze it.
- Discovery: UDP broadcast on port 3483, response format to be checked in `Slimproto.pm` or
  the LMS discovery module. An option can force the server.

## Alarms and volume

- `alarms`, `alarm add|update|delete` and the player's alarm preferences, to be checked on
  the test server. Every change received is copied to the local alarm
  ([alarm.md](../../../docs/software/alarm.md)).
- The knob computes the volume and sends an absolute `mixer volume <n>`
  (`melosik/src/knob.rs`): one command at a time, only the latest value waiting behind it.
  While it turns the display follows the knob, at rest the value LMS reports. The gain
  received by SlimProto is applied by the player.

## Tests

- LMS in a container (community image, exact name to be checked, for example
  `lmscommunity/lyrionmusicserver`), with `-u uid:gid`, data in `scratch/<ID>/`, a small
  library of free files as fixture. Container stopped by its id, never by image.
- A player must exist: reference squeezelite with null output until SQ-20 is merged, then the
  app's player to a file output. squeezelite stays the reference to compare behavior and
  sync, never a dependency of the image.
- Recorded exchanges (JSON, SlimProto frames) replayed by the unit tests, without a container.
- Mandatory cases: server absent at startup, server that disappears then comes back, partial
  response from a plugin, empty list, missing cover art, non-ASCII characters, stream that
  stops.
