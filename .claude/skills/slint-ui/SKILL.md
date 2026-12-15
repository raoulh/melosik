---
name: slint-ui
description: Use to write, review or measure the Melosik Slint UI (Rust, LinuxKMS with software rendering and no GPU, winit window on a desktop, UI that adapts to the screen size, SPEC rendering rules, embedded fonts, cover art and blur cache, frames-per-second measurements, multi-size screenshots for ui-reviewer).
---

# Slint in Rust, without GPU, at every size: rules and pitfalls

Principle: the agent cannot reach the board. Smoothness can only be proven on the board: every
UI task delivers screenshots rendered by Slint on the host, at several sizes, and a
measurement protocol on the board for the human.

References: [SPEC.md](../../../docs/design/ui/SPEC.md) (authoritative),
[ui.md](../../../docs/software/ui.md), [architecture.md](../../../docs/software/architecture.md)
(D-15, D-16), Slint documentation (docs.slint.dev). Check the API in the documentation of the
pinned version before using it: it changes between minor versions.

## Portable first (D-15)

- The same binary runs on the board and on a desktop. Nothing Rockchip-specific in the UI.
- The backend is chosen at runtime (`SLINT_BACKEND`, or the config key): on the board
  `linuxkms-software`, on a desktop a winit window (`winit-software` to stay close to the
  board's rendering). Never hard-code a backend.
- Rust features: `default-features = false`, `compat-1-18`, `backend-linuxkms`,
  `backend-linuxkms-libinput` (touch, without libseat), `renderer-software`, plus winit for
  the desktop. `backend-linuxkms-noseat` is deprecated. Names checked against the Slint 1.19
  doc; recheck for the pinned version.
- LinuxKMS: the software renderer posts through DRM dumb buffers, otherwise falls back to
  `/dev/fbX` (`SLINT_BACKEND_LINUXFB=1` to force it). Output and mode: `SLINT_DRM_OUTPUT`,
  `SLINT_DRM_MODE` (`list` to list them). `SLINT_KMS_ROTATION` does not rotate the touch: fix
  it on the libinput side (`LIBINPUT_CALIBRATION_MATRIX` by udev rule).

## Adaptable (D-16)

- No pixel size in a screen or a component: everything goes through the `global Theme`, whose
  every token is the SPEC value (defined for 720×720 on 4″) × the scale computed at launch.
  Scale and layout choice: SQ-1.
- The layout is chosen by the shape of the screen: square (SPEC, the only one implemented),
  strip (enclosure B, to be mocked up first), centered square fallback. Resizing the window
  chooses it again.
- The models exposed to the UI (playback, menus, queue, alarms, settings) know neither the
  size nor the layout. A new layout does not touch the models.
- A new layout starts with a ui-designer round and a SPEC section, never with code.

## Rendering rules (SPEC, section 5)

- The background blur is computed once per track, off the UI thread, and shown as a fixed
  image. Never a blur or shadow computed on every frame.
- No translucent panel in motion: only opaque surfaces slide.
- No animated zoom or rotation of the cover art.
- Allowed animations: whole-page slide, short fades, small areas. Any new animation needs a
  measurement on the board before it is kept.

## Images and cache

- Cover art is decoded and resized once, to the sizes shown at the current scale, then kept in
  cache. Scrolling only makes copies.
- Decoding and blur off the UI thread; result passed to the UI thread through
  `invoke_from_event_loop` (or `Weak::upgrade_in_event_loop`), never by touching properties
  from another thread.
- Ask LMS for already reduced cover art (lms-client skill) rather than decoding large images
  on an A7. Bounded cache: 256 MB of RAM in all on the RV1106.

## Fonts: the scale pitfall

- Embedded Cantarell: `EmbedResourcesKind::EmbedForSoftwareRenderer` in the build script. The
  glyphs are pre-rendered at the sizes written in the `.slint` files.
- A size computed at runtime (token × scale) falls outside these sizes. Two remedies, to be
  measured on the board (SQ-3): declare at compile time the sizes of each planned scale
  (`SLINT_FONT_SIZES`), or let the renderer read the installed fonts
  (`software-renderer-systemfonts`). Every embedded size grows the binary.
- Check accented characters and labels +30 % in French and in English.

## Physical inputs

- Touch through libinput (Slint); on a desktop, mouse and keyboard.
- Knob and buttons do not go through Slint: they come from the app's hardware layer (evdev or
  GPIO line, depending on the config, SQ-22) and reach the UI thread as messages. No `/dev`
  path, GPIO number or key code hard-coded in the UI.

## Measuring

- On the host: screenshots only, no smoothness measurement (the CPU is not comparable).
- On the board, by the human: count the frames actually presented during a page swipe and a
  list scroll with cover art. Count events, never a wall-clock duration under load.
  Threshold from the concept page: about 40 fps.
- Measure during playback: the UI and the built-in player share one core on the RV1106, and
  the audio thread comes before the UI.

## Screenshots for ui-reviewer

- Offscreen rendering with the software renderer (`MinimalSoftwareWindow`, then
  `Window::take_snapshot`), simulated data, embedded fonts.
- Sizes: 720×720 compared to the reference, 480×480 and 1080×1080 without overflow, 1280×400
  and 800×480 without crashing. List set by SQ-1; exact command set by SQ-2.
- One screenshot per SPEC state touched by the task, named after the screen in `current.html`,
  where bin/verify expects them.
