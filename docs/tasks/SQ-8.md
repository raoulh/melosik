---
id: SQ-8
feature: prototype-a
repos: [melosik]
branch: sq-8-local-alarm
base: main
depends: [SQ-6, SQ-22, SQ-29]
agent: implementer
complexity: high
review: [reviewer]
skills: [lms-client, rust-app, luckfox-bsp]
mutation: true
status: todo
---

# SQ-8 — Local alarm

## Context
A radio alarm clock that does not ring has completely failed. Alarms are managed by LMS, as
on the Radio. But at the set time, the server or the network may be missing, including during
a power cut, when the device runs on battery.

The player therefore keeps a local copy of the alarms. If LMS does not start playback, it
rings by itself, with an embedded alarm sound.

The player is built into the app (D-17, SQ-20): the alarm sound goes through its audio engine,
with no second access to ALSA. The RTC is described by the config and read by `melosik-hal`
(D-15, SQ-22). The same code runs on a desktop, where the absence of an RTC limits the alarm
to a running app.

## Contract
- Alarm rules, including the anti-double-sound rule: `../software/alarm.md`.
- Delay D, snooze duration and catch-up threshold: proposed in `../software/config.md`,
  section `[alarm]` (30 s, 9 min, 10 min). This task fixes them.
- The alarm runs in the app (option A, D-22); sharing of the audio output:
  `../software/architecture.md`.
- RTC section of the config and interface of `melosik-hal`: `../software/architecture.md`,
  fixed by SQ-1 and SQ-22.
- Reference screens: `../design/ui/SPEC.md`.
  - D7-B: editing with ▲▼.
  - D8-A: on the ringing alarm, Snooze at the top and Stop at the bottom.

## Work
1. Keep a local copy of the LMS alarms, persisted in the data folder (`/data` on the board,
   `$XDG_DATA_HOME` on a desktop). The SQ-6 client reads it, then updates it on notification.
2. Write the scheduler, on an injected clock. It computes the next due time in local time,
   taking into account the time zone, the switch to summer or winter time, the days of the
   week and one-off alarms. A change of the system time recomputes the due time.
3. At the due time:
   - let LMS start playback;
   - if the local player is not playing once the delay D has elapsed, start the local alarm
     sound;
   - if LMS starts afterwards, apply the anti-double-sound rule from `alarm.md`.
4. Play the embedded alarm sound through the app's audio engine (SQ-20):
   - audio file installed with the app, path given by the config;
   - at the alarm volume, with a gradual ramp-up;
   - automatic stop after a maximum duration.
5. Snooze and Stop, from three sources: the screen, the snooze bar and the standby button. The
   two buttons arrive as events from `melosik-hal`. The screen sends the `Snooze` and
   `StopAlarm` commands of the UI model (`../software/architecture.md`); the app publishes
   whether an alarm is ringing so that the UI can show it.
6. RTC:
   - if the config describes an RTC with alarm, program the next due time into it through
     `melosik-hal`;
   - with no RTC in the config, the alarm only rings if the app is running; the app logs this
     at startup;
   - at restart, catch up a missed due time according to `catch_up_max_min`;
   - `set_wake` (SQ-22) clears the old alarm before it writes the new one, as the kernel
     requires. Re-arm the RTC at every start and after any `set_wake` error, and treat an
     error as "nothing armed".
7. First caller of the state store of SQ-22 (`melosik-config`, `store`), under `data_dir`:
   - a file set aside as `.bad` is logged at `ERROR`;
   - a file whose `version` is newer than the app's is kept, not set aside: the defaults are
     used and an `ERROR` is logged (`../software/architecture.md`, "Safe writing"). SQ-22
     does not check the version yet.

## Out of scope
- The alarm editing screens and the "Réveil qui sonne" screen (D8-A). Their mockup is partly
  still to be done (SQ-16) and they come with the UI tasks (SQ-7, SQ-19), which wait for the
  Slint board results (SQ-3).
- The choice of the sound or the station (SQ-16).
- Identifying the board's RTC, setting the system time at boot and the values of the board
  config (SQ-17).
- The Linux adapters for the RTC and the buttons (SQ-22).

## Done criteria
- On the host, tests with an injected clock, a fake LMS client, a fake RTC and a dummy audio
  output cover each invariant below.
- Coverage of `melosik-alarm` reaches the threshold fixed by SQ-1; `bin/verify` passes the
  mutants.
- `bin/build` compiles for the host, aarch64 and armv7 hard-float.
- On a desktop, with a config without RTC: an alarm set at +2 minutes rings through the
  machine's audio output.
- On-board validation, by the human (state "waiting" on the board), once SQ-5 and SQ-17 are
  merged. The protocol, written in the PR, sets an alarm at +2 minutes in each of these
  cases:
  - LMS reachable;
  - LMS stopped;
  - network cut;
  - mains unplugged, on battery;
  - after a restart without network (time taken from the RTC).

  It also checks Snooze then Stop from the snooze bar.

## Expected tests
- Unit, with an injected clock: due times, time change, snooze, stop, fallback,
  anti-double-sound, catch-up at restart.
- Config without RTC: no alarm programming, warning logged.
- Commands: `bin/test .wt/SQ-8-melosik`, or
  `bin/test .wt/SQ-8-melosik <test>`.

## Invariants to protect
1. If the local player is not playing D seconds after the due time of an active alarm, the
   local alarm sound starts. There is never a silent alarm.
2. A disabled or deleted alarm never rings, neither locally nor by fallback.
3. No double sound. If LMS is playing at the time of the fallback, the local alarm sound does
   not start. If LMS starts during the local alarm sound, the rule in `alarm.md` applies, and
   a test checks it.
4. Snooze reschedules the alarm sound at "now + snooze duration". Stop cancels it until the
   next occurrence, without disabling the alarm.
5. On time change days, an alarm set at 07:00 rings at 07:00 local time, and only once.
6. The alarm sound starts at the alarm volume, even if the current volume is zero.

## References
- `../software/alarm.md`, `../software/architecture.md`, `../software/audio.md`,
  `../DECISIONS.md` (D-15, D-17)
- `../design/ui/SPEC.md`, sections 1 and 4
- `../hardware/cpu-display.md`, `../hardware/controls.md`
- Skills `lms-client`, `rust-app`
