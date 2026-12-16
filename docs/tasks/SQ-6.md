---
id: SQ-6
feature: prototype-a
repos: [melosik]
branch: sq-6-lms-client
base: main
depends: [SQ-25]
agent: implementer
complexity: high
review: [reviewer]
skills: [lms-client, rust-app, docker-builds]
mutation: true
status: todo
---

# SQ-6 — LMS client without UI

## Context
The app is both the player and the controller, like the Squeezebox Radio (D-17). On the
controller side, it drives its own player through LMS. The client has three parts:

- real-time state, received by Cometd;
- commands, sent as JSON-RPC;
- menus, provided by the server (SlimBrowse). Qobuz, Spotify or radio plugins thus appear
  without specific code.

This task delivers the client alone, without UI: the `melosik-lms` crate, its sockets in
`melosik-net`, testable on the host against a real LMS in a container. The built-in player comes with SQ-20. Until then, the
benchmark uses a reference squeezelite, for tests only.

## Contract
- Protocols, requests used, menu format: `../software/lms.md`.
- Client boundaries, thread model, API exposed to the UI, crates:
  `../software/architecture.md` (fixed by SQ-1).

In brief:

- JSON-RPC: `POST /jsonrpc.js`, method `slim.request`, with the player identifier and the
  command as parameters.
- Cometd: `/cometd` endpoint, subscriptions through `/slim/subscribe`, in the SqueezePlay
  format.
- Player identifier: the MAC address announced by the built-in player. It is read from the
  config (D-15). The client receives it at construction and does not compute it.
- Files: the crate skeletons and module split come from SQ-25
  (`../archive/tasks/SQ-25.md`). This task edits `melosik-lms`, `core/src/lms.rs`, its own modules of `melosik-net` and `melosik-testkit`,
  the Dockerfile and `bin/lib` for the bench; not `melosik-config` nor the binary (SQ-22).

## Work
1. Find the server by UDP discovery on port 3483 (SqueezePlay format), or by the address given
   in the config or as a command-line option.
2. Handle the Cometd session:
   - handshake, then connect with long polling;
   - subscriptions to `serverstatus` and to the local player's status;
   - resubscription after a disconnection, with an increasing delay.
3. Send the JSON-RPC commands:
   - play, pause, next, previous;
   - volume and position;
   - queue: play, move, remove;
   - alarms (list, create, modify, delete), which SQ-8 will use.
4. Browse SlimBrowse:
   - the player's menu request;
   - `go`, `do`, `play`, `add`, `more` actions, with merging of the base actions;
   - pagination and search by input;
   - a neutral data model, exposed to the UI.
5. Download cover art at the size requested from the server, off the calling thread, with a
   cache in the data folder (`/data` on the board, `$XDG_DATA_HOME` on a desktop).
6. Make the whole public API asynchronous (messages or callbacks): no method blocks the
   caller.
7. Add the public API of `melosik-testkit` (LMS bench, reference squeezelite, `FakeClock`)
   to `../software/architecture.md`, section "Public API".
8. Set up the test bench, whose containers carry a task label. Its integration tests are
   `#[ignore]` and run by `bin/verify` with `--ignored` (`../software/tests.md`); SQ-20 reuses
   it:
   - LMS in a container (image `lmscommunity/lyrionmusicserver`);
   - a reference squeezelite with null output, MAC set by the test, until SQ-20 provides the
     built-in player; it never goes into the image;
   - a small library of generated and tagged FLAC files.

## Out of scope
- The SlimProto player (SQ-20), the UI (SQ-7) and the local alarm (SQ-8).
- Several players, group synchronization, mysqueezebox accounts.

## Done criteria
- Two series of tests: unit tests on recorded responses, run by `bin/test`, and integration
  tests against the LMS in a container, run by `bin/verify`. The containers are then cleaned
  up by label.
- Each invariant below is covered by at least one named test.
- The crate's coverage reaches the threshold fixed by SQ-1; `bin/verify` passes the mutants.
- `bin/build` compiles the client for the host, aarch64 and armv7 hard-float.

## Expected tests
- Unit:
  - decoding of `status` and `menu` responses;
  - merging of SlimBrowse actions;
  - matching of request identifiers;
  - computation of reconnection delays;
  - player identifier received at construction and sent with every command (MAC parsing is
    tested by SQ-25).
- Integration:
  - connection;
  - playing a file;
  - volume change received by Cometd;
  - LMS restarted with `docker restart`, then recovery;
  - non-empty root menu.
- Commands: `bin/test .wt/SQ-6-melosik`, or
  `bin/test .wt/SQ-6-melosik <test>` for a single test.

## Invariants to protect
1. After the Cometd connection is cut (server restarted, or network cut then restored), the
   client resubscribes. The published state becomes the server's state again without any
   action from the caller.
2. Every command targets the local player, identified by the configured MAC. None goes to
   another player. None goes out without an identifier when the command requires one.
3. No call of the public API blocks: network I/O runs off the calling thread.
4. A response that arrives after its request was cancelled or replaced, for example during
   fast navigation in the menus, does not change the current state.
5. An unknown or malformed SlimBrowse entry is ignored and logged. The client does not stop.
6. Reconnection delays grow up to a ceiling, and restart from zero after a success.

## References
- `../software/lms.md`, `../software/architecture.md`, `../DECISIONS.md` (D-15, D-17, D-18)
- Skills `lms-client`, `rust-app`
- LMS CLI documentation, served by the server: Help, then Technical Information
- Docker image: `lmscommunity/lyrionmusicserver`
