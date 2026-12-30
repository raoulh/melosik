# SPEC — Melosik (720×720 radio alarm clock, LMS/Lyrion client)

Visual reference: `current.html` (363 screens, openable via `file://`), `kit/kit.css` (tokens and components).
Square 720×720 screen at scale 1, touch, no GPU. Labels are English by default with a complete
French translation (D-29). `current.html` shows the English labels; the screens titled "French
translation" show the French ones. Labels are quoted in English below, with the French label
next to them; section 9 is the complete table.
Landscape screens use the wide layout, specified in [SPEC-wide.md](SPEC-wide.md); the
1280×400 strip has its own layout, in [SPEC-strip.md](SPEC-strip.md).

## 1. Locked decisions
| Point | Choice | Reason |
|---|---|---|
| D0 | Blurred cover art background, white text | Consistent with reference R2 |
| D0b | 720×720 | Target screen |
| D1-B | Now playing: cover art on the left, title/artist/album on the right, waveform, 3 buttons | Cover art readable without animated zoom |
| M-menu A, replaces D2-C | Full-screen menu: the clock and the track side by side, then four large keys in 2×2 | the six rows of D2-C gave way to tiles that also show the time and the track; still a single opaque surface |
| D3-B | Centered clock, two cards (alarm, playback) | Readable from afar |
| D4-C | Browse: list or grid, toggle in the header | Both uses, a single gesture |
| D5-A | Playback waveform (fallback D5-B simple bar) | Precomputed waveform; bar if unavailable or disabled |
| D7-B | Alarm editing: ▲▼ hour/minute, long press = fast scroll, days as 88 px pills | No animated wheel |
| D8-A | Ringing alarm: Snooze (amber) above, Stop (white) below | Big stacked blocks, safe gesture when half awake |
| D9 | Three night themes on #000: amber #b8741a, dimmed white #8a8a8a, dark red #b81c1c | Chosen in settings, preview included |
| D10-C | Cantarell font | Human's choice |
| Q1-C | Nothing more on the home screen | See constraint below |
| D12-A | Ringing screen on the built-in sound: same layout, header says "Server unreachable · built-in sound" | Same gestures whatever the source |
| D13-C | Deleting an alarm: swipe the row left to reveal a white Delete key, then a confirm screen | No delete key in the list at rest, confirm before any loss |
| D14-C | Alarm source: a "Source" row in the editor opens a "Pick a source" screen (Built-in sound, Favorites, Playlists, Albums, Folders) | Keeps the editor short, works offline for the built-in sound |
| D11-A | No server found at start-up: the Clock screen stays, with a banner giving the next search and two rows, "Search again" and "Enter a server" | The clock and the alarm stay usable |
| D15-C | Alarm volume: a row next to the source in the alarm editor opens a full "Alarm volume" screen; Settings holds the default on the same layout | Large control, room to say which value applies |
| Q1-A | Ringing: the Snooze key is amber in every night theme, dark red included | Found at once when half awake |
| Q5-A | Language: a "Language" screen with radio rows, opened from Settings | Same pattern as the other choice lists |
| K1-C | On-screen keyboard: rows of five keys 140×88, QWERTY in English, AZERTY in French, pages "123" and "#+=", numeric pad for an address | Large keys, no narrow target on 720 px |
| S1-A | LMS server: one list, "Automatic search" at top, found servers, "Enter an address" | Every way to reach a server on one screen |
| N1-A | Player name: the "Player" row of Settings opens the keyboard with the current name | No intermediate screen, no room list |
| W1-A | Network: one list, wired network and Wi-Fi networks; the screen and its row are called "Network", cable or not | "Wi-Fi" is wrong for a list that also shows Ethernet |
| T1-B | Night theme: touching a theme opens a full-screen preview, nothing changes before "Use this theme" | The theme is seen as it will be at night |
| R1-B | Dark red night theme is #b81c1c (3.22:1 on black) | Reaches the large-text threshold and stays dim |
| M1-B | Context menu: a bottom sheet with the item and a close key, three big keys, then the other entries as rows | The three usual actions are always in the same place; the list stays visible behind |
| M2-B | A "⋯" key on every list row, long press everywhere; no key on the grid | The menu is visible on lists, at the cost of 76 px of title width |
| M2b-A | After adding, an opaque banner at the bottom for 2 s | The result of an action that changes nothing on screen is said in words |
| M3-B | The menu applies to Browse rows and grid, queue rows, and the cover or title of Now playing | The playing track has its menu without a key added to Now playing |
| F1-C | Queue: "Move" then a tap on the new place; swipe left to remove | No row follows the finger; removing uses the gesture of the alarms |
| F2-A | Queue: "Save as playlist" and "Clear queue" behind "⋯" in the header, clearing is confirmed | The two rare actions take no row of the list |
| R8 Z1-B | Snooze on the Clock: the resume line and a white Stop block, held 1 s, replace the two cards | Ends the repeat from the screen already shown; a short or stray touch stops nothing |
| R8 Z2-C | Same at night: the first touch keeps the night theme and shows a big Stop key for 5 s | Nothing bright lights up; stopping takes two touches |
| R8 S1-B | "Current playlist" is the second row of "Pick a source", below the built-in sound | The two sources picked in one touch come before the categories |
| R8 S2-A | The current source is marked on its category row (filled dot and source name) | Visible before any browsing |
| R8 A1-A | Alarms of an absent server: a banner with "Choose a server", alarms and add greyed | One explanation for the whole list, and one key to the fix |
| R9 V1-B | Volume: banner at the top, replaces D6-A | It hides only the page title and, on Now playing, the pill, for 2 s; transport keys and rows stay visible and touchable |
| R9 P1-A | Repeat and shuffle: a pill in the Now playing header opens a "Playback" sheet | Both states are read on the Now playing screen without two more buttons |
| R9 P1-B keys | Repeat and shuffle keys at the head of the queue, in addition to the pill | Practical |
| R9 R1-B | Search: field at the top of the results, last five searches, results by category | A past search is run again with one touch, without typing |
| R10 L1-A | An opened list starts with a header (cover, name, count, duration) and a row "Play all", shuffle, add to end, scrolling with the list | Reason not given |
| R11 G1-A | Settings is one scrolling list, grouped under titles | Every setting is one touch away; reason not given |
| R11 E1-A | Brightness: two sliders, day and night, on one page | Reason not given |
| R11 N1-A | The Night page holds everything on one screen: what happens now, the choices, the hours | Reason not given |
| R11 V1 own design (D-54) | Turned off: a bigger clock, the next alarm small at the bottom, no menu key; a touch turns the player on; after a time without playback it turns off again | Design given by the human; V1-A and V1-B refused |
| R11 D1-A | Time zone picked by region then city, without a keyboard | Reason not given |
| R11 A1-B | About is one screen without scrolling; network details and licences one touch away | Reason not given |
| R13 B1 mixed (D-53) | On battery: icon and word on the Clock, the icon alone in the corner of every other page | Design given by the human |
| R13 Q1 | Battery level as a bar or a percentage, chosen with a setting | The human wants both |
| R13 Q2-B | The indicator shows on battery only | Reason not given |
| R13 Q3-A | Low starts at 20 % | Reason not given |
| R13 Q4-C | The light goes down only when the battery is low | Reason not given |

Constraint lifted: the brief limited to three touches; the human lifted it. Q1-C leaves 4 touches (menu, Browse, Favorites, radio).

## 2. Screens (sections of current.html)
Screen names are the section names of the mockup (the French name in parentheses).
- Clock (Horloge) (33): day, no alarm or playback, LMS unreachable, no server found (EN, French, +30%), network down (banner), 3 nights, night without alarm, French translation, +30%, snooze by day (at rest, held, network down, no server), snooze by night (at rest and after a touch, three themes), built-in sound announced.
- Now playing (Lecture) (28): playback pill and "Playback" sheet, volume banner, waveform, bar fallback, volume, light cover art `.art-w`, dark `.art-k`, long texts, missing cover art, loading, nothing playing, LMS unreachable, network down, error banner.
- Menu (4), Queue (File d'attente) (21), Browse (Parcourir) (44, the header of an opened list among them), Context menu (17), Alarms (Réveils) (33, including D7-B editing, source row, swiped row, delete confirm, Pick a source with its current source and unknown category, Alarm volume of one alarm, alarms of an absent server), Ringing alarm (Réveil qui sonne) (9, including the built-in sound variant and dark red with amber Snooze), Settings (Réglages) (20, including night theme choice, Default alarm volume and Language).
- Brightness (Luminosité) (7), Night (Nuit) (10), Turn off when idle (Éteindre au repos) (2), Battery level (Niveau de batterie) (2): the pages opened from Settings.
- Date and time (Date et heure) (12), About (À propos) (7): the pages and their sub-pages.
- Turned off (Éteint) (8): the off view by day and by night, with and without a next alarm.
- Battery (Batterie) (10): the indicator on the Clock and on the other pages, low, not responding, at night and when turned off.
- Pressed states (9): each kind of target at rest and pressed (section 3).
The Alarm volume screen is reached from the alarm editor and from Settings, Language from Settings.
- Keyboard (18): Wi-Fi password (empty, typing with key popup, masked, revealed, 63 characters), pages "123" and "#+=", numeric pad and its error, in English, French and +30%.
- LMS server (19): list, search, connecting, failures, no server, address typed, server set at start-up.
- Player name (13): keyboard with the current name, empty name, saving, saved, server unreachable, name set at start-up.
- Network (23): list with and without cable, connecting, wrong password, open network, detail, forget, no network, first start.
- Night theme preview (7): full-screen preview of each theme.
- Network, LMS server and Player are rows of Settings, and Night theme preview is reached from the Night theme screen; the keyboard is opened by these screens.
Navigation: menu from every header (`hdr-l`), back `<` on the left, contextual action on the right (`hdr-r`). The left key follows how the page was opened (D-40): opened from the menu, the header shows the menu key; pushed from another page, it shows back `<`. The Queue shows the menu key when chosen from the menu and back when opened from Now playing's queue key (added 2026-12-21); Browse does the same at its first level. Back undoes the last step (D-42): a page chosen from the menu goes back to the menu, a page opened by a link to the page holding the link, a Browse level to the level above, at the row left.
With a sheet open, Back closes the sheet and stays on the page. While a queue track is being moved, Back and "Cancel" both drop the move.

## 3. Kit and tokens (`kit/kit.css`)
- Targets: `--touch` 88 px; rows `.row.m` 100 px, `.row.l` 120 px.
- Text: body 28 px, artist 32 px, title 36 px, clock 200 px, Off screen clock 240 px (digits
  and ":" only), plus 230, 220 and 210 px for the wake-up animation (section 5). Cantarell.
- Spacing `--gap` 24 px; radius 20 px.
- Background: blurred cover art, `--shade` .6, `--vignette` .55, `--base` #1a1214. Cards `--card` rgba(0,0,0,.30) or `--card-solid` #1f1618.
- Text `--fg` #fff, `--fg-dim` white .92, `--line` white .18, `--disc` white .16.
- Components: `.pl-*` (now playing), `.ck-*` and `.card` (clock), `.row`, `.sw`/`.swt` (switch), `.sel` (radio), `.day` (day pill), `.btn`, `.banner`, `.state`, `.spin`, `.skel`, `.ovl`, covers `.art-a..f`, `.art-w`, `.art-k`, `.art-none`/`.cover.none`.
- Icons: solid SVG sprite `<use href="#i-...">`, including stop, moon, plus, warn.
- Keyboard: field with cursor, placeholder, eye toggle and character counter; letter keys 140×88, six rows of five; bottom row with page key, space and primary key; key popup; numeric pad. Its styles are in `current.html`, not in the kit.
- Icons of the Network and Settings screens (level, wired network, lock) are in the sprite of `current.html`.
- Row "⋯" key: 88×88 at x=628, 6 px under the top of the row; the row text narrows to 484 px in Browse and 412 px in the queue, where the play mark of the current track sits 112 px from the right.

### Bottom sheet

- Opaque `--card-solid`, top corners 28 px, a static veil over the page behind. Header: cover 88×88 at 24 px from the left and 16 px under the sheet top, title and artist, close key 88×88 at x=616.
- Three action keys 208×136 at x=24, 256 and 488, 120 px under the sheet top, `--disc` fill, radius 20 px, icon above the label. A long label wraps on two lines.
- Other entries: rows of 88 px under the keys, with an icon and, for an entry that opens a list, a chevron.
- The sheet is as high as its entries, its top never above y=96. Album menu drawn: top 352, one row. Track menu: top 96, four rows visible below y=368, the others scroll; header and three keys stay in place.
- It opens complete with the three action keys (those that apply to the item), and nothing is asked of LMS (2026-12-27). The last row, "More…", asks for the other entries, and has three states: offered; waiting, with a small spinner and "Loading…"; failed, "Couldn’t load · Retry". The entries LMS gives take its place; if there is none, the row goes.
- Waiting and server error: top 360, height 360. Queue header menu: top 392, height 328, two rows of 100 px at y=504 and 608.
- Banner over a list: 672×88 at (24, 608). Move hint: 672×80 at (24, 624).

### Volume banner

- 480×72 at (120, 4), opaque, the same shape, place and duration on every screen, ringing included.
- At volume 0 the icon is the muted speaker.
- Hidden after 2 s. It takes no touch. While shown it covers the page title and, on Now playing, the pill.
- Gap to the digit ink below: 16 px on the day clock, 8 px while ringing (the time is not moved), 110 px at night.
- Night themes, figure on ground: amber #b8741a on #150e04, dimmed white #8a8a8a on #111111, dark red #b81c1c on #140404; rail #4a3310, #383838, #490c0c.

### Playback pill and "Playback" sheet

- Pill in the Now playing header: touch area 360×88 at (180, 0), plate 72 high at y=8, rgba(0,0,0,.45). It shows the repeat and shuffle states; between them, the place of the track in the queue. On a radio it reads "Live radio" (360×72 at (180, 8)) and is not a key.
- Sheet: full-screen veil rgba(0,0,0,.6); opaque --card-solid panel 720×376 at y=344, top radius 28; title 36 px bold at (24, 344), 88 high; close key at (616, 344).
- "Repeat" label at y=440 and "Shuffle" label at y=584, 40 high; three segments per row, 216×88 at x=24+i×228, y=484 and y=628, radius 20, icon and label, 28 px semibold, gap 10.
- Selected segment: fill #fff, text #1a1214. Others: rgba(255,255,255,.14).

### Queue mode keys

- Two keys 328×88 at x=24 and x=368, y=100, radius 20, rgba(255,255,255,.16), 28 px semibold, gap 12. The rows start 103 px lower.

### Search field and recent searches

- Field at the top of the results; on the keyboard screen it is 576 wide at x=120, with a clear key.
- Recent-search rows: 100 high, touch area 88, the search words and the day.

### Round 9 components at other sizes

- 480×480: everything scales (volume banner 320×48).
- 800×480 and 1280×400: as long as the app shows a centred square on these screens, the volume banner follows the scale of that square (320×48 and 267×40), between its two header keys; "480 wide" applies to a future layout using the full width. The pill sits in the middle of the header; the sheet is at most 720 wide and at 400 high takes almost the whole height; the queue keys stay at the head of the list; search follows the keyboard and list layouts.

### Header of an opened list

Measures at 720×720.

- Page header 88 px, with the 88 px back key at x 16 and the title at 36 px. The header of the list starts at y 96.
- With a cover: opaque 160×160 at x 24; text at x 208, width 488: name 36 px semibold on 44 px lines, artist 32 px, count and duration 28 px.
- Without a cover the text starts at x 24. A folder has a 72 px icon at x 28 and its text at x 124.
- Action row 100 px high, 10 px under the header: "Play all" takes the width less 214 px, with a 72 px white disc at x 28 and its label at x 124. Two 88×88 keys (shuffle, add to end, icon only) at x 518 and 616, 6 px under the top of the row.
- The list starts 108 px under the top of the action row, with 100 px rows every 103 px.
- Banner 672×88 at (24, 608).
- Pressed: the row takes a white frame, a key a white ring.
- 800×480 and 1280×400: as long as the app shows a centred square on these screens, the header follows the scale of that square and scrolls with the list; the two layouts below apply to a future layout using the full width.
- 800×480: cover 200 at (24, 96), text under it from y 306 on 304 px (the name may take two lines); action row at (340, 96), 454 px wide; list from y 199, 460 px wide.
- 1280×400: cover 200 at (24, 96), text at (248, 112) on 320 px; action row at (590, 96), 690 px wide; list from y 199, 690 px wide.

### Pressed states

They apply to the whole application, Back and the transport keys included.

| Kind | At rest | Pressed |
|---|---|---|
| Icon only (Back, Menu, "⋯") 88×88 | icon alone | round `--disc` plate |
| Previous / Next 88×88 | icon alone | round `--fg` fill, `--base` icon |
| Play / pause 120×120 | round `--disc`, 64 px icon | round `--fg` fill, `--base` icon |
| Outlined key | `.btn` | `--disc` layer over `--card-solid` |
| White key | #fff, text #1a1214 | `--card` layer over #fff (about #b3b3b3) |
| Amber key | #f0a030, text #1a1214 | `--card` layer over #f0a030 (about #a87022) |
| Row | no fill | `--disc` fill |
| Card | `--card` | `--disc` layer over `--card` |
| Menu tile | rgba(255,255,255,.10) | opaque #6a5a5e |
| Grid thumbnail | cover and title | `--disc` plate extending 8 px around the cover and its title, radius 6 px |
| Switch | `.sw` | `--disc` layer around the switch, in the shape of its touch area (136×88, fully rounded) |
| Up / Down 88×88 | icon alone | round `--disc` plate |
| Sheet action key 208×136 | `--disc`, radius 20 px | `--fg` fill, `--base` text and icon |
| Keyboard key | its own fill | #fff fill, #1a1214 label; a letter also has its popup, up to the lift |
| Keyboard key white at rest (main key, Shift on) | #fff | `--card` layer over #fff |
| Hold block (Stop during a snooze), 672×216, radius 28 | #fff | #e3d9dc fill advancing from the left while held |
| Night Stop key, 672×176 | outlined, theme colour | layer of the theme colour at the strength of `--disc` |
| Playback pill | plate rgba(0,0,0,.45) | plate rgba(255,255,255,.34) |
| Sheet segment | rgba(255,255,255,.14), or --fg fill when selected | --fg fill, text #1a1214 |
| Queue mode key | rgba(255,255,255,.16) | rgba(255,255,255,.34), inset 4 px --fg outline |
| "Play all" row | no fill | `--disc` fill, inset 4 px --fg outline |
| Shuffle and "Add to end" keys of an opened list | rgba(255,255,255,.16) | rgba(255,255,255,.34), inset 4 px --fg outline |
| Search field | field | rgba(255,255,255,.3) fill, inset 4 px --fg outline |

No pressed state is drawn for the black screens (night, ringing) beyond the white and amber keys of this
table, nor for disabled keys: nothing else light ever flashes on them. A key that does nothing shows nothing.
The two keys of a night theme preview take a layer of the theme's colour at the strength of `--disc`,
in the shape of the key (round plate for the close key). The night Stop key takes the same kind of layer.

A tap is seen from its first frame and for at least 120 ms, then fades within 150 ms. Where the finger may
still scroll a list, swipe a row or slide a page (Clock, Now playing, night theme preview), a finger that
stays down lights the key 100 ms after it lands: a key lit at once would flash at every slide. A key lit that
way goes out when the movement starts, and a press that slides out of its key goes out. A row whose action
waits for the server keeps its fill at half strength until the answer.

## 4. States and behaviors
- Loading: `.skel` skeletons + `.spin`, never an empty screen. An opened list that is loading is the exception: it shows the skeleton rows without a spinner for the first 3 s. After 3 s without a first row, Browse, the source picker, the Queue and an opened list show the spinner with "The server is slow to answer". Empty: icon, title, action ("Add an alarm"). Server error: full-screen `.state` with "Retry"; on an already filled screen, opaque banner at the bottom. Network down: banner, content kept.
- Long texts: title 2 lines then ellipsis; never permanent automatic scrolling. Missing cover art: `.cover.none` square with a note.
- Long press ▲▼: fast scroll. The "Long press: fast scroll" hint is removed from the editing screen because the Volume row takes its place.
- No server found: banner "No server found · searching again in {n} s", rows "Search again" (searches at once) and "Enter a server" (opens the address entry of Settings).
- Alarm volume: one screen for one alarm and for the default. For one alarm, "Use default" shows active when the alarm's volume equals the default volume.
  - LMS 9.1.2 keeps a volume per alarm (`alarm update id:… volume:…`) and a default (`alarm defaultvolume volume:…`).
  - The `alarms` list always returns a `volume`, the default when the alarm has none of its own, without saying which case applies, and no command brings an existing alarm back to the default. How "Use default" is applied (recreating the alarm without a volume) is left to the implementation.
  - The screen goes no lower than 10 %, for one alarm and for the default, with the keys and the rotary knob; at 10 % the "−" key is greyed. A lower value set in LMS is shown and rings as is: "+" brings it to 10 %, "−" is greyed and does nothing.
- Language: applies at once; the server is not restarted.
- Ringing alarm: black background, time 200 px, amber Snooze (duration and resume time), white Stop.
- Ringing alarm on the built-in sound (server or network unreachable): same screen, header "Alarm · Built-in sound" or "Server unreachable · built-in sound".
- Delete: swiping a row left reveals a white "Delete" key (`i-trash`), 120 px high and at least 128 px wide, wider if the word needs it ("Supprimer", longer languages); the row moves by the width of the key. It opens "Delete this alarm?" with Cancel and Delete. Nothing is deleted without that confirmation.
- Browse in selection mode (from "Pick a source"): the same lists, tapping an entry picks it as the alarm source and goes back to the editor.
- Night: #000, time + date + next alarm only, color of the chosen theme.
- Settings list: see "Settings" below. A server or a name set at start-up keeps its value, with a lock instead of the chevron. The Network row shows the Wi-Fi name with its level icon, or "Wired".
- Night theme preview: the Night theme list marks the current theme. Touching a theme shows it full screen with its name, the time, date and next alarm, three dots and "Use this theme". A swipe or the knob moves between themes. "Use this theme" applies it and returns to the list; the close key (top left, 88×88) or Back returns to the list and changes nothing.

### Menu

A single opaque surface over the page it was opened from: its blurred art under a
rgba(0,0,0,.3) veil. Six destinations, no list: the clock and the track side by side, then four
large keys in 2×2. Positions are for 720×720.

| Element | x, y | Size | Content |
|---|---|---|---|
| Power key, accessible name "Turn off" | 16, 0 | 88×88 | power icon |
| Title "Menu" | 168, 0 | 384×88 | `--title-font`, centred |
| Battery | 560, 20 | 48 | icon alone, only on battery (below) |
| Close | 616, 0 | 88×88 | close icon |
| Clock tile | 16, 100 | 336×284 | time (96px, line 116), date, "Clock" |
| Now playing tile | 368, 100 | 336×292 | cover 160×160, title, artist |
| Queue, Browse tiles | 16 and 368, 400 | 336×144 | icon, name, subtitle |
| Alarms, Settings tiles | 16 and 368, 560 | 336×144 | icon, name, subtitle |

- Tiles: rgba(255,255,255,.10), radius 24 px, the whole tile is the target.
- Clock tile: content centred: time, date, then the entry name "Clock" (36px, line 44). The
  next alarm is not on this tile: it is the Alarms subtitle.
- Now playing tile: content centred, gap 4, padding 0 16. Cover radius 6 px; title 34px, line
  40, two lines then ellipsis; artist in `.ts`. No "Now playing" label: it is the accessible
  name. The tile always leads to Now playing.
- Destination tiles: a row, left aligned, gap 12, padding 0 12 0 16: 80 px icon, then a column
  with the name (34px, line 40) and the subtitle (`.ts`, line 32). Each takes two lines at most
  and is cut with "…" beyond; on a bottom key (Alarms, Settings) both on two lines fill the 144.
  Subtitles: "{n} tracks" or "1 track" for the Queue, the next alarm for Alarms, as before.
- Rendering: the veil and the tiles are static; the menu fades in, without zoom; a press is an
  opaque background (section 3). It is redrawn only when the minute, the track or a subtitle
  changes. It has no night version: at night it only opens from the day clock woken by touch.
- The 160 px cover is 107 px at 480×480 and 800×480, 133 at 1024×600, 240 at 1080×1080. Wide
  screens have their own placement.

States:

| State | What changes |
|---|---|
| Key pressed | that tile takes the pressed fill |
| Nothing playing | note icon (72 px) on #3b3033 for the cover, "Nothing playing", no artist, no Queue subtitle, plain #2a2326 instead of the blurred art |
| Radio without cover | radio icon for the cover, station name as title, station artist below |
| Server unreachable | warning icon for the cover, "Server unreachable", no Queue subtitle, plain #2a2326 |
| Very long title | two lines then ellipsis; the tile does not grow |
| No enabled alarm | "No alarm" as the Alarms subtitle |
| On battery | the icon left of the close key; the title stays centred between the keys |
| French, longer labels | names and subtitles wrap to two lines at most each, then ellipsis |

### Settings

One scrolling list under four titles, one touch per setting. Sizes below are at 720×720; a landscape screen uses the wide layout ([SPEC-wide.md](SPEC-wide.md)).

- Section title: 28 px weight 600, dim, left edge 28, in a block 56 high. Rows 90 high. The list starts at y=88 under the header (viewport 632 high), with a 4 px scroll thumb (white at 40 %) at x=710.
- The scroll position is kept when returning from a sub-page.

| Group | Row | Value shown | Present when |
|---|---|---|---|
| Screen | Brightness | "Day 80% · night 15%" | the device has a backlight |
| Screen | Night | "22:00 to 07:00 · Amber" | always |
| Screen | Turn off when idle | "5 minutes", or "Never" | always |
| Screen | Battery level | "Bar" or "Percentage" | the device has a battery module |
| Sound and alarm | Alarm volume | "35%" | always |
| Sound and alarm | Playback waveform | switch, sub "Plain bar when off" | always |
| Network and server | Network | Wi-Fi name and level icon, or "Wired" | always |
| Network and server | LMS server | server name | always |
| Network and server | Player | player name | always |
| Device | Date and time | "Europe/Paris · 24 h"; "24 h" alone when the device cannot set its clock (D-50) | always |
| Device | Language | language name | always |
| Device | About | "Version, credits" | always |

A setting the device does not have is absent: no greyed row, no gap, no message. The four titles remain without backlight and battery.

### Brightness

- With a light sensor, first a row "Follow room light", sub "Uses the light sensor", with a switch, 112 high at y=100. The sliders then start at y=252. Without a sensor, no such row.
- Two sliders, 176 apart: "Day" and "Night", or "In a bright room" and "In a dark room" while following the room light. Label 32 px bold at left 32, "NN %" right-aligned at 32 px. The touch area is 656×88 from 52 below the label; track 12 high (radius 6), knob 40.
- Minimum 5 % for both, or the platform's `backlight.min_percent` if higher (8 % on enclosure A); Night is limited to 20 % (proposed, see open questions).
- While Night is dragged, the screen takes that level and y=640 reads "Screen shows the night level". The day level returns on release.
- Knob devices only: the slider the knob moves has an 8 px ring (white at 30 %), and y=640 reads "The knob moves the circled slider." (28 px, dim, centred).

### Turn off when idle

- A list of choices, rows 100 high from y=96: "1 minute", "5 minutes", "15 minutes", "30 minutes", "1 hour", "Never". The current one is marked; the row in Settings shows it, "Never" included.
- Default "5 minutes". The same delay applies on mains and on battery.
- The countdown starts when nothing plays and restarts at each touch or knob turn. It never stops playing audio.
- When the device turns off by itself, the LMS power state of the player is updated as for a turn
  off by hand. With the server unreachable, the screen still turns off and LMS receives the state
  when it is back (proposed, see open questions).

### Off

The player is off in the LMS sense (player power). The screen shows the Off clock, not a black screen.

- At 720×720: time at top 170, box 260 high, 240 px weight 200, letter spacing -2; date at top 444,
  title size, weight 300; next alarm line at top 652, 48 high, body size, opacity .85, alarm icon 32
  and "Tomorrow 06:45". No next alarm, no line. In 12-hour form, "AM"/"PM" follows the time at 48 px
  (see "Formats").
- The 240 px size is new: the embedded font needs only the digits and ":" at that size.
- No button, no menu key, no other information except the battery (below).
- Day and night follow the same rule as the Clock: by day white on the dark plain background, at night the theme colour on #000.
- The whole screen wakes the player. The first touch turns it on and goes to the normal Clock
  through the wake-up animation (section 5); at night it shows the day Clock. It activates nothing
  else and does not restart the music.
- A knob turn does the same (the turn that wakes changes no volume), and so does a press of the knob
  (the press that wakes neither plays nor pauses).
- Press of the knob (chosen by the human on 2026-12-29): it plays or pauses, like the key of Now
  playing, on every page. It does nothing while an alarm rings or is snoozed.
- The player turns off by itself after the delay of "Turn off when idle", or from the menu: a power
  key at the top left of the menu header, opposite the close key, accessible name "Turn off". The
  menu tiles below are not affected.
- The alarm rings from the Off screen.
- Other sizes: the same centred column, scaled (160 px time at 480×480, 200 px at 1024×600).

### Battery

Shown only when the battery module answers, or the device configuration says there is one. No remaining time is ever shown. The percentage follows the discharge curve of the pack, given by the device configuration.

- On mains or charging, nothing on any screen.
- On battery: on the Clock, a pill at top 340, 48 high, with icon and "On battery"; every other page shows the icon alone, 64×32, right 24, in the 88 px header band.
- Low (20 % or less): "Battery low", and only then the light goes down. The light-sensor
  thresholds do not change.
- Low light (proposed): the day light is capped at 50 %; a level the person set lower is kept.
  The night light does not change (20 % at most). Measured on the board without the amplifier
  (2026-12-26): 2.0 W at 100 %, 1.45 W at 50 %, 1.34 W at 20 %, 1.30 W screen off. Below 50 %
  almost nothing more is saved and the screen is harder to read.
- Level: "Bar" is a battery icon filled with one to three segments (one is low); "Percentage" adds " · 60 %" to the pill, approximate, in steps of 10. "0 %" shows only at the bottom of the discharge curve: from 1 to 14 % it is "10 %". Never a level while charging.
- Low banner, 80 high: top 316 on the Clock, where it takes the place of the pill, 624 on other pages. "Battery low" and "Plug in, or the 06:45 alarm may not ring", or without alarm "Plug in the device". As with "No network": it stays on the Clock while not plugged in; on other pages a touch closes it and it returns on the Clock.
- Night: the indication only on battery or low, in the theme colour, no banner, no extra light. It sits between the date and the next alarm, at top 440 (48 high).
- Off screen: the "On battery" line at top 520 (48 high, icon 28), the low banner at top 516.
- A configured module that does not answer: "Battery not responding" on the day Clock, icon with "?".

"Battery level" page: rows at y=104 "Bar", sub "Three segments", and y=200 "Percentage", sub "Approximate, in steps of 10"; the current one is marked.

### Night

Header title "Night". A status card at y 94: what holds now (32 px 600, centred), a second line
at y 142 (28 px dim), then a divider at y 190.

| Status | Second line |
|---|---|
| Day now | Night starts at 22:00 |
| Night now | Until 07:00 |
| Night now | The room is dark |
| Day now | The room is lit |
| Night at any hour | Shows after 1 minute without a touch |
| Night is off | The screen keeps the day theme |

From y 192, one radio row per mode, 96 px high (radio at left 28, label at left 100):

- "Between set hours" (default without a light sensor, 22:00 to 07:00), with the two times as
  buttons of 130 x 88 at x 414 and 562, a dash between them;
- "When the room is dark" (only with a light sensor, and then the default; dark for 30 s);
- "Always";
- "Never".

Then the "Night theme" row (96 px, value "Amber", moon icon). A tip of 28 px dim, centred at
y 650 (y 678 when the rows fill the page, hidden with "Never" if there is no room): "Night shows
after 1 minute without a touch." The delay is fixed (proposed). Without an adjustable backlight
the page is the same: night changes the colours, not the brightness.

A touch on a time opens a sheet: black scrim at 55 %, sheet from y 220 (500 px high, top
corners 32 px), title "Night starts at" (32 px 600, y 244), hours and minutes columns (x 160 and
400, 160 wide) with "+" at y 308, the value (72 px 600) at y 408 and "−" at y 516, ":" between
them, and a "Done" button 256 px wide at x 232, y 624.

Value of the Settings row: "22:00 to 07:00 · Amber".

### Date and time

All pages of this section: back icon and title in the header; list rows 96 high from y 100,
chevron at right 20, no icons.

**Date and time page**, header "Date and time". Rows, top to bottom:

| Row | Second line | Control |
|---|---|---|
| Time zone | zone, "Europe / Paris" | chevron |
| Time from network | "Set automatically", "Waiting for the network" or "Off" | switch, on by default |
| Set date and time (only when the switch is off) | "Monday, November 30 · 06:42" | chevron |
| Time format | none | label 300 wide; two keys 130 × 88, "24 h" at x 424 and "12 h" at x 562, the current one on |
| Date format | today in the chosen format | chevron |

A device that cannot set its clock (D-50) has the last two rows only, from the top: the formats
belong to the application.

The language is left off this page on purpose: it has its own row in the Device group.

**Time zone**, header "Time zone": the list of regions (Africa, America, Asia, Atlantic,
Australia, Europe, Indian Ocean, Pacific), then the cities of the region under its name as
header. No keyboard. "UTC" closes the list of regions: it opens nothing, a touch applies it, and
it carries the check icon of the cities when it is the zone of the device.
Default zone: UTC. Label at left 32, 420 wide. Region rows: chevron at right 28. City rows:
local time 28 dim at right 88, check icon on the current city. City names stay in English
(proposed), sorted as they read: "New York", and "Buenos Aires, Argentina" for a name in three
parts. The list opens on the current city, the list of regions on UTC when it is the
current zone. Scroll thumb 8 × 120, radius 4, white 60 %, at right 6,
y 104; its length follows the list, as on the other pages.
A list of zones not read yet leaves the page empty under its header, without a word nor a
spinner: it is read in an instant. A device with no zone to offer shows the row "UTC" alone.

**A change under way or failed** (time zone, time from network, date and time): the row keeps the
value of the device until the device has answered, and takes no other touch until then. A failed
change shows the banner of an action refused, "Couldn’t do that", at the bottom; on "Set date and
time", whose keys reach the bottom, the same words are the second line of the header.

**Battery low on "Set date and time".** The banner would cover the "−" keys: here its title alone,
"Battery low", is the second line of the header. The words of a failed change come before it.

**Date format**, header "Date format": rows 96 with a radio 44 at left 28 and the label at
left 100, 590 wide: "Monday, November 30", "Monday 30 November", "30/11/2026", "2026-11-30".
In French the first two are "Lundi, novembre 30" and "Lundi 30 novembre". The label is today, once
in each format. Without a choice, the radio is on the order of the language: the first in English,
the second in French.
At y 520, x 32, 656 wide, 28 dim centred: "The Clock uses this format, day and night."

**Set date and time**, header "Set date and time". No "Done" key: each step applies.

| Group | "+" y | value y | "−" y | value type | columns (x, width) |
|---|---|---|---|---|---|
| time | 120 | 222 | 320 | 72, weight 600 | hours 180, 160; ":" 320, 80; minutes 380, 160 |
| date | 424 | 522 | 588 | 40, weight 600 | day 64, 160; month 240, 240; year 496, 160 |

The month is in full letters. The "+" and "−" signs are 72 for the time and 40 for the date, as
the values. In 12 h the hours count 12, 1 to 11, with "AM" or "PM" (28) after them.

**Formats.** One choice for the whole device, applied to every page at once: 24 h by default, and
the long date in the order of the language. The date is written in the language of the
application. No first day of week setting (proposed).

In 12 h an hour has no leading zero; midnight is "12:00 AM" and noon "12:00 PM". In a line of text
the time is whole, "6:45 AM", and does not break before "AM". Where the time is large, "AM" or "PM"
is smaller, on the same baseline, a quarter of its own size after the digits, and the whole is
aligned as the time alone was, centred nearly everywhere:

| Place | Digits | "AM", "PM" |
|---|---|---|
| Clock, night Clock | 200 | 48, weight 200 |
| Off | 240 | 48, weight 200 |
| Ringing screen | 200 | 48, weight 600 |
| Next alarm card | 80 | 36, weight 300 |
| Clock tile of the menu | 96 | 28, weight 600 |
| Alarm list, sample of a night theme | 56 | 28, weight of the digits |
| Hours of an editor or of a sheet | 80, 72 | 28, weight 600 |

Each digit of the minutes has the width of a "0", so that nothing moves when the minute turns.
"12:58 PM" fits beside its digits on every screen size: the suffix never goes under them.
The column of the hours of an editor counts 12, 1 to 11, and goes from 11 AM to 12 PM.

Value of the Settings row: "Europe/Paris · 24 h", or "Europe/Paris · 12 h".

### About

Read only: which device this is, where to find the project, and the IP address. Only what
exists is shown: no "System" line without a system version, no address without a network.

**About**, header "About", no scrolling:

| Element | Position and style |
|---|---|
| "Melosik" | x 32, y 112, 390 wide, 56, weight 700 |
| "Application 0.1.0" | y 196 |
| "System 0.1.0" | y 238; only with a system version, and the lines below then move down 42 |
| "Linux 6.1 · armv7" (kernel and architecture) | y 238 (280 with the system line), 28 dim |
| "by raoulh" | 42 below the previous line, dim |
| QR code | (444, 112), side 244 |
| "github.com/raoulh/melosik" | y 388, 32 |
| row "Network", second line the IP address | y 456, 96 high |
| row "Licences", second line "GPL-3.0-or-later · libraries and fonts" | y 552, 96 high |

Rows: label at left 32, 580 wide, chevron at right 20. The QR code holds
`https://github.com/raoulh/melosik`, error correction M, 4-module quiet zone, black on
white in both themes, crisp edges.

**Network**, header "Network": key and value pairs from y 112, one every 104; key 28 dim,
value 32, 36 below the key: "Wi-Fi", "IP address", "MAC address", "Music server" (host and
port; a host too long is cut and the port stays), "Player name". Without network: "Network" / "Not connected" at y 112, "MAC address"
at y 216, "Player name" at y 320.

**Licences**, header "Licences": rows from y 96, one every 96, the name with its licence:
Melosik GPL-3.0-or-later, Slint GPL-3.0-only, Symphonia MPL-2.0, ALSA library LGPL-2.1,
Cantarell font SIL OFL 1.1, GNU C library LGPL-2.1, libudev LGPL-2.1. Scroll thumb 6 wide at right 6 from
y 104, its length proportional to the part of the list that shows, as in the other lists (200 is
the example for six rows).

**Licence text**, header the name of the component: the text at 30, one line every 46 from
y 108, scroll thumb. Licence texts are in English, never translated.

### Volume

The banner of section 3 appears on each volume change and leaves 2 s after the last one. It takes no touch, so what it covers answers as before.

### A track LMS cannot play

The app shows a banner when LMS says that it cannot open a track: "Can’t play this track", with
the title of the track under it, or nothing under it when LMS gives no title. It is opaque, 672×136
at (24, 548), the place of the other bottom banners, on every page, the Clock and the menu included.
On Now playing it covers the transport keys while it is there, and a touch closes it.

- The music goes on with another track: the banner leaves by itself after 5 s.
- The music stopped because of it: the banner stays until a touch on it, or until music plays. "Turn
  off when idle" keeps its delay, and the banner is still there when the screen is turned on again.
- Several errors in a row: one banner, with the title of the last one.
- Nothing is drawn on a ringing alarm, the night Clock and the off view, and no light is raised. Nor
  over the keyboard, a question, the time sheet of Night or the night theme preview.
- The bottom of a page holds one banner: the answer to what was just touched comes first, then
  this one, then the low battery.

### Playback modes

- A choice in the "Playback" sheet applies at once; the sheet stays open.
- Refused or unanswered: the old value, no longer greyed, and the "Couldn’t do that" banner. With the sheet open the banner stands above it, top at y=192, clear of the segments; "Playlist saved", when it comes while the sheet is open, stands at the same place.
- A queue key advances one state per touch: repeat off, one, all; shuffle off, tracks, albums.
- Rest: pill and keys show the values of the player.
- Waiting: during a move, and while a change is not confirmed, greyed.
- Server or network lost: last known value, greyed, on the pill and the keys.
- Radio: "Live radio" instead of the pill, not a key.
- Empty or loading queue: the queue keys are absent.
- The last queue rows run past the bottom edge; the list scrolls.

### Search

- The field stays at the top of the results. A touch on it, or on a recent search, runs the search again or edits it.
- The last five searches form a single list, kept in the data partition.
- A search limited to a category leads straight to its results; otherwise results are grouped by category.
- Back goes from the results to the search page, then to Browse.
- "Searching…", no result and server lost each have their screen.

### Snooze on the Clock

- While an alarm is snoozed, the line "Rings at 06:54 · in 8 min" and a white block ("Stop", "Press and hold") replace the two cards. On the "no server" screen they also replace the "Search again" and "Enter a server" rows. A banner stays.
- Holding the block for 1 s stops the alarm. Releasing before, leaving the block or swiping the page cancels and sends nothing. A short touch only shows the fill.
- Stopping needs neither the network nor a server. After it the cards come back.
- When the snooze ends, the ringing screen returns and a press in progress is dropped.
- At night, at rest, the screen shows the line "Rings at 06:54". The first touch keeps the night theme and shows the big Stop key for 5 s. A second touch on the key stops the alarm; elsewhere it does what a night touch does (leaves the theme). After 5 s without a touch, back to rest.
- Outside a snooze, the clock and the night screen are unchanged.

### Pick a source

- Seven rows, in this order: built-in sound, current playlist, Favorites, Radios, Playlists, Albums, Folders.
- "Current playlist" ("Whatever is queued when it rings") is picked at once, like the built-in sound.
- The radio dot shows the source of the alarm, whatever the state of the server. A source inside a category is marked on the category row: filled dot and source name.
- LMS keeps only the URL and name of a source, not its category. When the app does not know the category, no dot is filled and "Current: FIP" is written under the title.
- Without a server, only the built-in sound can be picked; the other rows are greyed ("Server required"). The mark of the alarm's source stays.

### Alarms of an absent server

- When the app is connected to another server than the one the alarms come from: a banner with a "Choose a server" key, which opens Settings, LMS server; the alarms and the add key are greyed.
- A touch on a greyed item shows "Cannot be edited without Salon" for 2 s.
- Three alarms show between the banner and the add key: the rows are 100 px apart here, 124 px in the other states.
- With an empty list, the banner and the title "No alarm" stay, without "Add one to wake up to": an alarm cannot be added there.
- The next alarm card of the Clock announces the built-in sound.
- With no server at all, nothing changes from the behaviour described above.

### Keyboard

- English letter rows: qwert, yuiop, asdfg, hjkl., zxcv + Shift, bnm + Delete (two cells). French: azert, yuiop, qsdfg, hjklm, wxc + Shift (wide), vbn + Delete (wide).
- Page "123": 1234567 / 890-_.: / /@!?#$% / &*+=,() then "abc", "#+=", space, Delete, primary key. Page "#+=": the signs '";<>[] / {}\|^~` then "abc", "123", space, Delete, primary key.
- Shift applies to one letter, then releases. Delete removes the character before the cursor. A tap in the field places the cursor; the knob moves it by one character. A key popup shows the character being typed.
- Limits: 63 bytes for a Wi-Fi password, shown as "n/63"; "Connect" is greyed under 8. An accented letter counts for two or more (corrected 2026-12-24). A field at its limit takes no more characters. "Save" is greyed while the player name is empty.
- Playlist name (added 2026-12-26): the field opens empty, with "Playlist name" as its placeholder; it is the only title of the screen. "Save" is greyed while LMS would keep no name of what is typed (empty, spaces, or only characters it cuts). While LMS is asked, the keys take nothing and the text stays. A save that failed shows its reason in the field for as long as the text stays the same.
- A reason in the field (a failed save, a malformed address) is on the right, and the text keeps to its left, on two lines when it is long. Past two lines, the two around the cursor are shown.
- A password is masked; the eye key shows it.
- Address: IP address or host name, optional port, 9000 by default. The numeric pad has 1 to 9, ".", "0", ":", a ":9000" key, Delete, "abc" (letters, for a host name) and the primary key. A malformed address shows "Not a valid address" in the field and greys the primary key until the text changes. The primary key of the pad is 140 px wide: its label holds about 10 characters.
- The close key (top left) and Back leave the keyboard for the screen that opened it and drop what was typed.

### Network

- List: "Wired network" row, checked, only while a cable is plugged; Wi-Fi networks with level icon, lock if protected, "Connected" and a check on the current one. No network in range shows "No network in range" and "Search again".
- A protected network opens the keyboard; an open one connects at once. "Connecting…" carries the network name and "Cancel", which returns to the list.
- Wrong password: "Wrong password", with "Correct it" (keyboard, text kept) and "Cancel" (list).
- A connected network opens its detail (signal, IP address, "Forget this network"). Forgetting asks for confirmation and says that without a cable the player goes offline.
- First start: "Choose your network", with "Skip". It shows over the Clock when there is no cable, no known network, and none was ever chosen or skipped; a ringing alarm covers it (added 2026-12-24).
- Back: detail and failure return to the list, the list returns to Settings, or to the Clock when its "No network" banner opened it.
- Other ends of a join, drawn like "Wrong password" (added 2026-12-24): not found, no answer, Wi-Fi unavailable, cannot join. "Retry" tries again with the same password, "Cancel" returns to the list. A network the player cannot join is dimmed in the list, and its page says why, with "OK".
- A network joined or forgotten but not saved says so on its own page, with "OK" (added 2026-12-24).
- A name shown with several protections says so under it (added 2026-12-24).
- Without a cable and without a Wi-Fi service, the page says which of the two is missing (added 2026-12-24).

### LMS server

- List: "Automatic search" at top (subtitle "Now: {name} · {address}" when selected), found servers with name and address, "Enter an address".
- Choosing a server or saving an address shows "Connecting to {address}…" with "Cancel" (back to the list); success shows "Connected to {name}".
- A server that does not answer shows "{address} is not answering", with "Edit the address" (keyboard, text kept) and "Back to automatic search".
- A search that finds nothing shows "No server found", with "Search again" and "Enter a server".
- A server set at start-up (`server.host` of the config or the command-line option) wins over the on-screen choice: the screen shows it and says it cannot be changed here.
- A title that is too long (a long host name) takes two lines, then an ellipsis.
- Back returns to Settings from the list, and to the list from the other screens.

### Player name

- The "Player" row opens the keyboard holding the current name. "Save" shows "Saving…", then returns to Settings, where the row shows the new name and "Saved" for a short time.
- Server unreachable: "Saved on this player only", with "OK" (back to Settings).
- A name given at launch (`-n`) cannot be changed: the screen says so. The `player.name` of the config does not lock the name, a rename wins over it.
- Back and the close key leave without renaming.

No delay is drawn for "Connecting…", "Saving…", "Connected to" or "Saved": the values are left to the implementation.

### Context menu

- It applies to the rows and the grid of Browse, the rows of the queue, and the cover and title of Now playing (one block of 688×316 at (16, 96), filled with `--disc` and ringed with 4 px of `--fg` while held). It does not apply to the choice of an alarm source, where a tap picks.
- List and queue rows carry a "⋯" key that opens it; the grid has none. A long press opens it everywhere it applies.
- Long press: 500 ms, counted from when the finger lands (chosen 2026-12-24). It is given up if the finger moves by more than 22 px (a quarter of a key) or the list scrolls, so a swipe left on a queue row, the scroll of a list and the page slide win over it. Lifting the finger afterwards does not run the action of a short tap.
- A key or block outside a list lights up on contact (100 ms later on a page that slides, section 3); a row or thumbnail of a scrolling list follows the rule of "Pressed states" below.
- The sheet slides up from the bottom in 250 ms, ease-out, as a page slide (chosen 2026-12-24); the veil does not fade. It closes with the close key, a tap above it, or Back.
- The three big keys are "Play", "Play Next" and "Add to End" ("Play this track", "Play Next" and "Move" for a queue row). Their labels, like "Remove", are those of the application, in the language of the player: a key is recognised by the command its entry carries, not by its text. The track that plays has none of the three in Now playing: LMS offers "Remove" and its entries for it, and the rows then start right under the header. This menu follows what LMS offers, even where the mockup draws the three keys. The other entries follow in the order LMS gives them, with the text of LMS.
- An entry with a chevron opens a Browse page; Back returns from it to the list the menu was opened from.
- Waiting for LMS: the keys are there at once, and only "More…" waits. A row whose actions are not known waits as a whole: the header is already there, with the 72 px loader of the other screens and "Loading…", no key yet. Server unreachable: "Server unreachable" and a white "Retry" key 256×88 at (232, 592). Any other failure shows the texts of a Browse list that did not load, with the same key.
- After an action the sheet closes. A banner then shows for 2 s with a short fade: "Added to end" after "Add to End", "Plays next" after "Play Next", "Saved" after "Save to Favorites". "Play" shows none: the current row follows LMS. An action LMS refuses shows the error banner of the application, "Couldn’t do that".

### Queue

- A row's menu (long press or "⋯"): "Play this track", "Play Next", "Move", then "Remove" and the entries of LMS for the track.
- A key that would change nothing is dimmed (`--al-off`) and takes no press (added 2026-12-25): "Play this track" on the track that plays, "Play Next" on the current track and on the one after it, "Move" in a queue of one track.
- "Move": the sheet closes, the track's row turns white with `--base` text, every place it can go has a dashed frame (704×88, 3 px `--fg-dim`), five rows show above a hint that stays for the whole move, and "Cancel" replaces "⋯" in the header. The list scrolls as usual; a tap on a place moves the track there. "Cancel", Back, or 60 s without a touch leave the queue as it was.
- The queue can change under an open sheet, a swiped row or a move (another controller, a track that ends): they follow their track. When it is no longer there, or is there twice, they close, nothing is sent, and a banner says "The queue has changed" (added 2026-12-25).
- Swipe left on a row: it moves 168 px and shows a white "Remove" key 168×100. Removing one track asks for no confirmation.
- Removing the current track goes to the next one.
- "⋯" in the header: a sheet titled "Queue, {n} tracks" ("Queue, 1 track" for one) with "Save as playlist" and "Clear queue".
- "Save as playlist" asks for the name with the on-screen keyboard of section 4, then shows the banner "Playlist saved" on the Queue. The keyboard has no title: the placeholder of its field says what is asked.
- A playlist of the same name (added 2026-12-26) is replaced only after a confirmation screen like the one of "Clear queue", with "Cancel" and "Replace", over the name LMS would keep. "Cancel" and Back return to the keyboard with its text; Back from the keyboard returns to the Queue.
- A save that did nothing (added 2026-12-26) leaves the keyboard open and says why: no folder for the playlists on the server, a library scan running, a file the server cannot write, no answer, or refused.
- "Clear queue" opens a full opaque confirmation screen with two keys 300×104 at y=496 (outlined "Cancel" at x=48, white "Clear" at x=372). Clearing stops the music.
- Empty queue: "Queue is empty", "Add tracks from Browse" and a "Browse" key; the header has no "⋯".

### Header of an opened list

An opened list that can be read whole (album, playlist, folder of tracks) starts with a header and a row of actions. Home, the lists of artists, genres and albums, radios and apps have none.

- "Play all" replaces the queue and starts playback. The shuffle key does the same with shuffle by track.
- "Add to end" adds the list without touching what plays, and shows "Added to end" for 2 s, the banner of the menu of an item.
- One action at a time: while the response is awaited, the row and both keys are greyed. A refusal shows "Couldn’t do that", no answer shows "No response", as for the menu of an item.
- The reply of an opened level holds no name, cover, artist or duration (LMS 9.1.2). Name, artist and cover come from the row touched at the previous level, the number of tracks from the list, the duration of each track and the total from a second request.
- The total duration is rounded to the nearest minute, 1 at least: "{m} min" under an hour, "{h} h {mm}" from an hour on, minutes on two digits ("1 h 04"), in both languages.
- The durations arrive about 0.5 s after the rest. Their place is reserved, nothing moves, and nothing replaces them if they do not arrive ("13 tracks" alone).
- A folder with subfolders has no reliable track count or duration: its header shows the folder name and the folder icon, and the row of actions stays.
- At 720×720 and 480×480 the header and the row scroll with the list; once the name is off screen it shows in the page header. At 800×480 and 1280×400 the header is on the left and fixed; as long as the app shows a centred square on these screens, it scrolls there too.
- Without a GPU: the header cover is an opaque thumbnail at its final size, no blurred shadow is animated, and no translucent panel scrolls over the list.
- With the server lost, only the header and its keys are greyed. The rows below stay readable, not greyed.

### Pressed states

- The pressed look of section 3 shows before LMS has answered. A key outside a list lights up on contact, or after 100 ms on a page that slides. A row or thumbnail of a scrolling list lights up once the press is no longer a scroll (100 ms) and goes out if a scroll starts.
- A very short tap stays visible for at least 120 ms; a fade lasts at most 150 ms.

## 5. Rendering rules without a GPU
- From the Off screen to the Clock (wake-up): 400 ms, plus 100 ms for the
  background of a cover. Nothing is scaled or rotated. Figures at 720×720, times from the touch,
  "ease" = ease-out cubic.
  - At night the first frame switches to the day colours and the plain day background.
  - Time: its centre slides from y 300 to 156, ease over 0 to 300 ms. Its size steps down with the
    progress p of that slide: 240 px below .2, 230 below .45, 220 below .7, 210 below .92, then
    200. The embedded font needs the digits and ":" at these sizes, weight 200.
  - Date: top 444 to 264, with the time, same curve.
  - Cards: left from 120 to 360 ms, right from 160 to 400 ms, ease; top 480 to 400 while the
    opacity goes from 0 to 1. Opaque #120d0e over the plain background while there is no cover
    background, their usual veil once it is shown.
  - Menu key: fades in from 280 to 400 ms. Next alarm line of the Off screen: fades out from 0
    to 120 ms. With no alarm there is no line and nothing else changes.
  - Cover background, whether the music plays or not: never during the movement. A half-way image
    at 400 ms, the full one at 500 ms, as on a cover change.
  - Battery: the line of the Off screen, or its low banner, leaves with the next alarm line, from
    0 to 120 ms; the pill of the Clock, or its low banner, comes in with the menu key, from 280 to
    400 ms. Both stay where they are at rest. The low banner is opaque and only fades while
    nothing moves under it.
- From the Clock to the Off screen (by hand or by itself): the same in reverse, 250 ms. The cover
  background is cut to plain in the first frame; cards leave in 150 ms, the menu key in 100 ms;
  the time and date take 250 ms, sizes stepping back up; the alarm line fades in from 150 to
  250 ms. At night the night colours apply at the end. The pill of the battery and the low
  banner are there in the first frame and gone in the next one, since the date crosses their place;
  the battery line of the Off screen comes in with the alarm line.
- Sizes of the time: 240, 230, 220, 210, 200 px at 720×720; 160, 153, 147, 140, 133 px at
  480×480 (positions and travel × 2/3); 200, 192, 183, 175, 167 px at 1024×600 (times × 5/6, end
  positions are those of the Clock of the [wide layout](SPEC-wide.md)). Durations do not change.
  - At 480×480 the third size is rounded down in the app: 146 px, not 147.
  - At 1024×600 the app has no digits of these sizes: each step takes the nearest embedded size
    below.
- A touch during either animation ends it at once, on its end screen, and does nothing else. A
  knob turn on the Off screen starts the wake-up without changing the volume. A ringing alarm or
  the night Clock cuts it and shows at once, as for a page slide.
- Background blur precomputed once per track (static image), never recomputed during animation.
- No moving translucent panel; only opaque surfaces slide.
- No animated zoom or rotation of the cover art.
- Allowed: whole-page slide, short fades, small areas.
- A page opened over another slides in from the right and pushes it out to the left; back slides
  it out to the right. 250 ms, ease-out, the same for every page. The menu does not slide: it
  fades in place. The ring screen and the night Clock show at once and end a running slide.
- The page that leaves takes no touch. The rows and states of a list (Browse, Queue) do not
  change while a page slides: what arrives meanwhile shows at the end of the slide. The rest
  (title, time, cover, backdrop, alarm, banners) takes its final state at once, without a fade.
- Waveform: fallback D5-B (solid bar) if data is missing or the setting is off.
- Change of track, on Now playing and on the Clock card: the new cover fades in over the old one
  in 300 ms, at the same place and size; the background goes to the new one, or to the plain page
  when there is no cover, through one image half way between them, or at once when that image is
  not ready. The old ones stay, with their title,
  artist and album, until the new ones are ready, 2 s at most; the texts change with the first
  frame of the fade. The same cover on the next track does not fade. After the 2 s, the "no cover"
  state fades in, and a later cover fades in over it; on quick skips, the texts follow after 2 s
  and one fade shows the last cover. The time and the play state follow the new track at once.
- Waveform levels that come during the track: the solid bar fades out while the bars rise from
  its line to their height, in 400 ms. Levels known from the start come with the fade.
- Neither is played on a hidden page, under the menu or the alarm editor, on the night Clock or
  while an alarm rings.
- The bottom sheet is opaque and only it slides. The veil behind it is fixed, not animated.
- No row follows the finger to move a track.
- The fill of the hold block advances in small opaque surfaces.
- The night Stop key appears without sliding.
- The volume banner and the "Playback" sheet are opaque. Small areas are redrawn: about 34,560 px (480×72) when the banner appears, the 360×72 pill only when a mode changes, one 328×88 queue key, or the whole list if the order changes; only the 720×376 sheet slides, over a fixed veil. Estimates, not measured on the board.

## 6. Measured contrast (headless Chrome, pixel by pixel, worst pixel of each text's rectangle)
Background rendered without text, WCAG ratio with the real text. Thresholds: 4.5:1 normal text, 3:1 large text (28 px and up = large).
| Cover art | Title 36 | Artist 32 | Album/dim 28 | Time 28 |
|---|---|---|---|---|
| White `.art-w` (worst case), after correction | 6.4 | 5.7 | 5.16 | 8.0 |
| White, before correction (shade .5, dim .86) | 4.54 | 4.00 | 3.42 | not read |
| Dark `.art-k` (before correction) | >= 15 | >= 15 | >= 15 | >= 15 (20.6 in pure white) |
| Colored `.art-a`, after correction | 14.4 | 13.7 | 11.8 | 15.6 |
Correction applied: `--shade` .5 to .6 and `--fg-dim` .86 to .92. Dim remeasured at .92 on the white cover art: 5.16 (4.75 with .86, previous value). Dark: 17.4; colored: 11.8.
The screens added with D12 to D14 sit on black or on `--card-solid` #1f1618, not on cover art: white on #1f1618 17.7:1, dim #ebebeb 14.9:1, amber #f0a030 on black 9.8:1, black text on the amber or white key 9.8:1 and 21:1 (computed from the tokens).
Not measured: text on the other screens (lists, grids: backgrounds darkened the same way), night themes (text on #000), except as below.

Round 8 screens: amber night text (#b8741a) is 5.5:1, computed on pure black; dark red is 3.22:1, computed on pure black, over the large-text threshold of 3:1 and under 4.5:1, to be judged on the real screen; greyed rows measure 3.73 to 4.34:1.

Round 9 screens: contrast is not verified. The automated measure gave different results on two runs of the same new screens (ratios near 1.1 for dark ink on white keys, evident capture artefacts). White on the sheet ground (--card-solid #1f1618) is 17.7:1, computed from the tokens. The night-theme banner texts reuse the night colours, to be judged on the real screen.

## 7. Checks
Done on the 202 screens (headless DOM check and hit test): all 720×720, no text under 28 px, no target under 88 px. The deviations reported on the 167 earlier screens are unchanged: clamp of long texts, rows translated out of the screen by a swipe, content left under an overlay. The 35 screens added by round 7 report one kind only: the "Added to end" banner drawn over the list, on purpose. What lies behind a sheet is not checked. The older screens have French and +30% versions (the dark red ringing screen has French only); not every round 7 screen has both.
Contrast of the D12 to D15 screens: AA, except the dark red theme: #b81c1c on #000 gives 3.22:1, above the large-text threshold (3:1) and below 4.5:1, on the dark red night time, the ringing screen and the theme preview (date and next alarm are 28 px). Captures looked at, icons included.
Keyboard, LMS server, Player name, Network and Night theme preview (80 screens) and Settings: no overflow or clipping beyond what the 83 earlier screens already report for long text and swipe rows; lowest text contrast 7.37:1 (Keyboard, Network, Player name) and 13.13:1 (LMS server), 3.22:1 on the dark red preview. The greyed "Connect" and "Save" keys give 2.25:1 (disabled controls). The contrast of icons is not measured.
The contrast of the round 7 screens and of the pressed states is not measured.
Round 8 (233 screens): the layout check reports the same 63 deviations before and after integrating the 31 added screens, none new.

Round 9 (280 screens): the layout check goes from 63 deviations to 135. The 72 new ones were examined and are expected: queue rows past the bottom edge, the banner and the sheet over touch areas, an overlay over the queue keys, the 8 px gap while ringing. The ringing screen with the banner was not reviewed by eye.

Round 10 (294 screens): the layout check goes from 135 deviations to 212. The 77 new ones are expected: rows scrolled past the bottom edge, the 2 s banner over the duration of a row, the non-square screens themselves, and targets under 88 px on them, scaled with the screen (keys 79 px at 800×480; at 1280×400 keys 50 px, the "Play all" row and the track rows 56 px high).

Not done: contrast measured separately on the French and +30% variants (same colours as English), rendering on the Cortex-A7 target, real Slint/LVGL fonts, real LMS data, animation performance.

The wake-up animation (section 5) is not measured on the board. About 16 frames at 25 ms are
expected; the cards cost the most. If frames are too long: first show the cards in place, without
their slide; then one change of time size at mid-course (240 to 200 px, no extra size); last, the
clean cut.

## 8. Open questions
1. Dark red night theme: #b81c1c is to be judged in the dark on the real screen.
2. Player name with the server unreachable: "Saved on this player only", sent to the server when it returns, is a proposal not yet validated.
3. The entries under the three keys of a menu come in the language of the server, the rest of the sheet in the language of the player: a sheet can mix the two when they differ.
4. No screen offers to clear the recent searches.
5. Brightness: a minimum of 5 % (8 % on enclosure A, whose panel is black below) and a night level limited to 20 % (proposed).
6. About: the exact author name to show ("raoulh" or another).
7. Low battery: the day light capped at 50 % (proposed).
8. Turn off with the server unreachable: the screen turns off at once and LMS receives the power
   state when it is back (proposed).

## 9. On-screen strings (EN / FR)
Complete list of the labels shown by `current.html`; the catalogue of the app is built from it.
`{n}`, `{host}`, `{time}`, `{station}`, `{name}` and `{server}` are placeholders. Dates follow the language
(English `Monday, November 30`, French `Lundi 30 novembre`). Station, playlist, player and
track names (Radio Nova, Morning playlist, Kitchen…) are sample data, not strings. The `+30%`
screens are length stress tests, not extra strings. A string is identified by its screen and
role, so equal English labels used for two roles are two entries.
Typography follows the language: English `35%`, `192.168.1.20:9000`, French `35 %`,
`192.168.1.20 : 9000`. The French of states with no French screen (no alarm, server
unreachable, network banner, loading, empty and error states) appears only in this table,
which is the reference for the catalogue.

| Screen / role | English | French |
|---|---|---|
| Clock, card title | Next alarm | Prochain réveil |
| Clock, card title | Playing | En lecture |
| Clock, next alarm day | Tomorrow · {station} | Demain · {station} |
| Clock, next alarm day (same day, added 2026-12-19) | Today · {station} | Aujourd’hui · {station} |
| Clock, next alarm day (later, added 2026-12-19) | {weekday} · {station} (Monday … Sunday) | {weekday} · {station} (Lundi … Dimanche) |
| Clock, no alarm | No alarm | Aucun réveil |
| Clock, nothing playing | Nothing playing | Rien en lecture |
| Clock, server unreachable | Server unreachable | Serveur injoignable |
| Clock, network banner title | No network | Pas de réseau |
| Network banner text | Wi-Fi lost · the time stays displayed | Wi-Fi perdu · l’heure reste affichée |
| Network banner text, Browse, Queue and Alarms lists (added 2026-12-22) | Wi-Fi lost · the list stays displayed | Wi-Fi perdu · la liste reste affichée |
| Network banner text, Alarms with no alarm listed (added 2026-12-22) | Wi-Fi lost | Wi-Fi perdu |
| Date | Monday, November 30 | Lundi 30 novembre |
| Menu, title | Menu | Menu |
| Menu, entry | Clock | Horloge |
| Menu, entry | Now playing | Lecture en cours |
| Menu, entry | Queue | File d'attente |
| Menu queue subtitle, header of an opened list | {n} tracks | {n} titres |
| Menu queue subtitle, header of an opened list (one track, added 2026-12-20) | 1 track | 1 titre |
| Menu, entry | Browse | Parcourir |
| Menu, entry | Alarms | Réveils |
| Menu, alarms subtitle | Tomorrow {time} | Demain {time} |
| Menu, alarms subtitle (same day, added 2026-12-20) | Today {time} | Aujourd’hui {time} |
| Menu, alarms subtitle (later, added 2026-12-20) | {weekday} {time} (Monday … Sunday) | {weekday} {time} (Lundi … Dimanche) |
| Menu, alarms subtitle (no alarm, added 2026-12-20) | No alarm | Aucun réveil |
| Menu, entry | Settings | Réglages |
| Now playing, loading | Loading… | Chargement… |
| Now playing, empty title | Nothing playing | Rien en lecture |
| Now playing, empty text | Choose music or a radio | Choisissez une musique ou une radio |
| Empty-state button | Browse | Parcourir |
| Error, title | Server unreachable | Serveur injoignable |
| Error, detail | {host} · retrying in {n} s | {host} · nouvelle tentative dans {n} s |
| Error, button | Retry | Réessayer |
| Error banner, text | Retrying in {n} s | Nouvelle tentative dans {n} s |
| Now playing, transport key refused or failed, for 4 s (added 2026-12-22) | Couldn’t do that | Action impossible |
| Track LMS cannot play, banner title (added 2026-12-28), title of the track under it | Can’t play this track | Impossible de lire ce morceau |
| Queue, title | Queue | File d'attente |
| Queue, empty title | Queue is empty | File vide |
| Queue, empty text | Add tracks from Browse | Ajoutez des titres depuis Parcourir |
| Queue, list refused by the server (added 2026-12-21) | Couldn’t load this list | Impossible de charger cette liste |
| Queue, play refused (added 2026-12-21) | Couldn’t play | Lecture impossible |
| Browse, title | Browse | Parcourir |
| Browse, entry | Library | Bibliothèque |
| Browse, library subtitle | Albums, artists, genres | Albums, artistes, genres |
| Browse, entry | Radios | Radios |
| Browse, radios subtitle | Internet radios | Radios Internet |
| Browse, entry | Favorites | Favoris |
| Browse, favorites subtitle | {n} items | {n} éléments |
| Browse, entry | Services | Services |
| Browse, services subtitle | Qobuz, Deezer… | Qobuz, Deezer… |
| Browse, entry | Search | Rechercher |
| Browse, search subtitle | Tracks, albums, artists | Titres, albums, artistes |
| Albums, title | Albums | Albums |
| Favorites, title | Favorites | Favoris |
| Favorites, empty title | No favorites | Aucun favori |
| Favorites, empty text | Add some from the server | Ajoutez-en depuis le serveur |
| Browse, empty level (added 2026-12-21) | Nothing here | Rien ici |
| Browse, row the server did not serve (added 2026-12-21) | Unavailable | Indisponible |
| Browse, list refused by the server (added 2026-12-21) | Couldn’t load this list | Impossible de charger cette liste |
| Browse, play refused (added 2026-12-21) | Couldn’t play | Lecture impossible |
| Browse, action refused (added 2026-12-21) | Couldn’t do that | Action impossible |
| List, slow server (added 2026-12-27) | The server is slow to answer | Le serveur met du temps à répondre |
| Alarms, title | Alarms | Réveils |
| Alarms, repeat days | Mon–Fri · {station} | Lun–Ven · {station} |
| Alarms, repeat days | Sat–Sun · {station} | Sam–Dim · {station} |
| Alarms, one-shot | Once · {station} | Une fois · {station} |
| Alarms, add button | Add an alarm | Ajouter un réveil |
| Alarms, empty title | No alarm | Aucun réveil |
| Alarms, empty text | Add one to wake up to | Ajoutez-en un pour être réveillé |
| Alarm editing, title | Alarm | Réveil |
| Alarm editing, confirm | OK | OK |
| Alarm editing, section | Days | Jours |
| Alarm editing, days | Mon Tue Wed Thu Fri Sat Sun | Lun Mar Mer Jeu Ven Sam Dim |
| Alarm editing, save refused (added 2026-12-21) | Couldn't save the alarm | Impossible d'enregistrer le réveil |
| Ringing, header | Alarm · {station} | Réveil · {station} |
| Ringing, amber block | Snooze | Répéter |
| Ringing, amber detail | {n} min · resumes at {time} | {n} min · reprend à {time} |
| Ringing white block, Clock snooze block and night key | Stop | Arrêter |
| Ringing, white detail | Turns this alarm off | Éteint ce réveil |
| Settings, title | Settings | Réglages |
| Settings, row | Night theme | Thème de nuit |
| Settings, night theme values | Amber / Dimmed white / Dark red | Ambre / Blanc atténué / Rouge sombre |
| Settings, row | Playback waveform | Onde de lecture |
| Settings, waveform subtitle | Plain bar when off | Barre simple si désactivée |
| Settings, row | LMS server | Serveur LMS |
| Settings, row | Player | Lecteur |
| Settings, row | Alarm volume | Volume du réveil |
| Settings, row | Language | Langue |
| Settings, language value | English | Français |
| Settings, storage unavailable banner (added 2026-12-23), title then subtitle | Settings won't be kept: storage unavailable | Réglages non conservés : stockage indisponible |
| Settings, newer version banner (added 2026-12-23), title then subtitle | Settings won't be kept: saved by a newer version | Réglages non conservés : enregistrés par une version plus récente |
| Night theme, title | Night theme | Thème de nuit |
| Alarm editing, row | Source | Source |
| Pick a source, title | Pick a source | Choisir une source |
| Pick a source, entries (Radios added 2026-12-24) | Built-in sound / Current playlist / Favorites / Radios / Playlists / Albums / Folders | Son intégré / Playlist en cours / Favoris / Radios / Playlists / Albums / Dossiers |
| Alarm editing, source of an alarm without one (added 2026-12-24) | Current playlist | Playlist en cours |
| Pick a source, built-in detail | Built-in, works without network | Intégré, fonctionne sans réseau |
| Alarm sound, title | Alarm sound | Son du réveil |
| Ringing, header (built-in sound) | Alarm · Built-in sound | Réveil · Son intégré |
| Ringing, header (fallback) | Server unreachable · built-in sound | Serveur injoignable · son intégré |
| Alarms, swipe key | Delete | Supprimer |
| Delete, title | Delete this alarm? | Supprimer ce réveil ? |
| Delete, buttons | Cancel / Delete | Annuler / Supprimer |
| Delete, header | Delete alarm | Supprimer le réveil |
| Clock, no server, banner | No server found · searching again in {n} s | Aucun serveur trouvé · nouvelle recherche dans {n} s |
| Clock, no server, row | Search again | Chercher encore |
| Clock, no server, row detail | Next search in {n} s | Prochaine recherche dans {n} s |
| Clock, no server, row | Enter a server | Saisir un serveur |
| Clock, no server, row detail | Settings · LMS server | Réglages · Serveur LMS |
| Alarm editing, row | Volume | Volume |
| Alarm editing, default volume | Default · {n}% | Par défaut · {n} % |
| Alarm volume, title | Alarm volume | Volume du réveil |
| Alarm volume, button | Use default | Volume par défaut |
| Alarm volume, detail | Same as Settings: {n}% | Comme dans Réglages : {n} % |
| Default alarm volume, detail | Default for new alarms and the built-in sound. | Valeur des nouveaux réveils et du son intégré. |
| Language, title | Language | Langue |
| Language, note | Applies at once. The server is not restarted. | S’applique tout de suite. Le serveur ne redémarre pas. |
| Settings, row | Network | Réseau |
| Settings, row value | Wired | Filaire |
| Settings, forced rows | Set at start-up | Fixé au démarrage |
| Night theme, hint | Tap a theme to see it full screen. | Touchez un thème pour le voir en plein écran. |
| Night theme preview, button | Use this theme | Choisir ce thème |
| Keyboard, password title | Password for {ssid} | Mot de passe de {ssid} |
| Keyboard, counter | {n}/63 | {n}/63 |
| Keyboard, page keys | 123 / abc / #+= | 123 / abc / #+= |
| Keyboard, space | space | espace |
| Keyboard, primary key | Connect | Connecter |
| Keyboard, primary key | Save | Enregistrer |
| Keyboard, address error | Not a valid address | Adresse non valide |
| Keyboard, placeholder of the playlist name (added 2026-12-26) | Playlist name | Nom de la liste |
| Keyboard, playlist not saved: the server has no folder for them (added 2026-12-26) | No playlist folder | Aucun dossier de listes |
| Keyboard, playlist not saved: library scan (added 2026-12-26) | Library scan running | Analyse en cours |
| Keyboard, playlist not saved: file not written (added 2026-12-26) | Server cannot write it | Écriture impossible |
| Keyboard, playlist not saved: no answer (added 2026-12-26) | Server unreachable | Serveur injoignable |
| Keyboard, playlist not saved: refused (added 2026-12-26) | Not saved | Non enregistrée |
| LMS server, search | Searching for servers… | Recherche des serveurs… |
| LMS server, row and title | Enter an address | Saisir une adresse |
| LMS server, row | Automatic search | Recherche automatique |
| LMS server, row detail | Now: {name} · {ip} | Actuel : {name} · {ip} |
| LMS server, row detail | Find a server on the network | Chercher un serveur sur le réseau |
| LMS server, connecting | Connecting to {address}… | Connexion à {address}… |
| LMS server, failure | {address} is not answering | {address} ne répond pas |
| LMS server, failure text | Check that the server is on and the address is right. | Vérifiez que le serveur est allumé et que l’adresse est bonne. |
| LMS server, button | Edit the address | Modifier l’adresse |
| LMS server, button | Back to automatic search | Revenir à la recherche auto |
| LMS server, empty | No server found | Aucun serveur trouvé |
| LMS server, empty text | Check that LMS is running on this network. | Vérifiez que LMS tourne sur ce réseau. |
| LMS server, button | Search again | Chercher à nouveau |
| LMS server, done | Connected to {name} | Connecté à {name} |
| LMS server, forced | This server was set at start-up. It cannot be changed here. | Ce serveur a été fixé au démarrage. Il ne peut pas être changé ici. |
| Player name, title | Player name | Nom du lecteur |
| Player name, saving title | Player name | Lecteur |
| Player name, saving | Saving… | Enregistrement… |
| Settings, Player row after saving | {name} · Saved | {name} · Enregistré |
| Player name, server unreachable | Saved on this player only | Enregistré sur ce lecteur |
| Player name, server unreachable text | The server gets the name when it is back. | Le serveur recevra le nom à son retour. |
| Player name, forced | This name was set at start-up. It cannot be changed here. | Ce nom a été fixé au démarrage. Il ne peut pas être changé ici. |
| Network, row | Wired network | Réseau filaire |
| Network, row detail | Connected · {ip} | Connecté · {ip} |
| Network, row detail | Connected | Connecté |
| Network, row detail | Open network | Réseau ouvert |
| Settings, network values (added 2026-12-24) | Wired / Not connected | Filaire / Non connecté |
| Network, row detail, several protections (added 2026-12-24) | Connected · several protections / Open · several protections / Several protections | Connecté · plusieurs protections / Ouvert · plusieurs protections / Plusieurs protections |
| Network, row detail, network that cannot be joined (added 2026-12-24) | Not supported | Non pris en charge |
| Network, connecting | Connecting… | Connexion… |
| Dialog, button | Cancel | Annuler |
| Network, failure | Wrong password | Mot de passe refusé |
| Network, failure text | {ssid} did not accept it. What you typed is kept. | {ssid} ne l’a pas accepté. Votre saisie est conservée. |
| Network, button | Correct it | Corriger |
| Network, failure text, password saved earlier (added 2026-12-24) | {ssid} did not accept the saved password. | {ssid} n’a pas accepté le mot de passe enregistré. |
| Network, failure (added 2026-12-24) | Network not found | Réseau introuvable |
| Network, failure text (added 2026-12-24) | {ssid} is no longer in range. | {ssid} n’est plus à portée. |
| Network, failure (added 2026-12-24) | No answer | Pas de réponse |
| Network, failure text (added 2026-12-24) | {ssid} is there but did not answer in time. | {ssid} est là mais n’a pas répondu à temps. |
| Network, failure, Wi-Fi service absent (added 2026-12-24) | Wi-Fi unavailable | Wi-Fi indisponible |
| Network, failure text, Wi-Fi service absent (added 2026-12-24) | The Wi-Fi service does not answer. Try again in a moment. | Le service Wi-Fi ne répond pas. Réessayez dans un instant. |
| Network, failure, refused, or a network that cannot be joined (added 2026-12-24) | Cannot join this network | Connexion impossible |
| Network, failure text, refused by the service or name or password that cannot be stored (added 2026-12-24) | The Wi-Fi service did not accept this network or its password. | Le service Wi-Fi n’accepte pas ce réseau ou son mot de passe. |
| Network, text, network that cannot be joined (added 2026-12-24) | {ssid} uses a protection the player cannot join. | {ssid} utilise une protection que le lecteur ne gère pas. |
| Network, button (added 2026-12-24) | Retry | Réessayer |
| Network, done | Connected to {ssid} | Connecté à {ssid} |
| Network, done but not saved, text (added 2026-12-24) | It could not be saved: it will be lost at the next start. | Il n’a pas pu être enregistré : il sera oublié au prochain démarrage. |
| Network, detail | Signal: good / fair / weak (fair and weak added 2026-12-24) | Signal : bon / moyen / faible |
| Network, detail | IP address: {ip} | Adresse IP : {ip} |
| Network, detail, no address (added 2026-12-24) | No IP address yet | Pas encore d’adresse IP |
| Network, detail button | Forget this network | Oublier ce réseau |
| Network, confirmation | Forget {ssid}? | Oublier {ssid} ? |
| Network, confirmation text | The password is erased. Without a cable, the player goes offline. | Le mot de passe est effacé. Sans câble, le lecteur sera hors ligne. |
| Network, confirmation button | Forget | Oublier |
| Network, forgotten but not saved (added 2026-12-24) | Not saved | Non enregistré |
| Network, forgotten but not saved, text (added 2026-12-24) | {ssid} is still stored on the player, with its password if it has one. It comes back at the next start. | {ssid} est encore enregistré dans le lecteur, avec son mot de passe s’il en a un. Il reviendra au prochain démarrage. |
| Network, forget without an answer (added 2026-12-24) | Network not forgotten | Réseau non oublié |
| Network, forget without an answer, text (added 2026-12-24) | {ssid} may still be known: the Wi-Fi service did not answer. | {ssid} est peut-être encore connu : le service Wi-Fi n’a pas répondu. |
| Network, empty | No network in range | Aucun réseau à portée |
| Network, empty text | Check that the router is on and close enough. | Vérifiez que la box est allumée et assez proche. |
| Network, first search (added 2026-12-24) | Looking for networks… | Recherche des réseaux… |
| Network, no Wi-Fi and no cable (added 2026-12-24) | No cable plugged in | Aucun câble branché |
| Network, no Wi-Fi and no cable, text (added 2026-12-24) | Plug in a network cable. | Branchez un câble réseau. |
| Network, first start title | Choose your network | Choisissez votre réseau |
| Network, first start button | Skip | Passer |
| Context menu, key | Play | Lire |
| Context menu, key | Play Next | Lire ensuite |
| Context menu, key | Add to End | Ajouter à la fin |
| Context menu, key of a queue row | Play this track | Lire ce morceau |
| Context menu and queue, key and row | Move | Déplacer |
| Queue menu row and swipe key | Remove | Retirer |
| Context menu, LMS gave no answer to an action (added 2026-12-24) | No response | Pas de réponse |
| Context menu and header of an opened list, banner after adding | Added to end | Ajouté à la fin de la liste |
| Context menu, banner after Play Next | Plays next | Sera lu ensuite |
| Context menu, banner after saving to favorites | Saved | Enregistré |
| Sheet, rest of the menu (added 2026-12-27) | More… | Plus… |
| Sheet, rest not loaded (added 2026-12-27) | Couldn’t load · Retry | Échec du chargement · Réessayer |
| Queue, banner after saving the playlist | Playlist saved | Liste enregistrée |
| Queue, move hint | Tap where to put {title} | Touchez la nouvelle place |
| Queue, banner when the track of a sheet, a swiped row or a move is lost (added 2026-12-25) | The queue has changed | La file a changé |
| Queue menu, title | Queue, {n} tracks | File d'attente, {n} titres |
| Queue menu, title (one track) | Queue, 1 track | File d'attente, 1 titre |
| Queue menu, row | Save as playlist | Enregistrer comme liste de lecture |
| Queue menu, row | Clear queue | Vider la file |
| Replace confirmation, title (added 2026-12-26) | Replace this playlist? | Remplacer cette liste ? |
| Replace confirmation, button (added 2026-12-26) | Replace | Remplacer |
| Clear confirmation, title | Clear the queue? | Vider la file d'attente ? |
| Clear confirmation, text | {n} tracks will be removed and the music stops. | {n} titres seront retirés et la musique s'arrête. |
| Clear confirmation, button | Clear | Vider |
| Clock, snooze line | Rings at {time} · in {n} min | Reprend à {time} · dans {n} min |
| Clock, snooze line at night | Rings at {time} | Reprend à {time} |
| Clock, snooze block detail | Press and hold | Maintenir appuyé |
| Clock, next alarm on the built-in sound | Tomorrow · Built-in | Demain · Son intégré |
| Pick a source, current playlist detail | Whatever is queued when it rings | La file au moment du réveil |
| Pick a source, row greyed without server | Server required | Serveur nécessaire |
| Pick a source, category unknown | Current: {name} | Actuelle : {name} |
| Alarms, absent server, banner title | {server} cannot be found | {server} est introuvable |
| Alarms, absent server, banner text | Its alarms ring with the built-in sound. | Ses réveils sonnent avec le son intégré. |
| Alarms, absent server, key | Choose a server | Choisir un serveur |
| Alarms, absent server, touch on a greyed item | Cannot be edited without {server} | Modification impossible sans {server} |
| Playback sheet, title | Playback | Lecture |
| Playback sheet, label | Repeat | Répéter |
| Playback sheet, label | Shuffle | Aléatoire |
| Repeat, segments | Off / One track / All | Non / Un titre / Tout |
| Shuffle, segments | Off / Tracks / Albums | Non / Titres / Albums |
| Queue key, repeat | Repeat: off / one / all | Répéter : non / un / tout |
| Queue key, shuffle | Shuffle: off / tracks / albums | Aléatoire : non / titres / albums |
| Now playing header, radio | Live radio | En direct |
| Now playing header, place in the queue | {n} of {total} | {n} sur {total} |
| Now playing header, place in a queue of 1000 tracks or more (no room for the word) | {n}/{total} | {n}/{total} |
| Search field | Search… | Rechercher… |
| Recent search, day | Yesterday | Hier |
| Search, running | Searching… | Recherche… |
| Search, results of a category | {n} result(s) | {n} résultat(s) |
| Search, one artist | 1 result: {name} | 1 résultat : {name} |
| Search, no result | No result | Aucun résultat |
| Search, no result, hint | Touch the field to correct | Toucher le champ pour corriger |
| Header of an opened list, page title of an album | Album | Album |
| Header of an opened list, page title of a playlist | Playlist | Liste de lecture |
| Header of an opened list, page title of a folder | Folder | Dossier |
| Header of an opened list, action row | Play all | Tout lire |
| Header of an opened list, duration after the track count (under an hour, then from an hour on) | {m} min / {h} h {mm} | {m} min / {h} h {mm} |

Settings, Off and battery:

| Screen / role | English | French |
|---|---|---|
| Settings group | Screen | Écran |
| Settings group | Sound and alarm | Son et réveil |
| Settings group | Network and server | Réseau et serveur |
| Settings group | Device | Appareil |
| Brightness, row and title | Brightness | Luminosité |
| Brightness row value | Day 80% · night 15% | Jour 80 % · nuit 15 % |
| Room light switch | Follow room light | Selon la pièce |
| Its sub line | Uses the light sensor | Capteur de lumière |
| Sliders | Day / Night | Jour / Nuit |
| Sliders, following the room | In a bright room / In a dark room | Pièce claire / Pièce sombre |
| Knob hint | The knob moves the circled slider. | Le bouton règle la barre entourée. |
| Turn off when idle, row and title | Turn off when idle | Éteindre au repos |
| Its choices | 1 minute / 5 minutes / 15 minutes / 30 minutes / 1 hour / Never | 1 minute / 5 minutes / 15 minutes / 30 minutes / 1 heure / Jamais |
| Menu power key (accessible name) | Turn off | Éteindre |
| Off, next alarm | Tomorrow 06:45 | Demain 06:45 |
| Battery level, row and title | Battery level | Niveau de batterie |
| Its choices | Bar / Percentage | Barre / Pourcentage |
| Their sub lines | Three segments / Approximate, in steps of 10 | Trois segments / Environ, par pas de 10 |
| Battery states | On mains / Charging / On battery / Battery low | Sur secteur / En charge / Sur batterie / Batterie faible |
| Module silent | Battery not responding | Batterie sans réponse |
| Low banner, with alarm | Plug in, or the 06:45 alarm may not ring | Branchez : le réveil de 06:45 est menacé |
| Low banner, without alarm | Plug in the device | Branchez l'appareil |

Night:

| Element | English | French |
|---|---|---|
| Header | Night | Nuit |
| Mode | Between set hours | Aux heures choisies |
| Mode | When the room is dark | Quand la pièce est sombre |
| Mode | Always | Toujours |
| Mode | Never | Jamais |
| Row | Night theme | Thème de nuit |
| Theme | Amber | Ambre |
| Status | Day now | C'est le jour |
| Status, second line | Night starts at 22:00 | La nuit commence à 22:00 |
| Tip | Night shows after 1 minute without a touch. | Le thème de nuit vient après 1 minute sans toucher. |

Night, the other strings:

| Screen / role | English | French |
|---|---|---|
| Night, hours | Until 07:00 | Jusqu’à 07:00 |
| Night, state | Night now | C’est la nuit |
| Night, sensor | The room is dark | La pièce est sombre |
| Night, sensor | The room is lit | La pièce est éclairée |
| Night, choice | Night at any hour | La nuit à toute heure |
| Night, note | Shows after 1 minute without a touch | Vient après 1 minute sans toucher |
| Night, off | Night is off | La nuit est désactivée |
| Night, off | The screen keeps the day theme | L’écran garde le thème de jour |
| Night, sheet title | Night starts at | La nuit commence à |
| Night, sheet key | Done | Terminé |
| Settings, value | 22:00 to 07:00 · Amber | 22:00 à 07:00 · Ambre |

Date and time:

| Screen / role | English | French |
|---|---|---|
| Page title and Settings row | Date and time | Date et heure |
| Row and page title | Time zone | Fuseau horaire |
| Row | Time from network | Heure du réseau |
| Row, on | Set automatically | Réglée toute seule |
| Row, no network | Waiting for the network | En attente du réseau |
| Row, off | Off | Désactivée |
| Row and page title | Set date and time | Régler la date et l’heure |
| Row | Time format | Format de l’heure |
| Row and page title | Date format | Format de la date |
| Date sample | Monday, November 30 | Lundi 30 novembre |
| Date format, note | The Clock uses this format, day and night. | L’horloge utilise ce format, de jour comme de nuit. |
| Regions | Africa, America, Asia | Afrique, Amérique, Asie |
| Regions | Atlantic, Australia, Europe | Atlantique, Australie, Europe |
| Regions | Indian Ocean, Pacific | Océan Indien, Pacifique |
| Last row of the regions | UTC | UTC |
| A change that failed | Couldn’t do that | Action impossible |

About:

| Screen / role | English | French |
|---|---|---|
| Page title | About | À propos |
| Line | System 0.1.0 | Système 0.1.0 |
| Line | by raoulh | par raoulh |
| Row and page title | Network | Réseau |
| Row and page title | Licences | Licences |
| Row, second line | GPL-3.0-or-later · libraries and fonts | GPL-3.0-or-later · bibliothèques et polices |
| Network, key | IP address | Adresse IP |
| Network, key | MAC address | Adresse MAC |
| Network, key | Music server | Serveur de musique |
| Network, key | Player name | Nom du lecteur |
| Network, no network | Not connected | Non connecté |
| Licences, row | ALSA library | Bibliothèque ALSA |
| Licences, row | Cantarell font | Police Cantarell |

The context menu reuses "Loading…", "Server unreachable", "Retry", "Cancel" and "Couldn’t do that" (action refused) from the rows above.

The labels below come from LMS, in the language of the server: they are not in the catalogue of the application. The French is what `current.html` shows.

| Context menu entry | English | French |
|---|---|---|
| Row | Save to Favorites | Enregistrer dans les favoris |
| Row | Artist: {name} | Artiste : {name} |
| Row | Album: {name} | Album : {name} |
| Row | Year: {year} | Année : {year} |
| Row | Genre: {name} | Genre : {name} |
| Row | More info | Plus d'infos |
