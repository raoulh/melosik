# Interface

The mockup is authoritative. Reference documents, in [../design/ui/](../design/ui/):

- [SPEC.md](../design/ui/SPEC.md): locked decisions, screens, tokens, states, rendering
  rules, measured contrast, open questions.
- [current.html](../design/ui/current.html): the 60 screens at 720×720, to open as `file://`.
- [kit/kit.css](../design/ui/kit/kit.css): tokens and components.
- [DECISIONS.md](../design/ui/DECISIONS.md): feedback from the three rounds, choices and
  rejections.
- [BRIEF.md](../design/ui/BRIEF.md): uses, starting constraints.

This document does not repeat the SPEC: it says how to carry it into Slint, at all screen
sizes.

## Screens

| Screen | Contents | Decision |
|---|---|---|
| Clock (Horloge) | time and date centered, next alarm, now playing | D3-B |
| Now playing (Lecture en cours) | cover art on the left, text on the right, waveform, three buttons | D1-B, D5-A |
| Volume | opaque banner at the bottom when the knob turns | D6-A |
| Menu | full screen, opened from the header of each view | D2-C |
| Browse (Parcourir) | LMS menus as a list at the first level, cover art grid after that | D4-C |
| Queue (File d'attente) | thumbnail, title, artist, current track marked | — |
| Alarms (Réveils) | time, days, source, one-gesture activation | — |
| Alarm edit (Édition d'un réveil) | ▲▼, long press to scroll fast, days as 88 px pills | D7-B |
| Alarm ringing (Réveil qui sonne) | Répéter (amber) at the top, Arrêter (white) at the bottom | D8-A |
| Settings (Réglages) | night theme, waveform, server, player, alarm volume, language | — |

Navigation: menu from every header, back `<` on the left, contextual action on the right.

## Screen adaptation

The UI adapts to the screen size and shape (D-16). The structure is proposed in
[architecture.md](architecture.md#adaptable-ui-d-16) and decided by SQ-1.

- **Tokens × scale.** The SPEC values (target 88, body 28, clock 200…) hold for the 4″
  720×720 screen. They are multiplied by a scale computed at launch, from the diagonal given
  by the config, or failing that from the short side relative to 720.
- **Layouts by shape.** The width/height ratio picks the layout:
  - square: the SPEC one, the only one implemented for now;
  - 1280×400 strip of enclosure B: to be mocked up later by a ui-designer round and a SPEC
    section, before any code;
  - other formats: fall back to the square layout, centered.
- **Screen-independent models.** Now playing, menus, queue, alarms and settings know neither
  the size nor the layout. A new layout does not touch the models.
- **On a desktop**, resizing the window recomputes the scale and picks the layout again.
- **Screenshots in CI** at several sizes (D-18): 720×720 compared with the reference, 480×480
  and 1080×1080 without overflow, 1280×400 and 800×480 without crashing.

## GPU-less rendering rules

- The blurred, darkened background is computed once per track, off the UI thread, then shown
  as a still image. Never a blur recomputed during an animation.
- Only opaque surfaces move. No translucent panel in motion.
- No animated zoom or rotation of the cover art.
- Allowed animations: full-page slide, short fades, small areas.
- Cover art resized once to the sizes used at the current scale, then cached: scrolling only
  does opaque copies.

## States

Loading (skeletons and indicator, never an empty screen), empty list (icon, title, action),
server unreachable (full screen with "Réessayer", or a banner if the screen is already full),
network down (banner, content kept), missing cover art, long texts (two lines then ellipsis,
never permanent automatic scrolling).

## Night mode

#000 background, time, date and next alarm only. Three themes to choose from: amber #b8741a,
dimmed white #8a8a8a, dark red #a01818. The light sensor switches the screen; the threshold
and the hysteresis are to be defined. Without a sensor in the config, night mode follows the
time (D-15).

## Planned SPEC to Slint mapping

| SPEC / kit.css | Slint (proposed) |
|---|---|
| tokens (`--touch` 88 px, body 28, artist 32, title 36, clock 200, `--gap` 24, radius 20, colors) | a `global Theme`: one property per token, SPEC value × scale; colors do not change |
| `.row.m` 100 px, `.row.l` 120 px | `Row` component with a height variant, in tokens |
| `.sw`, `.sel`, `.day`, `.btn` | `Switch`, `Select`, `DayPill`, `Button` |
| `.banner`, `.state`, `.spin`, `.skel` | `Banner`, `StateView`, `Spinner`, `Skeleton` |
| cover art, `.cover.none` | `Cover` with a "missing" state |
| waveform (D5-A), bar (D5-B) | `Waveform` and `ProgressBar`, chosen by setting and by data availability |
| volume banner (D6-A) | opaque `VolumeBar`, shown by the knob |
| SVG icon sprite | embedded SVG or PNG images, rendered at the sizes used |
| screens of current.html | one component per screen and per layout, a page stack for navigation |

No size in pixels is hard-coded in a component: everything goes through `Theme`.

Font: Cantarell, embedded in the binary. Pitfall: with software rendering, Slint pre-renders
the glyphs at the sizes written in the `.slint` files, and a scale computed at run time falls
outside them. The two remedies and their measurement are described in
[architecture.md](architecture.md#adaptable-ui-d-16) and in the slint-ui skill.

## Checks to redo in Slint

The mockup was checked in HTML: 60 screens without overflow, no target under 88 px, no text
under 28 px, labels +30% and English, AA contrast on white cover art. None of this is proven
for Slint rendering. Each UI task provides the screenshots rendered by Slint at the sizes
listed above, for ui-reviewer. Smoothness is measured on the board (SQ-3).

## To do

- Screens not mocked up: fallback alarm sound without a server, deleting an alarm, choosing
  the sound or the station, choosing the language, full theme preview (SQ-16).
- Strip layout for enclosure B: mockup round to open when the time comes.
- Amber Répéter key on the dark red night theme: keep or tint depending on the theme.
- Source of the waveform: LMS plugin, or computed by the built-in player, which already
  decodes the stream; otherwise a plain bar.
- Queue and Settings: built with the locked components, without variants.
