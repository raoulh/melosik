# SPEC — Melosik (720×720 radio alarm clock, LMS/Lyrion client)

Visual reference: `current.html` (60 screens, openable via `file://`), `kit/kit.css` (tokens and components).
Square 720×720 screen at scale 1, touch, no GPU. All on-screen labels are French, as in `current.html`;
they are quoted as is below, with a gloss in parentheses on first use.

## 1. Locked decisions
| Point | Choice | Reason |
|---|---|---|
| D0 | Blurred cover art background, white text | Consistent with reference R2 |
| D0b | 720×720 | Target screen |
| D1-B | Now playing: cover art on the left, title/artist/album on the right, waveform, 3 buttons | Cover art readable without animated zoom |
| D2-C | Full-screen menu (6 entries) | 100 px targets, a single opaque surface |
| D3-B | Centered clock, two cards (alarm, playback) | Readable from afar |
| D4-C | Browse: list or grid, toggle in the header | Both uses, a single gesture |
| D5-A | Playback waveform (fallback D5-B simple bar) | Precomputed waveform; bar if unavailable or disabled |
| D6-A | Volume: opaque banner at the bottom | No moving translucent panel |
| D7-B | Alarm editing: ▲▼ hour/minute, long press = fast scroll, days as 88 px pills | No animated wheel |
| D8-A | Ringing alarm: Répéter (Repeat, amber) above, Arrêter (Stop, white) below | Big stacked blocks, safe gesture when half awake |
| D9 | Three night themes on #000: amber #b8741a, dimmed white #8a8a8a, dark red #a01818 | Chosen in settings, preview included |
| D10-C | Cantarell font | Human's choice |
| Q1-C | Nothing more on the home screen | See constraint below |

Constraint lifted: the brief limited to three touches; the human lifted it. Q1-C leaves 4 touches (menu, Parcourir, Favoris, radio).

## 2. Screens (sections of current.html)
Screen names are the French section names of the mockup.
- Horloge (clock) (10): day, no alarm or playback, LMS unreachable, network down (banner), 3 nights, night without alarm, EN, +30%.
- Lecture (now playing) (14): waveform, bar fallback, volume, light cover art `.art-w`, dark `.art-k`, long texts, missing cover art, loading, nothing playing, LMS unreachable, network down, error banner, EN.
- Menu (3), File d'attente (queue) (5), Parcourir (browse) (11), Réveils (alarms) (9, including D7-B editing), Réveil qui sonne (ringing alarm) (3), Réglages (settings) (6, including night theme choice).
Navigation: menu from every header (`hdr-l`), back `<` on the left, contextual action on the right (`hdr-r`).

## 3. Kit and tokens (`kit/kit.css`)
- Targets: `--touch` 88 px; rows `.row.m` 100 px, `.row.l` 120 px.
- Text: body 28 px, artist 32 px, title 36 px, clock 200 px. Cantarell.
- Spacing `--gap` 24 px; radius 20 px.
- Background: blurred cover art, `--shade` .6, `--vignette` .55, `--base` #1a1214. Cards `--card` rgba(0,0,0,.30) or `--card-solid` #1f1618.
- Text `--fg` #fff, `--fg-dim` white .92, `--line` white .18, `--disc` white .16.
- Components: `.pl-*` (now playing), `.ck-*` and `.card` (clock), `.row`, `.sw`/`.swt` (switch), `.sel` (radio), `.day` (day pill), `.btn`, `.banner`, `.state`, `.spin`, `.skel`, `.ovl`, covers `.art-a..f`, `.art-w`, `.art-k`, `.art-none`/`.cover.none`.
- Icons: solid SVG sprite `<use href="#i-...">`, including stop, moon, plus, warn.

## 4. States and behaviors
- Loading: `.skel` skeletons + `.spin`, never an empty screen. Empty: icon, title, action ("Ajouter un réveil", Add an alarm). Server error: full-screen `.state` with "Réessayer" (Retry); on an already filled screen, opaque banner at the bottom. Network down: banner, content kept.
- Long texts: title 2 lines then ellipsis; never permanent automatic scrolling. Missing cover art: `.cover.none` square with a note.
- Long press ▲▼: fast scroll (hint shown under the days).
- Ringing alarm: black background, time 200 px, amber Répéter (duration and resume time), white Arrêter.
- Night: #000, time + date + next alarm only, color of the chosen theme.

## 5. Rendering rules without a GPU
- Background blur precomputed once per track (static image), never recomputed during animation.
- No moving translucent panel; only opaque surfaces slide.
- No animated zoom or rotation of the cover art.
- Allowed: whole-page slide, short fades, small areas.
- Waveform: fallback D5-B (solid bar) if data is missing or the setting is off.

## 6. Measured contrast (headless Chrome, pixel by pixel, worst pixel of each text's rectangle)
Background rendered without text, WCAG ratio with the real text. Thresholds: 4.5:1 normal text, 3:1 large text (28 px and up = large).
| Cover art | Title 36 | Artist 32 | Album/dim 28 | Time 28 |
|---|---|---|---|---|
| White `.art-w` (worst case), after correction | 6.4 | 5.7 | 5.16 | 8.0 |
| White, before correction (shade .5, dim .86) | 4.54 | 4.00 | 3.42 | not read |
| Dark `.art-k` (before correction) | >= 15 | >= 15 | >= 15 | >= 15 (20.6 in pure white) |
| Colored `.art-a`, after correction | 14.4 | 13.7 | 11.8 | 15.6 |
Correction applied: `--shade` .5 to .6 and `--fg-dim` .86 to .92. Dim remeasured at .92 on the white cover art: 5.16 (4.75 with .86, previous value). Dark: 17.4; colored: 11.8.
Not measured: text on the other screens (lists, grids: backgrounds darkened the same way), night themes (text on #000).

## 7. Checks
Done: 60 screens at 720×720 with no overflow, no target under 88 px, no text under 28 px (headless DOM check); the only intended exception is the 2-line clamp of long texts; labels +30% and EN on the main screens; one capture looked at per section.
Not done: rendering on the Cortex-A7 target, real Slint/LVGL fonts (Cantarell to be embedded), real LMS data, animation performance.

## 8. Open questions
1. Amber Répéter #f0a030 on the dark red night theme: not decided, the rendering stays as mocked up (bright amber on the ringing screen whatever the theme). To be decided: keep it, or tint the button per theme.
2. Alarm when LMS or the network is unreachable at the time: local fallback sound? Not mocked up.
3. Deleting an alarm, choosing the sound or the station: not mocked up.
4. Queue and Settings: built with the locked components, no variants.
5. Full theme preview and language choice screens: not mocked up.
6. Extra points listed in DECISIONS.md.
