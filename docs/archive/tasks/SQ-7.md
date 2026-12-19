---
id: SQ-7
feature: prototype-a
repos: [melosik]
branch: sq-7-ui-clock-playback
base: main
depends: [SQ-3, SQ-6, SQ-22]
agent: implementer
complexity: high
review: [reviewer, ui-reviewer]
skills: [slint-ui, rust-app]
mutation: false
status: done
---

# SQ-7 — UI: Clock and Now Playing

## Context
This task writes the first real screens: the Clock and Now Playing, conforming to the SPEC,
and the volume banner. They are wired to the LMS client (SQ-6). The 58 screens of the mockup
are in `current.html`. The SQ-3 benchmark showed what software rendering allows on the board,
and which font strategy holds up with a computed scale.

The UI must adapt to the screen size (D-16). 720×720 is the only mocked-up layout. This task
therefore sets up the token scale, the layout choice and a fallback, so that the strip layout
of enclosure B can be added later without touching the models.

## Split (2026-12-19)
The task did not fit in one run. It keeps what lives in `melosik-ui`, rendered off-screen and
checked by `bin/test`:
- point 1;
- the layout and scale computation of point 2;
- points 3 and 4;
- the slide of point 5;
- the blur pipeline of point 6;
- the banner of point 7, driven by `UiUpdate`;
- point 9.

The binary keeps its inline window until the rest lands:
- SQ-47 puts `melosik-ui` in the binary. It covers the rest of points 2, 5, 6 and 7, then
  points 8 and 11, the next-alarm card and the on-board protocol.
- SQ-48 wires the LMS controller and the covers: point 10 and the DNS lookup.

## Contract
Excerpts from `../design/ui/SPEC.md` (complete: sections 1 to 5).

Decisions:

- D3-B Clock: time and date large and centered, and two cards (next alarm, now playing).
- D1-B Now Playing: cover art on the left, title, artist and album on the right, progress,
  three buttons.
- D5 Progress: waveform (D5-A), falling back to a simple bar (D5-B). The source of the
  waveform is not decided. So D5-B first, and D5-A only if waveform data is available.
- D6-A Volume: opaque banner at the bottom.

Tokens, for 720×720:

- touch targets of 88 px;
- text: body 28 px, artist 32 px, title 36 px, clock 200 px, Cantarell font;
- background: blurred and darkened cover art, precomputed.

States:

- loading, with skeletons;
- nothing playing;
- cover art missing;
- LMS unreachable, full screen;
- network down, as a banner;
- long texts: two lines, then ellipsis.

Adaptation: `../software/architecture.md`, section "Adaptable UI (D-16)". The tokens are
multiplied by the scale; the layout is chosen by the width/height ratio.

Reference screens: Clock and Now Playing sections of `../design/ui/current.html`. Tokens:
`../design/ui/kit/kit.css`.

## Work
1. Translate the kit's tokens and components into Slint, in a single theme file. The tokens
   are multiplied there by the scale computed at launch (rule fixed by SQ-1). No size in
   pixels outside the theme.
2. Layout selection by width/height ratio: the square layout of the SPEC is implemented; any
   other format falls back to the centered square. On a desktop, resizing the window picks the
   layout again. The models do not know the size.
3. Clock screen and its states: day, no alarm or playback, LMS unreachable, network down.
4. Now Playing screen and its states from the SPEC. The texts are extracted for translation:
   English by default, complete French translation (D-29).
5. Navigation between Clock and Now Playing by full-page slide. The header gives access to the
   menu; the menu screen stays empty in this task.
6. Background: blur and darkening computed once per track off the UI thread, then displayed
   as a fixed image.
7. Volume banner: it appears when the volume changes, in LMS or by a local command, then
   disappears after a delay. Local commands come from the hardware layer (SQ-22):
   keyboard on a desktop, evdev or GPIO on the board depending on the config. They reach
   the UI as a `UiUpdate` through the io thread: `melosik-ui` depends only on `melosik-core`.
8. Backend chosen at launch (config or `SLINT_BACKEND`): winit on a desktop, linuxkms on the
   board. The same binary runs on both.
9. Capture mode: render a given state to PNG, at a given size, off-screen, with simulated
   data, for ui-reviewer and CI. If the `bin/` contract does not say where to put these
   captures, raise it as `[outillage]`, with a proposal in `docs/PROPOSALS.md`.
10. Wire the LMS controller of SQ-6 into the binary and the screens:
    - the Cometd transport gets a timeout above the server's 60 s long-poll hold; commands
      keep a short one (`HyperTransport`, `../software/architecture.md`);
    - each screen holds its own `Latest` guard: a page that arrives after the user moved on
      is dropped, and a `now_playing()` read older than the last Cometd event does not
      overwrite it;
    - covers go to `paths.cache_dir`, resolved by the config (SQ-22). The cache stays under
      `paths.cover_cache_mb`, oldest first; `.part` leftovers are removed at start, and an
      undecodable entry is removed and fetched again (`melosik-net` cover module). In the
      same module: remove the `.part` file on a failed write, do not report a cached cover
      as an error when only the folder fsync fails, and drop the redundant removal of an
      empty entry, which can race with another fetch.
11. Finish the hardware inputs of SQ-22 now that they drive the UI:
    - an evdev or GPIO source that ends (unplugged, `ENODEV`) is reopened with a backoff,
      from 1 s up to 30 s; today it is dropped until restart;
    - the battery percent is smoothed (moving average, updated only while the current is
      stable), because amp peaks drop the 3S voltage by several hundred mV;
    - `display.rotation`, `scale` and `diagonal_mm` are applied; SQ-22 only validates them.

## Out of scope
- Menu, Browse, Queue, Alarms, Settings.
- Night mode and the ringing alarm screen.
- The strip layout (1280×400): mockup first, then its own task.
- The input adapters and the controls config (SQ-22, SQ-17).

## Done criteria
- `bin/build` compiles for the host, aarch64 and armv7 hard-float; `bin/test` is green, and
  coverage reaches the threshold fixed by SQ-1.
- Captures of each listed state, rendered by `bin/test`:
  - 720×720: ui-reviewer compares them to `current.html`;
  - 480×480 and 1080×1080: no text or component overflows;
  - 1280×400 and 800×480: the app starts on the centered fallback, without crashing.
- No target under 88 px and no text under 28 px at scale 1, except the deliberate clamp of
  long texts. At other scales, the same tokens multiplied. The check is automatic on the
  component tree if Slint allows it, otherwise on the captures.
- No size in pixels in the `.slint` files outside the theme file: automatic check in
  `bin/test`.
- On-board validation (moved to SQ-47 and SQ-48 by the split), by the human. With a real
  LMS, the protocol checks:
  - playing an album and showing the cover art;
  - volume, from LMS and from the rotary encoder;
  - server cut, then return;
  - frames per second of the slide.

## Expected tests
- View logic tests: from a given LMS client state, the right properties are displayed.
- Computation of the scale and choice of the layout for the five sizes above.
- One off-screen render per state and per size, without error.
- Volume banner triggered by a `UiUpdate`, and at binary level by the `melosik-hal` fake.
- Command: `bin/test .wt/SQ-7-melosik`.

## Notes at merge
- CI green on `ed5605c` (run 50522711215); `main` takes the closing head only with a green CI
  (D-32). On the host: `bin/test` 14/14, line coverage 97.7 %, 100 captures (scenes × sizes,
  English and French) in `scratch/SQ-7/captures/`.
- Three code review rounds and two UI review rounds (`scratch/SQ-7/review-*.md`,
  `ui-review-*.md`). The third code round found four more ways past `check_slint.py`; they
  are now refused, and its scope is set: it catches good-faith mistakes, not a deliberate
  bypass, which code review and the captures cover (`docs/software/ui.md`). No more variant
  hunting on it.
- Split on 2026-12-19: work points 2, 5 to 8 and 11 go to SQ-47, point 10 to SQ-48. The cover
  size bound before decoding was added to both. The on-board protocol in
  `scratch/SQ-7/notes.md` runs once SQ-47 and SQ-48 are merged.
- UI review debts accepted, in the board's follow-ups: the "Playing" card wraps on two lines;
  the queue tap and the "+" have no accessible label.
- Open with the human: P-1 (captures copied by `bin/verify` into its output folder) and what a
  character outside the embedded glyphs shows (D-27).

## References
- `../design/ui/SPEC.md`, `../design/ui/current.html`, `../design/ui/kit/kit.css`,
  `../design/ui/DECISIONS.md`
- `../software/ui.md` (with the SQ-3 measurements), `../software/architecture.md`,
  `../DECISIONS.md` (D-16)
- Skills `slint-ui`, `rust-app`
