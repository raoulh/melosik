# Wide layout

Companion of [SPEC.md](SPEC.md). SPEC.md gives the behaviour, states, strings, colours and
rendering rules; this file only says where things go on a wide screen. Where it says nothing,
SPEC.md applies as on the square.

## 1. When it applies and the canvas

- Wide layout: a landscape screen from 16:10 to 16:9. One layout serves 1280×720, 1024×600, 800×480
  and 1280×800. A 3:2 or 4:3 screen keeps the square of SPEC.md, centred: at 4:3 the label of a
  menu row has 60 units, and the right column of Now playing 288 for the 384 of its keys. The
  1280×400 strip has its own
  layout, in [SPEC-strip.md](SPEC-strip.md). Portrait screens are not covered.
- Canvas: height 720 units, width W = 720 × screen width / screen height. 1 unit = screen
  height / 720 pixels.

| Screen | W | Pixels per unit |
|---|---|---|
| 1280×720 | 1280 | 1.000 |
| 1024×600 | 1229 | 0.833 |
| 800×480 | 1200 | 0.667 |
| 1280×800 | 1152 | 1.111 |

- Geometry below is in canvas units, written `(x,y) width×height`. No pixel value in the code.
- No GPU: nothing translucent moves, nothing zooms, as on the square.
- Models do not change with the screen; only layouts know the width.

## 2. Common parts

**Header**, 88 high: left button 88×88 at (16,0); title at x=120, width W−240; right button
88×88 at x=W−104.

**Volume banner**: (W/2−240,4) 480×72, opaque; icon 48 at (20,12); bar 284×10, radius 5, at
(84,31), background rgba(255,255,255,.3); value 76×56 at (384,8), 36px/600, right aligned.
Night colours at night, gone after 2 s, takes no touch. Same place on every page, ringing
included.

**Transport** (centre c, top y): previous 88×88 at (c−192,y+16); play/pause disc 120 at
(c−60,y); next 88×88 at (c+104,y+16).

**Waveform** (x, y, w): elapsed 84×64 at (x,y); bars area (w−176)×64 at (x+88,y), bars 6 wide,
pitch 9, radius 3, height 14 to 52; duration 84×64 at (x+w−84,y).

**Track text** (x, w, y): title (x,y) w×84; artist at y+92; album at y+176, body size, dim.

**Playback pill** (centre c): touch zone (c−180,0) 360×88; visible 360×72 at y=8, radius 36,
rgba(0,0,0,.45). Inside, segments top 16, height 56: shuffle at left 14 width 96; position
("3 of 12", 28px) at left 110 width 164; repeat at left 274 width 72.

## 3. Pages

### Clock, day

Header with the menu button. Time and date form one column of width W−372 starting at x=0:
time at y=200, date at y=408. Two cards 324×280 on the right at x=W−348: next alarm at y=104,
playback at y=408.

In 12 h the "AM" or "PM" is beside the digits as on the square (SPEC.md, "Formats"), the whole
centred in the column; the four date formats fit in it.

- Next alarm card: key line dim, time "06:45" big, "Tomorrow · Radio Nova".
- Playback card: cover thumbnail, "Pasilda · Afro Medusa".

### Clock, night

No layout of its own: the square's night screen stretched, content centred on W, amber on
black.

### Now playing

Header with the menu button, the queue button on the right, the playback pill centred at W/2.

- Cover 592×592 at (24,104).
- Right column x=648, width w=W−x−24: track text at y=128; waveform at y=456; transport
  centred on x+w/2 with top y=560.

The volume overlay is the common banner.

The banner of a track LMS cannot play, and the toast of an action, are in the right column: x and w
above, y and height of the square, that is (648,548) w×136 for the banner. They cover the transport
alone, never the cover, the waveform nor the texts. The text takes the width of the banner, on two
lines at most, then "…". "No network", an error of the server and the low battery stay at full
width, (24,y) (W−48), as on every wide page.

### Alarm ringing

| Element | Place |
|---|---|
| "Alarm · Radio Nova" | height 40 at y=20, centred on W |
| Time | 200px/600, height 200 at y=50, centred on W |
| Snooze block | (24,256) (W−48)×208, #f0a030, radius 28 |
| Stop block | (24,480) (W−48)×216, white, radius 28 |

The time has the size of the square: digits are drawn from glyphs embedded at fixed sizes, and none
is embedded at 190 px. The Snooze block starts 6 units below.

Block text is #1a1214. Snooze: icon 64 at x=40 centred vertically; title 48px/600 at (126,38)
520×60; subtitle 28px at y=112, height 36, "9 min · resumes at 06:54". Stop: title at y=44,
subtitle "Turns this alarm off" at y=120.

### Snooze pending

Header with the menu button. Time at (0,56) and date at (0,264), both width W. "Rings at
06:54 · in 8 min", 36px, at (24,344) (W−48)×56. Stop block (24,440) (W−48)×216, white, radius
28: icon 56×56 at (40,70); "Stop" 48px/600 at (126,44) 520×60; "Press and hold" 28px at
(126,120) 520×36. Hold 1 s.

### Menu

Veil rgba(0,0,0,.3). Header: "Turn off" (power) on the left, title "Menu", close on the right.
Let w2=(W−64)/2 and w4=(W−96)/4.

| Tile | Place | Content |
|---|---|---|
| Clock | (24,100) w2×344 | time, date, name |
| Now playing | (40+w2,100) w2×344 | cover beside text |
| Queue, Browse, Alarms, Settings | (24+n·(w4+16),460) w4×244, n=0..3 | icon, name, subtitle |

- All tiles: radius 24, rgba(255,255,255,.10), pressed #6a5a5e opaque, no zoom. The menu fades
  in; it has no night version.
- Clock tile: time 128px on a 156 line, date 28px, name 40px/600 on a 46 line, centred.
- Now playing tile: cover 160×160 radius 6 on the left, then a left-aligned column: "Now
  playing" 28px, title 40px on two lines at most, artist 28px. Gap 28, side padding 32. The
  cover is decoded at 160 units (133 px at 1024×600, 107 px at 800×480,
  178 px at 1280×800).
- Small tiles, centred column, gap 2, side padding 16: icon 96; name 34px/600 on a 41 line;
  subtitle 28px on a 32 line. Name and subtitle take two lines at most, cut with "…". With two
  lines each (Alarms) the gap goes to 0: the tile has no room for it.
- Redraws only when the minute, the track or a subtitle changes.

| State | Now playing tile and others |
|---|---|
| Nothing playing | #3b3033 box with a note icon 72 at 60 %, "Nothing playing", no artist, |
| | no Queue subtitle, plain #2a2326 background |
| Server unreachable | warning icon, "Server unreachable" |
| Radio without cover | radio icon in place of the cover |
| Long title | two lines, then "…" |
| No alarm | Alarms subtitle "No alarm" |

French: Menu, Éteindre, Fermer, Horloge, Lecture en cours, File d'attente, Parcourir, Réveils,
Réglages, "Rien en lecture", "Serveur injoignable", "Aucun réveil".

### Queue

Header: back, "Queue", dots. Two mode buttons of width h=(W−64)/2 at y=100, x=24 and x=40+h,
height 88, radius 20, gap 12 inside, 28px/600; on: white with #1a1214 text; off:
rgba(255,255,255,.16). Buttons stay; only the list scrolls.

Rows W×100 at y=203+103·n: cover 72×72 at (28,14); label (124,16) (W−308)×72; playing icon 48
at (W−164,26); row menu 88×88 at (W−92,6).

### Browse, list

Header: back, the list name, grid toggle. Rows from y=100, pitch 103, width W: cover 72×72 at
(28,14); label from x=124, width W−148.

### Browse, grid

Header: back, name, list / grid toggle. Five columns of 208 between margins of 24:
x=24+column·(208+gap), gap=(W−48−5·208)/4; y=100+292·row. Cover 208×208; title at +212 (208×36,
body bold); artist at +248 (208×36, dim). Scrolls.

- The title has one line, then "…": the two lines of the square would run over the artist.
- A list left and opened again, or a window that changes size, keeps the row that was at the top,
  whatever the number of columns.
- Narrower than 1184, five covers no longer fit with gaps of 24: there are four.

### Album open

Header: back, "Album". The left column is fixed; only the track rows scroll.

- Cover (24,96) 300×300. Title (24,412) 300×88, 36px/600 on 44, two lines. Artist (24,508)
  300×40, 32px. "13 tracks · 1 h 14" (24,556) 300×36, 28px.
- Right column x=348, width w=W−372. "Play all" (x,96) a×100 with a=w−214: white disc 72 at
  (28,14) with icon 40; text 28px/600 at (124,30) (a−140)×40.
- Shuffle and add-to-end: round 88×88, radius 44, rgba(255,255,255,.16), at x+a+14 and
  x+a+112, y=102.
- Track rows w×100 at y=207+103·n: number 72×72 at (28,14); title (124,14) (w−140)×40,
  28px/700; duration (124,52) (w−140)×36 at 92 % opacity.
- The number and the duration of a track are drawn, not shown: SPEC.md gives the rows of the square
  neither, and the app keeps only the total of the durations. A row shows what that of the square
  shows, the thumbnail or the note at the place of the number, then the title and the line under it.
  The label ends where that of the other wide lists does.
- A playlist and a folder that have a header in SPEC.md take the same form. Without a cover, the
  plate of the square is at the same place and size, with the note or the folder. Without an
  artist, the count takes the place of the artist. A count longer than the column goes on on a
  second line.
- As a grid, the rows are covers of 208 from x=348, y=207, spread over w: four columns at
  1280×720, three at 1024×600, 800×480 and 1280×800.
- The skeletons, the spinner, the empty list and the error are in the right column, in the place
  of the rows. The header keeps "Album", "Playlist" or "Folder": the name never leaves the screen.
- When the list cannot be read, the left column stays with what is known, and the three keys stay in
  their place, greyed.

### Item menu (sheet)

Scrim rgba(0,0,0,.55). Sheet W wide from y=top to the bottom, opaque card colour, top corners
radius 28. With n rows, top=720−(24+100·n): six rows 96, three rows 396. With more than six
rows, 5.5 are in view and top=146: the half row says that there are more, and the right half
scrolls. Offsets below are from the top of the sheet.

- Left half, fixed: cover 88×88 radius 12 at (24,16); title (bold) and artist, 28px on 36, at
  (136,24) width 464; close 88×88 at (616,16).
- Three keys 208×136, radius 20, disc colour, at y=120 and x=24, 256, 488: icon over a 28px
  label, gap 6: "Play", "Play Next", "Add to End".
- Right half: rows 100 high at x=720, width W−736, y=16+100·i: icon 36 at (24,32), label from
  x=92, width row−164, centred vertically. The row that asks for the rest of the menu has no
  chevron: its label is 280 wide at least (row−136 at W=1152), so that its failure holds on two
  lines there.

Rows: View artist, View album, Save to Favorites, Open folder, Add to playlist, More info.
Short case: View artist, Save to Favorites, More info.

### Keyboard

A ten-column keyboard replaces the square's rows of five. Back button at (16,0).

- Name page: field (120,6) (W−144)×80; "Name shown in LMS" body dim at (120,100); counter
  "7 / 63" at the right, margin 24, y=100. The limit is that of the square.
- Search page: field (120,6) (W−240)×80, leaving room for the right button; recent searches in
  rows (W−48)×88 at (24,94) and (24,182), with the day at the right. They
  are the two latest and stay while a text is typed; a tap on one searches it at once, or leaves it
  in the field when it is too short for this search.

Pitch p=(W−8)/10, gap 4 between the keys of a row. The rows of the name page are 104 high at
y=262, 374, 486, 598. Those of the search page sit below the recent searches: 100 high at
y=282, 388, 494, 600.

| Row | Keys |
|---|---|
| 1 | q w e r t y u i o p: ten keys of width p−4 at x=4+i·p |
| 2 | a s d f g h j k l: nine keys of width p−4 at x=4+p/2+i·p |
| 3 | shift from x=4, 1.5p−4 wide; z x c v b n m at x=4+(1.5+i)·p; delete at x=4+8.5·p |
| 4 | "123" at x=4, 2p−4 wide; space at x=4+2p, 5.5p−4 wide; action key at x=4+7.5p, 2.5p−4 |

At W=1229: keys 118 wide, shift and delete 179, "123" 240, action 301, space 668, or 545 beside a
full-stop key. The French layout uses the same grid (azertyuiop / qsdfghjklm / wxcvbn) and so do the
symbol pages; row 2 then holds ten keys without the half-pitch offset. Behaviour and limits: SPEC.md,
"Keyboard".

What the mockups do not draw is placed so:

- **Other fields**: the Wi-Fi password, the playlist name and the server address are on the name page.
  The password has its eye where Search has its right button, (W−104,0) 88×88, and a field of W−240.
  Name, password and playlist have the counter; only the name has a note at its left. What is wrong
  with a text is said at the right end of the field, as on the square.
- **Full stop**: English letters and the digits have a "." one pitch wide before the action key, and a
  space of 4.5p. French letters have none, as on the square: their space is the 5.5p of the table.
- **French row 3**: shift 1.5p, the six letters, then delete, 2.5p wide.
- **Digits**: 1 2 3 4 5 6 7 8 9 0 / - _ : / @ ! ? # $ % / the key of the signs, & * + = , ( ), delete.
  The two rows of the signs page start at 1.5p, after the width of the key that leads back to the
  digits, which is on row 3.
- **Numeric pad**: three columns 2.5p wide, and in the fourth delete, letters, ":9000" and the action.
- **Touch**: a key answers on its drawn area. The gaps between the keys, and the empty ends of a row,
  answer nothing.
- **Popup of a held letter**: 200×140, radius 20, letter 80px, centred over its key, its foot on the top
  of the key. It never leaves the window: at both ends of a row it stops at the edge. Over the first
  row it covers the line of the note.
- **Background**: the wallpaper, as on the square.

### Alarms list

Header: back, "Alarms". Rows (W−48)×100 at (24,100+104·k): time 56px on 72 at (28,14) 200×72;
label box from x=264, width W−48−264−140, height 72 (second line "days · source", body dim);
switch at right 16, top 6. Swipe to delete and vertical scroll as on the square.

### Alarm editor

Header: back, "Alarm", "OK" (W−120,0) 104×88, 36px/600. Nothing scrolls.

- Left column, 544 wide: hours at x=48, minutes at x=312. Up arrow 200×88 at y=266 (card
  colour, radius 20, icon 36); value 80px/600 200×88 at y=354; down arrow at y=442. ":" 96px at
  (248,346) 64×104. In 12 h the "AM" or "PM" follows the hour as on the square, both centred in
  the 200 of its column.
- Right column x=544, width cw=W−24−x: "Days", body dim, at (x,112); seven day pills of diameter
  d=min(88, (cw−12)/7) at x+k·(cw−d)/6, centred on y=204 (88 wide, 81 at W=1152, where seven of 88
  would cover each other); source row (x,296) cw×104 (radio icon, name, chevron); "Alarm volume"
  row (x,416) cw×104, "Default · 35%".
- The banner of the editor (not saved, server lost) is under the rows, (x,532) cw×78, with the icon
  and the texts of the square. It hides no row, and the low battery banner has its place below it.

### Pick a source

Header: back, "Pick a source". Rows (W−48)×88 at (24,100+88·k), selected mark at right 28,
top 22. The seven sources and their subtitles and states are those of SPEC.md, "Pick a source";
all seven fit (last row ends at 716).

### Settings

Header: back, "Settings". Two columns of width cw=(W−64)/2 at x=24 and x=40+cw. At 16:10 the left
one is 566 wide and the right one 522: the French text beside the switch needs it. A group title
is 28px/600 on 36, at (column+28,y+4) (cw−28)×36; its rows start 44 below y and are cw×88,
pitch 88, with a chevron. The first group of each column starts at y=96.

| Column | Group | Rows |
|---|---|---|
| Left | Screen | Brightness, Night, Turn off when idle, Battery level |
| Left | Sound and alarm | Alarm volume, Playback waveform (switch) |
| Right | Network and server | Network, LMS server, Player |
| Right | Device | Date and time, Language, About |

Values and presence conditions: SPEC.md, "Settings". An absent setting leaves no gap; the four
titles remain. If rows are added, the two columns scroll as one block, read left then right.
The scroll position is kept on return.

### Settings sub-pages

Common rule: header as above; content stretched between margins of 24; single-column pages
keep the y and heights of the square.

| Page | Placement |
|---|---|
| Brightness | see below |
| Night | status card at y=94 and tip (y=650 and 678) centred on W; state lines at y=142, |
| | divider y=190, radio rows 96 high from y=192; the two time buttons 130×88 at x=W−306 |
| | and W−158 |
| Night time sheet | scrim; sheet W wide from y=220; the two columns at x=W/2−200 and W/2+40; |
| | "Done" 256 wide at (W/2−128,624) |
| Turn off when idle | rows 100 high from y=96; six rows end at 696 |
| Battery level | rows at y=104 and 200 |
| Date and time | rows 96 high from y=100; 24h and 12h keys 130×88 at x=W−296 and W−158 |
| Time zone, date format | stretched list; scroll thumb at right 6 |
| Set date and time | the square's group of columns, centred: x = square x − 360 + W/2 |
| Network | key and value pairs at x=32, from y=112, every 104 |
| Network list, LMS server | stretched lists |
| Player name | the keyboard name page |
| Licences | rows 96 high from y=96; a licence text is 30px, lines every 46 from y=108 |

**Brightness**: track width tw=W−96. One block at y=140 (Day), one at y=360 (Night): label
36px (48,y) (tw−160)×44; value (W−208,y) 160×44, right aligned; touch zone tw×96 at (48,y+68)
with a track 16 high at top 40, radius 8, filled to the value, and a knob 64×64 radius 32 at
(fill−32,16). With a light sensor, the "Follow room light" row is (24,100) (W−48)×112 and the
blocks move to y=252 and y=428. The note line is at y=640, centred on W.

**About**: left column at x=32: "Melosik" 56px at y=112, application at y=196, system at y=238,
kernel at y=280, "by raoulh" 42 below the block above it. QR code 244×244 at (W−276,112), with
"github.com/raoulh/melosik" right aligned under it. Network row at y=456 and Licences row at
y=552, each (W−48)×96.

### Night theme

Units of this layout, behaviour of SPEC.md: a theme opens its preview, and nothing changes
before "Use this theme".

**List.** Header: back and "Night theme". The three theme rows of the square page, stretched
between margins of 24 (x=24, width `W−48`), one every 124 from y=100: sample 200×80, radius
12, at x=24; label at x=260, size 36 (600); radio mark at the right end. Under the rows, centred,
"Tap a theme to see it full screen."

**Preview.** Full screen on black, everything, icons included, in the theme colour.

| Part | Place |
|---|---|
| Close key | 88×88 at (16,0) |
| Theme name | 480×48, centred, y=24; size 40 (600) |
| Time | centred, y=150, box 200 high; size 200 (200) |
| Date | centred, y=360; size 36 (300) |
| Bell (36×36) and next alarm | centred, y=420; size 36 |
| Dots | three of 16×16, one every 32, centred, y=548; border 2, the shown theme filled |
| "Use this theme" | 500×88, centred, y=604; border 2, radius 16; size 36 (600) |

### Alarm volume

Header: back and "Alarm volume". One column, for the default volume and for one alarm.

| Part | Place |
|---|---|
| Value | centred, y=110, box 150 high; size 128 (600) |
| Bar | 12 high, radius 6, at x=96, y=280, `W−192` wide |
| "−", "+" | 240×120 at y=326; "−" at x=96, greyed at 10 % or below; "+" at x=`W−336`, greyed at 100 % |

For one alarm, the "Use default" row at (24,540), `W−48` wide, 100 high, the whole row being
the target: label at +28,+8 (size 36, 600), "Same as Settings: 40%" at +28,+58 (size 28),
switch 112×64 at +(width−140),+18. As on the square screen, this page has no error banner.

For the default volume, "Default for new alarms and the built-in sound." centred at y=540,
size 28, dimmed; the error banner at (24,610), `W−48` wide, 78 high.

### Off view

The square's column centred on W: time 240px weight 200, letter spacing −2, box of height 260
at y=170; date at y=444; next alarm line at y=652, height 48; all of width W. The whole screen
wakes. Day: white on dark plain; night: theme colour on #000.

The wake-up animation is that of SPEC.md §5. Its targets are those of the wide Clock: the time
goes to the clock column (x=0 to W−372, y=200), the two cards arrive from their side.

## 4. Battery on wide screens

On mains nothing is shown. On battery:

| Where | Indication | Low battery banner, 80 high |
|---|---|---|
| Clock, day | pill 48 high, centred in the clock | replaces the pill, at y=500, inside the |
| | column, at y=500 | clock column with margins of 24 |
| Clock, night | between date and next alarm | none: the indication only |
| Menu | icon 48 at (W−160,20); title from x=168, | (24,624) (W−48)×80 |
| | width W−336 | |
| Other pages | icon 64×32 at right 24 in the header, | (24,624) (W−48)×80 |
| | as on the square | |
| Off view | "On battery" line, 48 high, at y=520 | y=516, centred on W |

"No network" on the Clock, day: the place of the low battery banner, (24,500) (W−420)×80.
The banner of a track LMS cannot play has the same place there, and covers "No network" whole.

Levels, thresholds and strings: SPEC.md, "Battery".

## Drawings

The wide pages are drawn in the round files, not in `current.html`. Open a file and go to the
point. Where this spec and a drawing differ, this spec applies.

| Page | File | Point |
|---|---|---|
| Clock, day | round-15.html | H1 |
| Alarm ringing | round-15.html | H2 |
| Snooze pending | round-15.html | H3, variant A |
| Now playing | round-15.html | L1 |
| Volume banner | round-15.html | L2 |
| Queue | round-15.html | F1 |
| Browse, list | round-15.html | P1 |
| Browse, grid | round-15.html | P2 |
| Album open | round-15.html | P3 |
| Item menu sheet | round-15.html | W-sheet |
| Keyboard | round-15.html | W-keys |
| Alarms list | round-15.html | W-alarms |
| Alarm editor | round-15.html | W-alarm |
| Pick a source | round-15.html | W-source |
| Settings, two columns | round-15.html | W-settings |
| Brightness | round-15.html | W-bright |
| Full-screen menu | round-17.html | W-menu, variant C (sizes: section 3) |
| Night theme, alarm volume | round-19.html | T, V, variant A (sizes: section 3) |

Not drawn: the night colours of the Clock, the Off view and the battery display, which follow
the Clock, and the Settings sub-pages other than Brightness, Night
theme and Alarm volume.

## Order of the code

A page not yet adapted stays in the centred square, as today. Each task also does the battery
display of its pages (section 4).

| Task | Pages | Size | Depends on |
|---|---|---|---|
| a | Choice of the wide layout; Clock day and night, Off view; Alarm ringing, Snooze pending | large | - |
| b | Now playing, volume banner | medium | a |
| c | Queue, Browse list, Alarms list, Pick a source | medium | a |
| d | Settings in two columns and sub-pages | large | a |
| e | Alarm editor | medium | c |
| f | Browse grid, Album open | medium | c |
| g | Full-screen menu | medium | a |
| h | Item menu sheet | small | c |
| i | Keyboard (name and search) | medium | c, d |
| j | Night theme (list and preview), alarm volume | small | d |

The 1280×400 strip has its own order of the code, in [SPEC-strip.md](SPEC-strip.md).
