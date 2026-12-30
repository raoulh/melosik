# Strip layout

Companion of [SPEC.md](SPEC.md), like [SPEC-wide.md](SPEC-wide.md), for a screen about three
times as wide as it is high, such as a 1280×400 panel. It says only where things are.
Behaviour, labels, states, colours, fonts, gestures and timings are those of SPEC.md; a part
this document does not mention is unchanged.

The drawing is [round-20.html](round-20.html), variant A: zones side by side. A page marked
**not drawn** takes the form that follows from that variant; the drawing does not show it.

## 1. When it applies and the canvas

- A screen with a width to height ratio from 2.8 to 3.6 gets this layout by itself, on every page
  (the 1280×400 panel is 3.2): only 1280×400 is drawn, and beyond that range the flexible zone has not been seen. A screen
  outside it and outside the wide and square ranges keeps the square of SPEC.md, centred.
  Portrait screens are not covered.
- The canvas is **1901 × 594 units**. One unit is 0.1 mm on the reference panel, a 7.84"
  panel with an active area of 190.08 × 59.40 mm
  ([vendor page](https://www.buydisplay.com/spi-1280x400-7-84-ips-tft-lcd-module-with-ra8876-capacitive-touch-panel),
  read 2026-12-29).
- The unit is not the height / 720 of the wide layout: a key of 88 units would then be
  7.3 mm (49 px) on that panel, too small for a finger. With this canvas it is 8.8 mm (59 px).
- The canvas is always 594 units high, its width is `594 × w / h`, and one unit is `h / 594`
  pixels (0.673 on 1280×400). The layout holds no dimension in pixels. On a narrower or wider
  strip the zones given from the right edge stay, and the flexible zone takes the difference.
  The scale stays between 0.5 and 3, so a strip under 297 px high is cut.
- The minimum size of a touch key is 88 units, which is 8.8 mm on the reference panel.
- Limit: on a panel of another physical size the keys change size with it, so a smaller one
  gets keys under 8.8 mm. `scale_for`
  ([scale.rs](../../../src/app/crates/melosik-ui/src/scale.rs)) already derives a scale from the
  diagonal the config gives, but for the square and the wide canvas only. With a canvas of fixed
  height the diagonal cannot enlarge the keys without cutting the zones: on a strip it changes
  nothing, nor does a scale forced in the config.

All positions below are in units on the 1901 × 594 canvas, as `x, y` of the top left corner
and `width × height`. `W` is the canvas width.

## 2. Common parts

| Part | Size and place |
|---|---|
| Header | 88 high; left key 88×88 at x=16, title at x=120, y=26, right key 88×88 at x=W−104. The title is elided before the battery icon when that stands left of the right key |
| Key, smallest touch target | 88×88 |
| List row | 100 high, one row every 101 (1 unit divider) |
| Row with a cover | cover 72×72 at (24,14), label at x=120 |
| Row with an icon | icon 36×36 at (32,32), label at x=96 |
| Row with neither | label at x=24 |
| Two-line row | title box y=10 to 54, second line y=54 to 86: 14 units free above the divider |
| One-line row | label at y=30 |
| Row chevron | at (row width − 64, 30) |
| Row switch | 96×52 at (row width − 120, 24) |
| Scroll bar | 6 wide at x=W−8, from y=92, length in proportion |

Text sizes: header title 36 (600), second title 32 (300), body 28 (300), main button 48,
menu tile label 32, key and search field 36, chip 28. Radii: keys 14, buttons and tiles 20,
sheet and dialog 28.

Not drawn, placed as follows:

| Part | Size and place |
|---|---|
| Volume banner | 480×72 at (W/2−240, 4), opaque, content as in SPEC-wide.md section 2 |
| "No network", "Server unreachable" | the banners of SPEC.md, across the width, under the header |
| Track unplayable, action toast | in the right zone of the page, 136 high, never over the transport |
| Low battery banner | 80 high, (W−48) wide at x=24, against the bottom edge |
| Battery icon | 64×32, its right edge 24 left of the header's right key |

On a page without zones, the track banner and the toast are 672 wide, 24 from the right edge and
12 from the bottom edge.

What a banner does to the page under it:

- **"No network", "Server unreachable"**: on a list page the scrolling area starts under the banner
  and scrolls, and its scroll bar starts lower with it. A row cut at the bottom edge is then
  normal. On a page of two columns, both start under the banner.
- **Low battery**, y=514 to the bottom edge, its touch area from y=506: it moves nothing, but what
  it covers stays within reach. While it shows, a list page has 88 units more at the end of its
  scroll, and a page with fixed keys at the bottom raises them above that touch area, like the Stop
  block of a pending snooze.

## 3. Pages

### Clock, day

- Menu key at (16,0); player name at (120,30), body, dimmed.
- Time: size 240, centred in x 0 to 1200, y=112. Date: centred in the same zone, y=392, 32.
- Two cards 324×300 at y=135, x=1205 and x=1553 (gap 24, right margin 24).
- Card "Next alarm": label (24,22); time (24,80), size 80; day (24,180); source (24,232),
  dimmed.
- Card "Now playing": label (24,22); cover 132×132 at (24,64); title (24,208); artist
  (24,248), dimmed. At least 16 units stay free under the artist. The drawing has a cover of
  140 and the artist too close to the bottom edge; these values replace it.

### Clock, night

- Black background, everything in the theme colour.
- Menu key, dimmed, at (16,0). Time: size 240, centred on the full width, y=120.
- Bell and next alarm time, centred, y=404.
- On battery, or with the battery low: the battery line of SPEC.md, alone, centred like the bell at
  about y=470, in the theme colour, without a banner. Nothing on mains.

### Screen off (not drawn)

Black, the backlight off. The off view with the battery line "On battery" is that of SPEC.md,
centred on the full width.

### Now playing

The queue stays in sight beside the track.

| Part | Place |
|---|---|
| Menu key | (12,0) |
| Cover | 546×546 at (112,24) |
| Title, artist, album | column x=690, 564 wide, centred; y=28, 84, 132 |
| Waveform | 540×72 at (702,208) |
| Elapsed, duration | y=292, at x=702 and x=1142, each 100 wide |
| Transport | centred on x=972, y=344: previous 88 at (780,360), play/pause 120 at (912,344), next 88 at (1076,360) |
| Playback pill | 360×88 at (792,486), radius 44: shuffle, position "3 of 12", repeat |
| Queue pane | x=1286 to the right edge, full height |

In the queue pane: title "Queue" at (1310,28); rows from y=88, one every 101, with cover;
the current track is highlighted; five rows show and the list scrolls.

On Now playing the page banner (network, server, refused key) may lie over the top of the cover,
across the full width; the queue list starts under it.

The states without a track, without a cover or with a radio are those of SPEC.md, in the same
places.

### Alarm ringing

- Left zone, x 0 to 1060: "Alarm · <source>" at y=56; time, size 240, y=130; date y=420; all
  centred in the zone.
- "Snooze": 753×240 at (1100,48). "Stop": 753×240 at (1100,306). Labels 48, radius 20.
- The click of the knob does nothing, as decided for every screen.

### Snooze pending (not drawn)

The form of the ringing alarm: the text of SPEC.md for a pending snooze in the left zone, its
actions in the two blocks on the right, the block that stops the alarm at the bottom.

### Menu

- "Turn off", 300×88 at (16,0), with the power icon. "Menu" centred at y=26. Close key at
  (W−104,0).
- Six tiles 298×446 at y=120, x = 16 + i×314: Clock, Now playing, Queue, Browse, Alarms,
  Settings. Large icon over a label of size 32, 36 apart, radius 20. The current page is
  highlighted.
- The states of the Now playing tile are those of SPEC-wide.md (nothing playing, server
  unreachable, radio without cover).

### Queue (not drawn)

Header: back, "Queue", "⋯" as in SPEC.md. Two columns of rows as in "Browse, list", read
row by row, the current track highlighted.

### Browse, list

- Header: back, title, search key.
- Two columns 942 wide (`(W−16)/2`) at x=0 and x=958, rows from y=88, one every 101, with
  cover and chevron. Scroll bar at the right edge. Entries are read row by row:
  the first at the left, the second at the right, the third under the first.

The root of Browse and the other lists (not drawn) take the same two columns.

### Browse, grid (not drawn)

Header as for the list. The grid scrolls down like the lists. Cells take the cover and caption
of SPEC.md, as many columns as fit between margins of 24.

### Album open (not drawn)

Header: back and the album title. Left zone 546 wide: cover 360×360 centred, artist under it,
"Play" and "Add to end" as in SPEC.md. Right zone: the track rows of SPEC.md, one column.

### Item menu (sheet)

- The page dimmed behind. Sheet 1200 wide at x=350, from y=82 to the bottom (512 high), top
  radius 28.
- Cover 64×64 at (24,12), title (108,8), subtitle (108,52), close key at (width−104,0).
- Three keys 368×136 at y=108, x = 24 + i×392: "Play", "Play next", "Add to end".
- Then rows 100 high at y=260 and y=363: favourite, and "Artist: <name>".

A menu with more rows scrolls inside the sheet. The other sheets (not drawn), such as the
queue menu, take this form.

- With fewer rows the sheet is less high and stays against the bottom edge: 306 + 103 per row with
  the keys, 154 + 103 per row without them, 512 at most.
- Without the keys, the rows start at y=108.
- **Playback modes** (not drawn): sheet 320 high. Two rows of keys 286×88 at x = 296 + i×297,
  y=104 (repeat) and y=208 (shuffle), the name of the row in the 256 at their left. Its toast lies
  above the sheet, 672 wide, centred, y=126.

### Keyboard

| Part | Place |
|---|---|
| Close | (16,0) |
| Field | 1445×76 at (120,6), radius 20, size 36 |
| Primary key ("Search", "Save") | 300×88 at (1585,0) |
| Letter rows 1 and 2 | keys 176×88, x = 9 + i×189, y=100 and y=198, ten per row |
| Row 3, y=296 | Shift 270 wide at x=9; seven keys at x = 292 + i×189; Delete 277 wide at x=1615 |
| Row 4, y=394 | "123" 270 wide at x=9; space 1600 at x=292, up to x=1892 |
| Suggestions | label at (24,512); chips 300×88 at x=200 and x=516, y=496, radius 44 |

Letters and their order follow the language, as in SPEC.md, on these positions.

### Alarms list (not drawn)

Header: back, "Alarms", add key as in SPEC.md. The alarm rows of SPEC.md in two columns read row
by row, as in "Browse, list", with their switch; swiping a row left reveals "Delete".

### Alarm editor

- Header: back, "Alarm", "OK". "Delete alarm" is a header key left of "OK". Nothing scrolls.
- Hours column at x=56, minutes column at x=408, 348 wide each: up key 176×88 at
  (column+86, 96), digits size 200 at y=208, down key at (column+86, 454). Colon at (372,196),
  size 180. In 12 h, "AM"/"PM" as in SPEC.md, under the colon.
- Right zone x=840, 1045 wide: "Days" at y=100; seven day pills 132×88, one every 148, y=144;
  row "Once" with its switch at y=248; source row (cover, name, chevron) at y=351; "Alarm
  volume" row, value such as "Default · 35%", 100 high at y=454.
- The banners of the editor (not saved, server lost) lie over the bottom of the right zone,
  under the rows.

See [Where the drawing and SPEC.md differ](#where-the-drawing-and-specmd-differ).

### Pick a source (not drawn)

Header: back and the title of SPEC.md. The seven sources in two columns of rows, read row by
row as in "Browse, list", the selected one marked.

### Settings

- Header: back, "Settings".
- Two columns 932 wide at x=8 and x=965, rows at y = 88, 189, 290, 391, 492, then scrolling.
  Scroll bar at (W−8,92).
- Rows, sections, order, values and controls are those of SPEC.md, "Settings". Unlike the
  lists of Browse, they are read down the left column, then down the right one. A key inside a row
  is 120×88; the two time format keys sit at the right end of their row.

See [Where the drawing and SPEC.md differ](#where-the-drawing-and-specmd-differ).

### Settings sub-pages (not drawn)

Header: back and the page name. Lists (language, network and server, update, about) take the
two columns of Settings.

- **Brightness**: two sliders, day and night, one in each half of the width (margins 24),
  each with its label and value above and keys of 240×120 under it.
- **Night theme**: the three themes side by side, three equal cells between margins 24, gap
  24, y=100 to 440: sample, name, radio mark, the whole cell is the target. Under them,
  centred, "Tap a theme to see it full screen."
- **Theme preview**: full screen on black in the theme colour. Close key at (16,0); theme name
  centred at y=26; time centred, size 240, y=96; date y=342; bell and next alarm y=390;
  three dots at y=448; "Use this theme" 500×88 centred at y=490.
- **Alarm volume**: header back and "Alarm volume". Value centred, size 128, y=96; bar at
  x=96, `W−192` wide, 12 high, at y=260; keys 240×120 at y=300, "−" at x=96 and "+" at
  x=`W−336`, greyed at the limits. For one alarm, the "Use default" row (100 high, x=24,
  `W−48` wide, switch at its right end) at y=460, the whole row being the target. For the
  default volume, "Default for new alarms and the built-in sound." centred at y=460, and the
  error banner 78 high at y=508.

### Questions (dialogs)

- The page dimmed. Box 900×350 at (500,122), radius 28, centred.
- Question centred at y=56, detail at y=122; "Cancel" 402×96 at (32,220); the action 402×96
  at (466,220), white.
- Error banner (not drawn): 900×96 under the box, y=484.
- **Question on a page of its own** (not drawn): the same places without the box nor its border, on
  the plain colour of the box over the whole window. A title of two lines ends where that of one
  line does.

### Battery (not drawn)

The indications of SPEC.md: on the day clock a line in the left zone under the date, on the
night clock the line of "Clock, night", the icon in the header of the other pages and left of the
close key on the menu, the low battery banner of section 2 except at night.

## Drawings

| Page | File | Point |
|---|---|---|
| Clock day and night, Now playing with queue | [round-20.html](round-20.html) | B1, B3, variant A |
| Browse list, alarm ringing | [round-20.html](round-20.html) | B1, variant A |
| Menu, keyboard, alarm editor, item menu, settings, question | [round-20.html](round-20.html) | B2, variant A |

Not drawn: screen off, snooze pending, Queue page, Browse grid, album open, Alarms list, pick
a source, settings sub-pages (brightness, night theme and preview, alarm volume and the list
pages), banners, toast, volume banner, battery.

## Order of the code

Every page has its form, and a strip screen shows it. The pages were drawn one after the other and the
form chosen for a screen after the last one. A window has one scale factor: a page in its square
needs 720 units of height, and the strip canvas has 594, so an adapted page and one that is not
cannot share a window.

| Task | Pages | Size | Depends on |
|---|---|---|---|
| a | Strip layout chosen from the ratio, canvas and unit, header, rows, banners, volume banner | medium | - |
| b | Clock day and night | small | a |
| c | Now playing with the queue pane | medium | a |
| d | Menu | small | a |
| e | Alarm ringing, snooze pending | small | a |
| f | Browse list, Queue, Alarms list, Pick a source | medium | a |
| g | Browse grid, album open | medium | f |
| h | Item menu and other sheets, dialogs | small | a |
| i | Keyboard | medium | a |
| j | Alarm editor | medium | a |
| k | Settings and its sub-pages | medium | a, h |
| l | Night theme and alarm volume | small | k |
| m | Battery indications | small | b, d |

## Where the drawing and SPEC.md differ

The drawing is validated and applies to all that does not contradict SPEC.md. On these points
SPEC.md rules:

- Keyboard: the drawing has an accents key in row 4; SPEC.md has none, the space takes its place.
- Alarm editor, delete: the drawing has a bin key in the header; SPEC.md has "Delete alarm".
- Alarm editor, validation: the drawing has "Cancel" and "Save" keys at y=484; SPEC.md has back
  and "OK" in the header.
- Alarm editor, volume: the drawing has no volume row; SPEC.md has "Alarm volume".
- Clock, night: the drawing has no battery line; SPEC.md has one on battery or with the battery low.
- Settings, brightness: the drawing sets it with a stepper inside the row; SPEC.md has no
  setting in that row, which opens its sub-page.
- Settings, rows: the drawing's titles, order and switches are not those of SPEC.md, "Settings".
