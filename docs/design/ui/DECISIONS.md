# Decisions

No direction round: the style is fixed by the brief's reference.

## Round 1 feedback (copied as is)
```
## Melosik feedback — round 1
- D1 (Now playing on a square): B
- D2 (Navigation between clock, now playing, queue, browse): C
- D3 (Clock / standby): B — The time must be large and centered, not left-aligned, same for the date
- D4 (Browse): C
```

## Round 2 feedback (copied as is)
```
## Melosik feedback — round 2
- D5 (Track progress): A — A and if not possible B as a fallback. We'll look at the technical side later
- D6 (Visual volume feedback): A (replaced by V1-B, round 9)
- D9 (Night mode): All 3 are ok. It will be configurable.
- D10 (Font): The preview is the same in my browser, I have the same fonts twice, replaced by my browser.
- Q1 (Favorite in 3 touches from the clock): that's ok
```

## Locked
- D0 Style: blurred background taken from the cover art, white text, solid pictograms, per
  `ref/style-reference-800x480.png`. Reason: requested by the user.
- D0b Format: square 720×720 screen. Reason: user's choice.
- D1 B: cover art on the left, texts on the right, texts centered in the column (R2). Reason: user's choice.
- D2 C: full-screen menu. Reason: user's choice (R1).
- D3 B: time + two cards; time AND date large, centered. Reason: requested by the user.
- D4 C: list (level 1) then cover art grid (level 2). Reason: user's choice (R1).
- D5 A: progress as a waveform. Fallback B (simple bar with a cursor) if the waveform is
  technically impossible; both states are in current.html. Reason: user's choice (R2).
- D6 A: volume feedback as an opaque banner at the bottom. Reason: user's choice (R2). (replaced by V1-B, round 9)
- D9: the 3 night colors (amber, dimmed white, dark red) are delivered as themes selectable in
  the settings. Reason: "all 3 are ok, it will be configurable" (R2).

## Rejected
- R1 (reason not given): D1 A, D1 C, D2 A, D2 B, D3 A, D3 C, D4 A, D4 B.

## Round 3 feedback (copied as is)
D10: C; D7: B; D8: A; Q1: C

## Locked (R3)
- D10-C Cantarell (the kit's default font). Reason not given.
- D7-B ▲▼ buttons with long press for editing the time; days as 88 px pills. Reason not given.
- D8-A two stacked blocks: amber Répéter (Repeat) on top, white Arrêter (Stop) at the bottom.
  Reason not given.
- Q1-C nothing more: launching a favorite takes 4 touches (menu, Parcourir, Favoris, radio).
  The brief's "three touches at most" constraint is lifted by the human.

## Rejected (R3)
- D10 A Titillium Web, B Red Hat Display. D7 A wheels, C numeric keypad. D8 B touch/swipe, C two discs.
- Q1 A Favoris card on the clock, B Favoris line in the menu. No reason given.

## Round 4 feedback (copied as is)
```
## Retour Melosik UI — round 4
- D11 (No server found at start-up (discovery bounded)) : melange de C et de B
- D12 (Ringing screen when the fallback sound plays) : A
- D13 (Deleting an alarm: entry point) : C
- D14 (Choosing the sound or station of an alarm) : C — il manmque aussi le reglage du volume du reveil en plus de la source, comme sur les Squeezebox
```

## Locked (R4)
- D12-A the ringing screen says "Built-in sound" in its header when the fallback sound plays.
  Reason not given.
- D13-C swipe a row of the Alarms list to reveal a trash tile; no delete control in the editor.
  Reason not given.
- D14-C the source of an alarm is picked in the Browse hierarchy, in selection mode. Reason not given.
  The human adds that the alarm volume is missing next to the source, as on the Squeezebox:
  carried to round 5 as D15.

## Rejected (R4)
- D12 B banner card above Snooze, C second header line. No reason given.
- D13 A trash icon in the editor header, B delete button at the bottom of the editor. No reason given.
- D14 A full-screen flat list with radio buttons, B overlay list of favorites plus Browse.
  No reason given.

## Open (R4)
- D11 (no server found at start-up): "a mix of C and B", not precise enough to lock.
  Round 5 proposes mixes, each saying what it takes from B (clock kept, search restarted with a
  countdown, access to Settings) and from C (status screen, two action rows).

## Postponed to round 6
- Task point 5: full preview of the night theme (all screens in the three night colors).

## Open (final)
- Question left unanswered: the amber Répéter key (#f0a030) of D8-A when the night theme is
  dark red. Not decided; rendering kept as mocked up, carried into SPEC.md as an open question. Put to the human in round 5, point Q1.

## Fixes after the final
- kit.css: `--shade` .5 to .6 and `--fg-dim` .86 to .92. Reason: AA on white cover art (`.art-w`), worst case.
  Pixel-by-pixel measurement (title 36 / artist 32 / dim 28): before 4.54 / 4.00 / 3.42; after 6.4 / 5.7 / 5.16.
  Colored: dim 11.8; dark: 17.4. No locked choice touched.
- current.html screen 3: "Pas de réseau" (No network) banner reduced from 136 to 78 px (top 316), between the date and
  the cards (y 400); they do not move. Same banners on screens 21 and 46: in the capture, nothing useful is covered
  (screen 46: bites into the bottom margin of the 3rd row, text intact).

## Extra points
- None.

## Round 5 feedback (copied as is)

## Retour Melosik UI — round 5
- D11 (No server found at start-up: mix of B and C) : A
- D15 (Alarm volume in the editor, next to the source) : C
- Q1 (Amber Snooze key on the dark red night theme) : A
- Q5 (Language choice) : A

## Locked (R5)

- D11-A: no server found at start-up: large clock, banner, two action rows ("Search again",
  "Enter a server").
- D15-C: the alarm editor has a volume row next to the source; it opens a full-screen "Alarm
  volume" with a "Use default" switch. Settings opens the same screen without the switch.
- Q1-A (amber Snooze key): it stays amber in every theme, night themes included.
- Q5-A: language is chosen on a list screen with radio buttons.
- The "Long press: fast scroll" hint leaves the alarm editor: the Volume row takes its place. The
  application still shows it; to be removed from the code.

## Rejected (R5)

No reason was given.

- D11-B: status screen with a small clock.
- D15-A (row with − and +) and D15-B (row with a slider).
- Q1-B: Snooze key tinted by the theme.
- Q5-B: two pills in the settings row.

The open points D11, D15, amber Snooze and language choice are closed. The full preview of
the night themes stays postponed to round 6.

## Round 6 feedback (copied as is)

```
## Retour Melosik UI — round 6
- K1 (Clavier à l’écran) : C
- S1 (Serveur LMS) : A
- N1 (Nom du lecteur) : A
- W1 (Wi-Fi) : A — Le menu ne doit pas s'appeler "Wifi" si il y a le reseau ethernet aussi affiché dedans. On peut faire plutot "Network" a la place.
- T1 (Aperçu du thème de nuit) : B
- R1 (Rouge sombre) : B
```

## Locked (R6)

- K1-C: on-screen keyboard of six rows of five 140×88 keys, QWERTY in English and AZERTY in
  French, pages "123" and "#+=", numeric pad for an address with "abc" for a host name. No
  reason was given.
- S1-A: LMS server as a single list ("Automatic search", servers found, "Enter an address"). No
  reason was given.
- N1-A: the "Player" row opens the keyboard on the current name; no list of rooms. No reason
  was given.
- W1-A with one change: the screen is called "Network" (French "Réseau"), not "Wi-Fi", because
  it also lists the wired network. "Wi-Fi" is kept where the radio itself is meant.
- T1-B: a theme of the list opens a full-screen preview; nothing changes before "Use this
  theme". No reason was given.
- R1-B: the dark red is #b81c1c (3.22:1 on black) instead of #a01818. No reason was given.

## Rejected (R6)

No reason was given.

- K1-A: letters chosen in two steps, by groups.
- K1-B: AZERTY in two halves.
- S1-B: Automatic / Manual switch.
- N1-B: suggested room names.
- W1-B: connection card.
- T1-A: trial of the theme, to confirm within 30 s.
- R1-A: keep #a01818.
- R1-C: #e52b2b.

The full preview of the night themes and the colour of the dark red, open since the final
round, are closed. How the dark red reads in the dark on the real screen is not yet judged.

## Round 7 feedback (copied as is)

```
## Retour Melosik UI — round 7
- M1 (Forme du sous-menu) : B
- M2 (Comment on sait que le menu existe) : B
- M2b (Confirmation de « Add to End ») : A
- M3 (Où le menu s'applique) : B
- F1 (Déplacer et retirer dans la file) : C
- F2 (Vider la file et l'enregistrer) : A
- P (Touches enfoncées (information)) : Il faudra aussi des changements d'etat appuyé pour les boutons "back" next play, etc...
```

## Locked (R7)

No reason was given for any choice.

- M1-B: the menu of an item is a bottom sheet with three big keys (Play, Play Next, Add to
  End), then the other entries of LMS as rows.
- M2-B: a "⋯" key on every list and queue row, long press everywhere; the grid has the long
  press alone.
- M2b-A: after adding, an opaque banner at the bottom for 2 s.
- M3-B: the menu applies to Browse, to the queue and to the cover or title of Now playing; not
  to the choice of an alarm source.
- F1-C: a track is moved by "Move" in its menu then a tap on the new place, and removed by a
  swipe left or from the menu.
- F2-A: "Save as playlist" and "Clear queue" behind "⋯" in the queue header; clearing is
  confirmed.
- P: every key has a pressed state, Back and the transport keys included. Asked by the human;
  it was shown for information, with no variant.

## Rejected (R7)

No reason was given.

- M1-A: full page.
- M1-C: bubble over the row.
- M2-A: long press alone.
- M2-C: long press and a hint.
- M2b-B: check mark on the row.
- M3-A: lists only.
- M3-C: lists and a key on Now playing.
- F1-A: drag handle and swipe.
- F1-B: "Edit" mode.
- F2-B: two keys at the bottom.
- F2-C: behind "⋯", undo instead of a confirmation.

The points of round 7 are closed. The dashed frames of the places a moved track can go were not
a point of the round; the human confirmed them afterwards (D-48).

## Round 8 feedback (copied as is)

```
## Retour Melosik UI — round 8
- Z1 (Arrêter pendant un « Répéter », de jour) : B
- Z2 (La même chose la nuit, dans les trois thèmes) : C
- S1 (« Playlist en cours » dans « Choisir une source ») : B
- S2 (La source actuelle visible à l’accueil de « Choisir une source ») : A
- A1 (Réveils d’un serveur absent) : A
```

## Locked (R8)

No reason was given for any choice.

- Z1-B: during a snooze the Clock shows "Rings at 06:54 · in 8 min", and a white Stop block held
  1 s takes the place of the two cards.
- Z2-C: at night the first touch keeps the night theme and shows a large Stop key for 5 s; a
  second touch on it stops the alarm.
- S1-B: "Current playlist" is the second row of "Pick a source", below the built-in sound.
- S2-A: the current source is marked on its category row (filled dot and source name).
- A1-A: alarms of an absent server show a banner with "Choose a server"; the alarms and the add
  key are greyed.

## Rejected (R8)

No reason was given.

- Z1-A: snooze card instead of "Next alarm".
- Z1-C: top bar on the Clock and "Now playing", two touches.
- Z2-A: key visible at once, held.
- Z2-B: one touch, then the day screen.
- S1-A: first row, above the built-in sound (the round's recommendation).
- S1-C: two large tiles at the top.
- S2-B: "Current: ..." mention with a check.
- S2-C: name in the header, dot on the row (its form is used when the category is unknown).
- A1-B: mention on each alarm and a "Use Bureau" key.
- A1-C: discreet list, explanation on touch.

The points of round 8 are closed.

## Round 9 feedback (copied as is)

```
## Retour Melosik UI — round 9
- V1 (Forme et place de la surcouche de volume) : B
- P1 (Place du repeat et du shuffle) : A — On ajoute aussi sur la vue Queue comme B, car c'est bien pratique.
- L1 (Lire une liste entière) : J'aime bien le A pour le design de l'item "tout lire", mais j'aime aussi le C avec les details de l'album, pochette et le nombre de titre etc... Il manque sur C le bouton "ajouter a la fin" qui est tres pratique
- R1 (Parcours de la recherche) : B
```

## Locked (R9)

- V1-B: volume banner at the top, replaces D6-A.
- P1-A: playback pill and "Playback" sheet, with the two queue keys taken from P1-B ("bien pratique").
- R1-B: search with the last five searches and results by category.
- L1 (read a whole list): a mix was asked; settled in round 10 (L1-A).

## Rejected (R9)

- V1-A: volume column on the left side.
- V1-C: volume band on the waveform.
- P1-B as the only place: not chosen; its queue keys are kept.
- P1-C: capsule with the transport keys; two more buttons next to previous and next.
- R1-A, R1-C: not chosen, no reason given.

## Round 10 feedback (copied as is)

```
## Retour Melosik UI — round 10
- L1 (En-tête d’une liste ouverte) : A
```

## Locked (R10)

- L1-A: an opened list that can be read whole starts with a header (cover, name, track count, duration) and a row "Play all", shuffle, add to end.

## Rejected (R10)

- L1-B: not chosen. Reason not given.

## Round 11 feedback (copied as is)

```
## Retour Melosik UI — round 11
- G1 (Organisation de Réglages) : A
- E1 (Écran et lumière) : A
- N1 (Comment présenter quand le thème de nuit s’affiche ?) : A
- V1 (Comment éteindre et rallumer depuis l’écran, et montrer que c’est éteint ?) : aucune — La clock s'agrandie, le next alarm devient plus petit tout en bas. le bouton menu disparait. un tap sur l'ecran allume sur la vue clock normale. Apres timeout sans lecture on revient sur la vue eteinte. Un reglage dans settings permettra de choisir la durée avant que ca passe en off si pas en lecture.
- D1 (Comment régler la date, l’heure et le fuseau horaire ?) : A
- A1 (Que montre l’écran « À propos » ?) : B
```

## Locked (R11)

- G1-A: Settings is one scrolling list, grouped under titles; every setting is one touch away. Reason not given.
- E1-A: brightness is set with two sliders, day and night, on one page. Reason not given.
- N1-A: the Night page holds everything on one screen: what happens now, the choices, the hours. Reason not given.
- V1, the human's own design: turning off makes the clock bigger, the next alarm smaller at the very bottom, and removes the menu key. A touch turns the player on and shows the normal Clock. After a time without playback the player returns to the off view; that time is set in Settings.
- D1-A: the time zone is picked by region then city, without a keyboard. Reason not given.
- A1-B: About is one screen without scrolling; the rest of the network details and the licences are one touch away. Reason not given.

## Rejected (R11)

- G1-B (five groups, each with its page), G1-C (common settings first, the rest grouped): not chosen. Reason not given.
- E1-B (a list, then one screen per level), E1-C (minus and plus keys): not chosen. Reason not given.
- N1-B (24-hour timeline), N1-C (a sentence): not chosen. Reason not given.
- V1-A, V1-B: both refused ("aucune"), replaced by the human's design.
- D1-B (search with the keyboard): not chosen. Reason not given.
- A1-A (one scrolling page): not chosen. Reason not given.

## Round 13 feedback (copied as is)

```
## Retour Melosik UI — round 13
- B1 (Place et forme de l'indicateur de batterie) : B pour la vue Horloge, mais sur les autres vues si on est pas en mode secteur on affiche l'Icône seule dans le coin sur toutes les autres pages
- Q1 (Pourcentage ou niveaux ?) : configurable % ou barre, avec une option dans settings
- Q2 (Toujours visible ou seulement sur batterie ?) : B
- Q3 (À partir de quand « faible » ?) : A
- Q4 (Et la luminosité sur batterie ?) : C
```

## Locked (R13)

- B1, mixed: on the Clock, icon and word (variant B); on every other page, when the device is not on mains, the icon alone in the corner.
- Q1: percentage or bar, chosen with a setting.
- Q2-B: the indicator shows on battery only.
- Q3-A: low starts at 20 %.
- Q4-C: the light goes down only when the battery is low.

## Rejected (R13)

- B1-A (the icon alone in the corner of every page, the Clock included): not chosen for the Clock.
- Q1, one form only: the human wants both, as a setting.
- Q2-A (always shown), Q2-C (shown on battery and while charging): not chosen.
- Q3-B (10 %), Q3-C (30 %): not chosen.
- Q4-A (no change on battery), Q4-B (dimmed as soon as on battery): not chosen.

## Locked (R14)

The human chose A on every point ([feedback-14.md](feedback-14.md)).

- V2-A: a turn-off key at the top left of the menu, opposite the close key. A seventh "Turn off"
  row (V2-B) was rejected.
- With V2: waking by touch moves the clock to the normal Clock, the rest slides and fades in
  ("it brings some dynamism"). Judged in round 16 (E1-A).
- S1-A: "Turn off when idle" is a page of choices, "5 minutes" at start; five boxes on one line
  (S1-B) rejected. When the device turns off by itself, the LMS power state is updated.
- B2-A: the bar is the battery icon itself, one to three segments, and the percentage goes in
  steps of 10; a gauge under the word (B2-B) rejected.
- G2-A: "Battery level" in the "Screen" group of Settings; the "Device" group (G2-B) rejected.

## Round 16 feedback

Copied as is in [feedback-16.md](feedback-16.md).

## Locked (R16)

- E1-A: animation between the Off screen and the Clock. 400 ms at wake-up, the time slides and
  shrinks through three embedded in-between sizes (230, 220, 210), the cards rise while fading
  in; reverse in 250 ms. Cost not measured on the board.

## Rejected (R16)

- E1-B (one jump from 240 to 200 px at mid-course, no extra glyph size): not chosen, no reason
  given.

## Round 15 feedback

Copied as is in [feedback-15.md](feedback-15.md).

## Locked (R15)

- H1-A: wide day clock.
- H2-A: wide ringing alarm.
- H3-A: while a snooze is pending, the time is centred and the Stop block stays at the bottom over the full width, where Stop was during the ringing.
- L1-A, L2-A: wide Now Playing and volume overlay.
- F1-A: wide queue.
- P1-A, P2-A, P3-A: wide list, grid and opened album.
- W-menu-A: the layout is kept, the drawing is to be revised: "not great with only 6 items, bigger icons may be needed to give the content volume" (round 17).
- W-sheet-A, W-keys-A, W-alarms-A, W-alarm-A, W-source-A, W-settings-A, W-bright-A: wide bottom sheet, name and search keyboard pages, alarm list, alarm editor, source list, Settings list (G1-A grouped) and a Settings sub-page.

## Rejected (R15)

- H3-B: two-line snooze text and a 324×220 Stop block in the cards column. Not chosen: the target is smaller and moves compared with the ringing screen.

## Round 17 feedback

Copied as is in [feedback-17.md](feedback-17.md).

## Locked (R17)

- W-menu: C (two live tiles: time, now playing). The human wants the 720×720 menu redrawn close
  to C (round 18).

## Rejected (R17)

- W-menu A (six tiles) and B (side icons): C preferred.
- Leaving the square menu as it is: refused by the human's remark.

## Round 18 feedback

Copied as is in [feedback-18.md](feedback-18.md).

## Locked (R18)

- M-menu: A, the square menu has the layout of the wide menu C: time and now playing as two
  tiles side by side, then Queue, Browse, Alarms and Settings in two rows of two. It replaces
  the six rows of D2-C.
- Menu cover: 160 units on every format, wide menu included (220 in round 17).

## Rejected (R18)

- M-menu B (now playing over the full width, time band, four destinations in one row): not
  chosen, no reason given.

## The wide form starts at 16:10 (2026-12-29)

- The wide layout goes from 16:10 to 16:9, 1280×800 and 1920×1200 included. 3:2 and 4:3 screens show
  the centred square. It used to start at 4:3.
- Reason: at 4:3 the width is 960 units. The label of a row in the menu of an item has 60 of them,
  and the right column of Now playing 288, for a row of keys of 384.

## Round 19 feedback

Copied as is in [feedback-19.md](feedback-19.md). It draws the two pages the wide layout lacked.

## Locked (R19)

- T: A, Night theme on a wide screen is the list of the square page stretched over the width, then
  the full-screen preview of the theme touched.
- V: A, Alarm volume on a wide screen is one stretched column, as Brightness: the default volume and
  the volume of one alarm.

## Rejected (R19)

- The other forms of T and V: not chosen, no reason given.

## Round 20 feedback

Copied as is in [feedback-20.md](feedback-20.md). It draws the application on a 1280×400 strip.

## Locked (R20)

- B1: A, zones side by side: the Clock with two cards, lists on two columns, the ringing alarm with
  the time on the left and its two keys on the right.
- B2: A, the difficult pages as drawn in that form.
- B3: A, the queue stays in sight beside the track on Now playing.
- The unit of the strip is 0.1 mm on a 7.84" panel (190.08 × 59.40 mm), not height / 720: with the
  unit of the wide layout a key of 88 units would be 7.3 mm wide, it is 8.8 mm here.

## Rejected (R20)

- The other forms of B1, B2 and B3: not chosen, no reason given.

## The click of the knob plays and pauses (2026-12-29)

- A click is a touch of the play/pause key, on every page. The click that lights the screen does only
  that. From the ring of an alarm to its end, snooze included, a click does nothing: it must not stop
  an alarm by mistake.
