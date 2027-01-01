# Interface

The mockup is authoritative. Reference documents, in [../design/ui/](../design/ui/):

- [SPEC.md](../design/ui/SPEC.md): locked decisions, screens, tokens, states, rendering
  rules, measured contrast, open questions.
- [current.html](../design/ui/current.html): the 58 screens at 720×720, to open as `file://`.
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
| Now playing (Lecture en cours) | cover art on the left, text on the right, [waveform](#waveform) or plain bar, three buttons; the [playback modes](#playback-modes) in the header | D1-B, D5-A, D5-B |
| Volume | opaque banner between the two header keys when the knob turns or LMS changes the volume set, on every screen, the menu and the ring screen included; not on the [off view](#standby) | V1-B |
| Menu | full screen, opened from the header of each view; the power key at the left of its header turns the player off | D2-C |
| Browse (Parcourir) | LMS menus as a list at the first level, cover art grid after that | D4-C |
| Queue (File d'attente) | thumbnail, title, artist, current track marked; two [playback mode](#playback-modes) keys above the list | — |
| Alarms (Réveils) | time, days, source, one-gesture activation | — |
| Alarm edit (Édition d'un réveil) | ▲▼, long press to scroll fast, days as 88 px pills | D7-B |
| Pick a source (Choisir une source) | what the alarm plays: built-in sound, current playlist or an LMS entry | D14-C |
| Alarm ringing (Réveil qui sonne) | Répéter (amber) at the top, Arrêter (white) at the bottom | D8-A |
| Settings (Réglages) | [brightness](#brightness), [night](#night), waveform, server, player, alarm volume, language, [About](#about) | — |

Navigation: menu from every header, back `<` on the left, contextual action on the right
(model: [Navigation](#navigation)). The left key follows how the page was opened (D-40): Queue
and Browse chosen from the menu show the menu key, a page opened by a link shows back. Back
undoes the last step (D-42).

## Screen adaptation

The UI adapts to the screen size and shape (D-16). The structure is proposed in
[architecture.md](architecture.md#adaptable-ui-d-16) and decided by SQ-1.

- **Tokens × scale.** The SPEC values (target 88, body 28, clock 200…) hold for the 4″
  720×720 screen. They are multiplied by a scale computed at launch, from the diagonal given
  by the config, or failing that from the short side relative to 720.
- **Layouts by shape.** The width/height ratio picks the layout:
  - square: the SPEC one, which every page has;
  - wide, from 16:10 to 16:9: [below](#wide-layout), one page at a time;
  - strip, about three times as wide as high (1280×400): [below](#strip-layout), one page at a
    time, in zones side by side;
  - other formats: fall back to the square layout, centered.
- **Screen-independent models.** Now playing, menus, queue, alarms and settings know neither
  the size nor the layout. A new layout does not touch the models.
- **On a desktop**, resizing the window recomputes the scale and picks the layout again.
  Closing the window (winit) ends the UI only: the player and the local alarm keep running
  without a screen, on purpose, since the alarm must not depend on the screen. This is logged
  at info; a window that fails or panics, or a screen that cannot open, is logged as an error
  and leads to the same headless run. Stop the app with Ctrl+C.
- **Screenshots in CI** at several sizes (D-18): 720×720 compared with the reference, 480×480
  and 1080×1080 without overflow. 1280×720, 1024×600, 800×480 and 1280×800 show the wide form of
  every page, 1280×400 its strip form.

### Wide layout

Contract: [SPEC-wide.md](../design/ui/SPEC-wide.md). `scale::layout_for` gives `Layout::Wide` when
width / height is from 1.59 to 1.8, and the app sets `wide` of `AppWindow` at each change of size. It
is the only thing the window is told: the models do not know it. A 3:2 or 4:3 screen is too narrow
for it, and shows the centered square.

- **The unit** is the height over 720, which is the scale of the square of that height: the tokens
  are the same, and only the width grows, to W = 720 × width / height units. A forced scale and a
  diagonal keep their meaning.
- **The viewport** is the whole window, and every page has a wide form that fills it. A page that had
  none would be drawn in the square, in the middle, on the plain background of the theme, with
  nothing under a tap beside it. A slide goes by the width of the viewport.
- **Over the pages**: the dialogs, the sheet of the playback modes and the toast have no wide form yet
  and stay in the square, but for the toast [on Now playing](#track-error). The alarm editor, the
  menu, the off view and the ringing screen have a wide form, whatever the page under them; the other
  sheets and the keyboard take that of the page they open over. Alarm volume, opened from the editor,
  covers the whole of it. Under a dialog or a sheet, the scrim lies over the wide page itself, which
  stays in sight. A full-page question takes the whole window, in its own colour. So does the
  keyboard: its page is hidden under it, and it is on the wallpaper, as in the square.
- **Volume banner**: centered on the width, with its larger icon, over every page.

The pages with a wide form:

- the Clock, Now playing, Queue, Browse with its lists, its grid, an opened list and "Pick a source",
  and Alarms;
- Alarm volume, for the default volume and for the volume of one alarm;
- the Settings and their pages: Brightness, Night with its time sheet, Night theme and its preview,
  Turn off when idle, Battery level, Language, Date and time, Date format, Time zone and its cities,
  Set date and time, Network and its lists, LMS server, About, its Network page, Licences and their
  text, Player name.

Over the pages: the alarm editor, the menu, the off view, the ringing screen, the menu of an item, the
sheet of the queue, the time sheet of the Night page and the keyboard. Still in the square: the sheet
of the playback modes, to which the SPEC gives no wide form, the dialogs and, but for Now playing, the
toast of an action. The rows have one component for both forms and take their width from the page.

**Giving a page its wide form**:

1. in the `.slint` file of the page, draw the wide form when `self.width > self.height`. The page
   learns it from its own size: nothing is passed to it, and a test or the bench shows the wide form
   by sizing the page. The dimensions are tokens of `theme.slint`, and what depends on W is computed
   from `root.width`. The square keeps its own positions: `wide ? … : …` where one differs;
2. in `app.slint`, add the page to `has-wide`, and give its instance `width: root.w-of(Page.<page>)`
   in place of `root.side`. Its place, its slides and its touch area follow.

Then its scenes are rendered at the four wide sizes and its fingers pressed there, with nothing to
add. A page left out of `has-wide` is drawn in the square, and a test refuses it. A finger of
`scenes/pressed.rs` whose target is elsewhere in the wide form gives its place with `wide_at`.

**A new page, whatever its form**. Its list is a `PlacedList`, or a `RowList` when the window keeps
its place: it stops when its page is left and when an alarm rings. The page moves it with `put` or
`keep-in-view`, never by writing `content-y`, which leaves a flick running. Only the window writes
the place of a `RowList` it keeps, as `settings-scroll = 0`, and only while its page is not the one
shown. What opens over a page starts with a `Barrier` or a `Veil`, which keep the touches and the
wheel of a mouse from what is behind. The ground of a page is a `Shield`, which lets the wheel
through to the volume.

**The Clock**. By day: the time and the date in a column at the left, the two cards at the right, one
over the other. The battery pill, the low banner and "No network" are in the column. While an alarm
is snoozed by day, the time, the date and the Stop key take the whole width. When the server is out
of reach, the Clock shows its square composition centered on the width. At night it is the square's
too, Stop key of a snooze included.

**Now playing**. The cover at the left, asked at the size at which it is drawn: 592, 493, 395 and
658 px on heights of 720, 600, 480 and 800. The column at its right holds the texts, the times with
the waveform or the plain bar between them, and the keys. Only the column and the waveform grow with
W. A drag that starts on the bar seeks to where the finger lifts, both ends included, and gives up
when it lifts above or below the bar, or when the track changes meanwhile; one that starts anywhere
else slides the page. So does one from the bar of a radio, which has no length to seek in. In the
square a drag slides the page from the bar too, and only a tap seeks, in the track it was pressed
on. The banner of a track error and the toast, which leave by themselves or at a touch, cover the
keys of the column alone. "No network" and the low battery, which last, take the whole width as on
every wide page.

**The grid of Browse**. Five columns, and the gap between two is computed: the covers keep their side
and share what they leave of the width, down to four columns on a window narrower than 1184 units.
A title has one line.

**An opened list**. A list that has a header (album, playlist, folder: SPEC.md) shows it at the
left, in a column of 300 that stands still and takes no touch. "Play all", the shuffle and "Add to
end" stand still too, over the rows, and only the rows scroll. So the title of the page stays
"Album", "Playlist" or "Folder". The skeletons, the spinner, the empty list and the error take the
place of the rows, at the right. A list of covers opened there as a grid has the columns that fit:
four at 1280×720, three at the other wide sizes. A list without a header, that of the albums of an
artist for one, takes the whole width.

**The Settings and their pages**. The two columns of the Settings are one list: they scroll
together, and the place kept on return is that of the list. The pages under it have one column of
rows, which keeps the heights and the places from the top of the square and takes the whole width:
`OverPage` gives them `inset` and `row-w`, and `extra`, the width beyond the square, moves what is
placed from the right edge. A sheet or a dialog of these pages lays its veil over the whole page.

Its limits:

- The background image of the Clock is that of the square, stretched over the width: it is blurred, so
  this does not show. But it is scaled where the square copies it, at each full redraw: at every frame
  of a slide and of a cover fade. This cost is not measured on a board with a wide screen.
- On a height of 600 px the texts take the nearest embedded size below, that of 480, up to a fifth
  smaller than specified. Only the large digits of the time have their own size there
  ([glyph subsets](#glyph-subsets)).
- The cover of Now playing is copied, never scaled, but it has 3.9 times the pixels of the square's:
  each frame of its fade and of the light under a held cover paints them all. This cost is not
  measured on a board with a wide screen either.
- A licence is cut into lines by the model for the width of the square: in the wide form they end at
  about half the page.
- A list of the Settings keeps its position, counted in rows, when the window changes shape while it
  is shown: between one column and two, the rows in sight are not the same. Under another page, it
  comes back at the nearest place it can.

**The alarm editor**. The time and its arrows at the left; the days, the source, the volume and the
banner at the right. Only the right column grows with W. The banner takes no place from a row, so
the volume stays in reach while it shows, unlike in the square.

**Night theme and its preview**. The list has the three rows of the square over the whole width, the
mark at their right end. The preview is black from edge to edge, everything on it in the colour of the
theme; a swipe starts anywhere on it. What the SPEC leaves open: the names of the list keep the size
of the square, 28, and the line of the next alarm its light weight.

**Alarm volume**. The value is centred on the width, the bar goes from margin to margin and the two
keys stand at its ends. The row "Use default" takes the whole width and answers over all of it. The
switch is the one of every page, 112×64, centred in the height of the row. As in the square, only the
page of the default volume has an error banner.

**The menu**. Clock and Now playing in two large tiles, over the four keys. It fills the screen over
every page, whatever the form of the page, so it is not in `has-wide`. The words, the states and the
order of the knob are those of the square, and so is the side of the cover. The banner of the low
battery takes the width of the menu while it is open.

Its limits:

- The background image is stretched over the width, as that of the Clock, and scaled at every frame
  of the opening. The scene `open` of the [bench](#measurements) measures it.
- On a height of 600 px the time is drawn at 96 px, for 107 specified.
- A name and a subtitle on two lines each would take 246 units in a tile of 244: the two gaps of 2
  are then left out.

**The menu of an item**. The head and the three keys at the left, the rows at the right, on a sheet
as high as its rows, up to six. Past six, "More…" included, it is lower and shows five and a half:
the half row says that there are more, and the right half scrolls alone. What the SPEC leaves open:

- the left half sets a least height: 280 units with the keys, 120 without. One or two rows are at
  the top of the right half;
- waiting, without an entry or in error, the sheet has the 360 units of the square, its words
  centred on the whole width;
- the labels of the rows keep the weight of the square, in the smaller size of the wide form.

The sheet of the queue is the same component with a title alone, and takes this form too. Two others
do not: the sheet of the playback modes has keys of its own, for which the SPEC draws no wide form,
and stays in the square; the playlist to choose is a page, "Pick a source", not a sheet.

Its limits:

- A label has 252 units at 1280×800 and 300 at 800×480, for 550 in the square: past two lines it is
  cut.
- When the window changes shape while a menu is open, its rows may move: their place is kept in
  pixels.

**The keyboard**. Ten columns over the whole width, for every field. A key has two places in
`keyboard/keys.rs`, one per form, and the same rank in both: what was typed, the page of keys and
the cursor go through a change of form, and only the lines of the field are cut again. A place is
counted in halves of a pitch, so the width of the window appears only in `ui/keyboard.slint`. A field
that opens the keyboard has nothing to do for its wide form.

Its limit: the popup of a letter and the counter are redrawn together, up to a quarter of the window
at each letter. This cost is not measured on a board with a wide screen.

### Strip layout

Contract: [SPEC-strip.md](../design/ui/SPEC-strip.md), for a width / height from 2.8 to 3.6.

`scale::layout_for` gives `Layout::Strip` in that range, both ends included. The app then draws the
strip at each change of size, and a window that changes shape keeps its page and what it shows. A
window has one scale: a page in its square needs 720 units of height, a strip page has 594 of them, so
the two cannot stand side by side. A page without a strip form would be cut at the bottom: a test goes
through all the pages and names it.

- **The unit** is the height over 594, W = 594 × width / height units. The keys keep their 88
  units, which are more pixels than on the square of the same height. Neither a diagonal nor a
  forced scale enlarges them: the zones would be cut.
- **The form** is `Theme.strip`, set together with the scale. A strip is also wider than high: a page
  asks for the strip before it asks for the wide form, `!Theme.strip && self.width > self.height`.
- **The parts that every page shares** (header, rows and their switch, scroll bar, banners, toast)
  exist once and take their strip form by themselves; the scroll bar, `ScrollMark`, needs the width
  of the page in `page-w`. Where the strip has another value than the
  square, `theme.slint` holds both, `row-ic-x` and `row-strip-ic-x`, and the global `Form` of
  `form.slint` gives the one of the form shown.
- **Glyphs**: no size is embedded for the strip. At 1280×400 its texts fall within about 1 % of the
  sizes of the 480 px square. At another height a text takes the nearest embedded size below, as in
  the wide form.

The pages with a strip form: the Clock by day and at night, Now playing with the queue beside it,
Browse (its root, its lists, its search results, its covers in a grid and an opened album or
playlist), the search, the name of a playlist, Pick a source, the queue, the alarms, and Alarm volume,
for the default volume and for that of one alarm. Settings and the pages it opens: brightness, night, the night themes with their
preview, turn off when idle, battery level, network, server, name of the player, date and time with
its lists and the clock set by hand, language, about, licences.
Over any page: the menu, the ringing screen, the off view and its passage to and from the Clock, the
sheets (menu of an item, queue menu, choices, playback modes), the dialogs and the questions on a
page of their own, the keyboard and the alarm editor.

No page is left in the square.

**Giving a page its strip form**:

1. in the `.slint` file of the page, draw it when `Theme.strip`. Take the shared places from `Form`
   (`Form.row-pitch`, `Form.row-lbl-x`…), and what depends on W from `root.width`. A value of the
   page alone is a token of `theme.slint` with `strip` in its name, chosen in the page:
   `Theme.strip ? Theme.mn-strip-top : Theme.mn-top`;
2. in `app.slint`, add the page to `has-strip`. Its width, its place and its slides follow, if its
   instance has `width: root.w-of(Page.<page>)`. This is not a choice: every page needs it;
3. every scene is rendered at 1280×400. In `scenes/strip.rs`, name those to draw at 1120×400 and
   1440×400 too. A scene with a finger on a key gives its place on the strip in `strip_at`.

A sheet, the keyboard, the alarm editor and a dialog are not values of `Page`: `has-strip` does not
apply to them, they test `Theme.strip` themselves. Now playing also needs `by-cover`, `notice-x` and
`notice-w` of `app.slint`: they place its notices clear of the cover in the wide form only.

`scale.rs` has nothing to learn from a new page. Two pitfalls:

- a list that multiplies `Form.row-pitch` by its rank rounds otherwise than with `Theme.row-pitch`, and
  can move an edge of the square by one pixel. Put the choice around the product, `Theme.strip ?
  i * Theme.row-strip-pitch : i * Theme.row-pitch`. The short form, `i * Form.row-pitch`, is allowed
  only where the captures of the square and of the wide form were compared and are identical, as in
  `browse.slint`, `queue.slint` and `server.slint`. A pitch given to a function, such as `cell-y` of
  `OverPage`, rounds like the short form;
- an element given a `width` and no `x` is centred in its parent, which a part as wide as the page
  hides until the strip makes it narrower.

**The Clock**. The time and the date in the left zone, the two cards at the right. What the SPEC
leaves open:

- the banner of a lost network or server, across the width, reaches under the top of the time and of
  the cards: everything below it moves down by 53 units. That of the low battery lies on the bottom
  edge and moves nothing;
- without a server, the two rows take the place of the cards and the next alarm goes under the date;
- while an alarm is snoozed by day, the Stop key is the bottom block of the ringing alarm;
- the banner of a track error and the toast stand at the right, under the cards, or over
  their bottom edge when a banner has moved them down.

**The Clock at night**. The time, the bell and the next alarm, not the date. On battery, low battery
or not, one more line at y=470, centred on the window and in the colour of the night theme; on
mains, nothing. The menu key is only drawn: as in the square, the first touch wakes the screen. When
a tap asks about the snooze, the Stop key stands at the right, the time leaves it the room and the
battery line goes away with the rest.

**The battery**. By day on the Clock, its line stands under the date, or under the line that tells
the end of the snooze. On the menu and in the headers, the icon alone, left of the key at the right
or against the edge. A banner takes the place of the line, as in the square.

**The menu**. Six tiles in one row, the page it covers highlighted. The words, the states and the
order of the knob are those of the square.

**Now playing**. The cover, the column of the track and, from there to the right edge, the queue. The
pane is `queue_pane.slint`; it exists only on the strip. What the SPEC leaves open:

- the pane shows the queue of the Queue page: while `queue-beside` is true, `queue_screen.rs` reads,
  marks and refuses on Now playing as it does on the Queue page. A tap plays a row; the item menu, the
  removal and the move of a row stay on the Queue page;
- the pane opens on the current track, then follows it, which the list of the Queue page does not do.
  When the track changes, the mark moves and the list:
  - stays if the whole row of the new track is in view. What the banner of the low battery hides is
    out of view, and the list starts under the banner of the network;
  - else, if the row of the track before was at least partly in view, puts the new row first, as when
    the pane opens and without an animation;
  - else stays: a finger took it elsewhere;
  - never moves under a finger or during a glide. The next change then follows, also when the last row
    the list followed is the one still in view;
- the keys, the waveform and the texts keep their size at every width: the pane takes the difference;
- when the page has nothing to show for want of a server, its message is centred on the whole width
  and the pane is not there;
- the banner of a lost network or server lies over the top of the cover; the texts and the list start
  under it;
- the banner of the low battery raises the transport and the pill by 68 units, and the texts and the
  waveform close up above them. The list gains 88 units at the end of its scroll;
- the notices and the banner of a refused reading or row stand over the pane, never over the
  transport. On the narrowest strip they start left of it, where their words fit.

**The sheets**: `sheet_strip.slint` and `modes_strip.slint`. What the SPEC leaves open:

- a sheet is as high as its rows ask, 512 at most as drawn, and stands on the bottom edge. Past that
  height the rows scroll under the keys, which stay, and the scroll bar shows it;
- a sheet without keys, such as the queue menu, has its rows right under its title;
- the playback modes take one row each, the words at the left and the three keys beside them, all
  in sight. Their toast lies above the sheet; every other toast keeps the place of the page;
- the veil covers the whole window, and a touch on it closes the sheet as in the square.

**The questions**: `confirm_strip.slint`. A dialog and a question on a page of its own have the same
box and the same keys. The dialog dims the page; the other hides it in its own colour, draws no box
and may have a title on two lines, which grows upwards. The banner of a refusal is under the box.

A sheet or a question stays open when the window changes shape; a list that had scrolled starts at its
top again. The question that forgets a Wi-Fi network is a stage of the network page, with its own box.

**The keyboard**. The field and the primary key in the header, four rows of keys, then the last
searches. The places of the keys are the `strip` of each `KeySpot` in `keyboard/keys.rs`, in the
twenty half columns of the wide form. What the SPEC leaves open:

- the primary key keeps its place in the header for every use and every page of keys, the numeric
  pad included; the space takes the end of the last row, and Delete is two rows high on the pad;
- the error stands at the left under the keys, on one line, in the place of the last searches. While
  the text is being sent only the primary key changes, as in the square;
- the last searches are the words alone, without their day. The name of a player has no note;
- the popup of a key of the first two rows starts under the header, over its own key;
- no banner is shown while the keyboard is open, as on every other screen.

**The alarm editor**. `editor_strip.slint`, an element apart from the square and wide form: `app.slint`
draws one or the other, and releases the held key when the shape changes, because the element that
held it goes away without hearing the finger lift. The hours and the minutes in two columns at the
left, everything else at the right; nothing scrolls. What the SPEC leaves open:

- "AM"/"PM" keep one place under the colon, right after the hour, and the digits do not move between
  12 h and 24 h;
- when a banner shows, that of the editor or the low battery one, the three rows are 88 high and
  closer, so that they end above it. With the low battery one the two down keys rise too, not the
  digits. With both, the banner of the editor takes the place of the volume row, as in the square;
- the day pills are 101 wide at 1120×400, where seven of 132 do not fit;
- "Once" and "Delete alarm" exist only in this form. "Delete alarm" shows for an alarm that exists,
  is dimmed when the deletion cannot be sent, asks the question of the alarms list, and a deletion
  that succeeds closes the editor. OK and "Delete alarm" are dimmed while the deletion waits for its
  answer. "Delete alarm" is also dimmed for an alarm half replaced: the server still holds the old
  one and its replacement, and deleting one would leave the other to ring;
- the source row has an icon: the editor receives no cover;
- at night the editor keeps its day form.

**Lists in two columns**. The rule is `src/columns.rs`, the same for every list read row by row; the
pages ask it through the global `Columns` of `columns.slint`:

- the first row stands at the left, the second at the right, the third under the first. The last row
  of an odd list leaves the place at its right empty, where no finger finds anything;
- the title of a section takes a whole line, and the row after it starts at the left. No page has
  sections yet: they pass `[]`;
- a place depends only on the rows before it. A list that grows moves none of those it shows;
- the scroll counts lines, not rows. A page builds the rows of the lines in sight and turns its
  scroll into rows for the model, which knows nothing of the columns;
- when the window takes or leaves the strip form, the first line in sight keeps its first row;
- `ColumnsMark` is the scroll bar, and needs `page-w`. `ColumnsBanner` is the banner of the network,
  under the header: the list starts lower. Under the banner of the low battery, 88 units are added
  at the end of the scroll, so that the last line rises above it.

Settings read column by column: this rule is not theirs.

**Settings and their pages**. The rule is the global `SettingsColumns` of `settings_columns.slint`: down
the left column, then down the right one, both scrolled as one. The left column takes the odd row. A
page of `OverPage` asks its places with `cell-x`, `cell-y` and `cell-w`, which give the single column in
the other forms. What the SPEC leaves open:

- the drawing of Settings has no section titles; SPEC.md has them, and they stay. The screen and the
  sound are at the left, the network and the device at the right. A section never crosses from one
  column to the other, so a title always has a row under it, and a row that the config hides is
  replaced by the next one of its section;
- the brightness row of Settings opens its page, as SPEC.md says: no stepper in the row;
- each half of the brightness page has its slider and, under it, two keys that move it by 5 % at each
  press, within the bounds of the slider. Holding a key does not repeat it. The knob keeps the slider
  that is circled;
- the hours of the night are set in a sheet with its Done key at the right of the wheels, and the
  clock set by hand has its five wheels on one line;
- the keys of the network and of the server stand at the middle of the page. In the list of the
  networks, the key of a hidden network stays at the bottom and the list ends above it;
- the text of a licence is one column: its lines are cut for that width, and two columns with one
  scroll could not be read in order;
- under the banner of the network a list starts lower; with that of the low battery it gains 88 units
  at the end of its scroll, and a key or a sheet at the bottom rises above it;
- a list keeps its place while a page, a question or the keyboard is over it. When the window changes
  shape the page stays with what it shows.

**Browse and Pick a source**. The key of the search stands in the header of a list, at the left of
the key that shows covers; the root keeps its search row.

**Covers in a grid**. The cells of the wide form, one line of title, on as many columns as the width
takes: 7 at 1120×400, 8 at 1280×400, 9 at 1440×400. The columns share what is left of the width.
Every line of a grid scrolls as a line of a list does: lower under the banner of the network, 88 units
more at the end under that of the low battery.

**An opened album or playlist**. The cover, the artist and the three keys at the left, the tracks in
one column at the right, which alone scrolls. What the SPEC leaves open:

- "Shuffle" keeps its place beside "Play" and "Add to end", as a round key;
- the header gives the name and, under it, the number of tracks. It has no search key; the key that
  shows covers stays where the list can change its form;
- a banner lowers the top of the cover and the low battery raises the artist and the keys. The cover
  then loses height, never width: it is the same image, cropped, and is not asked again;
- without a cover, its place holds the folder or the note; without an artist, the line stays empty.
  The left zone stays while the list is read and when it cannot be read, its keys as in the other forms;
- an opened list shown in covers has them at the right, on 4, 5 or 6 columns.

**The queue**. The two mode keys stand in the header, at the left of its right key: a row of keys above
the list would leave it three lines. While a track is moved, the hint lies at the bottom, above the
banner of the low battery when there is one.

**The alarms**. The key that adds an alarm stands in the header, which leaves the list the whole
height. When it cannot answer, the notice that says why takes its place there. The banner of an
absent server is one line, its key at the right. A row swiped to the left stops at the edge of its
column.

**The night themes, their preview, Alarm volume**. Drawn in `night.slint` and `volume.slint`, with the
square and wide forms. What the SPEC leaves open:

- the note of the themes ends above the banner of the low battery: nothing moves there. The list has no
  banner of the network, as in the square;
- the preview has no menu key, unlike the Clock at night, and shows the date; the line of the next
  alarm keeps the weight it has on that Clock;
- under the banner of the low battery, the value, the bar and the two keys of Alarm volume rise by 8 to
  20 units, and "Use default" is 88 high so that it ends above it. With the error banner of the default
  volume too, that banner takes the place of the note.

## GPU-less rendering rules

- The blurred, darkened background is computed once per track, off the UI thread, then shown
  as a still image. Never a blur recomputed during an animation.
- Only opaque surfaces move. No translucent panel in motion.
- No animated zoom or rotation of the cover art.
- Allowed animations: full-page slide, the slide of the [menu of an item](#menu-of-an-item),
  short fades, small areas. The change of track is one of them: [below](#change-of-track). So is the
  [movement of the off view](#from-the-off-view-to-the-clock-and-back).
- A slide builds, decodes and asks nothing on its frames: see [Page slides](#page-slides).
- Cover art resized once to the sizes used at the current scale, then cached: scrolling only
  does opaque copies.

### Art thread

Now Playing's cover is prepared by the `art` thread (`melosik::art`, nice 10), never on the UI
thread:

- **Input**: the encoded bytes and the track key. A newer request replaces the waiting one, so
  at most one cover is pending; a cover whose track changed while it was prepared is dropped.
  The same key again is not prepared twice. A screen size change prepares the current cover
  again at the new sizes; nothing is prepared before the first size is known.
- **Refusals**: a side over 2048 px is refused from the header, before any decode. The pixel
  buffers are capped at 16 MiB of allocation, which refuses a 16-bit PNG at the limit. The PNG
  decoder's own allocations (ICC profile, text and EXIF chunks) are capped at 2 MiB, apart from
  the pixels: a profile that inflates past it is dropped, as covers are shown without colour
  management, while a compressed iCCP chunk, a text or an EXIF chunk over 2 MiB refuses the
  cover. A JPEG must end with its end marker (zero padding after it is accepted): the decoder
  fills a cut file with grey instead of failing. A JPEG too costly to decode, by its pixels or
  by its metadata, is refused from its headers, and so is a JPEG whose headers the decoder reads
  otherwise (below). A cover up to 2048² and about 3 MiB, metadata included, is not refused for
  its weight, except a progressive one in 4:4:4 or CMYK over the sides given below. A refused,
  cut or undecodable cover shows the missing state.
- **Failure**: a panic in the preparation is caught; the cover shows the missing state, a
  warning is logged, and the thread takes the next cover. If the thread cannot start, the app
  runs without covers, like a headless display.
- **Work**: decode to RGB, shrink, then cover, card, [menu tile](#menu-tiles) and blurred,
  darkened backdrop at the current scale's sizes, once per track; then the half-way mix of the background handed over
  last and the new one, for the [change of track](#change-of-track).
- **Next cover.** The cover of the next track of the queue is asked 3 s after its predecessor
  started (`AHEAD_AFTER`) and prepared at the lowest priority. The thread keeps the set and hands
  it over when that track starts, without another preparation; the io thread still reads its file
  then, from the cache or from the network. It is dropped by a new screen size, and by a track
  that shows another cover; one still waiting for its turn is then not prepared at all. A next
  cover that fails, or whose set a resize dropped, is not asked again before the change of track.
  None is asked while the current cover is read, prepared or late, nor while another next one is
  prepared: the memory bound counts one file of each.
- **Hand-over**: the four pixel buffers go through the UI bridge, which keeps only the latest
  and shares the wake of the other updates. The UI thread only swaps the images; the old cover
  stays shown until the new one is ready, then the new one
  [fades in over it](#change-of-track).

Peak heap per cover, above what was live before, measured by `tests/art_memory.rs` and held
under **32 MiB** by that test:

| Source | viewport 720 | viewport 1080 |
|---|---|---|
| JPEG 2048², baseline | 14.0 MiB | 21.3 MiB |
| JPEG 2048², baseline CMYK | 12.8 MiB | 21.3 MiB |
| PNG 2048² with alpha | 28 MiB | 28 MiB |
| JPEG 2048², progressive 4:2:0 | | 24.3 MiB |
| JPEG 1896², progressive 4:4:4 | | 31.0 MiB |
| JPEG 1712², progressive CMYK | | 30.9 MiB |
| JPEG 1896², baseline, one scan per component | | 31.0 MiB |
| PNG 2048² with alpha and a 1 MiB ICC profile | | 28 MiB |
| PNG 2048² with alpha and a 15 MiB ICC profile | | 28 MiB |
| PNG 1×1 with a 64 MiB ICC profile | 8.3 MiB | |
| JPEG 2048², baseline RGB or CMYK, 7.5 to 8.3 MB of pixels | | 21.3 MiB |
| JPEG 2048², baseline, 8.3 MB with its ICC profile | | 26.5 MiB |
| JPEG 2048², baseline, 7.5 MB with its extended XMP | | 30.6 MiB |
| JPEG 2048², progressive 4:2:0, 750 KB of small segments after its last scan | | 27.1 MiB |
| PNG 2048² with alpha, 7.8 MB of pixels | | 28 MiB |

The PNG peak is the decoded RGBA buffer and its RGB copy, both alive for a moment; the JPEG peak
at 1080 is the source plus the backdrop's float buffer. The covers kept for the screen take
(cover² + card² + viewport²) × 3 bytes: 4.0 MiB at 1080, 1.8 MiB at 720. The bound assumes a
viewport of 1080 or less; a larger desktop window costs more.

A progressive JPEG keeps the 16-bit coefficients of every component for the whole image until
its last scan, then writes the RGB output while they are still alive. So does a baseline JPEG
whose first scan lacks a component, as `cjpeg -scans` can write one: the decoder keeps every
coefficient until the other scans come. The peak of any JPEG is counted as

    coefficients + 3 × width × height + the encoded size + the metadata the decoder keeps
    coefficients = Σ over components (MCUs × 64 × Hi × Vi × 2), or 0 when it decodes by blocks

with the MCUs padded as the decoder does (a single component counts as 1×1). No allocation limit
of the decoder sees the metadata. It keeps each APP segment, plus a record of it, counted as 128
bytes: a file made of tiny segments costs several times its size. APP1 counts twice, as extended
XMP is kept in parts, then joined. Segments between or after the scans are kept too and count
the same. At 2048², a progressive JPEG would take 36 MiB in 4:4:4 and 44 MiB in CMYK, and a
baseline one of 8.3 MB took 32.9 MiB with extended XMP and 36.4 MiB with tiny ICC segments: all
are over the bound and refused. The art thread finds the frame
header by the decoder's own marker walk, so that a dummy segment cannot hide it, and reads its
type, size, sampling factors and the number of components in the first scan. The decoder's
header pass must then report the same size, component count, progressive flag and largest
sampling factors, or the cover is refused: a segment the two walks skip differently, such as
an APP0 of length 6, of which the decoder reads a byte too many, cannot show the check a dummy
frame. The decoder reports neither the factors of each component nor the number of components
in the first scan, so those come from the walk alone, which mirrors the decoder's version
(pinned for that reason). Only baseline, extended and progressive Huffman frames (SOF0 to SOF2)
are accepted; the other coding processes, which the decoder cannot decode, are
refused. A JPEG whose sum is over 31 MiB is refused, the last MiB being left to the decoder's
small buffers. The largest squares kept with their coefficients are 1896² in 4:4:4, 1712² in
CMYK, and 2048² in 4:2:0 or greyscale. A baseline JPEG whose first scan holds every component
decodes block by block: only its metadata can have it refused.

The art and `thumbs` threads prepare one cover at a time, by turns, so that their peaks never
add. When several wait, Now Playing's cover goes first, then the thumbnails, then the cover of the
next track, which moves up when a current cover waits behind it on the art thread. A preparation
in progress is not interrupted, so Now Playing waits for one at most: a cover no longer wanted
when its turn comes gives it back at once. A panic gives the turn back.

### Thumbnails

Lists of covers (Browse, Queue) use their own path, `melosik::thumbs`, apart from Now
Playing's single cover:

- **Keys**: a thumbnail is keyed by its `CoverRef` and the side the layout draws it at,
  clamped to 1 to 512 px. The bytes are asked from LMS at that side through the cover cache
  on the io thread, so two requests for one key are fetched once.
- **Wanted window**: the screen calls `Thumbs::want` with the keys visible now; it returns at
  once the thumbnails already decoded, and replaces the previous window. A fetch, a waiting
  download or a preparation for a key no longer wanted is dropped: it is neither delivered
  nor cached.
- **Work**: the `thumbs` thread (nice 10) applies the art thread's header check and bounds,
  decodes, shrinks and resizes to side × side, without blur. A refused or undecodable cover,
  or a panic in the preparation, gives the missing state (`.cover.none`) and is cached as
  such. A cover that could not be fetched is also delivered missing, but not cached.
- **Retries**: a cover not fetched for a reason that may pass (no connection, no network,
  timeout, closed without a reply, body cut short, HTTP 5xx) is asked again on its own while it
  is wanted: after 5 s, then twice as long each time, up to 60 s. A successful fetch goes back to
  5 s. There is one delay for the whole worker, and one request at its end: the others follow
  only if it succeeds. During the delay, the covers never asked are fetched at once if the server
  answers (HTTP 5xx, closed without a reply, body cut short); if it does not (no connection, no
  network, timeout), those already in the cache on the disk are shown at once, without a request,
  and the others wait for the same deadline. A try dropped by a scroll while the server
  is silent waits the current delay again, without lengthening it. After three HTTP 5xx in a row
  for the same cover, it waits like a missing one. Such a cover, and any other failure, a 404
  for one, is asked again when wanted anew or at the next session. No timer runs when nothing
  wanted is left to ask again.
- **Hand-over**: each thumbnail goes through the UI bridge keyed by `ThumbKey`, the latest one
  per key kept until the UI thread takes them all with `take_thumbs`, sharing the wake of the
  other updates. The UI thread applies each one to its row; it never decodes nor copies the
  list.

The decoded cache holds at most **8 MiB**, counted as side² × 3 bytes, plus 256 bytes and
twice the name length per entry. At 720 a list row is about 72 px (15 KiB) and a grid cell
about 208 px (127 KiB): 8 MiB keeps about 64 grid cells, two screens of grid plus a margin.
On a wide screen 720 high the side is the same: 20 cells are asked at once; the rows keep 60, those
20 included (7.4 MiB), and the cover of an opened list, 300 px, takes 264 KiB.
The least recently used thumbnail not wanted goes first. The wanted keys are never evicted, so
`want` keeps only the first keys whose sum of bounds fits the 8 MiB; the others are ignored
until the window shrinks.

Peak heap per thumbnail, above what was live before, measured by `tests/thumbs_memory.rs` and
held under **32 MiB** by that test:

| Source | side 72 | side 208 | side 512 |
|---|---|---|---|
| JPEG 2048², baseline | 14.0 MiB | | 14.0 MiB |
| PNG 2048² with alpha | | 28.0 MiB | 28.0 MiB |
| JPEG 1896², progressive 4:4:4 | | | 31.0 MiB |

The peak is the decode of the source, the same as for Now Playing: the side changes little.
The worker also holds at most three encoded covers at a time, each at most 8 MiB, the bound of
a cover read: the one being fetched, the one waiting for the worker and the one being prepared.
A fetch cancelled while its cover is written to the disk cache leaves the bytes to that write;
no other cover starts to be read, from the network or the disk, before it ends, so the count
stands however fast tracks and rows change.

The disk cache evicts by date of writing, not of use, and thumbnails share it with Now Playing:
a long scroll may push Now Playing's cover out of it. That costs one more download after a
restart or a resize, its pixels being kept in memory until then.

#### Worst case of the cover paths

Heap held at once while Browse shows a grid at 1080 and Now Playing's cover is replaced, each
term at its bound (not yet checked on the board):

| Term | Bound |
|---|---|
| Decoded thumbnail cache | 8 MiB |
| Encoded covers in the thumbnail worker: three of 8 MiB | 24 MiB |
| One preparation, thumbnail or art (one turn) | 31 MiB |
| Encoded covers of the art thread: the one prepared and the one waiting, that of the next track included, two of 8 MiB | 16 MiB |
| Encoded cover of a newer track or of the next one, being read on the io thread, one at a time | 8 MiB |
| Now Playing covers kept: the old cover and card (0.7), the half-way background (3.3), the new set (4.0) and one more set (4.0), not taken yet by the UI thread or ready for the next track | 12 MiB |
| Browse images, shared with the thumbnail cache | 0 |
| Browse rows: three screens of grid cells, their strings and the read pages | < 1 MiB |
| Frame kept in ordinary memory by the [display path](#display-path) | 4.5 MiB |
| **Total** | **under 105 MiB** |

Each encoded cover is at most 8 MiB, the bound of a cover read. The io thread reads a newer
track's cover while the art thread still prepares one and holds another waiting, so the three
can be alive at once; a cover being written by a cancelled fetch takes the place of the one
being read, never adds to it. Handing it over drops the one waiting. A prepared set replaces the
one the UI thread has not taken yet, so at most one waits there. The window drops the old set at
the last frame of the fade; a set that comes during a fade ends it and takes its place, so the
window never has three. Its buffers are freed with their last reference: whether the page off
screen, drawn before the change, keeps one until it is drawn again is not checked.

The half-way background takes the place of the old one, which the window drops at the first step.
Towards a track without a cover there is no new set, so that fade holds less: the half-way image is
mixed from the background shown, and freed when the fade ends or is cut short.
Only one exists: while the last one is still alive, the next set comes without it and its
background changes in one frame. A set ready for the next track and one the UI thread has not
taken do exist together, when a track is skipped before the next set is drawn, but no file of the
art thread is waiting then: 4 MiB more, 8 less. `tests/art_memory.rs` holds the 12 MiB of a
change at 1080 as well as the 32 of a preparation.

These figures are those of a square. On a wide screen 1080 high the cover of Now playing is 888² in
place of 450²: 1.7 MiB more in each set, 5 MiB more during a change. On one 720 high a set takes
2.5 MiB, less than that of a square of 1080.

The [wake from the off view](#from-the-off-view-to-the-clock-and-back) mixes a half-way image of its
own, which the table does not count: a track that changes during its 100 ms holds two of them,
3.3 MiB more.

The Browse images are the thumbnail cache's own buffers, so they add nothing. On the 256 MiB of the
RV1106 this leaves room for the player's buffers and the system, but no second cover path may be
added beside these without taking from this sum.

One cost stays outside this sum: the io thread checks the headers of a cover just read, and the
decoder copies its metadata until the check ends. That is almost nothing for a usual cover, and
about 16 MiB at worst, for a cover of 8 MiB made of extended XMP only.

### Change of track

The logic is `melosik_ui::transition`, driven by the time it is given; the drawing is `Cover`,
`Backdrop` and `SeekBar` in `components.slint`. The durations and the number of steps are theme
tokens (`fade-time`, `fade-steps`, `wave-rise-time`, `wave-rise-steps`), read once at launch.

The areas named below are what Slint is asked to redraw. Through DRM on the board, only what
changed is drawn, then copied to the screen ([Display path](#display-path)).

- **Steps, not `animate`.** Slint's `animate` redraws at every refresh of the screen. Here a
  single-shot timer sets one progress value per step: 8 steps in 300 ms for the fade, 16 in
  400 ms for the bars. A slow board skips steps and still ends on time; fewer steps leave more
  of the core to the decoder.
- **Next cover ready.** The set of the next track is prepared while the current one plays, so the
  change starts with its first event instead of after the read and the decoding, which kept the
  only core of the board busy during the change. The current cover is read then prepared as
  before when the next one is not known or not ready: a radio, repeat one, the last track of the
  queue, a skip within the first seconds, a jump elsewhere in the queue.
- **The cover fades in its square**, over the 8 steps, and only that square is redrawn.
- **The background is never blended at each step.** It covers the window, so that cost a
  full-screen blend per step. It goes through two opaque images instead, each drawn once: the
  half-way one, mixed by the art thread, at the first step, and the new one from the middle of
  the fade. More steps would cost one more frame of the whole window and one more image
  of 3.3 MiB each, for a background that is blurred and dark. Without a half-way image, it is
  replaced in one frame, at the first step: a set prepared before another one was shown, at
  another size, or while the last half-way image is still used, and a cover that comes after the
  2 s wait, mixed from the background that the page has left since.
- **Towards "no cover"**, the art thread hands over no set. The page has one plain color, so the
  half-way image takes one pass over the bytes of the background shown: the UI thread does it
  once, at the first step, when the fade is seen and a background is shown. From the middle of
  the fade, the page has its plain color alone. The `uncover` scene of the bench measures that
  change. Only one of its 32 frames does the pass, so its maximum, 72.9 ms through DRM on the board
  ([figures](#display-path-2026-12-26)), is an upper bound for that frame: other scenes reach as
  much without the pass.
- **Three rectangles.** Slint's partial renderer keeps three dirty rectangles and merges the
  others into the one that grows least, in the order of the elements. The order of the elements
  of Now Playing keeps the texts, the times and the bar in small separate rectangles; moving one
  may make a tick redraw half of the page. A struct property marks as changed all who read any
  of its fields: what changes each second (`TimeData`) is apart from what changes with the track
  (`TrackData`). `transition/tests/redraw.rs` holds the redrawn area of a tick, of a step and
  of a change.
- **Waiting for the cover.** The old cover, its background, title, artist and album stay until
  the new set is decoded, then all change with the first step. A track without a cover changes
  at once, fading to the "no cover" state. When a cover does not come within 2 s
  (`COVER_WAIT`), which includes one that cannot be decoded, the page takes the "no cover"
  state; a set that comes later still fades in. The time, the play state and the keys follow
  the new track all along. The bars of the old track keep the part played when it ended, so a
  seek made during the wait shows on them only once the new cover is there.
- **The shown cover said missing.** A track without a cover that comes and goes within one turn
  of the UI thread leaves only its "no cover", while the current track is the one shown. The
  cover then stays, and "no cover" is taken after 2 s if no set confirms it.
- **Quick changes.** A change during a fade ends it, and only the newest set is waited for: ten
  quick "next" give one fade. The old texts are held for 2 s from the first of them, so that
  the title follows someone who keeps skipping, over a cover that waits for the last one.
- **No fade** when the next track has the same cover, by its key or by its pixels, when a resize
  prepares the shown cover again, and when nothing is played.
- **Waveform.** Levels that come while the plain bar is shown make the bars rise from its line
  while the plain bar fades out. Levels already there wait for the cover and rise with the fade.
  The played part and the touch area do not depend on the step.
- **A page that slides or has changed** ends the fade and the rise at once, between the Clock and
  Now Playing too: a slide already redraws the whole window at each frame. What comes during the
  slide takes its final state at once. `Seen::of` is the only place that reads this, from the
  page of the last look and `AppWindow.sliding`; another slide only has to be added there.
- **Not seen, not played.** On a page other than Now Playing and the Clock, under the menu or the
  alarm editor, which opens over the Clock without a change of page, on the night Clock and while
  an alarm rings, the final state is set at once and no timer runs.

### Waveform

Now Playing draws the levels it is given in `UiUpdate::Waveform`: 256 levels of one byte, spread
evenly over the track, with the URL and the duration of that track. They come from
[an analysis in the background](#waveform-levels); until then the track keeps the plain bar.

- The model keeps one waveform, the last one received, and matches its URL and duration with the
  current track when it draws. The LMS id would not do: another server, or a rescan, gives the
  same one to another track. New levels replace those shown, so they are sent only while their
  track is the current one.
- The plain bar stays when they differ, and for a radio, a track without a URL and a track
  without a duration, and always when the Playback waveform [setting](#settings-screen) is
  off. It takes the same place and the same touch: a tap seeks to the touched fraction on
  either.
- 55 bars, 6 wide, one every 9, 10 to 56 high at scale 1. In the [wide layout](#wide-layout), as
  many as the width holds, 48 on 1280×720, 42 on 1024×600, 39 on 800×480 and 34 on 1280×800, 14 to 52
  high. A bar shows the mean of the levels from its left edge to the next one, the last bar to the
  end of the track. They are computed once, when the levels come, and again when a change of size
  changes their number.
- A bar is played once the progress reaches its left edge: the first one is lit from the start.
- The waveform takes the number of played bars, not the progress, apart from the texts of the
  page: between two bars, a progress update changes none of its properties.

The texts do change every second, title and artist included, since they are fields of one
structure. The renderer merges what it redraws into three rectangles at most, and one of them
then covers the waveform: at 720x720, 672 x 240 from y 280. Its bars are painted again there
every second, unchanged, as the plain bar is.

### Waveform levels

LMS gives no levels, and the player sees the samples only as it plays them. So the app
downloads the file of the track a second time, decodes it in the background
(`melosik::waveforms`, `melosik_player::track_levels`) and keeps the levels on disk. Nothing is
computed without a screen, nor while the Playback waveform [setting](#settings-screen) is off:
switching it off stops the analysis and its download at once and keeps nothing of them, switching
it on again takes up the current track without a word from LMS, and retries an analysis that had
failed.

**Source**: `GET /music/<track id>/download`, with the headers of every other request to LMS.
Read in LMS 9.1.2 (`Slim/Web/HTTP.pm`): it sends the original file with its length, and a 404 for
anything but a library file. No request is made for a track without a duration, for one whose
`url` (tag `u` of `status`) is not a `file:` one, nor for a track of a cue sheet: its `url` ends
in `#<start>-<end>`, and LMS would send the file of the whole album.

**Levels**: each is the RMS of 1/256 of the track, all channels together, scaled so that the
loudest is 255. The slices come from the duration LMS gives, so nothing has to be kept until the
end. A track that lasts more than 2 s or 2 % (the larger one) away from it has no waveform; the
decoding stops as soon as it is exceeded.

**Formats**: those the player decodes. These are given up, from their header alone when it says
so:

- an MP4 whose header is at its end, or one made of fragments;
- an MP4 whose sample tables exceed 2 MiB, the default size of the stream buffer: about 3 hours
  of AAC at 44.1 kHz. With that buffer the track does not play either;
- a FLAC with blocks over 64 Ki samples, an MP4 sample or an Ogg packet over 128 KiB.

**When it runs**: on the `melosik-waves` thread, nice 19, below the covers.

- It starts 5 s after the track does. Levels already on disk are shown without this delay.
- A track change stops it at once and closes the download. A stop does not start one, a pause
  lets it go on.
- It waits, download included, while the player's stream buffer is under half full and not fully
  received, and while an alarm rings. A stream is fully received once the server has closed it; one
  that was cut is not. It reads the fill in the atomics of `EngineStatus`: the audio thread shares
  no lock with it. While it waits it looks again every 500 ms; with nothing to compute no timer
  runs.
- If LMS closes the waiting download, which a long alarm may cause, the track keeps the plain bar
  until it is played again, or the setting is switched off then on. Whether and when LMS does so
  was not checked.
- The download stops while the analysis waits: 64 KiB wait for the decoder, then the socket is no
  longer read.
- A panic of the decoder ends that analysis only, and counts as a file that cannot be decoded.

**Memory**: encoded bytes and samples hold in 1 MiB, whatever the track; the sample tables of an
MP4 come on top, 3.2 MiB at worst for a real file, more for a crafted one ([audio.md](audio.md),
"Memory of an MP4 header"). The network side is counted for 128 KiB: the 64 KiB above, held by
construction, and 64 KiB assumed, not measured, in the HTTP client. The rest is bounded at 896 KiB
by `melosik-player/tests/levels_memory.rs`. Peak heap of the decoding, measured there:

| Track | Peak |
|---|---|
| FLAC 16/44.1 | 171 KiB |
| FLAC 24/192, blocks of 4096 | 460 KiB |
| FLAC 24/192, blocks of 32768, not compressed | 838 KiB |
| MP3 with a 3 MiB picture | 431 KiB |
| AAC-LC in MP4 | 159 KiB |
| AAC-LC in ADTS, one more decoder being opened to look for HE-AAC | 320 KiB |
| HE-AAC v1 and v2, in ADTS or MP4 | 346 to 356 KiB |
| AAC in MP4, tables of 25 minutes | 736 KiB |
| AAC in MP4, tables of 90 minutes | 1182 KiB |
| MP4, one table of 2 MiB | 2206 to 3233 KiB |
| MP4 crafted, 2 MiB of runs of no chunk | 4255 KiB |
| Ogg Vorbis | 1876 KiB |

Pictures and tags are skipped as they arrive. Vorbis is over the sum because of its codebooks,
which the decoder unpacks whole: neither encoded bytes nor samples, and the same amount as when
the player plays the track.

**Cost**: not measured on the board yet. Playing a FLAC took about 10 % of its core, which puts a
4-minute track at about 25 s of it, once. The same figure puts a file of 90 minutes at about 9
minutes of the core and one of 3 hours at about 18, plus a second download of the whole file: an
estimate from FLAC, AAC was not measured.

**Cache**: `waveforms/` in `paths.cache_dir`, one file of 261 bytes per track, 2000 at most, the
ones written first removed first.

- The key is the `url` and the duration, not the id, which a rescan changes. The download does
  go by id: if a full rescan gives the id the player still holds to another file, whose length is
  within the tolerance above, the levels of that file are kept under the first `url`. Whether LMS
  reuses ids this way was not checked.
- A file is written whole or not at all; one with a wrong size or header is removed and the track
  computed again. A full partition or a folder that cannot be written costs only the caching.
- The header changes with the way levels are computed and when more files can be decoded: after
  such an update, what was kept, refusals included, is computed again once, when the track is next
  played.
- What will never work is kept as such and not tried again: a 404, a format, a length, a decoding
  error. A network error or an analysis cut short keeps nothing; the track is tried again the next
  time it is played, or with the next session with LMS. Stopping then starting the same track
  counts as playing it again; a pause, a seek to the start or a repeat without a stop does not.

### LMS controller

The screens are fed by the controller on the io thread ([lms.md](lms.md#expected-behavior),
[architecture.md](architecture.md#threads)), through `UiUpdate`:

- the connection state: retrying with no track shown gives the full "Server unreachable"
  screen, a track already shown stays; "network unreachable" or "network down" on connect,
  or a failed name lookup with no route out, gives the "Network down" banner, content kept;
  a failed lookup with a route out is "Server unreachable";
- Now Playing, its strings already NFC-normalised on the io thread;
- the volume: the banner shows on every page when the volume set changes, in LMS or by the
  knob. It follows the `mixer volume` of the status, which LMS reads from its preference, not
  the volume frames of the player: LMS sends one every 50 ms to fade a pause, a resume or a
  track start, and only the audio output follows those. The first status after a connection
  shows nothing. A muted player shows 0, and a notch counts from there.
  The banner (`VolumeBanner`) has no touch area and is the last element of the window, so a
  tap, or a press it appears or leaves during, reaches what it covers, and nothing declared
  after it is drawn again when it goes. It takes the night colours on the night screens and
  their preview, but not while an alarm rings over the preview by day. On a wide screen it
  follows the scale of the centred square, between its two header keys. It shows the bare
  number, without a percent sign, and the muted speaker at 0.
  The controller session turns the notches into a volume, from 0 to 100, in one place
  (`Knob`), and gives the same value to the banner and to LMS
  ([lms.md](lms.md#knob-volume)):
  - A notch turned before LMS has told its volume, or after a command that failed, does
    nothing: no banner, nothing sent. It has the status read at once, one read at a time. After
    a failure, only a status read since then lets the notches count again: one LMS pushes on
    its own shows, but may be older than the command.
  - A status without `mixer volume` comes from a player without volume setting: the banner
    stays as it is and the notches do nothing.
  - While the knob turns, it wins over another controller: the banner ignores the status, and
    each notch sends the value shown. LMS sends its status 1.3 s after a volume change, so one
    read in between is older.
  - 2.5 s after the last notch (`KNOB_HOLD`), the knob is let go: nothing leaves any more, the
    status is read again and LMS wins, whoever set its volume.

The cover is asked from LMS at the side the layout shows it (720 before the first layout),
cached on disk, then handed to the art thread. A resize that changes the cover side asks it
again at the new side: meanwhile the art thread scales the one in hand, which stays if the
new one cannot be fetched.

### Navigation

`Navigator` (`melosik-ui/src/nav.rs`) is the page model: pure Rust, no Slint, no screen size.
It holds the root page (Clock or Now playing), the pages opened over it (Queue, Browse, Alarms,
Settings, Language, Brightness, Night, Night theme, its preview, Turn off when idle, Battery level,
Player name, Network, About and the pages under it), each with whether the menu or a link opened it,
and whether the full-screen menu is open; the window only reads `page` (top of the
stack), `page-over` (opened by a link) and `menu-open` back from it. `wire_navigation` connects
the window callbacks to it on the UI thread; every step is a few vector operations, nothing waits.

| Callback | Effect |
|---|---|
| `open-menu` | opens the menu over the current page, from the header of every view |
| `close-menu` | closes it (the ✕ of the menu header), the page under it unchanged |
| `choose(page)` | a menu entry: Clock or Now playing becomes the root page, alone; another page goes over the one under the menu, which closes |
| `open(page)` | a link inside a page (the queue key of Now playing): the page goes over the one holding the link |
| `back` | closes the menu if open, else leaves the page: to the menu, over the page that was under it, when the menu opened it, to the page holding the link otherwise; the root page is never left |
| `slide(page)` | the Clock / Now playing swipe: only at the root, menu closed |
| `turn-off` | the power key of the menu: closes the menu and sends `UiCommand::Standby(true)`; the [off view](#standby) comes with the state posted back |

Back undoes the last step (D-42), with this one rule and no case per page. A page is in the
stack once at most, which bounds it: opened again, it moves to the top and the pages linked
from it leave the stack, while a link to a page the current one was opened from goes back to it.
So from Now playing, after the queue key, "Browse" and Queue in the menu, back leads to the
menu, over Now playing.

The levels of Browse are not in this stack: back pops them first, then leaves the page. The
alarm editor is a view over the current page: it closes on the page it was opened from, the
Clock or the list.

A screen that holds resources while shown (Browse and Queue: their rows, covers and
requests) learns the page change through `page-shown(Page)`, called once the page is at rest:
at the end of its slide, or at once when nothing slides. Opening or closing the menu over a page
is not a change: a failed read is not asked again for it. `page-shown` is a single Slint
callback, set by `wire_pages`: every screen that needs it implements `PageScreen` and is added
there. It may be raised from an answer handled inside the tick, so it borrows each screen with
`try_borrow_mut` and never the `Model`; the screen entered is told last, whatever the order of
the list, so that the cover wants of the others are dropped before it asks its own.

A list screen with covers holds them in `Covers` (`melosik-ui/src/covers.rs`). The thumbnail
path keeps one wanted set for all the screens, so `Covers` asks nothing while its page is
hidden.

#### Page slides

`Slides` (`melosik-ui/src/slide.rs`) moves the window from one page to the next, whatever the
callback that asked for it. `Navigator::forward` gives the direction from the stack: a page
opened over another comes from the right and pushes it out to the left; back sends it out to the
right and brings the one below from the left. Now playing is to the right of the Clock. The
time and the easing are `Theme.slide-time` and `Theme.slide-easing`, for every page.

- `sliding` of `app.slint` is the one flag that says a page slides; `slide.rs` alone sets it.
  While it is set both pages exist, `page` and `page-left`, and the single animated value is
  `front`, the place of the page on the right. At the end the page left is dropped, then
  `page-shown` tells the screens, which drop, ask and build there.
- **On the frames of a slide** Browse and Queue take answers and updates into their models, but
  touch neither the window nor the server; the end of the slide does both. The
  [Network](#network) page does the same with its list. The `Model` (title,
  time, cover, backdrop, alarm, banners) is not held back: it takes its final state at once,
  without a fade.
- **First opening**: a list page never shown slides in with its skeletons, not empty.
- **Touches**: a shield covers the page that leaves. The page that enters works at once, except
  the keys of the [keyboard](#keyboard).
- **Back during a slide** turns it round from where it is. Any other page asked during a slide
  ends it at once, then slides in from the page it was going to.
- **Ring screen and night**: `ringing` or `asleep` ends the slide at once, and nothing slides
  while either is set.
- **Menu**: it fades in place, within 150 ms, over the page. A page chosen in it slides in over
  it; back slides that page out and shows the menu again. The page under the menu is not drawn
  during these slides, since nothing shows it. The alarm editor and the dialogs are views over a
  page, not pages of the stack: they show at once.
- **Levels of Browse** do not slide: each would need a second list of rows and covers in memory,
  and a frame made of two lists costs at least one of the `list` scene, which is at the
  threshold on the board under load ([Board results](#board-results)).

Adding a screen:

1. build the page as its own component, with the shared `Header` (`components.slint`):
   `left-button: back`, or `menu` when the page has a menu key and `page-over` is false, and
   `right-button` for its action, and `Rule` under its rows, which stays one physical pixel
   thick when the scale goes below 1. The back key raises `back`, whatever
   opened the page, and the menu key `open-menu`;
2. place it in `app.slint` with the others, under `root.holds(Page.<page>)` and at
   `root.x-of(Page.<page>)`, of width `root.side` (or `root.w-of(Page.<page>)` with a
   [wide form](#wide-layout)), with `visible: root.seen(Page.<page>)` and its `Shield`:
   opaque, and drawn under the menu and the volume banner, which stay on top of every page at
   rest;
3. add its menu subtitle, if any, beside `Model::menu_queue_sub`;
4. add its scenes to `scenes.rs`: the captures and the render test pick them up.

### Menu tiles

`MenuScreen` (`ui/menu.slint`) shows six tiles, each a component over `MenuTile`: `ClockTile`,
`NowTile`, and `KeyTile` for the four keys (icon, name, subtitle). The whole tile takes the tap.
It is drawn in a square of the short side, centered, a strip included. A wide screen has its
[own form](#wide-layout).

What the tiles say comes from five functions of `Model`, one or two properties of the window each. Slint
draws again every text read from a struct that changes, so what changes apart is kept apart:

| Property | Content | Changes |
|---|---|---|
| `menu` (`menu_view`) | title of the header, names of the tiles | with the language |
| `menu-queue-sub` (`menu_queue_sub`) | subtitle of Queue | with the queue or the server |
| `menu-alarms-sub` (`menu_alarms_sub`) | subtitle of Alarms | with the next alarm |
| `menu-clock` (`menu_clock_view`) | time and date | every minute |
| `menu-card` (`menu_now_view`) | track, nothing or warning: the ground, the icon | with the state |
| `menu-now` (`menu_now_view`) | texts of the track, or what stands in for it | with the track or the state |

`present` sets them on every tick; one that is equal to the last draws nothing. The Queue
subtitle is the LMS track count (`{n} tracks`), and stays empty without a track, with an empty
queue or with a server that does not answer. The Alarms one is the next local alarm as on the Clock
card (`Today`, `Tomorrow` or the weekday, then the time), or "No alarm".

The tile of the track shows, the first that applies:

| State | Icon | Text | Ground |
|---|---|---|---|
| no network, or the server does not answer | warning | "No network" or "Server unreachable" | plain |
| a track, its cover ready | cover | title on two lines at most, artist | background of the track |
| a track without its cover | note, or radio for a stream without an end | same | background of the track if there is one |
| no server found, or still searching | warning | as on the Clock | plain |
| nothing playing | note | "Nothing playing" | plain |

**Cover of the tile.** The [art thread](#art-thread) makes it with the others, at the exact size of
its box (160 px at 720×720): the UI thread copies it and never decodes nor scales. The box has its
size before the cover comes, so the tile does not move. It costs one RGB buffer per set of images:

| Side of the square | Cover | Memory |
|---|---|---|
| 480 | 107 px | 34 KB |
| 720 | 160 px | 77 KB |
| 1080 | 240 px | 173 KB |

Two sets are held once the next track is prepared, three for the time of a change: 154 to 230 KB at
720×720, against 1.6 MB for one background of that size.

**Change of track with the menu open.** The tile follows the rule of
[Now Playing](#change-of-track): title, artist and cover of the last track stay together until the
new cover is ready, 2 s at most. The fade between the two covers is not played: it would draw the
whole menu again at each frame, for a tile.

**Cost.** The menu exists only while it is shown: closed, a minute or a track that changes builds
and draws nothing. Open and at rest it runs no timer and no animation; a minute draws the time
and the date again, a new title its text. A pressed tile is opaque, so its content is drawn over
one color. The opening is a fade in place, without zoom.

### Browse model

`Browse` (`melosik-ui/src/browse.rs`) is the data of the Browse screen: pure Rust, no Slint,
no screen size. The window will call it on the UI thread; every call is a few map or vector
operations, the LMS requests leave as `UiCommand`s and the pages come back as `UiUpdate`s.

The home is mapped from the LMS root menu by node id, not by label, so it does not depend on
the server language: Library `myMusic`, Radios `radios`, Favorites `favorites`, Services
`opmlmyapps`, Search `globalSearch`. An entry the server does not offer is hidden. Each has
its subtitle from `text.rs`; Favorites shows `{n} items`, read with a one-entry page of the
favorites level once the root is read. Search opens the search of the library ([Search](#search)).

Opening an entry, in this order:

- an entry with a search field opens the page of its [search](#search); one with an input of
  another form does nothing;
- a track (`type: audio`) with a `play` action plays: LMS 9.1.2 gives a track a `go` that
  opens its context menu or its track info (`goAction: playControl`) or repeats `play`, and a
  tap plays it, as on the Squeezebox Radio. Recorded: `browse_tracks.json` (album),
  `browse_tracks_artist.json`, `browse_tracks_search.json`, `favorites_track.json`;
- a paged `go` pushes a level, titled with the entry's first line, shown as a grid when its
  `mode` is `albums`, and asks its first page at once;
- a non-paged `go` runs it: the outcome is `Done { next_window }`, such as `nowPlaying`, or
  `Failed { action, failure }`, `action` naming what was asked (play, add, go, do);
- a node of the root menu pushes a local level made of its children, which costs no request;
- otherwise its `do` action runs, on one tap and without a confirmation, as on the
  Squeezebox Radio (Jive): the root menu's "Turn Off" is such an entry.

`play` and `add` run the entry's action, inherited from the page's `base` when the entry has
none ([lms.md](lms.md#slimbrowse-menus)). `back` pops one level and never the home; the
page the level left was waiting for is given up, so the level above asks its own at once.

`menu(index)` is the request for the menu of an entry, from its `more` action; there is none in
the source picker. A list opened from that menu is a level like the others (`open_list`), and
`enter_list` starts Browse on it when it comes from another page: `leaves()` then tells that
Back returns to that page instead of the home.

An action may ask to close windows with `nextWindow`: `parent` and `parentNoRefresh` close the
level it is in, `grandparent` the one above too. LMS counts the menu of an item as a window, so a
level opened from it counts for two. Two cases close less:

- nothing is closed when the user has left the level in between;
- the last level of a list opened from another page stays when the user has left Browse or has the
  full-screen menu open: closing it would act on the page they went to.

After `parent` and `grandparent`, the level then shown is read again, whether one was closed or
not: the user may already be back on the list the action changed. `parentNoRefresh` reads nothing.
An action run from the menu of an item closes the sheet only; the list under it follows the same
rule.

A list read again keeps its rows and its place until the answer: the pages around the window are
asked one after the other, and each replaces the old one when it comes. The total follows the
answer. Meanwhile a tap acts on the item displayed, even one the action removed. When the answer
puts another item in a row, the rows are made again, so a finger held on one does not open the item
that takes its place; a page that comes back identical changes no row and asks no cover. A reading
refused keeps the old rows under the banner; it is asked again when a scroll changes the pages
wanted, or when the server is back.

"Play" from the menu of an item opens Now playing only when Browse still shows the list the menu
was opened from, with neither another sheet nor the full-screen menu over it.

A level is read by pages of `MENU_PAGE` entries ([lms.md](lms.md#page-size)). The window
reports the rows it shows with `set_window(first, count)`; the pages under them, plus half a
page on each side, are read, and pages more than one page beyond those are dropped, so a long list
keeps a bounded number of entries in memory. A row not read yet is `None`. A page that failed
because time ran out (`TimedOut`, `Expired`) is asked again by itself, twice at most (`RETRIES`),
only while its level is the one shown; any other failure shows at once. "Try again" or a page that
comes gives the two tries back. So a server frozen for 25 s is asked at 0, 10 and 20 s and the list
comes without a touch; frozen longer, the error shows after 30 s. A failed page is otherwise asked
again when the user scrolls on, presses Retry, or the network comes back.
`status()` gives `Loading`, `Ready`, `Empty` or `Error` for a level with
no rows to show.

**One request at a time on the Browse lane.** The model takes only the answer to its latest
ticket ([Tickets and answers](#tickets-and-answers)): two pages asked together would lose one of
them. The io thread holds the same rule: one page per screen is out at LMS, and a second one takes
the place of the first ([Command path](#command-path)). So:

- the prefetches (root pages, level pages, the favorites count) come from `next_command()`,
  which gives one only when nothing is pending; the window calls it after each change and
  after each answer;
- a user action (the first page of an opened level, play, add, do) is sent at once; it makes
  a pending prefetch stale, and that page is asked again by the next `next_command()`;
- an answer is taken only for the latest ticket; a page is also checked against the level
  it was asked for (each level gets an id), so a page of a level left is dropped, and a root
  page against the offset it was asked at.

A `Run` (play, add, do) blocks the prefetches until its answer, so nothing is asked behind it.
Opening a level during a `Run` makes that answer stale: it is dropped, and its switch to Now
Playing is lost. The queue still reads it when the run changes the queue
([Editing the queue](#editing-the-queue)). `enter()` and `leave()` forget the pending request and any outcome not yet
taken, so an answer arriving outside Browse changes nothing.

**Pages that come back short.** A page is filed under the offset of the reply, and cut to
`MENU_PAGE` entries. An entry the parser cannot decode is kept in the page as an unreadable
placeholder: its row shows "Unavailable", dimmed, at its own index and does nothing, and the
rows after it keep their place. A plugin may also serve fewer entries than asked or more: the rows it did
not serve at the end of a page show "Unavailable" too, and the page counts as answered, so it
is not asked again. `total` is the server's; it is not lowered, which would shift the rows
after a short page and change the scroll length. The entries of a node follow the server
order, not the weight that Jive sorts by on the client. The root menu is read up to 10 pages
(1000 entries), with a log warning past that.

**A list played whole.** A level opened from the row of an album, a playlist or a folder keeps what
that row said of it: name, artist, cover, and its `play` and `add` commands (`MenuItem::opened`,
[lms.md](lms.md#playing-a-whole-list)). No other level has a header, nor any in the source picker of
the alarms. `top()` is the header to show, `whole(what)` sends one of its three actions. They are
`Run`s of the Browse lane: they replace a page being read, which is asked again after, and a row tapped
while one is under way makes its answer stale. They change the queue, so the queue holds its own edits
back as for a `play` ([Editing the queue](#editing-the-queue)). A page being read is withdrawn when
one of them is touched, if it is not sent yet ([Dropped requests](#dropped-requests)).

**How long it plays.** `next_durations()` asks for it once the first rows are there, on a lane of its
own, one page of `MENU_PAGE` at a time and 10 pages at most: a longer list shows its number of tracks
alone. So does a list with a track LMS has no duration for, a page LMS refuses, or a count that is not
the one of the rows: a part would be taken for the whole. An answer counts for the level it was asked
for and only while it is the one shown. What failed is asked again when the server is back, and all of
it when the list read again has another number of tracks. A folder shows a number of tracks only when
every row is one; past its first page, only once the durations have found nothing else in it.

Giving up the request for durations frees the client only. LMS still serves it: a tap made right
after a large folder was opened waits behind one page of durations.

A refused request (`Busy` from a full queue) is reported with `refused()` and handled as a
failure of what it asked. A failure is logged with the server's text; the screen never shows
that text, only catalogue strings.

### Browse screen

`BrowseScreen` (`melosik-ui/src/browse_screen.rs`) draws `Browse` in `browse.slint`
(Browse D4-C of the mockups) and lives on the UI thread. The binary routes to it the
answers of the Browse lane, the network and server updates, and the thumbnails taken with
`take_thumbs`; its commands leave through the same `CommandSink` as Now Playing's.

- **Root and levels**: the home is a list of the LMS entries with their subtitles; the header
  shows back from the first level down, and at the home the menu key, or back when a link
  opened Browse (D-40). A row taps open
  when it opens a level, otherwise it plays, and a row with only a `do` (the root menu's
  "Turn Off") runs it: to Now Playing when its `nextWindow` says so, else it stays on the
  level; a level of albums opens as a grid, and the
  list / grid key, at the right of the header, switches any level with covers, the choice kept
  for the session.
- **Window**: the Slint list holds the rows of one screen above and one below the view,
  rebuilt when the view leaves them; `set_window` gets the rows in view, so the pages read
  follow the scroll. A level of more than 50,000 rows (`MAX_ROWS`) shows the first 50,000:
  past that the viewport height leaves what Slint lays out reliably.
- **Place**: each level under the one shown keeps the height its list was scrolled by and the
  rows in view, not the rows. Back places the list there before the first frame and asks first
  the pages missing around it, their rows being skeletons until then; a level that got shorter
  shows its last rows. The home keeps its place too. Opened again, Browse starts at the top of
  the home. The height holds for the window it was read in. With another size, or in the wide form with
  the other of the list and the grid, `ListPlace` gives the item that was at the top, and its line
  comes back there, whatever the number of columns.
- **Header of an opened list**: it is above the rows in the same `Flickable`, and scrolls with them.
  Its height is `lead` in `browse.slint`. In the wide form it stands [beside the rows](#wide-layout)
  and `lead` is 0. One place turns a scroll position into a row, `report()`, which takes that height
  off first; the pages asked, the rows built and the letters follow from it. A tap needs no
  conversion: a row knows its index. The place kept for Back is a height scrolled, header included.
  Once the name is under the header of the page, it takes the place of "Album", "Playlist" or
  "Folder" there. The header shows from the first frame, with the skeletons; the place of the cover,
  of the number of tracks and of the duration is reserved, so nothing moves when they come. When the
  list cannot be read, the header of the square goes with the rows; that of the wide form stays, its
  keys greyed, and the error takes the place of the rows. `ListHead` says so with `unread`, as the
  model does not know the shape of the screen.
- **Actions of an opened list**: greyed while one is under way, while the queue can take no edit, on an
  empty list and with the server or the network lost. "Play all" and the shuffle open Now Playing when
  LMS has answered, if Browse is still the page shown; "Add to end" stays there with its banner. All
  banners are those of the sheets.
- **Covers**: asked from `Thumbnails` for the header and for the rows in view only, at the side the
  layout draws them (header, row or grid cell); an image is kept for the rows of the window and dropped with them.
  A row not read yet, or a cover not arrived, shows a skeleton; a missing cover the note.
- **Titles**: two lines then an ellipsis, in rows and under grid covers; one line under the covers of
  the wide grid.
- **Banner**: the bottom banner covers the end of the list instead of shrinking it. While it is
  shown, the list and the grid scroll further by the height it covers plus the usual gap, so the
  last row ends up whole above it; when it goes, a list scrolled to its end comes back within its
  bounds, and one scrolled elsewhere does not move. A list shorter than the room above the banner
  does not scroll. The home rows scroll the same way when the banner covers one. The volume
  banner leaves by itself and no room is kept for it.
- **States**: a level with no rows shows skeletons and the spinner while loading (the
  skeletons alone under a banner). After 3 s without a first row (`SLOW_AFTER`) the spinner carries
  "The server is slow to answer" in place of "Loading…"; asking the page again does not restart the
  3 s, opening another list does. Under the header of an opened album or playlist, the skeleton rows
  are alone for those 3 s, then the spinner and the line take the place of all the rows. The source
  picker is the same component. "No favorites" (Favorites)
  or "Nothing here" when empty, and on error a panel with Retry. "Server unreachable" is kept
  for no server answering (`NotConnected`), with the host and the retry countdown of Now
  Playing (`Model::unreachable_detail`, pushed each tick with `set_server`). A server that
  answered and refused (`Failed`, `Expired`, a full queue) shows "Couldn’t load this list".
  A page failing over rows already shown, or a refused play or action, shows a banner:
  "Couldn’t load this list", "Couldn’t play" or "Couldn’t do that", or "Server unreachable"
  when no server answers. The screen has no add key, so it has no add string. The
  "No network" banner covers the list as on the other pages, and says that the list stays.
- **Spinner**: a static ring and an arc of a quarter turn that goes round by 12 steps, one
  every 90 ms, about a turn a second. The arc is a `Path` whose two ends are computed from the
  step: the software renderer ignores `transform-rotation` and `transform-scale`, so nothing
  turns by a transform, and a test refuses one in any `.slint` file. A `Timer` of the window
  advances the step, not `animation-tick()`, which asks for a frame at the rate of the screen:
  between two steps nothing is drawn and the event loop sleeps, and a step repaints the square
  of the spinner alone. The timer stops when no spinner is seen: another page, a page sliding,
  the menu, a sheet, a confirmation page, the keyboard over its field, the ring screen, the
  screen asleep, the alarm editor. A spinner still in sight there stands still. Queue and an
  opened list have one only once the server is slow.
- **Leaving**: at the end of the slide to another page, `Browse::leave` drops the pending
  request and the last failure, so the server coming back asks nothing for a hidden page. A page
  left (back, home, another list, another page of the app) is withdrawn if it is not sent yet; one
  already sent is not cancelled in LMS. The
  rows, the images and the wanted covers are released; nothing is prefetched outside Browse.
  Coming back reads the current level again.

Memory: the rows of the window (three screens of rows) and their images, shared with the
8 MiB thumbnail cache. The worst case of the cover paths together is summed under
[Thumbnails](#worst-case-of-the-cover-paths).

### Search

The home row Search looks through the library; a row of an LMS menu that takes a text runs its own
command ([lms.md](lms.md#search)). Both use the same pages, which are levels of `Browse`
(`browse/search.rs`), so Back goes from the results to the search page, then to the list the search
was started from.

- **Search page**: the field, then the last five searches with their day: nothing for today,
  "Yesterday", the weekday under seven days, then the date. A search dated after today, made before
  the clock went back, shows its date. A touch on one runs it again in the search of this page.
  The first use shows no list.
- **Field**: it stays at the top of the page and of the results, and does not scroll. The list of a
  category has its name there instead, with the list / grid key, and opens as a list. A touch on
  the field opens the [keyboard](#keyboard) with the text in it. Before a text, it reads "Search…"
  for the home and the name of the row for an LMS entry.
- **Results of the library**: the four categories are counted one after the other, and each row
  shows as its count comes. One without a result is not listed. A row says how many it holds, and
  the name when it holds one. "No result" shows once the four are counted. Opening a
  row, going back or touching the field asks no more; back on the results, the count goes on where it
  stopped.
- **Results of an LMS row**: the level its command gives, like any other. In a search of the library, the
  row "Empty" that LMS puts in an empty list becomes "No result"; a lone row from a service is shown,
  since it may be a message.
- **Two searches in a row**: a new search closes the results of the one before and gives up
  its request. An answer is taken only for the latest ticket and for the level it was asked for, so a
  late one never shows under other words.
- **Failures**: the text is never lost. The states are those of a list ([Browse screen](#browse-screen)),
  under the field: "Searching…", the slow line, "Couldn’t load this list", "Server unreachable", which
  starts again by itself when the server is back. A failure once rows are shown keeps them, under
  the banner. A change of server leaves the search, since the row it came from is gone.

The last searches are one list for the player, latest first, kept by the io thread in
`searches.toml` ([architecture.md](architecture.md#persistent-data)). The same words are listed once,
whatever their case. `Words` holds a text typed: its `Debug` gives only its length, so that no log
carries it.

### Menu of an item

The sheet over the page (SPEC, "Context menu") is `Sheet` in `ui/sheet.slint`, with its banner
`Toast`. It knows nothing of the page that opens it: the header, the three keys and the rows are
data, and the tap of a key or a row comes back as an index. With no keys the rows start under the
header. On a low screen the sheet stops at the top of the SPEC, the header and keys stay and the
rows scroll. Only the rows in view exist, as in Browse.

| File | Role |
|---|---|
| `sheet.rs` | what the sheet shows, from the request to the last answer: pure Rust |
| `sheet_screen.rs` | opens it from Browse, Queue and Now playing, sends its requests, shows the banner |
| `hold.rs` | the long press, here and on the [Stop of a snooze](#snooze-on-the-clock): pure timing on an injected clock |

**Long press.** `HoldTap` tells `hold.rs` when the finger lands, moves and leaves. A list or a
page that slides delays the press by 100 ms: the 500 ms count from the landing all the same. The
timer runs only while a finger is down. A drift of more than a quarter of a key, a scroll, a page
slide, or a row that leaves the screen gives the press up. Once the menu is open, what that
finger does next runs nothing. The menu is that of the item shown when the hold ends: a track that
changes under the finger gives its own. None opens while the alarm rings, under the night clock or
during a page slide, even for a press begun before.

**Requests.** The menu has its lane and the entries run from it have another
([Tickets and answers](#tickets-and-answers)):

- the sheet opens complete with its known keys, and nothing is sent
  ([lms.md](lms.md#menu-of-an-item)). Under them, the row "More…" asks LMS for the rest; while it
  waits it carries a spinner and "Loading…", then "The server is slow to answer" after 3 s, as the
  lists do; the keys work and the sheet closes. The row takes the pressed colour of any other. A failure turns
  it into "Couldn’t load · Retry". If the answer brings nothing more, the row goes; an answer
  after the close changes nothing. When the queue changes, the keys are held back while the place
  of the track is not known again; the menu is not asked again and a "More…" under way goes on;
- a row with unknown actions opens on a spinner and waits for its whole menu, with the same line
  after 3 s;
- an answer that comes while the sheet slides in shows at the end of the slide, since laying the
  menu out takes a long frame and the sheet would jump;
- what follows an action waits in the same way for the sheet to be gone: reading the list again,
  or "Play" opening Now playing. Its banner shows at once. Several actions make one reading. With
  another sheet opened meanwhile, "Play" leads nowhere and the reading waits for that sheet to be
  gone too. Whether "Play" may still change the page is judged at that moment. A sheet that leaves
  without a slide (page change, alarm, night mode) keeps nothing back;
- closing it while a menu is awaited drops the request in the controller too
  ([Dropped requests](#dropped-requests)), and a late answer changes nothing; a transport key
  closes the sheet;
- an action already sent is never dropped: it runs, and its banner shows even if the sheet is gone;
- a menu that fails shows "Server unreachable" and Retry when no server answered in time, else
  "Couldn’t load this list" and Retry, an answer that is not a menu included, and a list LMS could
  not get (`networkerror`, no entry);
- an action that fails shows a banner: "Server unreachable", "No response" when LMS did not
  answer in time, else "Couldn’t do that", a full command queue included.

`SheetScreen::close` is the only way to close it, whoever asks: a key or a row pressed, the close
key, the veil, Back, a transport key, a page change, a ringing alarm, night mode, a change of
server. After a change of server, what the old one still answers to an action is ignored too, what
was waiting for the sheet to be gone is forgotten, and its banner goes.

An entry with a chevron closes the sheet and opens a Browse level. Back returns to the list at the
same place, or to Now playing when the menu was opened there.

**Drawing.** The sheet is opaque and only its own area is redrawn while it slides. The veil is
painted once when it opens and cleared once when it is gone. The shadow of the mockup is left out
of the sheet, since it would be blurred on every frame, and kept under the banner, which does not
move. The loader is the 72 px one of the other screens.

**From the queue.** The three keys of a row are "Play this track", "Play Next" and "Move"
(`QUEUE_ROW` in `sheet.rs`). "Move" is an action of the application, and so are "Play", "Play Next",
"Remove" and "Clear queue" there: they go through `QueueScreen`, which knows where the track is now,
not through the command of the LMS menu, which names an index that may be out of date. "Play Next"
is a move to the place after the track that plays, with its own banner. The other entries run as in
any menu. The sheet of the header has no LMS menu behind it.

**A menu that names an index of the queue**, the one of a queue row or of Now Playing, follows the
rule of [Editing the queue](#editing-the-queue): while the queue changes, its keys and entries that
name an index are dimmed and take no press; those that name none, as "Save to Favorites" and the
artist, stay live. The command of any menu that changes the queue ("Add to End" of an album, "Remove" of
Now Playing), and what Browse plays or adds, make the queue wait as one of its own edits does. The
index of the sheet of Now Playing comes from the player state: that sheet waits for the player state
itself, a page of the queue is not enough.

### Queue screen

`QueueScreen` (`melosik-ui/src/queue_screen.rs`) draws `QueuePage` in `queue.slint` (Queue
of the mockups) over the model `Queue` (`melosik-ui/src/queue.rs`), on the UI thread. It
reads the player's playlist with `LmsAction::QueuePage` (`status <start> 100`) on the
`Queue` lane and plays a track with `QueuePlay(index)`. The binary routes to it the answers
of that lane, the player state, the network and server updates, and its thumbnails.

- **Opening**: from the menu entry (header: the menu key) or from Now Playing's queue key
  (header: back, since the page goes over Now Playing; `page-over` in the window), as D-40
  rules for every page; captures `queue-from-menu` and `queue`. The first
  page read is the current track's, and the list scrolls to the current track once the
  length is known; when the player state has no index yet, the first answer gives it.
- **Read ahead**: while Now Playing is shown, the page of 100 rows that holds the current track
  is kept up to date, with the thumbnails of the rows Queue opens on, so the page slides in with
  its rows, at the current track. The request leaves once the player state it follows is
  handled, and those thumbnails wait behind Now Playing's cover, prepared first. One request
  per playlist change (`playlist_timestamp` or track count), and one when the current track
  enters another page of 100; none on another page, under the night Clock, or for an empty
  playlist. Coming back to Now Playing asks nothing when the playlist did not change. A request
  that failed waits for the server or the network to come back, or for Queue to be opened.
- **Rows not there yet**: the skeletons slide in and the rows replace them in place at the end
  of the slide (captures `queue-loading-sliding`, `queue-sliding`).
- **Window**: the rows window and the page bookkeeping are Browse's, shared in
  `melosik-ui/src/window.rs` (`Paged`, `rows_around`): three screens of rows, a repeater
  whose length depends only on the count in view and the total, so a press held while
  scrolling still plays. One request at a time. An answer to an older request is dropped, and
  so is one that arrives after Queue was left. A page asked ahead is kept even when Now Playing
  was left before it arrived; the list is placed at the next opening. A page answered shorter
  than the total (tracks removed while it was read) shows its missing rows as "Unavailable".
- **Queue changes**: the player state carries LMS's `playlist_timestamp`. A new timestamp or
  track count while the page is shown reads the window again in place, the scroll position
  kept and clamped to the new length; the rows are rebuilt, so a press held across the
  change plays nothing. A new current index only moves the play mark: no request, the rows
  kept.
- **Tap**: sends `QueuePlay(index)`, even while the page slides in, and slides to Now Playing
  when LMS accepts it; a refusal or a full command queue keeps the rows and shows the
  "Couldn’t play" banner, at the end of the slide if the page still slides in.
- **States**: skeleton rows while loading; "Queue is empty" with a Browse button that opens
  Browse; on error a full-screen panel with Retry, "Server unreachable" with the host and
  countdown when no server answers (`NotConnected`), "Couldn’t load this list" when a server
  answered and refused. A page failing over rows already shown gives the same strings as a
  banner, and the "No network" banner covers the list with Browse's wording. No error text
  from LMS reaches the screen. A failed page is asked again on Retry, on a scroll, or when
  the server connects again.
- **Slow server**: as Browse, a page that ran out of time is asked again twice, after 3 s without
  a first row the server is said slow, and a page left is withdrawn. Here the first 3 s show six
  skeleton rows without spinner or text, then three rows, the spinner and the line. A page read
  ahead while Now playing is shown is not asked again by itself, and is kept when Now playing is
  left. A touch that plays or edits takes back the page being read, so as not to wait behind it,
  and the page is asked again after; a play or an edit is never taken back. No line under
  "No network" nor while the server is unreachable: the banner or the error says it.
- **Banner**: the list keeps clear of the bottom banner as Browse's does.
- **Sheet over the page**: while a sheet slides over Queue or Browse, the page takes answers into its
  model and draws them once the sheet is still, as for a page slide.
- **Covers**: asked from `Thumbnails` for the rows in view only, at the row side; dropped
  with the rows that leave the window. A missing cover shows the note tile.
- **Leaving**: at the end of the slide, the request in flight is forgotten, and the rows,
  images and wanted covers are released; towards Now Playing, the page around the current
  track stays, as read ahead. The player state is still followed, for the next opening.

Memory: as Browse, the rows of the window and their images, shared with the 8 MiB thumbnail
cache.

#### Editing the queue

A row's sheet, a swiped row and a move hold **a track, not an index** (`queue/held.rs`). One is held
at a time. LMS names a track of the queue by its index only, counted in the whole queue and in
playing order when shuffle is on ([lms.md](lms.md)).

**The rule**: no command that names a track by its index leaves while the application knows, or could
know, that its indexes are out of date. It holds for `playlist jump`, `move` and `delete` and for the
actions of a menu asked with a `playlist_index`, whatever the way in: a row, the revealed "Remove", the
sheet of a row or of Now Playing, a move. Setting the shuffle mode names no index but changes them all:
it is an edit as the others ([Playback modes](#playback-modes)). The indexes are out of date from the moment a command
that changes the queue is sent, by this page, a menu or Browse, until LMS has answered it and its new
playlist is known, or, after 3 s without it, until a page is read; and from a new playlist until
its page is read.

- **A new playlist** is told by its `playlist_timestamp` or its count, in a push or in a page of
  `status`: a page of another playlist than the rows drops the rows read before it. After such a page
  the index of the track playing is still the old one, so the sheet of Now Playing waits for the
  player state, 3 s at most; a player state older than the page is ignored.
- **Several commands** are performed in order: a new playlist ends the wait of the oldest one only.
- **An answer is never lost to a later one**: the bridge keeps one per request on the lanes of the queue
  and of Browse. For a command the page does not follow (a menu, Browse, an edit whose page was left),
  an answer that never comes ends the wait after 25 s, more than the 10 s it may wait to be sent and
  the 10 s LMS has to answer, and the queue is read again.
- **The queue changes meanwhile**: the queue is read again, and the held track is looked for
  by its id. Found once, it is followed to its new index. Not found, or found twice, whatever holds it
  closes, nothing is sent and the banner says "The queue has changed". Nothing is sent while it is
  looked for. Every page is read, since only that tells whether it is there twice, the nearest to its
  last place first; over 20 pages (2000 tracks) it counts as lost.
- **What is left**: another controller may edit in the same instant, before any answer or push of LMS
  reaches the application. LMS takes an index, not a track, and has no way to refuse an edit made on an
  older queue. "Play Next" goes after the playing track the application knows: if LMS has just moved
  on, the track lands after the previous one.
- **One edit at a time**: the row keeps the quiet mark until LMS has answered and the new queue is
  known, on this page or not, and meanwhile the keys that would edit are dimmed. "Clear queue" stays
  live, since it only asks the question: the OK key of its confirmation is dimmed. LMS answers an index
  past the end with success and pushes nothing, so the queue is read again after 3 s. The list is never
  edited by the screen: it shows what LMS says next.
- **Read again after an edit**: the rows stay as they are until the page is there, the keys that
  would edit still dimmed. So a queue whose network or LMS goes in the middle of an edit is not
  emptied: it is read when they are back. A page that a slow server did not answer is asked twice
  more, also off the Queue page; after that, once at each player state received, until it is read.
  An edit in flight when "Reconnect" gives up the session is answered as failed, not as never
  sent: LMS may have performed it.
- **An edit that fails**: a command never sent (server not connected, queue of commands full, or "No
  response" when it waited too long there) frees the rows at once. One that failed after it was sent
  shows "Couldn’t do that" at once, but LMS may have done it all the same: the rows wait as after a
  success.
- **Move**: the frames and the hint replace "⋯" and the play mark. A row not loaded is a valid place,
  its index is known. The place of the track itself leaves the mode and sends nothing. The hint keeps
  the taps that land on it, no frame is drawn under it, and the last row scrolls clear of it. The mode ends
  with "Cancel", Back, 60 s without a touch, a change of page, a ringing alarm or the night Clock.
- **Swipe**: `RowSwipe`, shared with the alarms ([Deleting an alarm](#deleting-an-alarm)). The gesture
  handler is over the list and outlives its rows: when they are rebuilt under a finger, it goes on with
  the index of the press, now another track's. The row is then left as at a release, and the finger has
  no effect until it lifts.
- **Clear**: `ConfirmPage` (`confirm.slint`) over the Queue page. It closes when it is tapped; a
  refusal shows on the Queue page.

The dashes of a place are the commands of one `Path`: Slint has no dashed border. The renderer draws
it through a buffer of its size, up to six per frame while the list scrolls in this mode; its cost is
not yet measured on the board.

#### Playback modes

Repeat and shuffle, on the pill of Now Playing, in its "Playback" sheet and on the two keys of Queue.
`Modes` (`melosik-ui/src/modes.rs`) holds their logic, `modes_screen.rs` wires it to the window.

- **The value shown is that of LMS**, read from the player state, never the one asked for. A mode absent
  from the state, or with a value outside 0 to 2, is unknown: the pill and the keys are not shown.
- **A change under way**: from the touch until LMS shows the value asked, the mode is greyed and takes
  no other touch. A refusal, an answer that never comes (25 s) or a state that never shows the new value
  (3 s after the answer) gives the control back with the value of LMS and says "Couldn’t do that": LMS
  may accept a shuffle and keep it off ([lms.md](lms.md#repeat-and-shuffle)). The banner is that of Queue
  on that page; elsewhere it is that of the sheets, above the "Playback" sheet when it is open, whose
  keys it would cover at its usual place. "Playlist saved" stands there too when it comes with that
  sheet open.
- **Shuffle is an edit of the queue.** `playlist shuffle` gives every track another index, even when it
  sets the value LMS already had. It is refused while another edit is under way, a track is being moved or
  the pages of a new playlist are being read; its key and its segments are then greyed too. From the
  moment it is sent until the new order is read, every command that names an index waits, and the held
  track is looked for by its id. `playlist repeat` changes no index and is held by nothing but a move,
  which takes over the whole Queue page.
- **Another controller that shuffles** changes the `playlist_timestamp`: this is the new playlist of the
  rule above, with nothing particular to a shuffle.
- **Server or network lost**: the last known values, greyed.
- **Place in the queue**: "3 of 12"; from 1000 tracks on `1234/1500`, the words no longer fit the pill.
- **Radio**: "Live radio" in place of the pill, which is then not a key. `Track::is_live` tells one: a
  remote track without a duration, as LMS itself does. A stream that announces a duration counts as a
  track, and a remote track whose duration LMS has not found yet reads as a radio for that moment.
- **Drawing**: the pill and each key have their own property, set only when a value changes: a second that
  passes draws none of them.

### Saving the queue

"Save as playlist" of the queue menu opens a page of its own over the Queue
(`Page::PlaylistName`, `view/playlist.rs`): the [keyboard](#keyboard), and the confirmation of
"Clear queue" over it when the name is taken.

| Step | Shown |
|---|---|
| typing | the keyboard, "Save" greyed while LMS would keep no name |
| waiting for LMS | the same, its keys without effect: the text sent is the one shown |
| the name is taken | "Replace this playlist?" over the name LMS would keep |
| saved | back to the Queue, with "Playlist saved" for 2 s |
| nothing saved | the keyboard and its text, with the reason in the field |

- LMS is asked once "Save" is pressed, never while typing. The questions put to it are in
  [lms.md](lms.md#saving-the-queue-as-a-playlist).
- `NotConnected` and `Expired` say "Server unreachable". A refusal, a list of playlists that cannot be
  read and a full command queue say "Not saved".
- The page can be left while LMS is asked. The save goes on: its success still shows the banner, a
  failure or a name already taken is dropped, and nothing is replaced.
- The answers have their lane, `Playlist`. Only the latest counts. They go to the model, which holds
  the page, and to the sheets, which hold the banner: `reader` in `melosik-ui/src/lib.rs` says who
  reads each lane, and a lane it does not name does not compile.

### Command path

A key on a screen becomes a `UiCommand`, handed to a `CommandSink` on the UI thread. The
sink (`CommandQueue`, `melosik/src/commands.rs`) only calls `try_send`: when a queue is full
the key gets `Busy` back at once, and the UI thread never waits.

| Command | Goes to |
|---|---|
| `Lms(LmsRequest)`, `Reconnect` | the controller session, queue of `COMMAND_QUEUE` (8); the name of a `Rename` goes first to the player, which keeps it even when the queue is full |
| `Snooze`, `StopAlarm` | the alarm, through `alarm::from_command`, on its own queue |
| `Setting` | the settings task (`melosik/src/settings.rs`), queue of `CHANGE_QUEUE` (8) |
| `PreviewLight` | [night mode](#night-mode), without a queue: the last one wins |
| `Touched` | [night mode](#night-mode) and the [idle count](#turn-off-when-idle), without a queue: a burst is one touch |
| `Standby` | the controller session, on its own queue: [Standby](#standby) |
| `Backlight` | dropped with a debug log, no consumer yet |

The routing is done in the sink rather than on the io thread, so that one queue per consumer
is enough: a backlog of LMS commands (a server slow to answer) never holds Snooze or Stop.

The bound of 8: the controller performs one order at a time, and an order is answered or failed
within the 10 s command timeout (what only reads for a screen runs beside, below). A server that
answers keeps the queue nearly empty; eight taps waiting means LMS stopped answering, and a full
queue gets `Busy`, logged at debug. A Snooze or Stop refused by a full alarm queue is logged as a
warning: a lost one leaves the alarm ringing.

A request that waited in the queue longer than the command timeout is not sent: it is
answered `Expired` when the session takes it. Without this, taps made while LMS was stalled
would all be replayed once it answers again, a Next skipping several tracks.

In the session ([lms.md](lms.md#expected-behavior)):

- Orders, all that changes something in LMS, run through `Client::perform` one at a time, in the
  order they were sent. What only reads for a screen, the pages of the lists (`RootMenu`, `Found`,
  `QueuePage`, a paged `Menu`), the durations of a list and the menu of an item, leaves in its turn,
  after the answer to the order before it, whose effect it must show. It is then awaited beside the
  orders that follow, so a key pressed meanwhile is sent at once.
- One page per screen is out at a time (`pages.rs`): Browse, the source list of an alarm and the
  queue, so three at most, and one or two in practice. LMS runs on one thread, and each screen shows
  only one list. A page waits for no other page: the latest one a screen asks takes the place of the
  one out, which is answered `Expired`. A single page for the whole app would make the source list
  wait up to 10 s behind a Browse page that a plugin is slow to give.
- A new request for durations gives up the one under way. A menu waits for the one out
  ([lms.md](lms.md#menu-of-an-item)).
- The Cometd stream, the volume of the knob and the cover fetches are other arms of the same
  `select!`: a slow command delays none of them.
- A page read before an order can be answered after it. The screens take no removed row back from it:
  - Queue: an edit takes a new ticket on the lane, which makes the page stale. After an order of
    another screen, the playlist stamp of the page says what it holds. Older than the one LMS then
    pushes: the queue is read again. Already the new one: the page holds the effect of the order,
    whose answer then ends the wait; for a shuffle, the player state that says the order asked ends
    it; a whole list loaded shuffled waits for its 3 s limit. If the new stamp came from another
    controller, the push for the order brings a newer one, and the queue is read again.
  - Browse: an order from the list takes a new ticket too, and an order from the menu of an item
    makes the page asked again. The results of a search do not change with an order.
- While the connection is not `Connected`, a command is answered `NotConnected` at once, so
  a key never waits for a reconnection. A command already sent when the connection drops is
  answered by its own timeout, up to 10 s later. If the session ends first, an order is answered
  `Failed`, since LMS may have performed it, and what only reads `NotConnected`.
- Each command taken from the queue is logged at debug, with its ticket: `lms: command`, or
  `lms: page` for a page.
- A `Seek` answered `Done` makes the session read the play status again: LMS pushes no
  status for a seek, and the bar would keep counting from the old position.
- `Reconnect` (the Retry button) ends a session that is `Retrying`: the controller follows
  the same server again with a fresh backoff, so the next attempt is immediate. In any other
  state it is ignored. A "No network" banner stays up during the new attempt until it
  succeeds. Retry also ends the wait of the player link (SlimProto) before its next try, in
  whatever state the controller is; the delay after a try that fails keeps growing. A player link
  that is up is not touched, and repeated presses never open two connections at a time.

There is no optimistic state: the screen changes only when Cometd reports the new LMS state.
Play/pause asks `Pause` when LMS last reported playing, `Play` otherwise. Seek is a fraction
of the track length LMS reported; nothing is sent without a length.

#### Tickets and answers

Each request carries a `Ticket { lane, seq }`. A screen holds one `Tickets` per lane
(`Transport`, `Browse`, `Queue`, `Playlist`, `Alarms`, `ItemMenu`, `ItemRun`, `Repeat`, `Shuffle`,
`Durations`); `issue()` gives the next `seq`, increasing, and
`is_latest(ticket)` tells whether an answer is for the latest request of that lane. The
answer, `UiUpdate::Answer(LmsAnswer { ticket, result })`, comes back through the bridge, which
coalesces answers per lane and keeps the highest `seq`. A screen drops an answer that is not
`is_latest`: a page asked again, or a key pressed again, makes the earlier answer stale. Four
lanes are exceptions, and the bridge keeps the answer to each of their requests; no more than the
command queue and those LMS works on can wait there. On `Alarms` an older error still puts back the
switch it was for, or an alarm that will not ring could stay on on the screen. On `ItemRun` every
run is answered, so that one does not hide the failure of another. On `Queue` and `Browse` an older
answer may be the one that ends the wait of a command that changes the queue
([Editing the queue](#editing-the-queue)).

The [menu of an item](lms.md#menu-of-an-item) holds its two lanes in `ItemMenuRequests`, one
for the whole app: `ItemMenu` for the menu, `ItemRun` for the entries run from it. `close()`
makes the answer still awaited stale, and gives its ticket for the drop below.

`result` is `Ok(LmsReply)` (`Done`, `Menu`, `Queue`, `Alarms`, `AlarmId`, `ItemMenu`,
`QueueSaved`, the same type as `Client::perform` returns) or `Err(LmsFailure)` (`NotConnected`,
`Busy`, `Expired`, `TimedOut`, `Failed(text)`). `TimedOut` is a request sent that got no answer
in time, `Expired` one that waited too long in the app. A
new screen that asks LMS gets its own lane, issues its
tickets with `Tickets`, sends `UiCommand::Lms`, and reads only the answers that are `is_latest`.

Browse keeps a single request in flight on its lane, so that no answer it still needs is stale:
[Browse model](#browse-model).

Now playing keeps the failure of its latest transport request (`transport_failure`) and shows
it in the bottom error banner: "Server unreachable" with the host when no server answers,
"Couldn’t do that" otherwise. The network and the reconnection banners come first. The next
key or a success clears it, and so does leaving the page; the server connecting again clears
"Server unreachable". The banner covers the keys, so it also goes away by itself 4 s after the
failure (`TRANSPORT_HIDE_AFTER`), and a new failure starts the delay over. `next_hide` gives the
binary the one instant its hide timer waits for, the end of the volume banner or of this
banner; it is None, and the timer stopped, when neither is shown. Under the menu, the ring
screen or another page, this banner arms nothing.

#### Dropped requests

`UiCommand::Drop(ticket)` withdraws the requests of the ticket's lane, up to its number. It does
not go through the command queue, where it would wait behind an order under way, but through a
`watch` channel that holds one number per lane. It applies only to what reads for a screen:
`ItemMenu`, `RootMenu`, `QueuePage`, `Found` (a count of a search) and a paged `Menu`. The controller
posts no answer for a page or a menu of an item under way, and does not send a request still queued
or a menu waiting its turn. A play, an edit or any other command asked before the screen was left
always goes.

A page under way is given up at once: its connection is closed, and the next page leaves without
waiting for it. LMS may still work on the one given up, so a user who goes through many slow menus
can leave several of them at LMS.

What still works while LMS is frozen: the sheet, opening and closing it, moving between pages, what
is already on screen, the sound already buffered and the local alarm. In the app nothing waits
behind "More…" nor behind the page of a list: pause, play and skip leave by the command queue,
volume and power by their own requests, the status by its own. LMS answers none of them before it is
free: a command fails after 10 s, and LMS may still perform it later, which has not been checked on
a real server. A player key then shows "Couldn’t do that", an action of a sheet or a queue edit "No
response". Lists come back by themselves within the limits above; while the app reconnects they are
refused `NotConnected`, and asked again once it is connected.

Closing the sheet, or the 90 s limit, frees only the app: LMS goes on with a `trackinfo` already
sent. Opening the sheet again on the same item and touching "More…" waits for that one, and adds no
wait; on another item its request leaves once that one is answered or has failed.

### Alarms screen

The list (SPEC "Alarms", `ui/alarms.slint`) shows the local alarm's copy of the LMS alarms,
posted as `UiUpdate::Alarms`, so it stays readable with LMS or the network down. Rows are
sorted by time: the time in the 56 px subset "Cantarell Time" (digits and `:` only, D-39),
the days from Monday ("Mon–Fri", "Sat–Sun", "Mon, Wed, Fri", "Once" for an alarm that does
not repeat) and the station name, on two lines at most, then the switch. The list scrolls
under a fixed header and a fixed "Add an alarm" button; when it is longer than its place, and only
then, the scroll bar of Settings (`ScrollMark`) shows at the right edge of the page (on a strip,
`ColumnsMark`). With no alarm, the empty state shows instead. A row tap opens the editor on that
alarm, Add on a new one. On the Clock screen the Next alarm card opens this list, and its add
button opens the editor over it.

While the player's switch for all its alarms is off (`UiUpdate::AlarmsOn`,
[alarm.md](alarm.md#the-players-switch)), every row shows off, since none will ring.

A switch tap sends `alarm update` with the alarm's whole spec and only `enabled` flipped, on
the `Alarms` lane, followed by the player's switch when the alarm is turned on: the other alarms
come back when LMS took it. The tapped switch moves at once (`set_row_data` on that row alone). The moved
value is kept over the local copy until the read-back that follows the server's answer. When LMS
took the alarm but not the player's switch, the row goes back to off and the banner says "Alarm
saved, but off", until an alarm is tapped or opened or the next one is turned on. It shows only
while the copy has the player's switch off: over alarms that ring, it would be wrong. A copy that
had the switch on and reads it off more than a minute after that answer clears the message: the
switch was then turned off by someone. An
error answer to an older request puts back the switch it was for. An error answer to the
lane's latest request, or a queue to the io thread that is full, puts the
switches back where the copy has them. A newer read-back during a pending request does not
move a switch back.

No alarm is changed without the server, so that the copy never goes out of step with it: while
the network is down the "No network" banner shows with Browse's wording, while the connection
retries the "Music server unreachable" banner with the host and the delay, and in both the
switches stay inert. Before the first connection (disconnected, connecting) they are inert
without a banner. The banner sits above the button and may cover the last visible row, which
the list scrolls out from under it.

The rows change nothing either as long as the list of the server joined has not been read, without a
banner: they may be those of the server before. The local alarm says so (`UiUpdate::AlarmsOf`,
posted after the list it speaks of): `Unread` until then, `Joined` once the rows are those of the
server joined.

`Absent` is the state of SPEC "Alarms of an absent server": the player is with another server than
[the usual one](alarm.md#the-usual-server). A banner above the list names the absent one, ahead of
the one about an alarm left off, and its key opens Settings > LMS server. The rows and the add key
are greyed; a tap on any of them shows "Cannot be edited without Salon" in place of the key for 2 s,
and a new tap starts the 2 s again. A row does not swipe, an editor left open closes with nothing
sent, and the default alarm volume in Settings is inert. The rows keep the state of their switch,
since these alarms ring. On the Clock the Next alarm card says "Built-in" instead of the station.
With an empty list the empty state shows under the banner, without its "Add one to wake up to". When
the network or the server is down, the banners above win: nothing changes from the behaviour without
a server.

### Deleting an alarm

Swiping a row left (SPEC D13-C) moves it aside and shows its white Delete key; the key opens
"Delete this alarm?" with the time and the days, Cancel and Delete.

The gesture is `RowSwipe` (`melosik-ui/src/swipe.rs`), shared with the queue, pure Rust fed with distances in widths
of the key, so it knows no screen size:

- The first direction taken wins and is kept until the finger lifts: more vertical than
  horizontal is the scroll of the list, leftwards is the row. A swipe right on a closed row is
  not taken by the row; no page but the Clock and Now playing slides under a finger.
- Released past half of the key, the row stays open, otherwise it closes; an open row pushed
  back closes by the same half.
- One row is open at a time. A tap elsewhere, a scroll, leaving the page or a new list closes
  it. While a row is open, a tap on another row only closes it, and the open row itself takes
  no tap.
- The row jumps to its end position on release, without an animation.

The list's `Flickable` holds a press back for about 100 ms before the row gets it. A quicker
swipe that ends on the row reaches it as a click with a drift, which `RowSwipe::tapped` turns
into a swipe rather than a tap; one that ends outside the row within that time is lost.

The key is as wide as its label needs: 128 px in English, wider for "Supprimer".

Delete sends `alarm delete` once, on the `Alarms` lane, under the same conditions as the
switches: without the server the key does nothing and the banner says why. The question closes
on the answer, and the list shows the read-back that follows; the screen never edits the list
itself. A command refused, expired or that found the queue full keeps the question open with the
"Couldn't do that" banner, and Delete can be tapped again. An alarm already gone is no error: LMS
answers an unknown id with success (checked on the bench LMS by `lms_bench`). Cancel closes the
question; a request already sent goes on. The ring and the RTC wake follow the answer at once:
[alarm.md](alarm.md#a-deleted-alarm).

### Alarm editor

The editor (SPEC D7-B, `ui/editor.slint`, model `editor.rs`) covers the Alarms page: the hour
and the minute in the 80 px subset "Cantarell Digits", the colon in the 96 px "Cantarell Colon"
(D-39), a ▲ and a ▼ key over and under each, seven day pills from Monday, the Source row,
which names what the alarm plays and opens [Pick a source](#pick-a-source), and the Volume row,
which shows "45%" or "Default · 35%" and opens the [Alarm volume](#alarm-volume) page. A new
alarm starts at 07:00, Monday to Friday, at the default volume. A step wraps within its field and
never carries: 59 + 1 gives 00 and leaves the hour alone. A held key steps once, waits 400 ms, then
repeats every 150 ms ten times and every 50 ms after that, on a 50 ms UI timer; the count of
repeats follows the timer ticks, so a late tick slows the scroll down rather than making it
jump. The repeat stops when the finger lifts, wherever it lifts, on Back, and when the editor
closes under the finger, even if another editor opens before the next tick, and when an alarm
rings: the ringing screen takes the finger, and its lift would never reach the key. The two time
columns are fixed instances, not a repeater over the editor's data: a repeater would rebuild
its keys at every step and drop the touch the held key took.

OK sends, on the `Alarms` lane, `alarm update` with the time, the days and the repeat: each is the
one of the last list read, unless the user changed it in this editor. The hour and the minute are
one value, and a value moved then put back counts as changed. The alarm's own on/off state goes
with them, from the list too (a switch the server took but has not read back yet counts more), not
the off shown for the player's switch. One exception: an alarm seen on at any moment since the
editor opened, at the opening or in a list read later, and off in the last list, because it rang
once or was turned off elsewhere, is sent on when the time, the days or the repeat were changed
here: it may ring once too often, never be missed. An alarm never seen on stays off. The shuffle
mode of the alarm, which the editor does not show, is sent back as the last list has it. OK also
sends the volume only when the user changed it ("Use default" on an alarm with its own volume sends
`AlarmReplace`, [lms.md](lms.md#alarms)), the source the user picked, else the one the alarm
had, or `alarm add` for a new one: enabled, repeating, and without a source picked no URL, which
LMS stores as `CURRENT_PLAYLIST`: the alarm plays the current playlist (checked on the bench LMS
by `lms_bench`). OK does nothing, and shows dimmed, with no day selected, while the server cannot
take it (the list's "No network" and "Music server unreachable" banners show in place of the
Volume row, with the time left before the next try as it stands when the editor opens, the edits
staying until Back) and while the previous OK has no answer; while that answer is awaited the ▲▼
keys and the day pills show dimmed and do nothing, so the time and the days stay what was sent.
The editor closes on the answer and the list shows the read-back that follows; it closes too when
a new alarm was added but left off by the player's switch: a second OK would add it twice, and the
list says it. An answer other than success keeps the editor with the edits and a banner: "Server
unreachable" with the host when the server is not connected; "Couldn't save the alarm" when the
server refused the command, when the command expired or when the queue to the io thread was full,
the server's text going to the log only. Back leaves without sending anything.

A volume change that failed once sent leaves the server's volume unknown: every later OK sends
the volume shown. A copy left on the server by `AlarmReplace` serves every later OK; one that
goes back to the default this way takes its value, and does not follow it if it moves afterwards
([lms.md](lms.md#alarms)). A list read while the editor is open, or a default that moves alone,
corrects a volume the user has not touched; the list also corrects the source as long as none
was picked in this editor, and the time, the days and the repeat the user has not changed. A list
read while OK has no answer yet moves nothing; it is taken if the answer is a failure. After a
failure what was changed here stays changed, so the next OK sends it again whatever the server
took, and the rest follows the list, which says what the server holds. An alarm deleted elsewhere
leaves the editor as it is.

A change of server closes the editor without saving, with its picker and its volume page: the
alarm and the source picked belong to the server left ([lms.md](lms.md#server-discovery)).

### Pick a source

A second `BrowseScreen` over the editor, on its own lane (`Pick`): the same model, lists,
covers and banners as [Browse](#browse-screen), so the level and the place of the Browse page
are not touched. It shows a list at every level, without the grid key.

- **Home**: seven rows of 88 px, all visible at once: Built-in sound, Current playlist, then
  Favorites, Radios, Playlists, Albums and Folders, mapped from the LMS root menu by node id. An
  entry the server does not offer is dimmed and inert rather than hidden (LMS lists Playlists
  only once it has one, or a playlist folder). Without a server, connection lost included, all
  but Built-in sound are; Current playlist then says "Server required", and a "Server
  unreachable" or "No network" banner tells why.
- **Built-in sound and Current playlist** are picked at once. Current playlist gives the alarm no
  source of its own: OK sends `url:0`, and the alarm plays what is queued when it rings.
- **A tap** on an entry that carries a URL ([lms.md](lms.md#alarms)) picks it and goes back to
  the editor; an album or a playlist is thus picked, not opened. On another one it opens the
  level, if there is one. An entry that plays without a URL, or with one over 4096 bytes, shows
  no mark and does nothing. Nothing plays and the queue does not change.
- **Mark in a list**: a circle at the right of what can be picked, filled on the current source,
  compared by URL. A source that is not listed fills none.
- **Mark on the home**: the filled circle is on Built-in sound, on Current playlist, or on the
  category the source comes from, with its name under the category. It stays without a server.
  LMS keeps the URL of a source, not its category, and the app neither guesses it nor asks for
  it: it knows it when the source was picked here since the app started, or was seen as the
  current one in a list opened from that category. It remembers 32 sources
  (`KNOWN_SOURCES`), and forgets them when the server changes. When it does not know, no circle
  is filled and "Current: FIP" shows under the title.
- **The choice** is the URL and the first line of the row, cut at 256 bytes (`MAX_ALARM_NAME`).
  The Source row shows the URL when no name is known. The choice stays in the editor until OK, and
  Back from the editor drops it. OK sends the URL; the name goes to the local alarm with the
  answer ([alarm.md](alarm.md#sources-of-truth)).
- **Back** goes up one level, and to the editor from the home, without a choice. The picker
  closes with its editor and always opens at its home. It does not open while an OK waits for
  its answer.

### Alarm volume

One page for two uses (SPEC D15-C, `ui/volume.slint`, model `view/volume.rs`): the value in
the 128 px subset "Cantarell Volume", its bar, and a − and a + key of 2 points (`VOLUME_STEP`)
that repeat like the ▲▼ of the editor, bounded at 10 (`MIN_VOLUME`) and 100.

An alarm nobody hears is worse than none: neither the keys nor the knob ever send less than 10 %.
A lower value set in LMS shows and rings as it is; from there + goes to 10 % and − is dimmed and
does nothing. "Use default" stays possible with a default under 10 %, and shows it.

- **For one alarm**, over the editor: the "Use default" switch is on while the alarm's volume
  is the default. A key gives the alarm its own volume and turns the switch off; the switch
  gives the default back. Back returns the value to the editor, and it leaves with OK.
- **From Settings**, for the default volume: no switch, a note instead. The value is sent when
  the page is left (back, menu or return to the Clock) if it moved, on its own lane
  (`AlarmDefault`). Without a server the keys are dimmed and the shared "No network" or "Server
  unreachable" banner shows; before the first connection they are dimmed without a banner. The
  Settings row shows the new value at once and goes back to the server's if it is refused. The
  refusal also shows the banner of a refused alarm command, "Couldn't save the alarm", on the
  page shown (Settings, or Alarm volume opened again), until the page changes. The page left keeps
  showing its value until its slide ends; opened again during that slide, it is live, at the value
  just sent.

While the page is open and can be changed, the knob moves its value instead of the player volume,
by the same step: the page takes the knob with `UiCommand::TakeKnob`, and the controller sends the
notches as `UiUpdate::Knob`. While an alarm rings the knob sets
[the volume of the ring](alarm.md#volume-of-a-ring), whatever the page beneath.

### Press of the knob

A press is a touch of the play/pause key, on every page, those that take its turns included. It acts
when the knob goes down, once, however long it is held.

- `knob_to` (`melosik/src/ui.rs`) posts `UiUpdate::PlayPause`, and the model answers it as the key:
  same request, same banner when it fails. Without a screen, the controller session chooses between
  play and pause from what LMS last told, by the same function (`LmsAction::toggle`).
- The press that lights the screen, from the off view or the night Clock, does only that. In standby
  on a lit screen it plays, with the power on first, as the key does.
- From the ring of an alarm to its end, snooze included, it only counts as a touch: a hand that looks
  for the snooze button must neither start the music nor end the alarm. A play pressed just before the
  ring may still reach LMS during it; a pause is [dropped](lms.md#a-pause-while-the-track-loads).

### Ringing screen

While the local alarm rings (`UiUpdate::AlarmRinging(Some(ringing))`), the ring screen (D8-A) covers
every page and the menu, under the volume banner only, and takes every touch; the page and the
menu beneath are left as they were and show again when it closes. Snooze sends `UiCommand::Snooze`,
Stop `UiCommand::StopAlarm`: both go to the alarm's own queue, so they work with LMS down or
the session queue full. The screen closes only when the alarm posts
`UiUpdate::AlarmRinging(None)`, never on the tap itself: a key refused by a full queue leaves
the alarm ringing, and the screen must stay up for it to be tapped again. The resume time is
the wall time plus the snooze duration, modulo 24 h; a clock change during the snooze is not
foreseen.

The ring state carries the sound heard (`RingSound`), and the header follows it during the ring
(SPEC D12-A):

| Sound | Header |
|---|---|
| `Server`: the stream, or nothing yet | "Alarm · {station}", the name kept with the ringing alarm, or "Alarm" alone when it has none |
| `Unreachable`: the app's sound, the server or the network not answering | "Server unreachable · built-in sound" |
| `BuiltIn`: the app's sound, the server answering, or an alarm set on it | "Alarm · Built-in sound" |

The ring state comes from the alarm task, which runs on the io thread's runtime: a stalled io
thread is ended by the watchdog and the process restarts. A ring posted while the UI thread is
busy opens the screen at its next take.

### Snooze on the Clock

After Snooze nothing rings any more, so the Clock is where the snooze is ended (SPEC, "Snooze on the
Clock"). The alarm task posts its end, `UiUpdate::Snoozed(Some(end))`, and `None` once there is no
snooze left: stopped here or on the server, alarm deleted, or ringing again. It is told apart from the
next alarm, since another alarm may be due before the snooze ends. The end is posted before the ring
screen closes, so the cards do not show in between. A snooze [set aside](alarm.md#after-a-restart)
because the clock lost the time is not shown until the time is set.

**By day**, the end and the Stop block take the place of the two cards, or of the two rows when no
server was found. A touch by mistake must not cost the alarm, so the block is held for
`Theme.sn-hold` (1 s), counted from the finger landing as for the [long press](#menu-of-an-item):

- the white layer turns grey from the left while the finger stays, and is full when Stop is sent;
- lifting the finger earlier, sliding it out of the block, or a page slide gives the press up, and
  coming back into the block does not start it again;
- the alarm ringing gives it up too, and the block sends nothing while it rings: a finger still down
  from the snooze never stops the new ring;
- the timer and the fill run only under a finger. The fill is an opaque surface that only grows, so
  each frame draws its new strip.

**By night**, a first touch keeps the theme and shows the Stop key for `Theme.sn-ask-time` (5 s),
without waking the screen: it is no touch for [night mode](#night-mode). Then a touch on the key stops
the snooze and the night stays; a touch elsewhere lights the day Clock, as a first touch does without a
snooze. The touch that shows the key never presses it, wherever it lands. The key also leaves when the
snooze ends and when the alarm rings.

Stop sends `UiCommand::StopAlarm`, as on the ring screen: what the alarm and the server do with it is
in [alarm.md](alarm.md#stop). The cards come back when the alarm posts the end of the snooze, not on
the press, so a Stop refused by a full queue leaves the block to be held again.

### Settings screen

Opened from the menu, its header shows back, which leads to the menu. Its pages: `SettingsPage`,
`LanguagePage`, `IdlePage` and `BatteryLevelPage` (`melosik-ui/ui/settings.slint`), `BrightnessPage`
(`melosik-ui/ui/brightness.slint`), `NightPage` (`melosik-ui/ui/night_page.slint`), `NightThemePage`
and `NightPreviewPage` (`melosik-ui/ui/night.slint`). They show the last `UiUpdate::Settings`
(`SettingsView`), posted by the settings task (`melosik/src/settings.rs`) at start-up and
after each change; the file and its rules are in
[architecture.md](architecture.md#persistent-data).

| Title | Row | Value shown | Tap |
|---|---|---|---|
| Screen | Brightness | the day level then the night level; no row without a backlight set from here | opens the [Brightness](#brightness) page |
| | Night | the hours or the mode, then the theme | opens the [Night](#night) page |
| | Turn off when idle | the delay chosen, "Never" included | opens the page of the same name |
| | Battery level | "Bar" or "Percentage"; no row without `[battery]`, nor with `battery.in_settings = false` | opens the page of the same name |
| Sound and alarm | Alarm volume | default alarm volume of the player, once a server gave it | opens the [Alarm volume](#alarm-volume) page |
| | Playback waveform | switch, with its note | `SettingChange::Waveform` |
| Network and server | Network | name of the Wi-Fi network with its level, "Wired" with a cable, "Not connected" otherwise; no row when the config describes no network | opens the [Network](#network) page |
| | LMS server | configured or chosen host and port, else the address joined; "Server unreachable" while the server does not answer, "No server found" while there is none; a lock when the options or the config gave it | opens the [LMS server](#lms-server) page |
| | Player | name of the player, renamed by LMS included; "Kitchen · Saved" for 4 s after a rename; a lock when `-n` gave it | opens the [Player name](#player-name) page |
| Device | Date and time | the zone of the device and the format of the time; the format alone without `system.clock_command` | opens the [Date and time](#date-and-time) page |
| | Language | the language in its own words | opens the Language page |
| | About | "Version, credits" | opens the [About](#about) page |

- **One list under four titles** (`SettingsGroup`). A row is placed by the layout, never by a
  number: adding one is a `MenuRow` in its group.
- **A setting the device does not have is absent**: no greyed row, no gap, no message. The page
  does not know the device, it shows a row when the model gives it: the model leaves the name of
  the network empty when the config describes none, and the rows below move up. A value the app
  does not have yet is left out, its row stays.
- **Scroll**: the page starts at the top when it is opened from the menu and comes back where it was
  from one of its pages. The page is gone while another one shows, so the position is kept in the
  window (`settings-scroll`). When the list shortens, the position is brought back so that its last
  row stays at the bottom of the view.
- **Scroll mark** (`ScrollMark`): a thin line at the right edge, as long as the part of the list
  that shows. It takes no touch and is absent when everything fits. A finger cannot pull the list
  past an end; the mark keeps its bounds as a guard, for a position set from the code.
- **Tests** ask for a row by its name: `settings_row` (`melosik-ui/src/tests/settings.rs`) gives its
  place on the screen and scrolls the list when it has to. The geometry it uses
  (`melosik-ui/src/scenes/settings.rs`) is also the one of the pressed captures. A new row is added
  to the table `GROUPS` of that file; a test checks it against the page.
- **No optimistic state**: a tap sends the change, and the switch or the radio follows the
  view that comes back. When the queue is full (io stuck) the tap is lost with a log line and
  the row keeps showing the real value.
- **Playback waveform** off: Now Playing shows the plain bar even when the levels are there, and
  [nothing is computed](#waveform-levels). It wins over `ui.waveform` of the config
  ([config.md](config.md#ui)).
- **Turn off when idle**: six choices, from one minute to never, as `IdleDelay::ALL` lists them. A
  tap sends `SettingChange::TurnOffWhenIdle` and the page stays, as for the language. The mark is
  at the left of the row, as drawn; that of the language stays at the right (`mark-left` of
  `RadioRow`). What the delay does is in [Turn off when idle](#turn-off-when-idle).
- **Battery level**: two choices, a bar or a percentage, by the same rules. A tap sends
  `SettingChange::BatteryLevel`; what it changes is in [Battery](#battery).
- **Language**: applied on the UI thread to the player model, Browse and Queue at once, dates
  and number formats included. The page stack, the rows and the playback are not touched. The
  titles LMS gave to the Browse levels stay as they were received.
- **Night theme**: opened from the [Night](#night) page, where back returns. Amber, dimmed white or
  dark red, each row with a sample of the time in its color. A row opens the [preview](#night-theme-preview) of its theme and changes nothing by
  itself. The choice is kept in `settings.toml`, used the next time the night Clock shows.
- **Banner**: when the settings will not be kept (`SettingsView::not_kept`), the shared banner
  says so at the bottom of the Settings page. The list ends above it, with a shorter scroll mark,
  and its last row can still be reached. Its subtitle gives the reason: storage unavailable (the
  marker `paths.data_unavailable` exists at start-up, or the last write failed) or saved by a
  newer version of the app. When the marker `paths.data_repaired` exists at start-up, the same
  banner says "Storage repaired", "Some settings may be missing" for the whole run
  (`SettingsView::repaired`): changes are kept, and the banner of settings that are not kept
  takes its place while it applies.

### Keyboard

The keyboard of the SPEC (K1-C) is one component for every text field of the app: the player
name, the server address, the Wi-Fi password, the name of a playlist and a [search](#search). The text model is pure Rust
(`melosik-ui/src/keyboard.rs` and `keyboard/`), `keyboard_screen.rs` puts it on the window and
`ui/keyboard.slint` draws it.

| Field (`FieldKind`) | Limit | Opens on | Primary key | Greyed or refused |
|---|---|---|---|---|
| `Name` | 63 characters | letters | Save | greyed while the name is empty or only spaces |
| `Password` | 63 bytes, with "n/63": an accented letter counts for two or more | letters | Connect | greyed under 8 bytes |
| `Playlist` | 63 characters | letters | Save | greyed while LMS would keep no name; the reason of a failed save, for as long as the text does not change |
| `Address` | 259 characters (host of 253, `:` and port) | numeric pad | Connect | greyed while empty; "Not a valid address" when pressed, until the next key |
| `Search` | 256 bytes | letters | Search | greyed under the length its entry asks for, spaces around it aside |

- **Key maps are data** (`keyboard/keys.rs`): QWERTY in English, AZERTY in French, pages
  "123" and "#+=", the numeric pad. A test types every printable ASCII character in both
  languages.
- **Letters are typed when the finger lands**, the other keys act when it lifts. Two quick
  taps therefore keep their order, and a tap while the popup of the previous key is still
  there (120 ms after the finger left) is a tap like any other: the popup takes no touch.
- **One finger at a time.** Slint follows one touch point. When a second finger lands before
  the first has left, its letter is typed only once the first finger lifts; if the second
  finger lifts first, its letter is lost.
- **What a key redraws**: itself, its popup and the field. The field, the keys and the frame
  are three separate properties, and the rows of keys that did not change are kept. A letter
  after Shift redraws the keys once, since they go back to small letters. A test reads the
  areas Slint draws again.
- **Field**: the model breaks the text on two lines and places the cursor from the width of
  each character, measured once per scale. A text longer than two lines shows the two lines
  around the cursor. The cursor does not blink.
- **Line breaks**: a name is broken after a space, and the spaces at the break stay at the end of
  their line, the cursor held at the edge of the field when they reach past it. A word longer
  than a line is cut. A password is broken between any two characters, shown or masked: the
  break must tell nothing of its spaces.
- **A character is a grapheme**: Delete and the knob never split an accented letter. A name
  set from LMS with letters the keyboard lacks is shown whole and can be edited around them,
  also when it is longer than the limit.
- **Knob**: while the keyboard is shown it moves the cursor, and the volume does not move
  (`UiCommand::TakeKnob`, as on the [Alarm volume](#alarm-volume) page). The volume gets it
  back while an alarm rings and when the page is left. The night Clock leaves it: what was
  typed and not sent is dropped.
- **A ringing alarm closes the eye** of a password: whoever comes to stop it does not read it.
  The text typed stays.
- **During the slide of its page** the keys and the field take no touch: their targets are small
  and moving, and a wrong letter is worse than a tap lost. Close works on the way in, and turns
  the slide round. The popup goes as soon as a slide starts and does not come back with the
  page. The page that leaves keeps its text and its keys as they were, and nothing is drawn on
  it again. The knob moves the cursor from the start of the slide in, like the Alarm volume
  page, and the volume from the start of the slide out: the page being opened is the one in use.
- **Address**: `keyboard/address.rs` accepts an IPv4 address or a host name, with a port or
  not. A text whose last part is a number must be a whole IPv4 address. IPv6 is refused. The
  `:9000` key sets the default port, replacing the one typed.

A new field gives the `Keyboard` its `FieldKind`, its first text and its placeholder; the
page decides what the text sent by the primary key does. `view/typing.rs` holds the one
place that knows which page has the keyboard: a page with a field adds its arm there, hides its
content under the open keyboard in `app.slint`, and gets the keys, the knob and the slide.

### Player name

The Player row of Settings opens the keyboard on the current name (`view/player_name.rs`,
`ui/player_name.slint`). Close and Back drop what was typed.

| State | Shown |
|---|---|
| Save pressed | "Saving…" |
| LMS took the name | back to Settings, the Player row says "Saved" for 4 s |
| LMS did not take it (away, slow, refused, queue full) | "Saved on this player only" |
| name given by `-n` | no keyboard: the name, and why it cannot be changed here |

- The player has the new name as soon as Save is pressed, before LMS answers: it is written
  to `identity.toml` and given to LMS at each connection
  ([lms.md](lms.md#player-identity)). An answer of LMS only changes what the page says.
- The page can be left while saving. The rename goes on, and its result is not shown.
- The page keeps what it shows, "Saving…" included, until its slide ends. Opened again during
  that slide, it is live, with a new keyboard on the current name.

### LMS server

The LMS server row of Settings opens the page (`view/server.rs`, `ui/server.slint`), which
starts a search. How a server is chosen and what a change does:
[lms.md](lms.md#server-discovery).

| State | Shown | Keys |
|---|---|---|
| Searching | "Searching for servers…" | Enter an address |
| List | Automatic search with the current server under it, the servers found, Enter an address; the choice in use is marked | a row tries its server |
| Connecting, or automatic search asked | no header, "Connecting to …" or "Searching for servers…" | Cancel |
| Not answering | "… is not answering" | Edit the address (the text is kept), Back to automatic search |
| No server found | what to check | Search again, Enter a server |
| Set at start-up | the server, with a lock, and why it cannot be changed here | none |

- **A server chosen that the search does not find** stays in the list, marked: it may be off, or
  outside the reach of the broadcast.
- **The mark follows the choice in use**, never the row just touched: a failure and Cancel have
  nothing to undo.
- **Attempts are numbered.** The outcome of an attempt that was cancelled or replaced changes
  nothing on the page.
- **"Connected to …"** shows for 4 s over the list.
- **Back** leads to the list from the other states, and to Settings from the list. Leaving the
  page during an attempt cancels it. "Enter a server" of the Clock opens the page on the
  keyboard: closing it goes back to the Clock.
- **A long title**, a host name of 63 characters for example, takes two lines, then an ellipsis.
- **No server found keeps its header**, which the mockup does not draw: without it, nothing on the
  screen would lead back to the list.

**Clock without a server**: the banner counts down to the next search, above "Search again" and
"Enter a server". The two cards leave their place; the next alarm stays on one line under the
date, when there is one. Now Playing shows the same state full screen, with "Search again".

### Network

The Network row of Settings and the "No network" banner of the Clock open the page
(`view/network.rs`, `network_screen.rs`, `ui/network.slint`). It shows the last
`UiUpdate::Networks` of the [network service](architecture.md#network-service). Without
`[network]` in the config nothing is posted: no row in Settings, an inert banner, no first start.

| State | Shown | Keys |
|---|---|---|
| List | the wired network while a cable is plugged, the current network, then the others by level | a row joins its network, opens the keyboard, or opens the details of the current one |
| First search, or nothing in range | "Looking for networks…", then "No network in range" | Search again |
| No Wi-Fi service, no cable | which of the two is missing | none |
| Connecting | name of the network, "Connecting…" | Cancel |
| Wrong password | what was typed is kept | Correct it, Cancel |
| Not found, no answer, Wi-Fi unavailable, refused | why | Retry, Cancel |
| Network that cannot be joined | why | OK |
| Joined, or forgotten, but not saved | what happens at the next start | OK |
| Details | signal, address | Forget this network, then a confirmation |

- **What is watched**: the list while the page is shown or a first start may be needed, the state
  under Settings, nothing on the other pages, asleep or without a screen. The service searches
  only for the list. Nothing is asked before the service posts its first view.
  While an alarm rings the state replaces the list: no search disturbs the stream, and a join
  still tells its end. The list is watched again once the alarm stops.
  The keyboard of a password keeps the list watched: a network that left it ends as not found.
- **During a slide** what is watched does not change, whether the page comes or goes: only sleep
  and an alarm do it, and they end the slide. The page enters with its header and "Looking for
  networks…"; its rows are built when the slide ends.
- **The list waits for the finger.** While a finger is on it, a new view is kept aside, and the row
  touched is looked up in the rows shown. The rows change one by one, so the scroll stays.
- **Passwords**: the text typed is dropped, and its memory wiped, when the page is left, when the
  player falls asleep, and when the network is joined. `Password` prints as `Password(..)`. Slint
  keeps its own copy of the text only while the eye key shows it, and that copy is not wiped.
- **Commands** leave in order and stay queued while the io thread is busy; they are offered again
  every 100 ms. Only the last `Watch` matters.
- **First start**: once the settings and the networks are known, the page opens over the Clock at
  rest when there is no cable, no known network and `network_chosen` is not set. Skip, or a network
  joined, sets it. A ringing alarm, the menu or a sleeping player hold it back.
- **"Connected to …"** shows for 4 s over the list. A join still running when the page is left goes
  on in the service, and its end is not told.

### About

The last row of Settings opens the page (`view/about.rs`, `about_screen.rs`, `ui/about.slint`),
which leads to the network in use and to the licences.

- **What the device does not say is not shown.** The binary fills `About` (`melosik-core`) once at
  start: its version, the version of the system, read from the file named by `system.version_file`
  ([config.md](config.md#system)), and the kernel. Without a system version that line is absent and
  the lines below move up. Without an address, neither the Network row nor the page says one.
- **Network page**: the network in use is the cable, else the Wi-Fi joined, else what the system
  says of the interface of the default route, for a device whose config describes no network. The
  MAC address is the one of that interface; without a network it is the one the player gives to LMS.
  Such a device tries the IPv4 route then the IPv6 one (no MAC line for an IPv6 address), and on a
  local network without a default route it says "Not connected".
  The page follows a change while it is shown. The system is asked only while About or this page
  shows.
- **Code of the project page**: `code/project-code.png` has one pixel per module, quiet zone
  included, and is enlarged without smoothing. `code/make_code.py` makes it. A test reads the code
  back from the rendered page at each captured size.
- **Licences**: the texts are files of the repository, embedded in the binary and unchanged
  (`melosik-ui/licences/`, where `melosik.txt` is a link to `LICENSE`, and `fonts/OFL.txt`).
  They are never translated. The list names
  the parts of the SPEC and every other part whose licence is not permissive, the system libraries
  the binary is linked with included. A new one is a row of `LICENCES` (`melosik-ui/src/licences.rs`).
- **A licence text** is cut into lines when its page opens, once, with the widths of the embedded
  glyphs: paragraphs are filled again to the width of the page, headings and lists keep their lines.
  The renderer rounds each glyph to whole pixels, so a line is cut to hold in the page at every embedded
  size, and is never drawn with an ellipsis.
  The page has an element only for the lines in sight; scrolling changes their text and their place.
  A rule of dashes or stars wider than the page is shortened to it.

### Brightness

The two levels of the backlight, day and night, on two sliders. The model is `view/light.rs`; the
page is there only when `SettingsView::light` is given.

- **Following the room light**: the switch shows only on a device with a light sensor; without it
  the sliders are higher on the page. Following, the sliders are the levels of a bright and of a
  dark room, and are named so.
- **Bounds**: they come from the settings, the page reads no config. Both sliders start at the
  lowest level where the page can still be read, which the device gives and which is never under
  5 %; a level set lower by the config shows at that floor and is not changed by opening the page.
- **Dragging**: the screen takes the level under the finger with `UiCommand::PreviewLight`, at each
  step of 1 % and at most every 100 ms. A finger that rests repeats it every 5 s, because the
  device drops a preview it has not heard of for [10 s](#night-mode).
- **Where the preview stops**: lifting the finger sends the change, then ends the preview, in that
  order: the screen goes from the level tried to the level kept. A finger that leaves the page any
  other way (a swipe, back, an alarm, the night Clock, the screen turned off) ends the
  preview and changes nothing. A change or an end refused by a full queue is sent again until it is
  taken; a preview refused is not, the next one says more.
- **On a low battery** the finger still shows the level it chooses, even above the limit of
  [Night mode](#night-mode), because that is the level kept. Once the finger is lifted, the screen
  goes down to that limit; the slider keeps the level chosen, which comes back with the mains.
- **Knob**: on a device that has one (`SettingsView::knob`), it moves the circled slider by 5 % per
  notch, each notch being kept at once. Touching the other slider circles it. The page takes the
  knob with `UiCommand::TakeKnob`, like [Alarm volume](#alarm-volume), and gives it back when it
  closes and while the menu, an alarm or the night Clock covers it. A
  [press of the knob](#press-of-the-knob) plays or pauses here too.
- A level just chosen stays shown until the settings that hold it come back: the slider does not
  jump back in between.

### Night

When the night starts, and what it looks like. The model is `view/night.rs`.

- **Status**: what the screen shows now, day or night, and why, from the last `UiUpdate::Night`.
  The page does not compute it. Until the first one, the two lines stay empty.
- **Modes**: with the light of the room (only on a device with a sensor), between set hours, always,
  never. The mode in force always has its row, even when the device lost its sensor; that row then
  stays as long as the page is open.
- **Hours**: two keys, which open the time sheet only in the mode "Between set hours". Equal hours
  make no night: the status says that the screen keeps the day theme.
- **Time sheet**: hours and minutes wrap on their own, minutes go by 5. A minute between two steps
  shows as it is and goes to the next step. A held key repeats like in the
  [alarm editor](#alarms-screen). "Done" sends the time when it changed; refused by a full
  queue, the sheet stays with its time. A touch outside, back or the night Clock closes it and changes
  nothing.
- **Tip**: after how long without a touch the night shows, the key `idle_s` of the
  [config](config.md). The low battery banner, which would cover only a part of it, hides it.

### Date and time

Five pages in `melosik-ui/ui/date_time.slint`: Date and time, Time zone, the cities of a region,
Set date and time, Date format. The model is `view/clock.rs`, the wiring `clock_screen.rs`.
Behind them: [Time settings and time zone](architecture.md#time-settings-and-time-zone).

- **They show what the device answered** (`ClockSettings`), never what was asked. A change waits
  for `ClockSettings::changes` to move; until then its row is inert, the switch and the mark stay
  where they are, and no other change is taken.
- **Time zone, its cities and Set date and time exist only with a clock command.** When the device
  tells it has none while one of them shows, it gives way to Settings. Date and time keeps its two
  rows of formats, which are settings of the app.
- **The device is read as long as one of them shows** (`clock-watch` of `AppWindow`), and no more
  once left, by a key, a ring or the standby. Going from one to the next stops nothing.
- **Retries**: the start and the end of the reading, the zone and the switch are offered to the
  queue of commands until it takes them. A step of the clock is dropped when the queue is full, and
  one still waiting behind a slow command when the pages are left: it would move a time nobody
  looks at any more. A zone or a switch already asked stays.
- **A failure** of a change is said until another change is asked, so that the same one a second
  time shows as new, or until a page of the clock opens again.
- **Regions and cities** come from the names of the zone database (`ZoneList`, `melosik-core`):
  the eight regions, "UTC" apart. The groups of links (`US`, `Etc`, `SystemV`…), the names in one
  word, `Arctic` and `Antarctica` are left out. A device set to such a zone shows it on the page,
  and no row carries the mark. So does an old name (`Asia/Calcutta`): only the names of the table
  `zone.tab` are listed. Without the table, or when it leaves no city, every name is.
- **The list of cities is virtual**: the page has elements only for the rows in sight, and asks for
  the local time of those only (`zone-time`), again when the minute of the Clock changes. It opens
  with the city of the device in the middle.
- **A key held** on Set date and time repeats as those of the [alarm editor](#alarm-editor): each
  repeat is one `ClockCommand::Step`. It ends when the finger leaves, when the page closes and when
  an alarm rings. The page closes when the network sets the time again. A step can pass the time
  of an alarm, which then rings over the page.

### Written times and dates

The formats are in `SettingsView` (`TimeFormat`, `DateFormat`). A change is a `SettingChange`; its
answer rewrites every page, the night and off views included. `date_format` is `None` until the
user chooses: a change of language then changes the order of the date too.

- **One type for a time**: `clock_time` (`melosik-ui/src/written.rs`) gives a `WrittenTime`: hour,
  minute, suffix. Every page takes it whole. The texts join its parts with a no-break space;
  `BigTime` (`ui/written_time.slint`) draws them at two sizes. A page cannot lose the suffix: it
  has no field for the digits alone.
- **`BigTime` in 12 h** puts each digit of the minutes in a cell as wide as a "0", because the
  digits of Cantarell are not all as wide. In 24 h it is one text, as the mockups draw it.
- **A new size of `BigTime`** needs a font subset with "A", "M" and "P" at the size of its suffix
  (`build.rs`); the tests look for the glyphs and measure "12:58 PM" in its box at every size.
- **The hour of an editor stays 0 to 23** in its model and in what it saves; only its writing
  changes.

### Night theme preview

The night Clock itself (`NightClock`) in the theme shown, with the current time, date and next
alarm, the theme name, a dot per theme and "Use this theme". The alarm line is higher than on
the night Clock, to leave room for the dots and the key.

- A horizontal swipe or a notch of the knob goes to the next or previous theme, in the order of
  the list, and stops at both ends. The theme changes at once: nothing slides over the black.
- "Use this theme" sends `SettingChange::NightTheme` and goes back to the list; the close key
  goes back without sending anything.
- The page takes the knob with `UiCommand::TakeKnob` like [Alarm volume](#alarm-volume), so
  the player volume does not move. It is given back when the page is left, under a ringing
  alarm and under the night Clock.
- For five minutes after it opens, after a touch, a notch of the knob or a wake, it reports
  itself as in use once a second: neither the light sensor nor `idle_s` interrupts it, and the
  backlight stays at the day level. Then it stops, and the [night rules](#night-mode) apply as
  on any page. By day it stays on screen until left.
- The night Clock covers it instead of replacing it. Once woken, the preview is there for five
  more minutes and takes the knob again. The touch or notch that wakes does nothing else; while
  the night Clock shows, the knob is not taken. An alarm longer than `idle_s`, at night, leaves
  the night Clock over the preview; a touch brings it back.

## States

Loading (skeletons and indicator, never an empty screen), empty list (icon, title, action),
server unreachable (full screen with "Réessayer", or a banner if the screen is already full),
network down (banner, content kept), missing cover art, long texts (two lines then ellipsis,
never permanent automatic scrolling).

## Press feedback

Every key and row shows the pressed state of the SPEC table. All of them take touch through the shared
components of `components.slint`, which alone hold a `TouchArea`:

| Component | For |
|---|---|
| `Tap` | a key or a row: `clicked`, the layer under its content |
| `RepeatTap` | a key that repeats while held |
| `DragTap` | a row that is also swiped; the row draws the layer from `lit` |
| `HoldTap` | a row or a block that also has a long press: `clicked`, `held` |
| `HoldBlock` | a block that only acts once held, filling up meanwhile: `held` |
| `Veil` | the veil under a sheet, a tap on it closes the sheet |
| `PressLayer` | a layer whose shape is not the key's, lit by the `lit` of a key |
| `TouchPad` | a key of the keyboard and its text field: the drawing above shows the press, from `lit` |

`press-fill` names the layer of the table for the kind of key (the default is `--disc`), in the shape of
`border-radius`; on the night theme preview it is the theme colour at the strength of `--disc`
(`Theme.press-tint`). A key that does nothing sets `inert`; a `RepeatTap` keeps the `inert` it had when the
finger landed, since its press may bring the value to the limit. A new touch area outside these components
fails a test, unless it is added with its reason to the list of areas that are not keys.

The state is held from the press event, not read from `pressed`: a list, a row that is swiped or a page that
slides (Clock, Now playing, night theme preview) delays the press to its keys by 100 ms, to know a drag from a
press, and replays a quick tap at once. So a tap is drawn from its first frame, a finger that stays lights the
key after 100 ms, and a slide that starts on a key does not make it flash. The state lasts `Theme.press-time`,
so that a tap shorter than a frame interval is still drawn, and the action still leaves on release.

`waiting` keeps the quiet mark on a row that asked the server to do something (play, add, a menu action)
until the answer or the failure. Opening a level needs none, since the new page shows at once.

A letter of the keyboard acts when the finger lands, so it stays lit up to the lift, even under a finger that
left it. Its other keys follow the rule above. Each key holds its own press: two quick taps light two keys, and
a change of page rebuilds the keys, so none stays lit on the new page.

## Night mode

#000 background, time, date and next alarm only. Three themes to choose from: amber #b8741a,
dimmed white #8a8a8a, dark red #b81c1c.

The policy is `Night` (`melosik-core/src/night.rs`): no clock, sensor or screen in it. The
night task (`melosik/src/night.rs`), on the io thread, feeds it, posts `UiUpdate::Ambient` and
drives the backlight. Keys: [config.md](config.md#night).

**When it is night** is a choice of the user, `night_mode` in
[`settings.toml`](config.md#what-the-user-chooses):

| Mode | Night | Offered |
|---|---|---|
| hours | between two local times, whatever the sensor reads; two equal times are an empty night | always; the default without a sensor |
| room | when the room is dark, by the rules below | with a light sensor, then the default |
| always, never | always or never | always |

In every mode the night Clock waits for `idle_s` without a touch. A new choice counts at once: it
forgets neither the last touch, nor a ring, nor standby, so a page in use stays under the finger
when the mode becomes "always". A change to "room" takes the last reading at once, without
`hold_s`: the question changed, not the room.

**Dark or lit room**, in the "room" mode
- With a light sensor: night at or below `dark_lux`, day at or above `light_lux`. Between the
  two the last state stays, and a change needs every reading of `hold_s` past the threshold:
  a hand over the sensor, or a lamp close to a threshold, does not make the screen blink.
- When the sensor has not answered for `hold_s` (three reads at least), the local time decides,
  between the two hours. The sensor takes over again when it answers.
- While the hours decide, a reading between the two thresholds changes nothing: the night
  still begins and ends at its hours. The first reading that agrees with them takes over at once,
  one that contradicts them after `hold_s`; from then on the hours no longer count.
- Something laid on the sensor reads as the dark: the night Clock then shows by day, until a
  touch.
- When the hours decide and the time is not set yet, the night Clock may show in daylight until
  the time is set.
- At start the first reading decides at once: `hold_s` is for the changes. A first reading between
  the two thresholds leaves it to the local time, and so does a sensor silent for 3 s.

**Night Clock**
- At start, it is the first frame when the local time says night. If a first reading then says day,
  the day Clock replaces it.
- It shows when it is night and nobody touched the screen or the knob for `idle_s`. It
  replaces the page in use: the app goes back to the Clock, the menu closes and **an alarm
  being edited is dropped without being saved**. The one exception is the
  [theme preview](#night-theme-preview), found again on waking.
- The first touch, or the first notch of the knob, lights the day Clock at the level of a page and
  does nothing else; `idle_s` then runs from the last touch. `ActivityArea` tells the io thread
  that a page is in use, once a second at most; on a desktop, moving the mouse counts.
- During a snooze, a first touch shows the Stop key instead: [Snooze on the Clock](#snooze-on-the-clock).
- Without a screen, or once it has failed, the first notch changes the volume.
- An alarm that rings goes over it: [alarm.md](alarm.md#screen-during-the-night). During the
  second after its end, or after the end of its snooze, a touch or a notch on the night Clock does
  nothing.
- Its data (`NightData`) holds no playback state and the pages are hidden underneath: it is
  drawn once a minute, whatever plays, but for the volume banner, for 2 s after a volume
  change.

**Backlight**
- **A ringing alarm is at 100 %**, whatever the levels chosen.
- The user chooses two levels: day for the pages and the day Clock, night for the night Clock. Their
  bounds and defaults are in [config.md](config.md#what-the-user-chooses). `Night::page_level` is
  the one place every day level goes through, and where a low battery limits it.
- **While the battery is low**, no day level goes above `battery.low_light_percent`, wherever it comes
  from; a lower one stays, and so does the lowest level of a page. The night Clock, a ringing alarm
  and the preview of a level do not change. The change is a fade, even on a page in use.
- With `follow_room` and a light sensor, the level goes from the night one, at `dark_lux`, to the
  day one, at `bright_lux`. The share between them grows with the logarithm of the light, as the eye
  compares lights by their ratio. A page never goes under 5 %, nor under `backlight.min_percent`;
  the night Clock never goes above `night.max_percent`. A page touched in a dark room is therefore
  dim. A night level chosen above the day one stops at the day one.
- The level moves once the readings have gone the same way for 3 s: a hand over the sensor or a
  lamp just switched on does not make the page blink. A change under 2 % of the way between the two
  levels is ignored. Only a first reading in the 3 s after the start sets the level directly; a later
  one is held, then fades, like any other.
- Without following, without a sensor, or while it is silent: the two levels as they are.
- A touch, the knob, an alarm and a level chosen act at once. Any other change goes by steps every
  100 ms: 4 points down, 5 points up, so 0 to 100 % takes 2 s.
- **Preview**: `UiCommand::PreviewLight(Some(percent))` shows a level while its slider is dragged,
  and nothing is kept. In a burst only the last one counts. It ends with `PreviewLight(None)`, when
  an alarm rings, when the night Clock or standby shows, and by itself 10 s after the last one
  received: the screen never keeps the level of a page that is gone. The page takes its level back at
  once, even if the light of the room changed meanwhile.
- The app starts from the level it reads on the backlight, and leaves it alone as long as neither
  the sensor nor the time has decided. A level that cannot be read is logged once, and the first
  level is then written in one go.
- For 5 s after the first level read or written, the level is read again every second and put back
  if it changed. The program that lights the screen before the app stops at a level that is not
  its own, but it may look just before the app writes and write just after. Later, a level changed
  by another program stays, as long as the app has nothing to write.
- The level reached is kept in the file `backlight` of `data_dir`, for the boot script that lights
  the screen before the app runs: one line, a percent from 0 to 100. It is written when the fade of
  a change between day and night ends and when the user changes a level or `follow_room`, never for
  a touch, an alarm, a preview or a change of the light of the room. It is the level of the Clock of
  the hour, even when chosen from a page. A file that cannot be written is logged once.
- One write at a time, off the UI and io threads. A write refused, or blocked for more than 2 s,
  is logged once and tried again: every 500 ms after a touch or for an alarm, every 5 s otherwise.
- Without `[backlight]` in the config, only the colors change.

**What the screen is told**, so that no page reads the config:
- `SettingsView.light`: the two levels, their bounds, and `follow`, `None` when following is not
  offered. The whole is `None` when the levels are not offered.
- `SettingsView.night`: the mode, the two hours, whether "room" is offered, and `idle_s`. With a
  sensor used but [hidden](config.md#what-the-screen-offers), the mode may be "room" although it is
  not offered.
- `UiUpdate::Night`, at each change: whether it is night now, and what said so, the light, the hours
  or the mode ("always", "never"). Nothing is posted before the first decision.

### Standby

Standby is the power of the player in LMS ([lms.md](lms.md#power)): the button of the enclosure, the
power key of the menu and any other controller put it on and off.

- It shows the off view (`OffClock`, `melosik-ui/ui/off.slint`): the time in digits of 240 px, the
  date, and the next alarm with the text of the card of the Clock. No alarm, no line. By day it is
  white on the plain dark ground, at night in the colour of the night theme on `#000`. Day and night
  are those of `Night`, and so is the backlight: standby adds no level of its own.
- The off view has no key and no cover, and no other word but those of the [battery](#battery). It
  covers everything but a ringing alarm: the
  volume banner does not show over it, only over the ring screen.
- When the power goes off, the off view replaces the page in use at once, without waiting for
  `idle_s`; only the Clock [turns into it](#from-the-off-view-to-the-clock-and-back). The pages under it go back to the Clock: the menu closes, an
  alarm being edited is dropped, and the [night theme preview](#night-theme-preview) closes too,
  which stays under the night Clock. When the night starts or ends in standby, the colours follow.
- The pages are hidden under it, and nothing is drawn while nothing changes: one frame a minute for
  the time.
- By day as at night, the first touch or notch turns the player on without resuming the music
  ([lms.md](lms.md#power)) and does nothing else: no key acts under the finger, and the volume stays.
  The day Clock and its level come at once, without waiting for LMS. A burst is one press. A
  [press of the knob](#press-of-the-knob) counts as such a touch.
- `AmbientView` tells standby (`OffDay`, `OffNight`) from the night Clock (`NightClock`) and from
  the day Clock of a snooze (`DayClock`).
- During a snooze the player stays off whatever is touched: the power would end the alarm in LMS. The
  Clock shows its Arrêter key, by day a touch acts at once, at night the first one lights the day
  Clock, and after `idle_s` the Clock comes back from any page. Standby itself shows once the snooze
  is over.
- When the power comes back, the Clock and the level are those of the moment. A press of the button
  that puts it on counts as a touch; a press that puts it off does not. At night, after `idle_s`,
  a player put on by another controller leaves the night Clock.
- An alarm rings over it as with the power on, and standby comes back after it. The touch that stops
  the ring or its snooze, and those of the second after it, do not turn the player on.
- Without a screen, a notch of the knob in standby is a turn of the volume like the others.

### From the off view to the Clock, and back

The wake (400 ms) and the way back (250 ms) follow section 5 of the
[SPEC](../design/ui/SPEC.md#5-rendering-rules-without-a-gpu). `melosik-ui/src/power_motion.rs` holds
the movement, `ui/power_motion.slint` its frame.

- **One progress.** `power-at` of `AppWindow` goes from 0 to 1 at an even pace; `power_motion::frame`
  gives the place, size and opacity of every element from the milliseconds elapsed, with no state.
  A late frame is the one of its own time, and the last one is always that of the view at rest.
- **What it draws.** `PowerMotion` takes the place of both views. It shows the data they had when it
  started: a cover, a title, a minute or a battery level that comes meanwhile shows with the view at
  rest. The parts at zero opacity are not in the tree, otherwise the renderer paints them each time.
- **The time** takes five sizes, each a font of its own: the renderer cannot scale a glyph. The text
  keeps its centre and moves by whole pixels, so it does not shake; its width changes by steps, with its size.
- **The background** of a cover is cut on the first frame. After the wake, the Clock at rest shows a
  half-way image for 100 ms, then the full one. The half-way image is mixed once, on the UI thread, as
  for the first and last covers of a [change of track](#change-of-track). A frame that comes after
  these 100 ms goes straight to the full image. The Clock shows its background whether the music
  plays or not, and the two steps apply to both.
- **When it plays.** `power_motion::follow`, called before `present`, starts it when the power changes,
  from this device or another controller, and only between the off view and the Clock alone: not from
  another page, nor under or from the menu, a sheet, the alarm editor or a ring. The menu closes on
  its own time: the power key of the menu shows the off view at once. There is none when the app starts.
- **What ends it.** Up to the full background, a touch goes to the last frame and does nothing else:
  it reaches no key and no page, and does not turn the player on again. The Clock, back under the finger, may count it as a
  use, which only puts off its idle time. The touch that wakes the off view does not count, only a
  press that starts during the movement. A ring, the night Clock, or the power changed again shows
  its view at once; there is no movement back from the middle.
- **At night** the wake has the day colours from its first frame, and the way back keeps them until
  its last one.

Its limits:

- The time, the date and the cards of the usual Clock move. What the Clock shows instead of the cards,
  the snooze or a server out of reach, comes with the last frame of the wake and goes with the first
  of the way back.
- The date crosses the place of the battery pill and of the low banner from the start of the way back:
  both are shown in the first frame only.
- In the [wide layout](#wide-layout) it ends on the wide Clock: the time and the date go to its
  column, the cards come from their side. On other screens that are not square it is that of the
  centered square. The sizes of the time are embedded for the sides of the
  [glyph subsets](#glyph-subsets): between two of them each step takes the nearest size below.
- Its smoothness is not measured on the board. About 16 frames are expected in a wake: the bench
  scene `power` counts them. If they are too long, the SPEC gives the order in which to simplify.

### Turn off when idle

The player turns itself off when nothing has played and nobody has used it for a while: 1, 5, 15 or
30 minutes, 1 hour, or never. The delay is `turn_off_when_idle` in `settings.toml`
([architecture.md](architecture.md#persistent-data)), 5 minutes when it was never changed. It is
chosen in the [settings](#settings-screen).

- `IdleCount` (`melosik-core`) counts while the power is on, nothing plays and no alarm rings or is
  snoozed. The count starts from zero when one of these ends, and again at each touch, notch or
  button. A pause is nothing that plays.
- Something plays when LMS says so, when a command that may start the music has no answer yet, or
  when the player still has a stream. The last one covers the music that goes on from the buffer
  while LMS is away; nobody tells its end, which is looked for every 5 s.
- The elapsed time is that of the monotonic clock. The time of day is not an input of the count: a
  clock set by the network or by hand cannot turn the player off.
- A new delay applies to the count in progress. The touch that chose it starts the count again, so
  that a shorter delay never turns the player off under the finger.
- The power off it asks for has a mark of its own, as it gives way to everything else
  ([lms.md](lms.md#power)). It is dropped when a touch, a notch or a button came while it waited its
  turn.
- Without a screen there is no count: nothing would show that the player went off.

### Battery

Drawn only on a device with `[battery]` whose gauge has been found. The state, the charge and `low` come from `BatteryView`
([architecture.md](architecture.md#battery)): the UI chooses the words and the drawing, nothing else
(`melosik-ui/src/view/battery.rs`, `ui/battery.slint`, `ui/battery_banner.slint`).

| State | Day Clock | Other pages | Night Clock, off view |
|---|---|---|---|
| mains or charging | nothing | nothing | nothing |
| on battery | icon and "On battery" | icon | icon and "On battery" |
| low | banner | icon with "!", and the banner | icon and "Battery low"; by day the off view has the banner |
| unknown supply | icon | icon | icon |
| not responding | icon with "?" and "Battery not responding" | icon with "?" | icon with "?" |

- **Unknown supply** is a gauge without a current reading. The app cannot tell battery from mains, so
  it shows the charge without a word. When it is also low, the banner shows.
- **Icon** (`BatteryIcon`): one segment up to 20 %, two up to 60 %, three above; none before the first
  charge is known. It is one path whatever the state, since the renderer blends each item apart.
- **Percentage**: with that choice, the words are followed by the charge to the nearest ten. The
  voltage of the cells gives no better. "0%" shows only when the charge is 0; from 1 to 14 % it is
  "10%". The icon alone never has it, nor the banner.
- **In a header** the icon is at the right end, or left of the key which holds that end; the title is
  then narrower. Every `Header` reads the global `BatteryLook`, so no page carries the battery in its
  data. The Clock and Now playing have no `Header` and place `BatteryCorner` themselves.
- **On the Clock** the line and a banner have the same place. Under "No network" or the banner of the
  server, the icon goes alone to the top right. A low battery takes the place of either banner. In the
  [wide layout](#wide-layout) the line and the banners are in the column of the time.

**Low banner**: "Battery low", with "Plug in, or the 06:45 alarm may not ring" when the next alarm is
due within 24 hours, "Plug in the device" otherwise.
- On the Clock it stays as long as the battery is low.
- On the other pages and the menu (`BatteryPageBanner`) a touch closes it until the battery is no
  longer low. Until then it covers the bottom of the page.
- While a low battery does not respond, the screen says only that, without the banner. The light
  stays down, and a banner closed before stays closed when the gauge answers again.
- It does not show over a ringing alarm, the keyboard, a question, the time sheet of
  [Night](#night), whose "Done" is in its place, the night theme preview or the night Clock. The
  off view shows it by day only: at night it would light the room.
- On the off view it takes no touch of its own: a touch there turns the player on, as anywhere else.

The light on a low battery is in [Night mode](#night-mode).

### Track error

LMS says that it cannot open a track ([lms.md](lms.md#tracks-lms-cannot-open)), the UI shows it in its
own words (`melosik-ui/src/view/track_error.rs`, `ui/track_error.slint`; SPEC, "A track LMS cannot
play"). `UiUpdate::TrackError` holds the title, or none.

LMS opens the next track while the current one still plays. The error therefore comes minutes before
the music stops, if it stops at all. The model keeps it, and what played when it came:

| What LMS reports then | Banner |
|---|---|
| nothing plays when the error comes | stays |
| still the track that played | 5 s |
| stopped on the track of the error | shows again, and stays |
| stopped on the track that played: somebody stopped it | 5 s, the error no longer counts |
| another track plays | 5 s from the error, or gone if it stayed; no later stop shows it again |
| the queue is empty, or another server | gone |

- A queue that ends goes back to its first track, stopped. That track may be the one that failed: the
  stop is then no news of it, since other tracks have played.
- LMS names the track in the title format of its settings, which may add the artist or the number.
  A stop on another track than the one that played counts when the text of the error holds the title
  of that track. A radio whose status shows its programme and not its name is not recognised: its
  banner leaves after 5 s.
- A touch closes the banner and forgets the error: closed while the music still plays, it does not
  come back at the stop.
- The banner is a `Banner` on a `Tap`, at the place of a toast and of `BatteryPageBanner`. It waits
  for the toast to leave, and hides the low battery meanwhile. Unlike that one it shows on the Clock
  and on Set date and time.
- In the wide layout it stays in the square, as the toast does, but for the wide form of two pages.
  On the Clock it has the place of "No network", in the column of the time, clear of the cards, and
  covers that banner whole until it closes. On Now playing the banner and the toast are in the
  column beside the cover, over the keys alone.
- The timer that turns an idle screen off does not know the banner. The model keeps the error
  behind the off view, which draws none of it.

The same banner says that the sound output is missing: "Sound output not found" / « Sortie son
introuvable », without a second line. `UiUpdate::OutputMissing` sets it and takes it away.

- It shows when a track has waited 10 s for the output, in a sync group too, and at once when Play is
  asked while the output is known to be missing
  ([audio.md](audio.md#a-sound-output-that-goes-away)).
- It stays until a touch or until the output is back, which is seen within 30 s when nothing waits
  for it. No delay, no change of track nor of server closes it. Touched, it comes back at the next
  Play asked, not every 10 s.
- It comes before the banner of a track, which shows again after it if it still holds. A touch closes
  both: the person has seen why nothing plays.
- Like the other, it does not show under a ringing alarm, on the night Clock nor on the off view.

## Planned SPEC to Slint mapping

| SPEC / kit.css | Slint (proposed) |
|---|---|
| tokens (`--touch` 88 px, body 28, artist 32, title 36, clock 200, `--gap` 24, radius 20, colors) | a `global Theme`: one property per token, SPEC value × scale; colors do not change |
| `.row.m` 100 px, `.row.l` 120 px | `Row` component with a height variant, in tokens |
| `.sw`, `.sel`, `.day`, `.btn` | `Switch`, `Select`, `DayPill`, `Button` |
| `.banner`, `.state`, `.spin`, `.skel` | `Banner`, `StateView`, `Spinner`, `Skeleton` |
| cover art, `.cover.none` | `Cover` with a "missing" state |
| waveform (D5-A), bar (D5-B) | `Waveform` and `SeekBar`, chosen by data availability and by the Playback waveform setting |
| volume banner (V1-B) | opaque `VolumeBanner`, shown by the knob and LMS |
| SVG icon sprite | embedded SVG or PNG images, rendered at the sizes used |
| screens of current.html | one component per screen and per layout, a page stack for navigation |

No size in pixels is hard-coded in a component: everything goes through `Theme`.

Font: Cantarell, embedded in the binary. Pitfall: with software rendering, Slint pre-renders
the glyphs at the sizes written in the `.slint` files, and a scale computed at run time falls
outside them. The two remedies and their measurement are described in
[architecture.md](architecture.md#adaptable-ui-d-16) and in the slint-ui skill.

## Checks to redo in Slint

The mockup was checked in HTML: 58 screens without overflow, no target under 88 px, no text
under 28 px, labels +30% and English, AA contrast on white cover art. None of this is proven
for Slint rendering. Each UI task provides the screenshots rendered by Slint at the sizes
listed above, for ui-reviewer. Smoothness is measured on the board (SQ-3).

### What `check_slint.py` sees, and what it does not

`bin/test <wt> ui_slint` reads the `.slint` files as text. It catches the mistakes made in
good faith: a length in pixels outside `theme.slint`, a theme length that is not an `out`
property worth `N px * scale`, a font size that is not a validated `Theme.fs-*` token, a
tappable component given a width, height, minimum or maximum under `Theme.touch` where it is
used (by a binding, an alias, an assignment in a handler, through its id or in `states`),
inherited, or held by a smaller element, and any use of `std-widgets`. It also refuses a
renamed import or export and a second `global Theme`, since its rules know components and
tokens by name.

It is not a barrier against a deliberate bypass: a size property re-exposed under another
name, an expression written to dodge a pattern, or a theme function that rewrites a token
would pass. Code review and the screenshots cover those.

A text scan also cannot evaluate a layout. It does not see a size computed from the parent
or from a property (`parent.width / 4` on a parent, `root.side - x`), a size set on the root
or on `self` in a `states` block, a layout (`HorizontalLayout`, `GridLayout`) that shrinks
its children below their minimum, or a tap pushed out of view or covered by a sibling. These
cases belong to the UI review and to the screenshots at every size.

### Text outside the embedded glyphs

The glyphs are pre-rendered at build time (D-27). What is embedded, per size, is the union of:

- the ASCII letters and digits, the space and `'!"#$%&()*+,-./:;<=>?@\[]{}^_|~` (the
  backtick is not in this list), plus `●` and `…`, always added by the Slint compiler;
- every character of a string literal of the `.slint` files: the labels, and the `glyph-set`
  string of `app.slint`:
  - the Latin-1 Supplement letters except `ÌÐÒÝÞìðòýþ`, plus `œ`, `Œ`, `Ÿ` and `ẞ`, the
    quotes, dashes, `¡`, `¿`, `€`, `£`, `¥`, `©`, `®`, `™`, `°`, `×`, `·`, `•` and U+00A0;
  - every letter Cantarell has in U+0100..U+024F, U+0370..U+03FF and U+0400..U+04FF
    (checked on the font's cmap): Latin Extended-A except `Ĳ ĳ ŉ ſ` (124 of 128), Greek
    with the tonos (74), Cyrillic (178), and only 78 of the 208 letters of Latin
    Extended-B (`Ə ƒ Ơ ơ Ư ư`, `Ǆ ǅ ǆ Ǉ ǈ ǉ Ǌ ǋ ǌ`, `Ǎ`…`ǜ`, `Ǧ ǧ Ǫ ǫ`, `Ǻ`…`ǿ`, `Ȁ`…`ȗ`, `Ș ș Ț ț`, `Ȫ`…`ȳ`, `ȷ`).

The English and French strings of `text.rs` and samples of each added script are checked
against this set by a test, with the per-block counts of the set. The tags LMS sends may be
in NFD (`e` + U+0301): the io thread composes them to NFC once, before posting
(`controller.rs`, `composed`), so title, artist, album and player name reach every screen
(Now Playing, the Clock "Playing" card, the menu subtitle) already composed, and the UI
crate does not normalise. SlimBrowse pages are composed there too (`composed_menu`): the
page title, each entry's text and its input title. The server host, from the config, and the names
of `alarm playlists`, shown by the alarm list and the Next alarm card, are not normalised.

A runtime string from LMS (track title, artist, album, station, menu) may still hold
characters outside the set: CJK, Arabic, Hebrew, emoji, the 130 Latin Extended-B letters
Cantarell lacks, polytonic Greek (U+1F00..U+1FFF, in Cantarell but left out by choice), Latin
Extended Additional (U+1EA0..U+1EFF, same: Vietnamese is only partly covered, `Ơ ơ Ư ư` are
embedded and `ạ ố ữ` are not), and a mark with no composed form (`x` + U+0301).
The software renderer of Slint 1.19 draws nothing for such a character and moves the pen by
one font size: a blank one em wide where the character should be, so a title in Japanese
shows as a row of blanks. Seen in the renderer source (`fonts/pixelfont.rs`).
The three Now Playing captures `now-playing-greek`, `now-playing-cyrillic` and
`now-playing-latin-ext` (720×720) show a Greek, a Cyrillic and a Latin Extended title
(`Żółć, ő, ğ, ș, ț`, with the album `Café Crème`) with no blank.

### Glyph subsets

Some font sizes carry only the glyphs of a few catalogue strings (D-39), so that a size used
by one screen does not cost the whole glyph set. `build.rs` lists them in `SUBSETS` (size at
720, weight, strings in every language of the catalogue), rasterizes them from the same
Cantarell file at each screen side, and writes a `BitmapFont` per subset under its own family
(`Cantarell Label` for the 48 px Snooze and Stop labels, `Cantarell Time` for the 56 px list
times, `Cantarell Digits` and `Cantarell Colon` for the 80 px digits and 96 px colon of the
editor, `Cantarell Volume` for the 128 px volume and the time of the wide menu, `Cantarell Key` for
its 72 px − and +, the hours
of the Night sheet and the time set by hand, `Cantarell Date` for the 40 px date and signs of that
last page,
`Cantarell Keyboard` for the 40 px keys, `Cantarell Pad` for the 48 px numeric pad,
`Cantarell Name` for the 56 px name of the app, `Cantarell Licence` for the 30 px licence texts,
`Cantarell Menu` for the 96 px time of the menu, digits and colon only, and
`Cantarell Off` for the 240 px time of the off view, digits and colon only). On a side of 600 px the
off view needs 200 px: `Theme.off-family` takes them from the main family, which has them for the
night Clock, where the subset would only give its 160 px digits. `Theme.mn-time-family` does the same
for the 80 px the menu needs there, and `Theme.mn-wide-time-family` takes the wide menu of that
height from `Cantarell Menu`, whose 96 px are nearer than the 85 px of the volume. The three sizes
between the off view and the Clock
(`Cantarell Off 230`, `220` and `210`) have a family each: in a single one, they would all take the same
nearest size between two embedded sides. They have a fifth side, 600 px, and so has the time of the
Clock: `Theme.clock-family` takes its 166 px from `Cantarell Clock`, digits and colon only, in the
weights of the day and of the night. This side adds 505 KB to the armv7 binary (258.2 MB, not
stripped, 2026-12-28); for every text it would add about 30 MB, estimated from the pixel areas.
`melosik_ui::new_window` registers them with the software renderer just after the window is
created: its generated code registers
the compiler's fonts first, so a text whose family matches no font falls back on a full font
rather than on a subset of the same weight. No test guards that order yet: a probe window
without a default family makes the compiler embed a whole system font (about 54 MB), and the
probes that keep the `Cantarell` family stayed green with the order reversed. A
`.slint` text in a subset family must hold one of those strings: any other character is not
drawn. A test checks that each subset holds exactly the characters of its strings. Adding a
size means adding a `Subset` and its strings, and using the family in the `.slint` file.
`BitmapFont` is reached through Slint's `private_unstable_api`, which the exact Slint pin
(`=1.19.1`) keeps stable: a Slint upgrade must check its fields again.

### Glyph pixels

The Slint compiler writes the pre-rendered glyphs in the Rust source, as expressions and byte
strings: 68,040 of them, 522 MB of source with the 1280×400 strip. The Rust compiler kept all of it
in memory, and a three-target release build no longer fitted in the 16 GiB of a CI machine.
`build.rs` therefore takes the glyphs out after the Slint compiler has run:

1. `build/pixels.rs` copies `app.rs` line by line. It writes the numbers of each glyph (place, size,
   advance) into `OUT_DIR/shapes.bin` and its pixels into `OUT_DIR/pixels.bin`, and leaves one
   `crate::pixels::table(first, pixel)` for each size of each font. The [subsets](#glyph-subsets)
   are written the same way.
2. `src/pixels.rs` puts the pixels in `.rodata` with `.incbin`, under one symbol, and `table`
   builds the array of glyphs at compile time. Nothing is copied at the start of the app: the
   pixels are paged in from the file on demand, as before. A glyph out of the block stops the build.
   The compiler does not follow the file read by `.incbin`, so the assembler text also carries a
   print of the pixels: an incremental build takes the new block when they change.

`include_bytes!` was measured and left out for the pixels: on a crate holding only them and their
glyphs, the compiler takes 3.0 GiB and 28 s with it, 0.8 GiB and 3.4 s with `.incbin`, because it
copies the block into the crate metadata. The price is a few lines of `unsafe` in `src/pixels.rs`.

Release builds measured in a container of 4 processors and 14 GiB without swap, on 2026-12-30:

| | Glyphs in the source | Glyphs in two files |
|---|---|---|
| `app.rs` | 522 MB | 25 MB |
| Three targets, empty target folder | killed after about 7 min 30 s | 12 min 53 s |
| Three targets at 11 GiB, dependencies built | not run | passes, 5 min 30 s |
| Memory for one target: x86_64, aarch64, armv7 | 8.6, 8.3, 8.0 GiB | 4.5, 4.9, 5.7 GiB |
| Stripped binary: x86_64 | 237,291,656 bytes | 237,348,104 bytes |
| Stripped binary: aarch64 | 233,358,696 bytes | 233,358,696 bytes |
| Stripped binary: armv7 | 228,763,100 bytes | 228,795,868 bytes |
| armv7 binary of the board image | 223,815,108 bytes | 224,298,436 bytes |

The memory is the highest of the container, file cache included. For three targets it depends on how the
compilers of this crate overlap. When all three start together, the worst case, the programs hold
10.1 GiB and the file cache brings the container to 11.4 GiB; at 11 GiB the build gives the cache
back and passes, at 10 GiB it is killed. The board image (`image` profile) links the app and the
tools side by side with LTO: with four jobs it does not fit in 14 GiB, in either form; with one job
it does.

What is left in the source is the code of the screens. A lower optimization level for this crate
was measured too: 200 MB less out of 3.9 GB, at the risk of a slower drawing. It stays at 3. These
3.9 GB are what the compiler alone holds for this crate, without the file cache nor the link that
the table counts.

When the build stops on "glyph pixels: …", or `the_generated_code_carries_no_glyph` fails, a new
version of Slint writes its glyphs in another way. Compare `generate_resources` in
`i-slint-compiler/generator/rust.rs` with `read_table` and `read_glyph` in `build/pixels.rs`, and
correct the latter. The build never goes on with glyphs in the source: one found outside of a known
table stops it, and the test bounds the byte strings left.

## Display path

On the board the screen has three DRM buffers, shown in turn at the vertical sync. Their memory is
write-combined: writing a row is fast, reading it back to blend a pixel is very slow. Slint's
software renderer draws straight into them, and it only knows buffers one or two frames old: with
three buffers in turn it draws the whole page again at every frame. This is the LinuxKMS software
renderer of Slint 1.19 (`display/swdisplay/dumbbuffer.rs`, `renderer/sw.rs`); its development
branch did the same as 1.19.1 on 2026-12-25.

The app draws in ordinary memory instead:

1. The renderer draws into one frame of ordinary memory that is never swapped. It still holds the
   last frame, so only what changed is drawn.
2. The screen buffer receives the rectangles it misses: those of this frame and those of the
   `age - 1` frames before, `age` being the number of frames since that buffer was drawn. Where
   rectangles overlap, each pixel is copied once.
3. The buffer is shown at the vertical sync, as before.

The whole frame is copied when the age is unknown (0) or beyond the four frames remembered, after
a change of size, on a rotated screen, and after a frame that could not be drawn or shown: the
buffers and the history then no longer advance together.

The logic is `melosik-scanout`, tested on the host against whole redraws. It is called from our
copy of Slint's `linuxkms` backend ([why, and how to update it](../../src/app/vendor/README.md)).

- A frame that changes the whole page, such as a page slide, is drawn and copied whole: the copy
  adds 3.6 ms at 720×720 ([figures](#display-path-2026-12-26)).
- Memory: one more frame, 2 MiB at 720×720 and 4.5 MiB at 1080×1080.
- `/dev/fb0` and a desktop window keep Slint's own path.
- `SLINT_KMS_NO_SHADOW_BUFFER`, set to any value, turns it off, to compare on the board.

## Measurements

`melosik-bench` (`src/app/tools/bench/`) measures the Slint software renderer on the board
before the screens are written. It ships as two binaries that draw the same Cantarell font
in two ways:

- `melosik-bench` uses glyphs pre-rendered at build time (`EmbedForSoftwareRenderer`), at
  the sizes 28, 32, 36, 80 and 200 px times the scales 480/720, 1 and 1080/720
  (`SLINT_FONT_SIZES`). Other scales (1280×400, 800×480, `--diagonal-mm`) use the nearest
  pre-rendered size, so slightly fuzzy text there is expected, not a defect.
- `melosik-bench-sysfonts` embeds the font file (`EmbedFiles`) and rasterizes it at run
  time. It does not read the fonts installed on the board.

Slint 1.19.1 has no separate switch for installed fonts. The `software-renderer-systemfonts`
feature is only an alias of `renderer-software`, so it is not enabled. The `std` feature of
the software renderer already brings the run-time rasterizer, and both binaries carry it.
What is compared is therefore pre-rendered glyphs against run-time rasterization of the same
file. Where the file comes from (embedded or installed) does not change the rendering path,
so "run time" in the tables below means "rasterized at run time from an embedded file".

Scenes (`--scene`, default `all`, one after the other):

| Scene | What it moves | Stands for |
|---|---|---|
| `slide` | two full pages (fixed image background, texts) slide back and forth | page swipe |
| `queue` | a Now playing page (cover with its shadow, waveform, keys) and a page of transparent rows with rounded covers slide back and forth, each over its backdrop image | Now playing to a full Queue |
| `menu` | the same page of rows slides back and forth over the menu of the app: backdrop image, shade, six translucent tiles, the cover of the track | back from a list page to the menu |
| `list` | 50 rows of 100 px with 76 px covers, scrolled back and forth | queue, menus |
| `grid` | 3-column cover grid, scrolled back and forth | album browsing |
| `clock` | the time text, woken once a second; the text changes once a minute | screen at rest |
| `fade` | the Now Playing page of the app, between two covers, backgrounds and waveforms | change of track |
| `bars` | the same page, its bars between the plain bar and their height | waveform that comes during the track |
| `change` | the same page: texts, cover, background and waveform of another track, then the 8 steps of the fade | the frames of a change of track, one by one |
| `tick` | the same page, its elapsed time and its played part | each second of playback |
| `uncover` | the same page, from a track to one without a cover, then back; the background is mixed by the code of the app | a track without a cover |
| `sheet` | the sheet of an item at its full height, three keys and more rows than it shows, rises and falls over a page of rows under its veil, with the animation of the app | menu of an item |
| `power` | the off view turns into the Clock, with its cards and a cover, then back; the views at rest last one frame each | wake and turn off |
| `open` | the menu of the app opens over the Clock, then closes, with the fade of the app | opening of the menu |
| `spinner` | the spinner alone on a plain ground, a new step at every frame | a list, a cover or a network on its way; only the CPU counts |

At a size of the [wide layout](#wide-layout), three scenes show the wide pages of the app, and the
others stay in their square: `slide` goes from the Clock to Now playing and back, by the width of
the screen, `tick` changes its time at every frame, where the app does it once a minute, and `open`
opens the wide menu over the Clock.

The app draws about 11 steps of `spinner` a second: its cost on the board is its frame time
times 11, not the CPU figure of the run.

`open` draws a new step of the opacity at every frame. Its cost at 1280×720 is compared with that at
720×720 in the same session.

`fade` and `bars` go back and forth at the speed of the theme tokens but draw a new step at
every frame, where the app draws only 8 and 16: their fps is what the board can do, not what the
app asks for. `sheet` must hold 40 fps on the board, with a 95th percentile under 25 ms, idle and
while a FLAC plays, and is compared with `menu` in the same run. If it does not, the veil is painted
in a frame of its own, before or after the slide; if that is not enough, the sheet shows without a
slide.

`power` follows the time, as the app does: a slow frame skips ahead. The number of frames of a wake
is 400 divided by the mean frame time in ms. Its maximum is likely to be the frame that mixes the
half-way background, which comes after the movement.

In `uncover`, one frame in 32 mixes a background on the UI thread: read its maximum, not its mean.
Off-screen, the time of that frame counts the mixing.

Per scene, the bench reports on the console, and appends to the CSV (`--csv`):

- frames and fps;
- mean, p95 and max frame time;
- CPU of the process and of the whole system, measured from the first frame of the scene, so
  the window and DRM setup is not counted;
- peak RSS so far (`VmHWM`, column `max_rss_kib`): the process peak since start, cumulative
  over the scenes, not per scene.

What a frame means depends on the backend:

- DRM (`--backend linuxkms`): a frame is a presented frame. The timer fires once per
  event-loop turn, and each turn first completes the previous page flip.
- fbdev fallback (`SLINT_BACKEND_LINUXFB=1`): the frame is copied to the framebuffer with no
  vsync. fps is then the render rate: it can exceed the refresh rate, with tearing.
- winit: indicative only.
- `--backend offscreen`: nothing is shown, and fps is the rendering throughput. It renders
  into RGB888, while the board scans out XRGB8888 or RGB565, so offscreen numbers only
  compare scenes and variants.

For the clock, only the CPU counts.

### Host results (indicative)

Off-screen, x86_64 host, 60 frames, mean frame time in ms. The host CPU is not comparable
with the Cortex-A7: these only show the relative cost of the scenes.

Measured on 2026-12-23, all the scenes in one run:

| Size | Font | clock | slide | list | grid | fade | bars | Peak RSS |
|---|---|---|---|---|---|---|---|---|
| 720×720 | pre-rendered | 0.21 | 1.26 | 1.20 | 0.70 | 4.24 | 0.25 | 27 MB |
| 720×720 | run time | 0.26 | 1.13 | 1.20 | 0.67 | 3.91 | 0.25 | 29 MB |
| 1080×1080 | pre-rendered | 0.34 | 2.09 | 1.79 | 1.15 | 8.01 | 0.43 | 41 MB |
| 1080×1080 | run time | 0.38 | 2.41 | 1.88 | 1.14 | 8.00 | 0.44 | 42 MB |

The change of track was measured again on 2026-12-25, before and after the next cover was prepared
ahead, the background went through one opaque image and the page was fed by smaller structs. The two
binaries ran in turn on a loaded host, 720×720, pre-rendered font, 320 frames, medians of 3 runs, in ms:

| Scene | Before: mean / p95 / max | After: mean / p95 / max |
|---|---|---|
| `change` | 2.08 / 4.29 / 5.11 | 0.80 / 2.18 / 2.92 |
| `fade` | 3.93 / 4.68 / 5.47 | 1.26 / 2.07 / 2.99 |
| `tick` | 0.83 / 0.84 / 0.89 | 0.07 / 0.09 / 0.31 |
| `bars` | 0.27 / 0.30 / 0.36 | 0.26 / 0.29 / 0.31 |

The two frames that replace the background, the half-way image and the last one, are still the
longest of `change` and `fade`. The board figures are in [Board results](#board-results); the
ratio between mean, p95 and max seen on the host does not hold there.

The `menu` scene drew six rows with icons until 2026-12-28, and draws the tiles of the app since: the
figures of `menu` below are those of the rows. The two binaries in turn on a loaded host, 720×720,
every frame a full redraw, 300 frames, medians of 3 runs, in ms:

| Menu | Mean | p95 | Max | Frames/s | Peak RSS |
|---|---|---|---|---|---|
| rows | 1.80 | 2.33 | 2.98 | 555 | 33.0 MiB |
| tiles | 2.48 | 3.43 | 4.62 | 404 | 37.1 MiB |

The tiles cover more of the screen with a translucent fill, and add a cover and larger digits. A
second series of three runs gave 1.71 and 2.16: a full redraw costs 26 to 38 % more than the rows. If
the ratio holds on the board, the 67 ms per frame of the rows become 85 to 92 ms: not yet measured.
Only the opening and the closing draw every tile; the bench does not play that fade.

The slides of a full list, measured later (2026-12-23) on a loaded host, medians of 5 runs of
300 frames, pre-rendered font, so to compare within this table only:

| Size | slide | queue | menu | list | Peak RSS |
|---|---|---|---|---|---|
| 720×720 | 1.03 | 1.63 | 1.78 | 0.99 | 25 MB |
| 1080×1080 | 2.20 | 3.11 | 3.58 | 1.89 | 38 MB |

A page over an image backdrop costs 1.4 to 1.6 times the plain slide, the way back to the
shaded menu 1.6 to 1.7 times. Neither scene has been measured on the board yet.

The sheet of an item, measured on 2026-12-24 the same way (loaded host, medians of 5 runs of
300 frames, the scenes in turn), mean and 95th percentile in ms per frame:

| Size | slide | menu | sheet | sheet, p95 | Peak RSS, sheet |
|---|---|---|---|---|---|
| 720×720 | 1.02 | 1.77 | 1.51 | 2.62 | 26 MiB |
| 1080×1080 | 2.31 | 3.79 | 2.92 | 5.25 | 38 MiB |

On average a frame of the sheet costs 1.3 to 1.5 times a plain slide and less than one of the
menu; its 95th percentile is 1.2 to 1.3 times the menu's (1.99 and 4.34 ms). The scene slides a
sheet already filled: the frame that lays the menu out at the end of the opening slide is not in
these figures. On the board: [Display path, 2026-12-26](#display-path-2026-12-26).

armv7 binary sizes (release, then after `arm-linux-gnueabihf-strip`):

| Binary | Release | Stripped |
|---|---|---|
| `melosik-bench` | 39.4 MB | 31.8 MB |
| `melosik-bench-sysfonts` | 24.6 MB | 17.7 MB |
| `melosik` | 23.2 MB | 16.7 MB |

In `melosik-bench`, which embeds only the ASCII and Latin-1 set, the pre-rendered glyphs cost
about 14 MB at five sizes and three scales.
With the Now Playing page of the app for `fade` and `bars` (2026-12-23), the release files are
46.3 MB for `melosik-bench` and 25.8 MB for `melosik-bench-sysfonts` (stripped: not measured).

Once `melosik` runs the `melosik-ui` screens (2026-12-20, armv7 release; MB = 10^6 bytes;
"before" is the tree without Greek, Cyrillic and Latin Extended (D-36), "after" with them):

| Part | Before | After |
|---|---|---|
| `melosik` file (release, not stripped) | 77.1 MB | 218.3 MB |
| same, `arm-linux-gnueabihf-strip` | 64.4 MB | 199.6 MB |
| `.rodata` | 45.0 MB | 179.1 MB |
| embedded glyphs (`SLINT_EMBEDDED_RESOURCE_*` symbols, `nm -S`) | 40.9 MB | 175.7 MB |
| `.text` | 17.1 MB | 17.1 MB |
| stripped file in a squashfs (`mksquashfs -comp zstd`, default level and block size) | 13.7 MB | 22.6 MB |
| unstripped file in the same squashfs | 15.8 MB | 25.2 MB |
| `rootfs.img` of `bin/build --target image` (profile `image`: strip and LTO) | 17.2 MiB | 29.4 MiB |
| clean armv7 release build (354 and 355 crates, empty target dir) | 47 s | 75 s |

The squashfs pays 8.9 MB more for the stripped file (9.4 MB for the unstripped one), the
image 12.2 MiB more, against slots of 512 MiB ([system.md](system.md#pico-ultra-w-image)).
The strip removes only 18 MB: the glyphs are in `.rodata`. The 4 embedded Cantarell weights
each hold all 21 sizes: 628 characters per font after, 177 before.

Where the glyph bytes are (after, 174.6 MB of pixel data parsed from the generated
`app.rs`, all 4 weights; the figures are tied to the pixel area, so the size column grows
with the square of the size):

| Range | MB | | Size (px) | MB | | Side | MB |
|---|---|---|---|---|---|---|---|
| ASCII | 20.1 | | 12 to 36 | 0.16 to 1.21 | | 400 (15, 17, 20, 44, 111) | 13.7 |
| Latin-1 | 17.7 | | 42 to 54 | 1.65 to 2.66 | | 480 (18, 21, 24, 53, 133) | 19.6 |
| Latin Extended-A | 36.7 | | 80 | 5.7 | | 720 (28, 32, 36, 80, 200) | 43.6 |
| Latin Extended-B | 27.8 | | 111, 120, 133 | 11.0, 12.8, 15.7 | | 1080 (42, 48, 54, 120, 300) | 97.6 |
| Greek | 19.2 | | 200 | 34.9 | | | |
| Cyrillic | 51.4 | | 300 | 78.4 | | | |
| punctuation, other | 1.6 | | | | | | |

Since then the titles of the [Network](#network) page add the size 40 (22, 27, 40 and 60 px
on the four sides), with every glyph because "Forget …?" holds the name of a network. That is
about 6 MB more of glyphs, estimated from the pixel areas above and not measured. The names of the
[menu tiles](#menu-tiles) add the size 34 (19, 23, 34 and 51 px), with every glyph because the tile
of the track holds its title:
about 4.3 MB more, 0.25 MB in the squashfs, estimated the same way.

The new ranges are about 135 MB of the 174.6. The four clock-digit sizes (111, 133, 200,
300) are 140 MB, 80 % of the glyphs, and they carry the whole set although the clock shows
only digits.

Options, measured on the stripped armv7 file (zstd squashfs) when a rebuild was run, else
estimated at 0.055 MB of squashfs per MB of glyphs (the slope between the two builds):

| Option | Stripped | zstd | Lost |
|---|---|---|---|
| keep everything (chosen, D-38) | 199.6 MB | 22.6 MB | nothing |
| drop the 1080 px side (measured) | 101.6 MB | 17.2 MB | 1080×1080 and above drawn from the 720 px glyphs |
| no 300 px size (estimate) | 121.1 MB | 18.3 MB | the clock digits at 1080 px |
| clock digits at 200 px only (estimate) | 94.5 MB | 16.8 MB | the digits at 400, 480 and 1080 px |
| new ranges only at LMS-text sizes | not possible | | Slint 1.19.1 embeds one set of characters per font, for every size |
| SDF fonts | not measured | | see below |

Slint builds one `character_map` per font and embeds it at every pixel size
(`i-slint-compiler` `embed_glyphs.rs`), so the characters cannot depend on the size. SDF
fonts (`CompilerConfiguration::with_sdf_fonts(true)`, feature `sdf-fonts` of `slint-build`,
software renderer supported) need `fdsm`, `fdsm-ttf-parser`, `nalgebra` and `rayon`, absent
from `Cargo.lock`: `bin/build` builds with `--locked` and the lock could not be extended
from the build tools, so size and rendering were not measured.

Memory: in a test process that renders the Clock scenes at 720×720 then 1080×1080 (a
coverage build, other tests running, so the anonymous figure is not usable), the file-backed
resident memory goes from 18.9 MB at start to 27.5 MB, then 29.2 MB, for a 250 MB binary:
the glyphs stay demand-paged `.rodata`, only the pages drawn are loaded.

The glyphs are embedded at the seven sizes of `BASE_SIZES` times four short screen sides (400, 480,
720 and 1080 px), 28 sizes less those that coincide, plus the 12 px of the compiler, up to 300 px for the clock digits
at 1080 px. They cover the capture sizes 480×480, 720×720, 800×480 (480 px short side),
1280×400 (the glyphs of the 480 px side, its scale is close) and 1080×1080. The 400 px side only serves
a centered square 400 px high, such as 1000×400. Dropping the sides a product does not ship is the
lever if the flash or the page cache gets tight; not yet measured on the board.

### Protocol on the board (human)

Use the Luckfox Ubuntu 22.04 image. The official Buildroot image uses uClibc and cannot run
the glibc binary. The board is `pico@172.32.0.70` over USB, as in the SQ-2 protocol
(`scratch/SQ-2/notes.md`, "On-board validation protocol"). Host commands are run from the
root of the main checkout, `~/repos/calaos-squeeze`, once this bench is merged.

1. Check glibc and the libraries (SQ-2 steps 1 and 2):
   - `ssh pico@172.32.0.70 ldd --version | head -1` must end in 2.35 or more.
   - `ssh pico@172.32.0.70 "ldconfig -p | grep -E 'libinput.so.10|libudev.so.1|libxkbcommon.so.0|libfontconfig.so.1'"`
     must print four lines.
   - If a library is missing:
     `ssh -t pico@172.32.0.70 sudo apt install -y libinput10 libudev1 libxkbcommon0 libfontconfig1`.

   Stop if glibc is lower.
2. Find the display: `ssh pico@172.32.0.70 ls -l /dev/dri/card0 /dev/fb0`.
   - With `card0`, use the commands of step 6 as written.
   - Without it, write `SLINT_BACKEND_LINUXFB=1` right after `sudo` in every `linuxkms`
     command, e.g. `sudo SLINT_BACKEND_LINUXFB=1 ./melosik-bench …`. Before `sudo`, the
     variable would be dropped. Note "fbdev" in the results.
3. Free the display (SQ-2 step 5):
   - Run `ssh -t pico@172.32.0.70 sudo fuser -v /dev/dri/card0 /dev/fb0`.
   - For each process listed, stop its service:
     `ssh -t pico@172.32.0.70 'sudo systemctl stop "$(ps -o unit= -p <PID>)"'`.
   - Run `fuser` again: no process should be listed.
4. Build and copy, from the host. `bin/build . --target armv7` builds into the target
   directory named after the checkout. Then:
   `scp scratch/cache/target/calaos-squeeze/armv7-unknown-linux-gnueabihf/release/melosik-bench{,-sysfonts} pico@172.32.0.70:`
5. Install the packages for step 7 before the runs:
   - With network on the board: `ssh -t pico@172.32.0.70 sudo apt install -y flac alsa-utils pv`.
   - Without network: on the host, download the Ubuntu 22.04 (jammy) `armhf` packages from
     packages.ubuntu.com: `flac`, `libflac8`, `libogg0` and `pv`. Copy them with
     `adb push *.deb /home/pico/` and install them on the board with `sudo dpkg -i *.deb`;
     fetch any other dependency that `dpkg` reports missing the same way. `aplay`
     (`alsa-utils`) is then optional: step 7 has a path without it.
6. Open a shell on the board, `ssh -t pico@172.32.0.70`. `scp` copied the binaries to the
   home folder, where the shell starts; run everything from there. Idle system, 20 s per
   scene, about 3 min per command. Every command runs under `sudo`, so that all three
   can append to the same root-owned `bench.csv`:
   ```
   sudo ./melosik-bench --backend linuxkms --seconds 20 --csv bench.csv --label idle
   sudo ./melosik-bench-sysfonts --backend linuxkms --seconds 20 --csv bench.csv --label idle
   sudo ./melosik-bench --backend offscreen --frames 300 --csv bench.csv --label offscreen
   ```
   Watch the screen: note any tearing, missing accent, clipped text or frozen frame.
7. Run the same two `linuxkms` commands under audio load, with `--label flac-load`, in the
   same shell and folder as step 6.
   - Use a 44.1 kHz, 16-bit stereo FLAC of a few minutes. Any CD track encoded to FLAC will
     do. Copy it to the board home folder as `file.flac`, with `scp` or `adb push`.
   - Open a second shell on the board, `ssh -t pico@172.32.0.70`. It starts in the home
     folder, next to `file.flac`. Start one of the loops below there, before the two runs.
   - The decode must be paced at real time. `aplay -D null` drops samples as fast as it gets
     them, so `flac` would run flat out and overstate the load.
   - If `aplay -l` lists a sound card, play to it. Its clock paces the decode, like the
     future player:
     `while true; do flac -d -c -s file.flac | aplay -q -D plughw:<card>,0; done`.
   - Otherwise, pace with `pv` at the CD byte rate (44100 × 2 channels × 2 bytes). This
     needs no `aplay`:
     `while true; do flac -d -c -s file.flac | pv -qL 176400 > /dev/null; done`.
   - Check in `top` that `flac` stays under about 5 % CPU, and note which of the two was
     used.
   - After the two runs, stop the loop with Ctrl-C in the second shell. If it is still
     running, run `pkill -x flac` there and press Ctrl-C again.
8. Send the results to the orchestrator, which stores them in `scratch/SQ-3/board/`:
   - `bench.csv`;
   - `free -m` before the runs, and `uname -a`;
   - the backend used (DRM or fbdev) and the audio pacing used (card or `pv`);
   - the screen notes, and a photo if something looks wrong.

Reading the results: the smoothness threshold is about 40 fps (concept page), on `slide`,
`queue`, `menu` and `list`, both idle and under `flac-load`. p95 shows jank that the mean hides.
The CSV fills the table below. Peak RSS (`max_rss_kib`) grows over the scenes of one command, so
for each command take its last, largest row. Then propose in `DECISIONS.md`:

- the SoC: RV1106 kept, or RK3566;
- the font strategy: pre-rendered glyphs if the 14 MB fit and run-time rasterization is
  slower or wrong, run-time rasterization otherwise.

### Board results

Measured on 2026-12-17 on the Pico Ultra W, binaries built from `e1ce3e9`. Two deviations from
the protocol above:

- The board ran the stock Luckfox Buildroot image (uClibc), not Ubuntu. The binaries ran
  through the glibc 2.36 loader and libraries of the build image, copied next to them.
- The audio load was `melosik --headless -o null` playing a FLAC from LMS: decoding paced at
  real time by the null output, as with `pv`, plus the network stream. The image has neither
  `flac` nor `pv`. The player cost about 10 % CPU, twice what the protocol assumed for `flac`.

Backend DRM, mode 720×720 at 48.9 Hz (30 MHz pixel clock, 812 × 756 total), so fps cannot
exceed about 49. `clock` draws no frame in 20 s, since its text changes once a minute.
Off-screen, a frame costs 14.7 ms on `slide`, 15.6 to 15.9 ms on `list` and 9.7 ms on
`grid`.

| Board | Backend | Font | Label | slide fps | slide p95 ms | list fps | list p95 ms | grid fps | clock CPU % | Peak RSS |
|---|---|---|---|---|---|---|---|---|---|---|
| Pico Ultra W | DRM | pre-rendered | idle | 49.3 | 20.50 | 48.5 | 26.64 | 50.2 | 0.0 | 16.5 MB |
| Pico Ultra W | DRM | run time | idle | 49.3 | 21.27 | 48.3 | 27.09 | 50.0 | 0.1 | 18.0 MB |
| Pico Ultra W | DRM | pre-rendered | flac-load | 48.5 | 26.48 | 44.9 | 31.17 | 49.5 | 0.0 | 16.4 MB |
| Pico Ultra W | DRM | run time | flac-load | 48.4 | 28.41 | 40.6 | 34.82 | 49.6 | 0.1 | 17.9 MB |

On screen: no tearing; small hitches while scrolling, idle and under load alike. `list`
saturates the core under load (system CPU 100 %). Decisions: RV1106 kept (D-26),
pre-rendered glyphs (D-27).

#### Change of track, 2026-12-25

Measured before the [display path](#display-path): through DRM, every frame drew the whole page.
Its figures are in [Display path, 2026-12-26](#display-path-2026-12-26).

These scenes only draw Now Playing. They leave out the model, the timers, the network and the art
thread of the app: read `change` as a minimum.

Pico Ultra W, board image of the project (Buildroot, glibc), app stopped, no audio load,
720×720, pre-rendered font, 320 frames. The same bench scenes were built on the code before and
after the next cover was prepared ahead, the background went through one opaque image and the page
was fed by smaller structs. "linuxfb" is `SLINT_BACKEND_LINUXFB=1`. Mean / p95 / max in ms:

| Scene | Before, DRM | After, DRM |
|---|---|---|
| `change` | 171.91 / 230.28 / 266.76 | 73.23 / 84.91 / 126.36 |
| `fade` | 216.42 / 230.36 / 232.63 | 80.90 / 85.88 / 95.32 |
| `tick` | 55.98 / 60.77 / 90.62 | 55.83 / 59.88 / 88.65 |
| `bars` | 58.11 / 62.09 / 86.35 | 57.87 / 62.29 / 87.63 |

| Scene | Before, off-screen | After, off-screen | After, linuxfb |
|---|---|---|---|
| `change` | 35.66 / 71.86 / 80.50 | 12.89 / 30.30 / 36.01 | 19.57 / 42.01 / 78.04 |
| `fade` | 69.16 / 75.72 / 142.59 | 19.75 / 29.80 / 35.50 | 30.62 / 41.65 / 67.46 |
| `tick` | 13.04 / 13.23 / 23.09 | 2.15 / 2.40 / 7.91 | 5.24 / 5.61 / 36.25 |
| `bars` | 5.25 / 5.67 / 6.57 | 5.17 / 5.48 / 10.10 | not run |

Peak RSS: 17.7 to 20.2 MiB before, 24.1 to 24.8 MiB after, about 26 MiB with linuxfb.

Page slides through DRM on the same image: `slide` 50.8 fps, `list` 50.8 fps, `grid` 50.9 fps
(19.7 ms per frame). Off-screen they cost 13.1, 14.7 and 8.5 ms per frame.

`tick`, the one-second update of the time and of the bar, changes 3 % of the page at most. It
costs about 56 ms through DRM and 2 ms off-screen, because the renderer draws the whole page in the
slow memory of the screen ([Display path](#display-path)).

The fbdev path keeps one frame in ordinary memory, redraws only what changed and copies the whole
frame. It shows what a partial redraw would give, without vertical sync.

Through DRM, the change divides the mean cost of a frame by 2.3 for `change` and by 2.7 for
`fade`. The limit of no frame above 30 ms is not reached while each frame draws the whole page.
With the display path, `change` takes 24.7 ms on average with a 95th percentile of 43.9 ms: the
limit is still not held for every frame. Off-screen, the p95 is about 30 ms.

#### Display path, 2026-12-26

Pico Ultra W, project image, 720×720 screen at 48.9 Hz, pre-rendered font. "Published" is Slint's
own path (`SLINT_KMS_NO_SHADOW_BUFFER=1`), "Display path" the one described in
[Display path](#display-path). The vertical sync keeps a frame from going below about 19.7 ms.

Both sides include the lighter change of title on a change of track, except the "Published"
figures of `fade`, `bars`, `slide` and `grid`, taken from the run of 2026-12-25, before it.

`melosik-bench`, mean / 95th percentile / max in ms per frame, and CPU of the process. `change` is
the change of track of the app, `uncover` the change from a title with a cover to one without
(20 s), `tick` the update of the elapsed time each second:

| Scene | Published | CPU | Display path | CPU |
|---|---|---|---|---|
| `change` | 73.33 / 85.05 / 122.59 | 98.6 % | 24.66 / 43.94 / 86.28 | 80.1 % |
| `uncover` | 71.70 / 85.95 / 114.39 | 98.6 % | 23.44 / 42.78 / 72.86 | 80.6 % |
| `fade` | 80.90 / 85.88 / 95.32 | not noted | 30.96 / 43.42 / 74.32 | 98.2 % |
| `tick` | 55.63 / 60.27 / 85.05 | 98.6 % | 19.70 / 19.96 / 84.10 | 19.5 % |
| `bars` | 57.87 / 62.29 / 87.63 | not noted | 19.71 / 19.72 / 78.25 | 37.5 % |
| `sheet` | 138.77 / 151.44 / 199.35 | not noted | 31.34 / 55.12 / 81.58 | 92.9 % |
| `slide` | 19.66 / 19.84 / 50.69 | 70.2 % | 19.88 / 21.09 / 51.28 | 98.0 % |
| `list` | 19.68 / 19.69 / 68.80 | 87.7 % | 20.22 / 20.40 / 78.52 | 98.1 % |
| `grid` | 19.64 / 19.89 / 50.62 | 45.0 % | 19.68 / 19.90 / 65.03 | 80.8 % |

Peak RSS: 24.7 to 25.3 MiB. `sheet` is 4.4 times faster but still misses its target of 40 fps with
a 95th percentile under 25 ms.

`slide`, `list` and `grid` redraw the whole page at every frame. The copy of the page (3.6 ms) and
the reading back in ordinary memory come on top: the CPU rises, the pace holds. With a dummy load
of about 30 % of the core, that of a playback, they lose: `slide` goes from 25.18 to 31.83 ms per
frame, `list` from 29.50 to 33.69 ms.

The app, slides through the menu and back, with injected touches: mean gap between frames, without
the first two gaps (the page is being built), then number of frames of the slide, press included.
"Loaded": a loop takes about half the core, more than playback does.

| Slide | Published | Display path | Published, loaded | Display path, loaded |
|---|---|---|---|---|
| Clock → Queue | 35.6 ms, 5.5 | 33.4 ms, 12.5 | 47.3 ms, 5 | 54.7 ms, 9.5 |
| Queue → Browse | 22.3 ms, 7.5 | 29.4 ms, 12.5 | 32.7 ms, 5 | 49.1 ms, 9 |
| Browse → Settings | 27.0 ms, 5.5 | 37.2 ms, 10 | 73.8 ms, 4 | 65.2 ms, 7 |
| Settings → Browse (back) | 80.9 ms, 7.5 | 40.2 ms, 10.5 | gaps above 150 ms | 65.9 ms, 8 |
| Alarms → Browse (back) | 73.8 ms, 8 | 36.1 ms, 11 | gaps above 150 ms | 60.1 ms, 9 |
| Queue → Now playing | 61.2 ms, 4 | 44.1 ms, 9 | gaps above 150 ms | 75.2 ms, 7 |
| Now playing → Clock | 64.2 ms, 4 | 43.0 ms, 9 | gaps above 150 ms | 68.9 ms, 7 |
| List scrolled | 19.1 ms | 19.9 ms | 28.8 ms | 20.2 ms |

A lower mean under "Published" (Queue → Browse, Browse → Settings) is not a smoother slide: it
shows fewer frames, because its first gaps, left out of the mean, are much longer (130 ms at the
start). The menu opens at 67 ms per frame on average, against more than 150 ms before.

The app, swipes between the Clock and Now playing during a playback (null output), with injected
touches. Frames per swipe, then mean and max time per frame:

| Swipe | Published | Display path |
|---|---|---|
| During the playback | 4 to 5, 67 to 76 ms, max 82 to 96 ms | 6 to 7, 38 to 44 ms, max 45 to 51 ms |
| 3.3 s after a change of track | not measured | 5 to 6, 41 to 48 ms, max 45 to 60 ms |
| 20 s after a change of track | not measured | 6, 41 to 45 ms, max 46 to 56 ms |

3.3 s after a change, the cover of the next track is being prepared: that hinders the swipe little.
In pause the values are close with the display path: 6 to 7 frames, 39 to 42 ms on average, max 43
to 56 ms. These frame counts come from another run and another script than those of the slides
above: do not compare them.

Drawing a page slide straight in the screen buffer was tried and dropped: it is worth it only for
flat pages, without a translucent part, and the slides of the app show more frames with the copy.

#### Reading the frames of the app

The app counts its own frames ([`log.metrics`](config.md#log)), with the finger on the glass and
the music playing. The bench above draws one scene at a time: these are the figures of the app.

From step 1 to step 4, the app lives in the SSH session: if the session drops, the app ends,
nothing starts it again and no alarm rings. Do not do this near the time of an alarm. If the
session drops or the trial is given up, do step 4 from a new session, or reboot.

1. On the board, over SSH, stop the app of the system and start it by hand:

   ```sh
   /etc/init.d/S99melosik stop
   NO_COLOR=1 melosik --config /etc/melosik/melosik.toml --metrics 2>/tmp/metrics.log
   ```

2. In a second session, `tail -f /tmp/metrics.log | grep melosik::metrics`: one line every 10 s.
3. Right after a line, repeat one movement about once a second, stop when the next line comes, and
   note that line. Leave the glass alone for one line before another movement.
4. Ctrl-C in the first session, or `kill` the number that `pidof melosik` gives if that session is
   lost. Once `pidof melosik` gives nothing, `/etc/init.d/S99melosik start`. Then `pidof melosik`
   gives one process and the Clock shows the next alarm.

| Movement | Read first |
|---|---|
| Clock ↔ Now playing, by swipes | `fps`, `fps_slowest` |
| Menu opened and closed | `fps`, `fps_slowest` |
| Menu → Browse and back | `fps`, `fps_slowest` |
| Menu → Settings and back | `fps`, `fps_slowest` |
| Power key of the menu, then a touch: the wake from the off view | `draw_max_ms`, then `fps` |
| Nothing touched, on the Clock, music paused | `frames` near 0, no `fps`; `cpu_percent` at rest |

- `fps` compares with the threshold of about 40 fps, and with the 48.9 Hz of the screen: at best
  one frame per refresh.
- On DRM, `wait_mean_ms` near 0 says that drawing takes all the time; a high value, that the
  display sets the pace. On `/dev/fb0` nothing waits for the display: it is always near 0 and says
  nothing about the drawing.
- A gap of 100 ms or more ends a run and is in no `fps`. The time a page takes to be built before
  its slide is not in `draw_max_ms` either when it is spent outside the drawing.
- A slide of fewer than six frames makes no run: `runs` below the number of movements means slides
  too poor to have a rate.

## To do

- Screens mocked up, not built: choosing the sound or the station (D14-C). Full theme preview:
  not mocked up.
- Strip layout for enclosure B: mockup round to open when the time comes.
- Night mode: the thresholds and the levels are starting values, to be set on the board.
- Volume step per knob notch: 2 points (`VOLUME_STEP` in `melosik-ui`), not given by the
  SPEC; to be confirmed or changed on the board with the real encoder.
