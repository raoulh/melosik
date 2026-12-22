# Alarm

The alarm is the function that must never fail. It is managed by LMS, as on the Squeezebox
Radio, and backed by a local alarm that sounds even without a server, without a network or
during a power cut. Task: SQ-8. The local alarm runs in the app (option A, D-22,
[architecture.md](architecture.md#player-and-controller)).

## Sources of truth

- LMS is authoritative for the list of alarms: time, days, source (playlist, radio,
  favorite), volume, activation. The UI reads and writes them through the server's alarm
  commands ([lms.md](lms.md)).
- The app keeps a local copy of these alarms in `alarms.toml` under `paths.data_dir` (data
  partition on the board), read from the server at each connection, every minute and at once
  after LMS accepts a change made from the Alarms screen (LMS sends no event for alarms), and
  saved only when it changes. The Alarms screen shows this copy, kept with each alarm's
  source URL so that an edit from the screen does not reset it, and with the URL's name
  (`station`), so that the screen names the source without LMS. LMS gives the name only in
  `alarm playlists` ([lms.md](lms.md#alarms)): the scheduler keeps the names of its copy
  when a sync brings none; a sync sends the alarms, then reads that list only for a URL
  still unnamed, within the read timeout, and sends only the `(URL, name)` pairs it found,
  which the scheduler applies to the current alarms of that URL; a URL the list does not hold is not looked
  up again until the app restarts or the server changes. A file without `station` reads as
  unnamed. The file also holds the last occurrence that rang, so that a restart never rings
  it twice.
- The local copy is replaced as a whole by the server's list: an alarm the server deleted or
  disabled never rings locally, and stops ringing if it was. Editing alarms without a server is
  not offered (SQ-16 decides the screens); there is no merge.
- A file the app cannot read is moved aside as `alarms.toml.bad` and logged at ERROR; a file
  written by a newer app (`version` higher than known) is left untouched, never overwritten,
  and the app runs without saved alarms until the server answers.

## Sequence at alarm time

The app rings every alarm of its local copy itself, whether or not the server rings it too;
the screen and the controls then offer Répéter and Arrêter (`UiUpdate::AlarmRinging`).

1. Server reachable: LMS triggers the alarm and the built-in player plays the chosen source.
2. The local alarm watches the player: if no server stream is heard `alarm.fallback_delay_s`
   (30 s) after the time, it plays the alarm sound. A stream at volume 0 is not heard.
3. Server or network unreachable at the time: the alarm sound starts at once.

No double sound: the local sound gives way as soon as a server stream plays, and starts again
if the stream then stays silent for `alarm.fallback_delay_s`. A ring nobody answers ends after
`alarm.ring_max_min` (60 min).

A stream that starts at most `alarm.fallback_delay_s` before the ring, or during it, is taken
for the server's own alarm. Only two things answer a ring:
- Répéter or Arrêter on Melosik;
- a stop or a pause the server commands while that stream plays: the alarm was answered on
  the server (another controller, the web page, its own timeout). A skip or a new play the
  server commands while it plays counts too, since it also arrives as a stop.

The server's alarm timeout (`alarmTimeoutSeconds`, 1 h by default) pauses the stream with
nobody there: it counts as an answer, since it is the user's own server setting and the alarm
was heard that long. When it is shorter than `alarm.ring_max_min`, it ends the ring first.

Any other silence rings on: an underrun, a stream that fails or stalls, a dropped connection,
the natural end of the alarm playlist, a stream at volume 0. The local sound starts after
`alarm.fallback_delay_s` and stops again as soon as the stream plays. When Melosik cannot tell
a server stop from the end of the playlist, it rings: a stop counts only if the player was
playing a stream that had not run dry at that moment. Pitfalls:
- the player state is sampled once a second, so a stream shorter than that may be missed;
- the server also sends a stop after the last track: it is not an answer, because the player
  has already drained its queue when it arrives;
- a stop that arrives while the output drains before a format change (at most the device
  buffer plus 100 ms, [audio.md](audio.md#track-boundaries-and-replay-gain)) is not counted
  as an answer either, since the queue is empty then: the local sound may still ring;
- a radio already playing before that window is not the server's alarm: when it stops, the
  local sound starts after the delay. One started inside the window and stopped from the
  server during the ring ends it, like the server alarm;
- in a server sync group, a stream error on another player of the group makes the server
  stop the whole group: Melosik takes that stop as an answer and does not cover it.

The alarm sound is `alarm.sound` (FLAC, WAV, AIFF or MP3, looped, cut to 10 s of 48 kHz stereo
or 5 s at 96 kHz, see below), or a two-beep sound generated by the app when the setting is
empty or the file cannot be used (a decoder that panics on it included) or does not load
within 5 s. It is played
by the built-in player's audio engine with a local source instead of the server stream
(D-17): there is no second process to compete with for the ALSA output. It plays at the
alarm's own volume (from the server's alarm, else `alarm.volume`), half a decibel per step
below 100, whatever the playback volume, with a 20 s ramp from silence. A sound at a rate
missing from `audio.rates` is converted when it is loaded, as a track would be
([audio.md](audio.md#rate-conversion)); the generated sound is made at the rate a 44.1 kHz
track is converted to. When the output refuses the sound's format, the generated sound is
played instead, at each rate of `audio.rates` in turn, then in a common format, skipping the
format just refused. A format the output offers in place of the one asked is tried first and
counts among these tries, so an output that offers a new one at each open is still given up
on until the next retry.

The sound stays in memory, kept as 32-bit samples: at most 960 000 samples at the rate it is
played at, 3.84 MB, that is 10 s of 48 kHz stereo or 5 s of 96 kHz stereo; the generated one
lasts 1 s, 384 KB at 48 kHz stereo. The decode buffer is sized from the duration the file
announces, capped at the same 960 000 samples. While a file is decoded the peak is about
twice the sound, plus a read buffer of at most 4 MiB. A sound to convert is first cut to what
fills the bound at the new rate (an 8 kHz mono file of 120 s keeps 20 s at 48 kHz); while it
is converted the decoded and the converted samples are both held, at most 7.7 MB.

Nothing on disk delays the sound: the state is written after the sound and the screen are
asked for, by a background writer that keeps only the latest state; a write that takes more
than 5 s is logged at WARN and still awaited; past 50 s it is logged at ERROR, since no alarm
change is saved behind it. At start the reads of `alarms.toml` and of the sound are bounded
to 5 s each, and the alarm task's heartbeat keeps moving while they run: past that, the app
runs with the built-in sound, or without saved alarms and without saving them until the next
start.

## "Réveil qui sonne" screen (SPEC D8-A)

- Black background, time at 200 px.
- At the top, Répéter (amber), with the duration and the resume time.
- At the bottom, Arrêter (white).
- Two large stacked blocks: a safe gesture when half awake.

## Physical controls

| Control | During an alarm | Outside an alarm |
|---|---|---|
| Snooze bar (top) | Répéter | to be defined (proposed: nothing, or toggle the night screen) |
| Standby button | Arrêter | standby or screen wake |
| Knob | alarm sound volume (not yet) | playback volume, click = pause |

Each control comes from the config (evdev or GPIO line, D-15); a control missing from the
config does not exist, and the touch screen remains the fallback. On a desktop, keyboard keys
replace them.

The snooze duration is `alarm.snooze_min` (9 min). Répéter rings again after it; Arrêter ends
the ring and a pending snooze until the next occurrence, without disabling the alarm. Both do
nothing outside a ring. Répéter and Arrêter are also sent to the server (`jivealarm`,
[lms.md](lms.md#alarms)) without waiting for its answer, so that it snoozes or stops its own
alarm; Arrêter during a snooze is sent too. The server's snooze preference is not read yet:
after a Répéter, the server rings again on its own duration, and the local alarm does not
cover that second ring.

When the player's `alarmsEnabled` pref on the server is 0, every alarm of the local copy is
disabled, and saved so.

## Time and RTC

- NTP when the network is there, RTC otherwise. The RTC must keep time during power cuts: the
  3S UPS module powers the board on battery; exact source of the RTC to be confirmed
  ([system.md](system.md)).
- The RTC and the standby exit by RTC alarm are declared in the config (D-15). Board values:
  SQ-17.
- Without an alarm RTC in the config, on a desktop for example, the local alarm sounds only if
  the app is running: it does not wake the machine from sleep.
- The alarm logic is checked every second against the system time, in the system time zone
  (`TZ`, `/etc/localtime`). The zone is read again every minute, and the time zone library
  caches it for a few minutes: a new zone takes effect within about five minutes, and the
  next alarm and the RTC wake move with it. Without a zone the alarm keeps the last one (UTC
  at start), logs an ERROR at each change of that state and publishes it in its status
  (`zone_missing`), which the UI will show; nothing reads it yet. The image must carry the
  zone files: no database is bundled.
- A time change (NTP correcting, daylight saving switch) is picked up at the next check. On a
  daylight saving day an alarm rings once at its local time; an alarm in the skipped hour
  rings an hour later, at 03:30 for 02:30 (RFC 5545); in the repeated hour, the first time
  only.
- The server and the device may be in different time zones: the alarm times are local to the
  device.
- When the app starts or the clock jumps forward, an alarm missed by less than
  `alarm.catch_up_max_min` (10 min) still rings, at most once; a clock set back never rings an
  occurrence again. A one-shot alarm caught up locally stays enabled on the server.
- A last ring saved more than a day ahead of the clock (a clock that was once wrong) is
  forgotten with a WARN, so that it does not hold the next occurrences back.
- With `rtc.wake`, the RTC is armed with the next due time (alarm or snooze) at start and at
  each change; a refused wake is logged and tried again a minute later. Without an RTC or with
  `rtc.wake = false`, a WARN at start says that alarms ring only while the app runs.

## Battery

- The INA219 gauge of the UPS module says whether the device is on battery and what remains.
  The UI can show it; the local alarm keeps working. Without a gauge in the config, no
  indicator.
- On battery, proposed: reduced backlight, Wi-Fi kept to try the LMS alarm.
- Low battery before an alarm: the local alarm sound keeps priority over everything else.

## Screen during the night

Night mode on a #000 background (amber, dimmed white or dark red), switched by the light
sensor, or by the time without a sensor. At alarm time, the screen returns to full brightness
on the alarm screen.

## Still to design

- Fallback alarm sound screen without a server, deleting an alarm, choosing the sound: not
  mocked up (SQ-16).
- Amber Répéter key on the dark red night theme: keep or tint.

## Tests

- In CI: alarm logic with a simulated clock (time change, daylight saving, alarm missed at
  reboot, server list changes), the app's alarm task on a paused clock with a fake engine and
  a fake RTC, the alarm sound mixed by the engine at its own volume with the playback volume
  at zero.
- On the board: protocol below, run by the human.

## On-board validation

1. Normal LMS alarm: the chosen source plays, the alarm screen shows.
2. Server stopped before the time: the embedded alarm sound starts on time.
3. Network cut: same.
4. Mains unplugged during the night: the alarm sound starts on battery.
5. Snooze and Arrêter during the alarm sound, and during the server's alarm.
6. App restart just before the time: the alarm is not lost.

The full protocol, with the daylight saving, power cut and memory checks, goes with the task.
