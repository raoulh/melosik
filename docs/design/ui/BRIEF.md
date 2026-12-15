# Brief: Melosik radio alarm clock UI

## Goal
Touch interface of a network radio alarm clock, successor to the Squeezebox Radio, client of
Lyrion Music Server (LMS). Sits on a bedside table or in a kitchen. It must feel like a 2026
device: plain, readable, smooth.

## Users and situations
- In bed, at 50 cm, sometimes in the dark and half awake: read the time, stop or snooze an
  alarm, start a favorite radio.
- Standing, at 1 or 2 m: read the time and the current title at a glance.
- One hand, whole finger, no stylus.

## Screen and physical controls
- 4″ square screen, 720×720 px, about 255 ppi, capacitive touch. Mockups in a 720×720 CSS px
  frame, at scale 1.
- Minimum touch target: 88 px (9 mm). Body text: 28 px minimum. The skill's default 44 px does
  not apply at this density.
- Knob: volume, click = pause. Standby button. Snooze bar on top. The screen therefore needs no
  permanent volume slider, only visual feedback when the knob turns.

## Screens
1. Clock / standby: time, date, next alarm, current title if playing. Very dark night mode
   driven by the light sensor.
2. Now playing: cover art, title, artist, album, progress, previous / play / next, access to
   the queue and the menu.
3. Queue.
4. Browse: menus provided by LMS (library, radios, favorites, services), long lists with
   cover art.
5. Alarms: list, enabling, editing the time and days.
6. Settings: network, server, brightness, update.
7. Ringing alarm: stop, snooze.

## Priority journeys
- See the time → see what is playing → pause.
- Start a favorite in three touches at most from the clock.
- Set an alarm for tomorrow.

## Style
Reference: `ref/style-reference-800x480.png` (now playing screen in landscape). To keep:
- full-screen background taken from the cover art, blurred and darkened, with a light vignette;
- sharp cover art with a drop shadow;
- white text, thin weight for artist and album, heavier for the title, centered;
- solid white pictograms, play button in a translucent disc;
- waveform-shaped progress bar, falling back to a simple bar (LMS does not provide the
  waveform by default).
To adapt: the reference is 800×480 landscape, the screen is square.

There is no existing project theme: the kit is to be derived from this reference. Font to be
chosen, under a free license; the mockups use a local font stack, with no network
dependency.

## Rendering constraints
Software rendering on a Cortex-A7 without a GPU (Slint or LVGL under Linux). Consequences for
the design:
- the background blur is computed once per track, never live;
- no translucent or blurred panel that moves (no animated frosted glass);
- during a movement, only opaque surfaces that slide;
- no animated zoom or rotation of the cover art;
- animations allowed: sliding of whole pages, short fades, small areas.
The mockups may use `filter: blur()` to simulate the precomputed background, but no variant
may depend on a live blur.

## Other constraints
- French and English; labels 30% longer must hold.
- Long titles: two lines then truncation, no permanent automatic scrolling.
- AA contrast on the blurred background, whatever the cover art (light or dark).
- Missing cover art: state provided.
