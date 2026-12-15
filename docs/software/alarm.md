# Alarm

The alarm is the function that must never fail. It is managed by LMS, as on the Squeezebox
Radio, and backed by a local alarm that sounds even without a server, without a network or
during a power cut. Task: SQ-8. SQ-1 proposes option A, the local alarm in the app, awaiting the human's
answer ([architecture.md](architecture.md#player-and-controller)).

## Sources of truth

- LMS is authoritative for the list of alarms: time, days, source (playlist, radio,
  favorite), volume, activation. The UI reads and writes them through the server's alarm
  commands ([lms.md](lms.md)).
- The app keeps a local copy of these alarms in its changeable settings (data partition on the
  board, `$XDG_DATA_HOME` on a desktop), updated at each change received from the server.
- An alarm created without a server (if the UI allows it) is local only, and pushed to the
  server when it returns. Merge rule to be written in SQ-8.

## Sequence at alarm time

1. Server reachable: LMS triggers the alarm and the built-in player plays the chosen source.
   The app shows the "Réveil qui sonne" (alarm ringing) screen.
2. The local alarm watches: if no playback has started a few seconds after the time (delay to
   be fixed), it plays the embedded alarm sound.
3. Server or network unreachable: the embedded alarm sound starts at the time, without
   waiting.

The embedded alarm sound is a file shipped with the app, played by the built-in player's
audio engine with a local source instead of the server stream (D-17). There is no second
process to compete with for the ALSA output. The alarm has its own volume ("volume du réveil"
setting), and a gradual ramp-up (proposed). If SQ-1 picks a separate alarm daemon (option B),
the question of sharing the output comes back: see [architecture.md](architecture.md).

## "Réveil qui sonne" screen (SPEC D8-A)

- Black background, time at 200 px.
- At the top, Répéter (amber), with the duration and the resume time.
- At the bottom, Arrêter (white).
- Two large stacked blocks: a safe gesture when half awake.

## Physical controls

| Control | During an alarm | Outside an alarm |
|---|---|---|
| Snooze bar (top) | Répéter | to be defined (proposed: nothing, or toggle the night screen) |
| Standby button | Arrêter (proposed) | standby or screen wake |
| Knob | alarm sound volume | playback volume, click = pause |

Each control comes from the config (evdev or GPIO line, D-15); a control missing from the
config does not exist, and the touch screen remains the fallback. On a desktop, keyboard keys
replace them.

The snooze duration comes from the server when it answers (the player's alarm preference),
otherwise from a local setting (default value to be fixed).

## Time and RTC

- NTP when the network is there, RTC otherwise. The RTC must keep time during power cuts: the
  3S UPS module powers the board on battery; exact source of the RTC to be confirmed
  ([system.md](system.md)).
- The RTC and the standby exit by RTC alarm are declared in the config (D-15). Board values:
  SQ-17.
- Without an alarm RTC in the config, on a desktop for example, the local alarm sounds only if
  the app is running: it does not wake the machine from sleep.
- The next local alarm is scheduled from the system time; a time change (NTP correcting,
  daylight saving switch) recomputes the deadline. The clock is injected into the alarm logic
  so that these cases can be tested in CI.
- When the app (or the daemon) starts, an alarm missed less than a few minutes ago still
  fires (threshold to be fixed).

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
  reboot, merge with the server list), alarm sound played to a dummy audio output, LMS server
  in a container stopped before the time.
- On the board: protocol below, run by the human.

## On-board validation

1. Normal LMS alarm: the chosen source plays, the alarm screen shows.
2. Server stopped before the time: the embedded alarm sound starts on time.
3. Network cut: same.
4. Mains unplugged during the night: the alarm sound starts on battery.
5. Snooze, Arrêter, knob volume during the alarm sound.
6. App restart just before the time: the alarm is not lost.
