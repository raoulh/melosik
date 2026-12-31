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
  partition on the board), read from the server at each connection and at each player status
  LMS pushes, which it also does when an alarm changes, whoever changed it: a change is in
  the copy within 5 s. Two reads asked by events are 2 s apart at least and the last event is
  always followed by a read; a read every minute stays as a safety net, also for a read that
  failed. An alarm added or changed from the device does not wait for a read: LMS's answer puts
  it in the copy as sent, with the player's switch when it came on too, and a deletion takes it
  out. A read that began before such an answer is dropped and done again: it may show the list
  as it was before the change. The copy is saved only when it changes. A source URL over 4096 bytes
  is not kept, and an edit from the screen leaves it to LMS ([lms.md](lms.md#alarms)). The Alarms
  screen shows this copy, kept with each alarm's source URL so that an edit from the screen does not
  reset it, and with the URL's name (`station`), so that the screen names the source without LMS.
  LMS gives the name only in `alarm playlists` ([lms.md](lms.md#alarms)): the scheduler keeps the
  names of its copy when a sync brings none; a sync sends the alarms, then reads that list within
  the read timeout, once per connection to the server when an alarm plays a URL, so that a favorite
  renamed in LMS takes its new name here. The name LMS gives wins over the one kept; without the
  server, without an answer or for a URL the list does not hold, the kept one stays. A renaming
  made during a connection is seen at the next one. For a URL still unnamed, the list is asked
  again at the next sync as long as it has not answered. That list holds the favorites and
  the saved playlists, not an album nor a radio that is not a favorite: a source picked on the
  screen goes into the copy with the name of its row, once LMS took the alarm. The name changes
  nothing to what rings. A file without `station` reads as unnamed. The file also holds the
  player's switch for all its alarms ([below](#the-players-switch)), the server's snooze
  duration, its default alarm volume, the last occurrence that rang, so that a restart never
  rings it twice, the ring or the snooze in progress, which a restart
  [takes up again](#after-a-restart), and what is still to be told to the server: the
  [last answer](#answer-given-while-the-server-is-away) and the
  [one-shot alarms rung without it](#one-shot-alarm-rung-without-the-server). These two are written
  only while they are owed: an answer or a ring that reaches the server at once costs no write.
- An alarm rings at its own volume, or at the server's default for an alarm without one. LMS
  gives one volume per alarm, its own or the default, and does not say which: the copy keeps
  that value, and the default serves an alarm that comes without a volume. The default is read
  last and applied before the list. When only that read fails, it is logged at WARN once until
  it works again, the list is taken all the same and the last default known stays.
  `alarm.volume` applies only while no server ever gave a default. The volume is looked up each
  time the sound may start, so a ring after a snooze takes the volume set during that snooze,
  unless [the knob](#volume-of-a-ring) turned the ring before it.
- LMS cannot take a volume back from an alarm. "Use default" therefore adds the same alarm
  without a volume, then deletes the old one once LMS gave the new id: a failure in between
  leaves two alarms at worst, never none, and the read that follows shows both. The new alarm
  does not ring an occurrence that already rang.
- An alarm that rings, is snoozed or is due within one minute keeps its id, which the ring
  depends on: it takes the value of the default as its own volume, and no longer follows the
  default if that changes ([lms.md](lms.md#alarms)). The minute covers the time a replacement
  takes on the server.
- An alarm replaced all the same, by another client or by a command sent before it rang, does
  not silence its ring: when the list no longer has the alarm that rings or is snoozed but has
  a new one at the same time, on the same days and with the same repeat, the ring or the snooze
  goes on under the new id. A list without such an alarm ends it, as for a deleted alarm. The
  app does not remove the replaced alarm from its copy itself: it leaves with the next list.
- The local copy is replaced as a whole by the server's list: an alarm the server deleted or
  disabled never rings locally, and stops ringing if it was. The exception is a one-shot alarm,
  which LMS disables itself when it starts it: read as disabled, it still rings if it is due within
  30 s, for that time only, and goes on if it already rings (see [Time and RTC](#time-and-rtc)). The
  other way round, one that [rang here without the server](#one-shot-alarm-rung-without-the-server)
  stays off here while the server still lists it as on. An alarm deleted from
  the screen leaves the copy before that list ([below](#a-deleted-alarm)). Editing alarms without
  a server is not offered (SQ-16 decides the screens); there is no merge.
- The copy belongs to one server, [the usual one](#the-usual-server) (D-48). Another server found
  by the search never replaces it; one chosen by hand does, but a ring or a snooze begun before
  the change [runs to its end](#ring-kept-when-the-server-changes).
- A file the app cannot read is moved aside as `alarms.toml.bad` and logged at ERROR; a file
  written by a newer app (`version` higher than known) is left untouched, never overwritten,
  and the app runs without saved alarms until the server answers.

## Built-in sound as a source

An alarm set on "Built-in sound" stays an alarm of LMS, with the URL `cli://melosik__builtin`
(`BUILT_IN_SOUND`, `melosik-core`). LMS 9.1.2 runs an alarm whose URL starts with `cli://` as a
command; it does not know this one, refuses it, and touches neither the player nor its volume
([lms.md](lms.md#alarms)). The local alarm rings it alone:

- at the alarm time, without the fallback delay, whether or not a server answers;
- what plays at that moment is paused, in the player and on the server: the music does not come
  back when the ring is answered. LMS ignores a pause while a stream fills its buffer: one still
  playing for LMS after the pause is stopped. A stream that starts during the ring does not
  replace the sound;
- the header is "Alarm · Built-in sound" in every case. Snooze and Stop act as on any local
  ring. What the server tells of its own alarms does not end this one;
- a restart of the app during the ring or its snooze takes it up again, as for any alarm
  ([below](#after-a-restart)).

The sound is the one of a fallback, `alarm.sound` or the generated beeps. Where the URL is not
understood:

- **an older version of the app**: with nothing playing, its local sound starts after the
  fallback delay. With music already playing, that music is taken for the alarm: it goes on, and
  the local sound starts after the delay once it stops;
- **another player with the MAC address of Melosik** (squeezelite in its place): **the alarm is
  silent**. LMS keeps the alarms of each player apart, so no other player gets this one;
- **the web page of LMS** can edit the alarm, but shows "current playlist" for a source it does
  not list, and a save stores that: the alarm then plays the current playlist, or the local
  sound when that is silent. It is the same for an album or a radio that is not a favorite.

## Sequence at alarm time

The app rings every alarm of its local copy itself, whether or not the server rings it too;
the screen and the controls then offer Répéter and Arrêter (`UiUpdate::AlarmRinging`).

An alarm on the [built-in sound](#built-in-sound-as-a-source) starts at step 3 in every case.

1. Server reachable: LMS triggers the alarm and the built-in player plays the chosen source.
2. The local alarm watches the player: if no server stream is heard `alarm.fallback_delay_s`
   (30 s) after the time, it plays the alarm sound. A stream at volume 0 is not heard.
3. Server or network unreachable at the time: the alarm sound starts at once.

No double sound: with the server connected, the local sound gives way as soon as a server
stream plays, and starts again if the stream then stays silent for `alarm.fallback_delay_s`.
Without the server, a stream still heard is not covered, but once it falls silent the local
sound starts at once and no longer gives way to it: what is left of the stream may come and go.
It gives way when the server is back and its stream plays. A stream that ran dry plays again
once `restart_ms` of it is queued, or its end when it is shorter, whether the local sound has
the output or not; the music goes on where it stopped. A ring nobody answers ends
`alarm.ring_max_min` (60 min) after the time of the alarm, or after the end of the snooze it
comes from.

The ring state posted to the screen says which sound is heard, and is posted again when it
changes: the server's, the app's own because the server or the network does not answer, or the
app's own with the server connected (a silent or failed stream). A file set in `alarm.sound` is
the app's own sound too, so the header calls it "built-in sound" as well.

A stream that starts at most `alarm.fallback_delay_s` before the ring, or during it, is taken
for the server's own alarm. Two things answer a ring: Répéter or Arrêter on Melosik, and an
answer given on the server, read as [below](#answer-given-on-the-server).

Any other silence rings on: an underrun, a stream that fails or stalls, a dropped connection,
the natural end of the alarm playlist, a stream at volume 0. The local sound starts after
`alarm.fallback_delay_s` and stops again as soon as the stream plays. When Melosik cannot tell
a server stop from the end of the playlist, it rings. Pitfalls, the last four only when the
server does not tell the state of its alarm:
- the player state is sampled once a second, so a stream shorter than that may be missed;
- a stop counts only if the player was playing a stream that had not run dry at that moment:
  the server also sends one after the last track, which is not an answer, because the player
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
alarm's volume (see [Sources of truth](#sources-of-truth)), or at the one
[the knob](#volume-of-a-ring) gave the ring, half a decibel per step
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

Nothing on disk delays the sound: the state is written after the sound and the screen are asked for,
by a background writer that keeps only the latest state; a write that takes more than 5 s is logged
at WARN and still awaited; past 50 s it is logged at ERROR, since no alarm change is saved behind
it. A stuck write is told once, until the file is saved again. A write that failed is tried again by
itself, with the state wanted by then, after 5 s, then twice as long at each failure, a minute at
most: one WARN at the first failure, one INFO once the file is saved again. A change made meanwhile
waits for the next try, a minute at most, so that a broken disk is not written at the pace of the
changes; a power cut before it leaves the file as it was, whole. A clean stop of the app does not
wait for the next try: the pending state is written at once, for 2 s at most, past which an ERROR
says that the last change may be lost. At start the reads of `alarms.toml` and of the sound are
bounded to 5 s each, and the alarm task's heartbeat keeps moving while they run: past that, the app
runs with the built-in sound, or without saved alarms and without saving them until the next start.

### A deleted alarm

Deleting an alarm that rings or is snoozed ends its ring, whichever side deleted it.

- From the screen: once the server has answered `alarm delete`, the alarm leaves the local copy,
  its ring or pending snooze ends, the copy is saved and the RTC wake moves to the next alarm, or
  is cleared, without waiting for the next read. A list the app was reading while the deletion
  was made may still hold the alarm: lists are taken without it until one no longer has it.
- From another client: the same happens on the next list, within 5 s, unless a new alarm of
  that list takes the ring over ([Sources of truth](#sources-of-truth)). A list that may lack an
  alarm (no `count`, fewer entries than it, an entry without an id) is refused as a failed read,
  and an alarm listed but not readable keeps its local copy.
- LMS does not stop an alarm deleted while it rings or is snoozed (`Slim/Utils/Alarm.pm`,
  `delete`, 9.1.2): its stream would go on, or start again after the snooze. The app therefore
  does what [Arrêter](#stop) does, in both cases.

A repeating alarm turned off while it rings or is snoozed, by its own switch or by the player's,
ends the same way, as with [Arrêter](#stop). A one-shot alarm is disabled by
LMS when it starts to ring, so reading it as disabled ends nothing.

A stop that does not reach the server is kept and told later, as any
[answer](#answer-given-while-the-server-is-away). One limit remains: a one-shot alarm turned off
elsewhere while it rings goes on, since nothing tells it from one that LMS disabled.

### Answer given on the server

LMS tells the state of the player's alarm in each status it pushes
([lms.md](lms.md#alarms)): `active` while it rings, `snooze`, `set` or `none` otherwise. While
the last state told is `active` or `snooze`, only a change of that state is an answer:

| Change seen | Effect here |
|---|---|
| `active` to `snooze` | the ring ends and starts again after the snooze duration, as after Répéter |
| `active` to `set` or `none` | the ring ends. A snooze made here ends too if the server had told `snooze` since it was made, and is kept otherwise |
| `snooze` to `set` or `none` | the ring, or the pending snooze, ends |
| `snooze` to `active`, `set` or `none` to anything | none: the local alarm rings by its own clock |

A server going from `active` to `set` or `none` may never have received a Répéter made here (LMS
unreachable), so the snooze stays. One that told `snooze` did receive it: when its own snooze is
shorter, it rings again before the one here ends, and a stop made there then ends the snooze here.
The other side of this: a stop made on the server before it has told its own snooze is ignored, and
the alarm rings again. So is one that comes after a restart of the app during the snooze, unless
the server tells `snooze` again before it.

A pending snooze ends on the server's word only while the player is connected, and from the second
state told after its return. LMS forgets a player away for more than 300 s
(`Slim/Networking/Slimproto.pm`, `$forget_disconnected_time`), and the player created at its return
has no alarm in progress (`Slim/Player/Client.pm`, `Slim/Control/Queries.pm`, 9.1.2): the server
then goes from `snooze` to `set` or `none` though nobody stopped anything. The other side of this:
a snooze stopped from another controller while the player is away, or just as it returns, still
rings at its end.

- A stream that stops alone is then no answer: the local sound covers it after
  `alarm.fallback_delay_s`. LMS ends its alarm on a `stop`, `pause` or `power` *command*
  (`Slim/Utils/Alarm.pm`, `_setAlarmSubscription` and `_alarmEnd`, 9.1.2). A stream error and
  the end of the playlist only notify `playlist stop` (`Slim/Player/StreamingController.pm`,
  `playerStreamingFailed` and `_notifyStopped`), which is not one of them: the alarm stays
  `active`, also for an error on another player of a sync group.
- LMS itself runs `stop` or `power` for its sleep timer (`Slim/Control/Commands.pm`), a move
  of the player to another server and a player firmware upgrade: they end its alarm, so they
  end the ring here.
- The server's alarm timeout (`alarmTimeoutSeconds`, 1 h by default) also ends its alarm with
  nobody there. It counts as an answer, since it is the user's own server setting and the
  alarm was heard that long. When it is shorter than `alarm.ring_max_min`, it ends the ring
  first.
- A change counts only between two states told on the same connection. After a loss, the first
  state told is a new starting point: a server restarted during the ring answers nothing.
- A state that is missing or unknown changes nothing, neither here nor to the last one known.
- LMS gives neither the id nor the due time of the alarm that rings. Its due time is taken from
  the `alarm_next2` told just before it started, and an alarm due more than 30 s away from the
  one ringing here does not answer it. Two alarms 30 s apart or less are taken for one: an answer
  to one also stops the other here.
- When that time was not seen (connected during the ring, for example), the server's alarm is taken
  for ours unless another one can be the one it rings; the answer then ends nothing here, and the
  alarm rings on. It can be another one:
  - when the next alarm the server announces is the one ringing here, or an earlier one. LMS plans
    the next alarm as soon as one starts, and never announces the one that rings (`sound`,
    `scheduleNext` and `findNextTime` in `Slim/Utils/Alarm.pm`, 9.1.2);
  - when the copy has another alarm on, not on the built-in sound, due after the one ringing here,
    before the next one the server announces, and at most `alarm.catch_up_max_min` from now.

  So with two alarms a few minutes apart, an answer given on the server to the first may be ignored
  here when the app joined during that ring: it has to be answered here as well.
- The `power` command ends the server's alarm, even snoozed. Sent by Melosik (standby button, or
  Play in standby) while the alarm rings or is snoozed here, it is not an answer. The ring goes on:
  the local sound takes over after the usual silence, unless the music asked with the power plays.
  The snooze goes on too, and rings with the local sound if the server no longer has its own. The
  end of the server's alarm is expected for 12 s from the command, then from its answer or its
  timeout (10 s). One command explains one end, or two when the first comes before its answer: the
  answer starts the 12 s again. These delays are measured on the time the app has run, not on the
  clock: a clock set by hand or by NTP in between never turns our own command into a stop. A
  `power` sent by another controller cannot be told from a stop: it ends the ring or the snooze.
- The power off the player asks for by itself ([ui.md](ui.md#turn-off-when-idle)) opens these 12 s
  too: when the alarm starts just after it, a stop made on another controller meanwhile is taken for
  its effect, and the ring goes on here.
- No press on the power leaves while the alarm rings here, and a power off pressed while LMS is away
  also waits for the end of the snooze: [lms.md](lms.md#power). One sent
  before the ring may still be run by LMS during it: the ring goes on, as above.
- Répéter or Arrêter on Melosik comes back as such a change. It finds the ring already ended,
  and it neither restarts nor ends the snooze. A snooze shorter than 10 s is refused, so that
  this echo, about 1 s late, cannot fall on the second ring.
- An answer given on the server before the local due time (server clock ahead) is lost: the local
  alarm still rings.
- The other way round, a server whose clock is behind starts an alarm already answered here. It is
  told the answer again, once: see [below](#answer-given-while-the-server-is-away).
- Without a known `active` or `snooze` (older server, nothing told yet, connection lost, an
  alarm that never rang there), a stop or a pause the server commands while its stream plays
  is the answer. A skip or a new play the server commands counts too, since it also arrives as
  a stop. So does a Répéter made on the server within about the first second, before `active`
  has arrived.

Nothing here is waited for: the ring and the local sound start on the local clock and on the
silence of the player alone.

## "Réveil qui sonne" screen (SPEC D8-A)

- Black background, time at 200 px.
- At the top, Répéter (amber), with the snooze duration in use and the resume time.
- At the bottom, Arrêter (white).
- Two large stacked blocks: a safe gesture when half awake.

## Physical controls

| Control | During an alarm | Outside an alarm |
|---|---|---|
| Snooze bar (top) | Répéter | to be defined (proposed: nothing, or toggle the night screen) |
| Standby button | Arrêter | standby, on or off ([ui.md](ui.md#standby)) |
| Knob | volume of the ring ([below](#volume-of-a-ring)); its click does nothing | playback volume; click = pause (not yet) |

Each control comes from the config (evdev or GPIO line, D-15); a control missing from the
config does not exist, and the touch screen remains the fallback. On a desktop, keyboard keys
replace them.

The snooze duration is the server's `alarmSnoozeSeconds`, told in each status, from 10 s to
24 h (another value is ignored with a WARN). It is saved with the local copy, so that it holds
without the server; `alarm.snooze_min` (9 min) serves until the server has told one. Both
sides then ring again together. Répéter rings again after it; Arrêter ends the ring and a pending
snooze until the next occurrence, without disabling the alarm. Both do nothing outside a ring.
The standby button is Arrêter only while it rings, and that press does nothing else: the power stays
as it was. During a snooze it puts the player in standby or out of it, and the snooze goes on.
During a snooze, Arrêter is on the Clock
([ui.md](ui.md#snooze-on-the-clock)).
Répéter and Arrêter are also sent to the server (`jivealarm`, [lms.md](lms.md#alarms)) without
waiting for its answer, so that it snoozes or stops its own alarm.

During a snooze no touch sends the power, in standby too, and Arrêter acts at the first touch by day
([ui.md](ui.md#standby)). A player [that nobody uses](ui.md#turn-off-when-idle) does not turn itself
off while the alarm rings or is snoozed; the count starts from zero when it is over.

The alarm rings in standby as with the power on: the local copy and the RTC wake know nothing of
it. LMS puts the power on for its own alarm, and back off about 1 s after its end.

### Volume of a ring

A notch of the knob changes what is heard by two points, as it does for the music. It never takes a
ring below 10 % (`MIN_RING_VOLUME`): turned off, it would wake nobody. An alarm set lower in LMS
rings as it is; a notch up then brings it to 10 %, and a notch down does nothing.

| Heard | The notch goes to |
|---|---|
| the built-in sound, or nothing yet | the alarm of the app, then the engine: no server is needed, and LMS hears nothing of it |
| the stream of the server | LMS, as for the music ([lms.md](lms.md#knob-volume)), heard at once in the same cases, and the alarm keeps the value sent |
| a snooze | the music: nothing rings |

While the volume of the server is not known, a notch for its ring goes to the alarm, which knows
the level of the ring and sends it. The first notch of a ring counts from the level the ring was
given, not from one the server still tells from before.

- The built-in sound neither starts again nor clicks: its gain slides to the new value as the music
  does (`ramp_ms`, 20 ms). During the rise of the first 20 s, a louder choice keeps the end of the
  rise and only moves its top; one under the gain already reached is heard at once.
- The built-in sound sets its volume in the samples, with the control of the sound card at 0 dB. A
  control that refuses that level leaves the ring lower than asked: it is tried again every second,
  unless a try takes so long that it cuts the sound ([audio.md](audio.md#outputs), Mixer).
- **The choice belongs to the ring**: it holds for this ring and for those after its snoozes,
  whichever sound plays next. A stream that takes over from the built-in sound is given it, and the
  built-in sound that covers a silent stream starts with it.
- **LMS rings again after a snooze at whatever volume the player has**, 0 included: it sets the one
  of the alarm only when it starts it (`sound` and `stopSnooze`, `Slim/Utils/Alarm.pm`, 9.1.2). As
  soon as it says that it rings again, and without waiting for the stream to be heard, the app
  sends the level of the ring: the choice made with the knob, or else the volume of the alarm. It
  does so even when LMS already tells that volume, which may be from before a last notch for the
  music.
- **A first ring sends its level only just after a volume chosen for the music**: LMS sets the one
  of the alarm by itself, but the choice may land after it. When the ring begins less than 5 s after
  a volume chosen on this device, its level is sent once, as after a snooze. The music gets the
  choice afterwards, even when LMS had told nothing since: music at 40, one notch up to 42, a ring at
  70 before LMS tells 42, the music ends at 42. LMS may have noted 40 before its alarm and puts it
  back: the app then sends 42. A volume told by LMS between the choice and the ring takes its place.
  A cut with the same server in between changes nothing to it; another server drops it.
- **An order sent for a ring is checked, for this ring only**: it may be lost, or an older one for
  the music may land after it. 2.5 s after it, if the volume told by LMS is another one, the level
  is sent again, and so on for 30 s at most. Once that check finds the right volume, the app sends
  nothing more by itself: a volume chosen later on another controller stays. A notch sent to LMS
  during a ring is checked in the same way.
- The volume saved in the alarm does not change: the next day it rings as it was set.
- The choice is saved in `alarms.toml` with the ring, within the second and not at each notch, so
  that [a restart](#after-a-restart) goes on with it.
- The notch that lights the screen does only that, as for the music. A page that takes the knob
  (alarm volume, theme, keyboard) gives it back to a ring, which covers it.
- Nothing shows the volume of the built-in sound. Turned in LMS, a ring shows the usual banner.

**The volume of the music afterwards.** LMS notes the volume before its alarm, sets the one of the
alarm, and one second after its end puts the first back, but only if nothing plays and the volume is
still exactly the one of the alarm (`sound` and `stop`, `Slim/Utils/Alarm.pm`, 9.1.2). A ring turned
by the knob would therefore leave its volume to the music. The app puts it back itself: it keeps the
last volume told with no alarm in progress, and sends it once the server has none any more, nothing
rings or is snoozed here, and nothing plays. It asks again every 5 s, for 30 s at most, until the
server tells that volume. Two alarms in a row give back the one from before the first.

A notch turned after the end of a ring, while the server still tells the level of the ring, counts
from the volume owed to the music and not from that level: music at 40, a ring at 80, one notch up
gives 42. It is what the banner shows, what LMS gets, and what the app now keeps for the music. When
that volume is not known, the notch counts from what LMS tells. Limits:

- a volume that is none of those sent for the ring was chosen by someone, and stays. Any of them
  counts, not only the last: a notch turned just before the end may never leave, and LMS then stays
  at an earlier one. Someone who chooses exactly one of them just after the ring is not told from
  it. LMS may still tell an older volume for 2.5 s after an order: a choice made within that time is
  noticed only after it. The knob of the device is no exception when its notch does not count from a
  volume owed: the alarm then keeps the choice only for a ring that begins before LMS tells a
  volume;
- music still playing 5 s after the end of the ring keeps the volume of the ring for good: a
  volume that changes by itself later would surprise more;
- during a snooze a notch still counts from the level of the ring. The volume chosen then is lost
  when the ring comes back: the music gets the one from before the alarm;
- a notch taken for the ring of the server just as it ends can still move the music;
- LMS that rings again while the snooze here still runs leaves the knob to the music, with no
  floor, until the ring starts here: its level is then sent and checked;
- a volume chosen on another controller within 2.5 s after an order of a ring is replaced by the
  level of the ring;
- an order for the music that lands after the check found the right volume stays, until the next
  notch or snooze;
- a ring resumed after a snooze can stay between 1 and 9 % if the order that sets its volume is
  lost and the connection to the events of LMS stays cut for more than 30 s while the stream goes
  on;
- the order that gives the music its volume back, still on its way when LMS starts another alarm,
  can replace the volume of that alarm: nothing is sent for this first ring, thus nothing is
  checked;
- a ring looks for a volume just chosen only once, when it begins: when the alarm is told of the
  choice just after, the level of the ring is neither sent nor checked;
- a volume chosen on another controller just before an alarm is not seen as a choice: nothing is
  sent;
- a volume chosen here just before an alarm is lost for the music if LMS tells an earlier one after
  the choice and before the alarm: nothing tells it from a later choice;
- after a ring that began on a choice LMS had not told, the volume from before that choice is taken
  for the one that LMS puts back: someone who chooses exactly that one just after the ring gets the
  choice back. The app forgets that volume when the alarm rings again after a snooze: if the first
  ring began more than 5 s after a choice that LMS still had not told, thus sent nothing, the volume
  that LMS puts back reads as a choice, and the one chosen here is lost;
- the volume from before is not known to an app that joined the server, or started, during the
  alarm: the one of the ring stays, and a volume chosen before LMS tells the one of the music is not
  kept;
- a volume chosen while the app is with another server, then followed by a ring there, counts as the
  one of the music of the usual server until this one tells a volume outside a ring;
- a player muted before the alarm reads as 0, and gets 0 back.

### Stop

Arrêter silences the music of the alarm, and so does an alarm deleted or turned off while it
rings. LMS does not do it alone: it ends its alarm and lets the music play
(`Slim/Utils/Alarm.pm`, `stop`, 9.1.2).

- **While it rings**, the player stops its stream and drops what it has buffered, without waiting
  for the server. LMS gets `jivealarm stop:1`, then `stop` as soon as it has answered, after
  500 ms at the latest, even if the first command failed.
- `stop` and not `pause`: LMS answers a pause without error but ignores it while a stream fills
  its buffer (`Slim/Player/StreamingController.pm`, `stateTable`), so a slow radio would start
  after Arrêter.
- One second after the end of its alarm, LMS puts back the volume from before it, only if nothing
  plays: hence the short delay.
- **During a snooze**, nothing rings: LMS gets `jivealarm stop:1` alone, so that music started
  since then goes on.
- What played before the alarm does not resume.
- **An order still on its way to a slow server** is dropped by a stop and by a new ring: a late
  `stop` does not cut the stream of the next alarm. Répéter, and the end of a snooze, wait for
  it instead, so that a pause made for the built-in sound is not lost. A request LMS has already
  received still runs. A "play" from the screen does not drop an order: on a slow server, music
  started right after Arrêter may be stopped once.
- An order still on its way when the player changes server is never sent to the new one. It is
  dropped after a choice by hand; with a server found by the search, a stop or a snooze is
  [owed to the usual one](#the-usual-server).
- A new ring drops the `stop` of the ring before it even when LMS does not play the new one
  (deleted there, for example): the server then goes on with the music of the first, and the new
  ring takes it for its own source. Arrêter on the new ring stops it.
- **With the server away**, Arrêter silences the device at once and the server is told
  [at its return](#answer-given-while-the-server-is-away).
- **In a sync group**, `pause` and `stop` apply to every active player of the group
  (`Slim/Player/StreamingController.pm`, `_Pause` and `_Stop`): Arrêter, and the pause made by
  an alarm on the built-in sound, silence the other players too. Read in the code of LMS, not
  yet checked on real players.

### Answer given while the server is away

An answer that the server did not take (no connection, an error, no reply within 3 s) is kept, one
at most, and told at the next state the server gives of its alarm:

| Answer here | State of the server at its return | Told |
|---|---|---|
| Arrêter, or the alarm deleted or turned off | this alarm is `active` or `snooze` | `jivealarm stop:1`, then `stop` |
| Répéter | this alarm is `active` | `jivealarm snooze:1`; the snooze made here keeps its own end |
| Arrêter or Répéter, and something that may play was asked from the screen since | this alarm is `active` (or `snooze`, for Arrêter) | `jivealarm stop:1` only, so that the music asked goes on; the snooze made here rings at its end |
| Arrêter or Répéter | no alarm, but music plays | `stop`, under the conditions below; the snooze made here goes on and rings at its end |
| any | no alarm and no music, or another alarm | nothing, and the answer is dropped |

- "Another alarm" is one due more than 30 s away from the one answered, or, when its time was not
  seen, one that may be another, as for an
  [answer given on the server](#answer-given-on-the-server). LMS never says which alarm rings: it
  is another one if the next alarm it had announced before the cut came due since. One added or
  moved on LMS during the cut is not seen, and takes the answer.
- **An alarm that starts after its answer.** LMS rings by its own clock: when it is behind, the ring
  here may be over before the one there starts. The last answer is therefore kept even once told, and
  told again, once, to a server that goes from no alarm to `active` for the very time of the alarm
  answered. Until then the stream is heard, for the time of a state and of an order: a second or two.
  An alarm that starts at any other time, even a minute away, is not concerned, nor is one the
  server started before the app joined it. This memory lasts `alarm.ring_max_min`, and neither a
  restart of the app nor a clock set back by hand keeps it.
- LMS forgets a player away for more than 300 s (`Slim/Networking/Slimproto.pm`,
  `$forget_disconnected_time`, 9.1.2): the alarm is lost, and LMS starts the music again by itself
  when the player comes back. That music is stopped only if it plays in a state told within 10 s
  of the return, and if nothing that may play was asked from the screen since the answer. An
  action that LMS refused counts as asked; reading a menu does not.
- These 10 s follow any return, even after a short cut: a restarted LMS forgets the player at
  once, so the length of the absence says nothing. Music started from another controller during
  the cut, or within these 10 s, is stopped too.
- An order that failed is told again at the next state of the server. `jivealarm stop:1` may have
  passed and `stop` failed: after a failed Arrêter, the music of a server without an alarm is
  stopped even outside the 10 s, unless something was asked from the screen since. Music started
  meanwhile from another controller is then stopped too. After 5 failures, a restart in between
  included, the answer is given up with a WARN; a new answer starts from zero.
- **A restart keeps the answer**, with its time, the alarm that the server had announced and whether
  the screen asked for music since: it is told under the same conditions as without the restart.
  When its age cannot be known, because the clock is behind the time of the answer, it is dropped
  with a WARN: told by mistake, it would stop another alarm or music asked since.
- An order may be done by LMS and still be taken for failed (reply lost or late). It is dropped, not
  told again, when a state told since it was sent, with the player connected, had neither alarm nor
  music: music heard after that is not the one of the alarm.
- **Music can be heard** between that return and our `stop`. LMS starts it as soon as the
  player is back, and the answer leaves with the first state read on the Cometd connection, which
  returns on its own. A server that is reachable again is tried at most 30 s later
  (`melosik-lms`, `Backoff`), and LMS may hold its state back for 2.5 s: up to about 35 s,
  usually a few seconds. After a shorter absence nothing is heard: LMS does not send the stream
  again to a player that only lost its connection.
- A new ring drops the answer still to be told, and so does `alarm.ring_max_min` elapsed since
  it was given.
- Limits:
  - an answer whose order is on its way when the app stops is lost: it is owed, thus saved, only
    once the order has failed, 3 s later at most;
  - an alarm on the built-in sound has no state on the server, so only the music started again is
    stopped;
  - a built-in ring that started with the server away did not pause what the server played: LMS
    may send that stream again to a player back within 300 s, and Répéter lets it play once the
    10 s are over;
  - a snooze told late ends later on LMS than here. The device rings at its own end, but the
    stream comes with the one of LMS: the local sound may wait `alarm.fallback_delay_s` for it;
  - when the link is lost while the order of Répéter is in flight, the end of that snooze may be
    told only as the end of a snooze, and a server that missed the snooze goes on playing.
- The answer is for the server that rang. With another one found by the search, it is kept and
  told once the usual server is back, under the same conditions; an order still in flight at the
  change is kept too, and may be told twice. Choosing another server by hand drops it.
- While the player is away, LMS may forget it, and says at its return that the alarm is idle. The
  local ring then goes on, until Arrêter, Répéter or its own end: only a state told while the
  player stayed connected since the start of the ring ends it. An alarm stopped from another
  client during the cut looks the same, and rings on here too. So does one stopped there up to
  about 2.5 s after the return: LMS itself sends stop orders to a player that comes back, and
  believing them would cut a ring nobody stopped.

### One-shot alarm rung without the server

LMS turns a one-shot alarm off only when it starts it itself (`sound`, `Slim/Utils/Alarm.pm`,
9.1.2). When its time passes while LMS is stopped, or has forgotten the player, it stays on there
and LMS plans it for the next of its days. An alarm that rang here is therefore turned off here, and
the server is told to do the same (D-64).

- **Told** with `alarm update id:<id> enabled:0`, which leaves the rest of the alarm as it is, once
  the list of the server was read, and only if the alarm in it is the one that rang: same id, on,
  one-shot, same time, days, source, volume and shuffle. Changed, deleted, or already off there, it
  is not owed any more and follows the server.
- The order leaves with a list handled at least 30 s after the time of the alarm: a server whose
  clock is a little behind may still ring it by itself. Until then the alarm shows as off here,
  whatever that list says, and the next one, a minute later at most, sends the order.
- **A ring uses up every one-shot alarm it covers**: those due at the same minute, and those that
  one catch-up brings back together. Each is turned off here and owed on its own. A repeating alarm
  among them stays as it is, and so does an alarm that a jump of the clock left further behind.
- **A clock set back after the ring**, by more than `alarm.catch_up_max_min`, or from the screen by
  whatever gap, was wrong at the ring: the alarm is on again here, the RTC wake is armed for it,
  nothing is owed any more, a WARN says so, and it rings at its real time. That holds after an
  answer as well, and only while the alarm is still the one that rang: changed, turned off or
  deleted since, on the screen or in a list of the server, it stays as it was made.
- **A server that still announces the alarm** has not come to it: its next alarm is that one, or one
  before it. The clock here may be the one ahead, so the alarm stays on here and nothing is sent,
  but the end stays owed: a clock set back makes the alarm ring at its real time, a server that
  rings it turns it off by itself, and one that went past it is told with the next list. An
  announcement left from before a cut only puts the order off to a later list. Before the first
  state of the server on a connection, nothing says where it is: the same holds, and that state has
  the list read again, about 2 s later at most.
- **Nothing is owed** for an alarm that the server rings, even when the built-in sound took its
  place here, nor to another server than [the usual one](#the-usual-server). Choosing another server
  by hand drops what was owed to the one left.
- **The screen comes first**: a change asked there for that alarm drops what is owed, even when the
  server then refuses the change, and waits for an order already on its way, 3 s at most. An order
  is not sent while a change is on its way.
- An order that failed is sent again with the first list read a minute or more after it: a server
  that just started may refuse for a while. A volume or a title that changes there has the list read
  sooner, which sends nothing more and leaves the alarm off here. After 5 failures, a restart in
  between included, a WARN says so and the alarm follows the server again: it may ring once more.
- 12 h after the time of the ring, nothing is told any more and the alarm follows the server.
  Someone who sees it still on there that late may count on it.
- A restart keeps what is owed, with its time. When the clock is behind that time, the age of the
  ring is unknown: the alarm is on again as above, unless its ring or its snooze is still to go on.
- An older app reads the file and ignores what is owed: a one-shot alarm rung here then follows the
  server, as it always did there.
- What is owed never costs the alarms: an entry of the file that cannot be read, written by another
  version or by hand, is dropped alone with a WARN, the answer to the server included. The alarms
  and the other entries are read.

When in doubt the alarm stays on (D-55), so these cases may ring once too often:

- an alarm whose entry could not be read in the list counts as no longer owed;
- after a small correction of the clock, an app that starts again in the minutes before the time of
  an alarm already answered cannot tell it from a wrong clock: the alarm rings once more;
- an alarm rung without any server, whose end stays owed, is on again after a start with a clock
  that lost the time, however old that ring is;
- the clock loses the time while the app runs, after a ring at the right time, and the app starts
  again before the clock is right: the file no longer holds that ring, and an alarm already answered
  rings once more if the clock comes back within `alarm.catch_up_max_min` after its time;
- a server lost again before its first state, and still away at that time the day after, or one
  whose state is not understood, is told nothing and the alarm stays on.

These cases turn off an alarm that may be wanted:

- within these 12 h, someone leaves the alarm on for the next day from another controller: they find
  it still on and keep it as it is, or turn it off and on again on purpose. When the list shows the
  same alarm, on, nothing tells it from one nobody touched;
- the board has a wrong time zone: an alarm rung here hours early, without the server, is turned off
  there too, and does not ring at its real time. The clock itself was right: nothing tells the ring
  was early;
- the clock is set back so late that the real time of the alarm is already `alarm.catch_up_max_min`
  behind: the early ring counts as its ring;
- the clock is set back, wholly or in part, while the app is stopped after an early ring, and shows a
  time already past the alarm when the app starts again. The app does not know of that part of the
  correction. Rung at a false 07:00 by a clock 12 min ahead, set right while the app is stopped, the
  alarm is off when the app starts at 07:03. What the clock goes back after the start is seen: by
  more than `alarm.catch_up_max_min`, the alarm is on again;
- the alarm is edited from here after its early ring, the server does not take the edit, and the
  clock is set back only then: the alarm stays off here until its list is read;
- the device sleeps between the early ring and the correction, or another alarm rings between two
  corrections: see [Time and RTC](#time-and-rtc);
- the clock that lost the time rings the alarm on its way, then is set forward: the alarm is off;
- the server was left for another by hand between the early ring and the correction: the alarms of
  the one left are not turned on again.

### The usual server

The usual server is the one the copy comes from: the first whose list was read, then the one
chosen by hand (Settings > LMS server, or another address in the config or on the command line).
Going back to the automatic search does not change it. It is saved with the copy, in
`alarms.toml`; a file from before has none, and the first server listed becomes it.

It is known by its **UUID**, which LMS keeps across its restarts and its changes of address, and
gives in `serverstatus` and in the discovery reply. The app reads the first at each reading of the
list. A server that gives none is compared by its address.

| The server joined | Copy | An alarm of the copy that comes due |
|---|---|---|
| the usual one, at any address | follows it | rings with its stream, or with the built-in sound after `alarm.fallback_delay_s` |
| not identified yet, at the address of the usual one | kept | same |
| not identified yet, at another address | kept | rings at once on the built-in sound |
| another one, found by the search | kept, in memory and in the file | rings at once on the built-in sound |
| another one, chosen by hand | replaced by its list | as for the usual one, which it now is |

With another server than the usual one:

- nothing about the alarms of the copy is sent to it: no change, no deletion, no snooze, no stop,
  no switch. The screen refuses the changes and says why ([ui.md](ui.md#alarms-screen));
- its list, its player's switch, its default volume and its alarm state are not applied to them;
- the music it plays is paused when an alarm of the copy rings, as for any alarm on the built-in
  sound: that is about its music, not about an alarm. When the ring ends (Arrêter, Répéter or
  `alarm.ring_max_min`), the engine drops whatever that server plays before the built-in sound
  stops, so that nothing of it is heard. The server is not told of it (no `DSCO`, on which LMS
  would start its next track): LMS 9.1.2 still shows the track as playing, and "Play" there does
  nothing, the player stays silent. Choosing a track plays again;
- a server not identified yet is told nothing at all, not even that pause: its music is silenced in
  the player only;
- **an alarm that this other server has for this player still plays**, through it, as music does:
  without a ring screen, a local fallback nor a snooze. Turn it off there if it is not wanted.

When the usual server is joined again, the copy follows it again without a restart, and the answers
owed to it are told to it. The app does not go back to it by itself: with the automatic search it
stays with the server it is on as long as that one answers
([lms.md](lms.md#server-discovery)). "Choose a server" on the Alarms screen, or a restart of
the app when only the usual server answers, brings it back.

Limits:

- a server chosen by hand is taken as the usual one even when it is a new LMS at a known address,
  but only until a server first says who it is after the choice. An LMS reinstalled later at that
  address is another server, to be chosen again on the screen, at the same address;
- a choice of the address already joined is not saved before that server says who it is: a restart
  of the app before that loses it, and it is to be made again;
- between the join and the first reading, a server at the address of the usual one is taken for
  it. If another LMS took that address meanwhile, an answer owed may be told to it;
- the name shown is the one of the discovery reply, asked once per address. A server that does not
  answer it is named by its address, and its first list waits for that second;
- a server not identified yet when the ring ends, which turns out to be the usual one, is not told
  of the drop either: it shows its track as playing until another one is chosen;
- with the command queue of the engine full at the end of the ring, the drop is tried again one
  second later and may hit a stream started meanwhile. Without that, a stream whose start reached
  the engine just before the drop goes with it, and one that comes just after plays.

### Ring kept when the server changes

A ring or a snooze in progress does not end because the player joins another server:

- the ring goes on with the built-in sound, at the volume it had, and ends with Arrêter or after
  `alarm.ring_max_min`. A snooze rings at its end, at its own volume;
- the new server has no say in it: its list, its alarm state, a stop it commands and its player's
  switch turned off speak of its own alarms;
- after a choice by hand, nothing done with the ring is told to the new server, nor kept for the
  old one: Arrêter is silent here. With a server found by the search, the answer is
  [kept for the usual one](#answer-given-while-the-server-is-away);
- after a choice by hand, an alarm of the new server that comes due rings as usual, and takes the
  place of that ring or of that snooze;
- what the server left was playing is dropped at the change: it is not taken for the alarm of the
  new one, and is not heard when the built-in sound ends. The server joined, which never started
  that stream, is told nothing of it.

Limit: music started during that ring by a server chosen by hand is not dropped at the end of the
ring. It goes on once the built-in sound stops.

A ring kept after a choice by hand stays apart from its first server, even once back there. It is
saved with that mark: a restart takes it up again, before or after the list of the new server is
read. A power cut before that server has said who it is leaves the ring to the old one; the list
read after the restart then keeps it the same way.

### After a restart

The ring or the snooze in progress is in `alarms.toml` from its start to its answer. When the
app starts:

| Saved | Effect |
|---|---|
| a ring whose alarm was due less than `alarm.ring_max_min` ago | rings again at once, with the same source rules |
| a ring due earlier | nothing, WARN |
| a snooze whose end is to come | goes on; the RTC wake is armed for its end |
| a snooze that ended less than `alarm.ring_max_min` ago | rings at once |
| a ring or a snooze answered, or ended alone | nothing |
| an alarm since deleted or turned off | nothing; a one-shot alarm that LMS disabled because it rang still rings |
| a ring or a snooze more than a day ahead of the clock | set aside: the clock has lost the time |

- **A clock that lost the time** (an RTC without its backup, back in 1970) tells nothing about the
  age of the ring. It is set aside with a WARN, without a sound nor an RTC wake, and stays in the
  file. When the clock is set, the table above applies, once: the catch-up does not ring the same
  alarm again. Without a network nothing sets the clock: the ring stays set aside, across restarts
  too, and does not sound. A new ring takes its place; the alarm deleted or turned off removes it.
- `alarm.ring_max_min` is checked again when a ring or a snooze read from the file starts to
  sound, as the clock may have been corrected since the start. A Répéter asked since the start
  always rings at its end, and so does a snooze read from the file that a clock set back has
  shortened. One that the clock jumps past by `alarm.ring_max_min` or more, without having been
  shortened since the start, does not ring: a clock that was behind at the start and is then put
  right looks the same, and that snooze is as old as it seems. Only a clock set forward by mistake
  over a snooze read from the file, and not shortened since, loses it.
- With **a clock ahead at the start**, by `alarm.ring_max_min` or more, the ring looks over: it is
  dropped with a WARN, and lost.
- **A ring that crashes the app** is resumed at each restart by the supervisor, for up to
  `alarm.ring_max_min`.
- Another alarm that came due while the app was stopped, recently enough to be caught up, takes
  the place of the saved ring or snooze.
- The ring waits for neither the server nor the screen: the local sound starts with the app, and
  gives way to the stream of the server as in any ring.
- The file is written after the sound starts and after the answer: **a power cut right after
  Arrêter, before the write, rings again** at the next start, and so does an app stopped at that
  moment. The other way round, a cut right
  after the start of the ring is an alarm missed, caught up as
  [below](#time-and-rtc).
- An older app ignores the ring in progress, and stays silent after a restart.
- What the server is still to be told survives the restart too, and waits for its return: the
  [last answer](#answer-given-while-the-server-is-away) and the
  [one-shot alarms rung without it](#one-shot-alarm-rung-without-the-server).

## The player's switch

LMS has a switch per player, the `alarmsEnabled` pref, above the switch of each alarm. An alarm
rings only when both are on.

- The two travel apart: each alarm of the local copy keeps its own state, and the copy holds the
  player's switch next to them (`alarms_on`), saved together. A file without `alarms_on` reads as
  on: the app that wrote it had already saved every alarm off when the switch was off, and the
  next list gives back their own states.
- An update rolled back by RAUC puts an older app on the same file. It ignores `alarms_on`, so
  that with the switch off it arms the alarms whose own state is on, until its first read of LMS
  saves them off: without LMS after the rollback, they ring. `FILE_VERSION` stays 1: another
  version would leave it without any saved alarm.
- The switch is applied before the alarms read with it: alarms that were on under a switch that
  went off never look on, not even for a moment.
- While it is off, no alarm is armed, the RTC included, and the ring or the snooze of a repeating
  alarm ends. A one-shot alarm that already rings goes on, as when LMS disables it
  ([Time and RTC](#time-and-rtc)); one that does not ring yet has no 30 s grace. Its snooze ends
  when the switch goes off, but not when LMS disables the alarm because it rang. The switch of
  [another server](#ring-kept-when-the-server-changes) ends neither.
- On the screen every alarm is off, and there is no next alarm. The editor saves the alarm's own
  state, not the one shown. An alarm seen on since the editor opened, then off, is saved on when
  its time, its days or its repeat were changed there ([ui.md](ui.md#alarms-screen)).
- An alarm turned on or added from the device turns the player's switch on too, once LMS took
  the alarm: the other alarms whose own state is on come back with it. When LMS takes the alarm
  but not the switch, the alarm shows off, with a banner that says so
  ([ui.md](ui.md#alarms-screen)); turning it on again sends both commands again.
- The device has no screen for this switch alone.

## Time and RTC

- NTP when the network is there, RTC otherwise. The RTC must keep time during power cuts: the
  3S UPS module powers the board on battery; exact source of the RTC to be confirmed
  ([system.md](system.md)).
- The RTC and the standby exit by RTC alarm are declared in the config (D-15). Board values:
  SQ-17.
- Without an alarm RTC in the config, on a desktop for example, the local alarm sounds only if
  the app is running: it does not wake the machine from sleep.
- The alarm logic is checked every second against the system time, in the zone of the process,
  the same as the Clock and the night hours
  ([architecture.md](architecture.md#time-settings-and-time-zone)). A new zone moves the next
  alarm and the RTC wake at once. Where the config names no `system.clock_command`, the zone is the
  system's (`TZ`, `/etc/localtime`), read again every minute and cached by the time zone library:
  a change made outside the app then takes a few minutes. Without a zone the last one stays (UTC at
  start), with an ERROR logged at each change of that state. The image must carry the zone files: no
  database is bundled.
- A time change (NTP correcting, daylight saving switch) is picked up at the next check. A change
  made from the app, and the first correction by the network that the app sees, are checked at once,
  and the RTC wake is armed again. On a
  daylight saving day an alarm rings once at its local time; an alarm in the skipped hour
  rings an hour later, at 03:30 for 02:30 (RFC 5545); in the repeated hour, the first time
  only.
- The server and the device may be in different time zones: the alarm times are local to the
  device. The times of the two sides then no longer match, and an answer given on the server is
  ignored when the due time of the alarm it rings [is known](#answer-given-on-the-server), since it
  is another one. When it is not known, the answer may still count.
- When the app starts or the clock jumps forward, an alarm missed by less than
  `alarm.catch_up_max_min` (10 min) still rings, once. One that a jump of the clock left further
  behind does not ring, and a WARN says so. A one-shot alarm kept on for the last 30 s before its
  time (below) goes off with a WARN of its own, since its server already turned it off.
- **What the screen announces rings**: that is the aim, and an alarm may ring once too many rather
  than be missed. Three known cases still miss one that repeats, without a warning; a one-shot alarm
  has [a few more](#one-shot-alarm-rung-without-the-server):
  - the app stops after a ring, the clock goes back while it is stopped, and the app starts again
    only once the clock is past that ring. An alarm due while it was stopped, up to the time of that
    ring, is not caught up. A clock that goes back by more than `alarm.catch_up_max_min` before the
    app stops is no such case: the file no longer holds the early ring;
  - the device sleeps between an early ring and the correction, since the time asleep is not counted
    in how far the clock was set back. The board never sleeps, a desktop may;
  - two alarms ring early with a correction after each, neither of more than
    `alarm.catch_up_max_min`: the first does not ring again, even when both corrections together are
    more than that.

  When the clock goes back before the last ring:
  - set by hand from the app, the last ring is forgotten, by whatever gap, and the file says so: an
    alarm that rang because the clock was set past it rings again at its time. So does another alarm
    due in the last `alarm.catch_up_max_min` before the new time, at once, even when the check of
    every second saw the new time before the app was told of the change;
  - set by the network just after network time was turned on from the app: the same, once. Set to
    07:02 by hand, the alarm of 07:00 rings and is stopped; network time turned back on takes the
    clock back to 06:55, and the alarm rings again at 07:00. This ends at the first time the network
    gives, also when the clock was already right, or when network time is turned off; an app that
    restarts forgets it. The app reads the state of the device every 5 s meanwhile, every minute
    after 5 minutes without a time: an alarm that rang before the correction, and whose time comes
    again before that reading, does not ring again;
  - moved by anything else (network, a command typed over SSH, the RTC), what counts is how far the
    clock was set back since the ring, not how far ahead of it the ring is. Up to
    `alarm.catch_up_max_min`, the last ring still counts: a small correction does not ring twice an
    alarm just answered, and the next alarm shown is the one after it. Further, the last ring no
    longer counts, and the alarms from there on ring at their time. After a restart the
    distance is counted from the restart when the last ring is already past. One still to come no
    longer counts, unless it is within `alarm.catch_up_max_min` and still sounds or is snoozed.

  Each time the last ring no longer counts, a one-shot alarm that rang is [on
  again](#one-shot-alarm-rung-without-the-server) with the others. The ring that is sounding does
  not start again.
- The end of a snooze is a time of the clock: a clock set forward past it rings at once. A clock set
  back never makes a snooze longer than its duration, counted from the new time.
- **The longest ring is real time**, `alarm.ring_max_min` counted on a clock nobody sets: whatever
  the changes of the clock during a ring, back, forward or both, it ends neither sooner nor later,
  and the local sound is not held, whoever plays. A ring started before its time by a clock set
  forward, then set back, lasts its whole length from the time of the alarm. The ring saved in the
  file follows the clock, so that a restart goes on with what was left.
- The server disables a one-shot alarm when it starts to ring it. A list that disables a one-shot up
  to 30 s before its local time does not silence the local alarm: it rings at that time, and is off
  from then on, rung or not, without waiting for a read that a lost server would not give. A clock
  that jumps past the catch-up window during those 30 s turns it off without a ring. So a one-shot
  disabled by hand in those 30 s still rings once. One disabled by hand while it rings looks the
  same: only the end of the ring on the server, or Arrêter, ends it.
- With a server clock more than 30 s ahead, the local backup of a one-shot alarm is lost if the
  list is read earlier than 30 s before the local time.
- A last ring more than `alarm.catch_up_max_min` ahead of the clock is ignored with a WARN, so that
  it does not hold the next occurrences back, but it stays in the file. If the clock had lost the
  time, it counts again once the clock is set: an alarm already answered does not ring twice. If it
  was stamped by a clock that was ahead, it is dropped when the clock runs to within
  `alarm.catch_up_max_min` of it. An app that starts again just then drops it too, and the alarms
  from there on ring.
- With `rtc.wake`, the RTC is armed with the next due time (alarm or snooze) at start and at
  each change; a refused wake is logged and tried again a minute later, or at once if the clock
  went back. Without an RTC or with
  `rtc.wake = false`, a WARN at start says that alarms ring only while the app runs.

## Battery

- The INA219 gauge of the UPS module says whether the device is on battery and what remains.
  The app turns its readings into a state, a charge while on battery and a low mark
  ([architecture.md](architecture.md#battery)), sent to the UI; the local alarm does not
  depend on them and keeps working. Without a gauge in the config, nothing is read.
- On a low battery the light of the day goes down ([ui.md](ui.md#battery)), never that of a ring.
  Proposed: Wi-Fi kept to try the LMS alarm.
- Low battery before an alarm: the local alarm sound keeps priority over everything else.

## Screen during the night

Night mode on a #000 background (amber, dimmed white or dark red), switched by the light
sensor, or by the time without a sensor: [ui.md](ui.md#night-mode).

- An alarm, from LMS or local, lights the screen fully at once, without a fade, on the alarm
  screen. Above the night Clock, its header and its time take the color of the night theme;
  Répéter stays amber and Arrêter white in every theme (SPEC, Q1-A).
- The night Clock stays underneath. After Stop or Répéter it is back, dimmed, without passing
  through the day Clock: the touch that ends the alarm, and what follows within a second, do
  not count as a use of the screen. If the screen was in use when the alarm rang, the usual
  delay runs from the last touch before it.
- The physical buttons act on the alarm at the first press, screen lit or not.

## Tests

- In CI: alarm logic with a simulated clock (time change, daylight saving, alarm missed at reboot,
  ring and snooze taken up after a restart, server list changes, each state the server tells,
  answers told at its return, another server joined during a ring, the usual server lost, back,
  moved to a new address or replaced by hand, a one-shot alarm rung without the server and what
  became of it there since, or rung early by a wrong clock, the file of the alarms read by an older
  app, the volume of a ring at its bounds, across its snoozes, its sounds and a restart), the app's
  alarm task on a paused clock with a fake engine and a fake RTC, the alarm sound mixed by the
  engine at its own volume with the playback volume at zero, and turned while it plays without a
  step larger than the one of the music.
- On the [LMS bench](tests.md#lms-bench): another client adds an alarm of a real LMS,
  switches all the player's alarms off, turns this one on, snoozes and stops it, and the local
  alarm follows
  (`the_local_alarm_follows_the_one_of_the_server`, up to 3 min: LMS sets alarms to the minute).
  An alarm on the built-in sound leaves a stopped and a playing player as they are, and keeps its
  source and its repeat (`an_alarm_with_the_built_in_sound_does_nothing_on_the_server`).
  A favorite and an album found in the menus play from the server at the alarm time, and the
  built-in sound from the app; an alarm put back on the current playlist is listed without a
  source and plays the queue (`an_alarm_plays_what_was_picked_for_it`).
  With the connections of the player and of the controller cut during the alarm, Arrêter silences
  the device and the server stops once they are back
  (`an_alarm_stopped_with_the_server_away_stops_there_at_its_return`).
  A one-shot alarm that comes due while LMS has lost the player rings here, is still on there at the
  return, then is turned off there and has no next ring
  (`a_one_shot_alarm_rung_with_the_server_away_is_turned_off_there_at_its_return`, up to 4 min).
- On the board: protocol below, run by the human.

## On-board validation

1. Normal LMS alarm: the chosen source plays, the alarm screen shows.
2. Server stopped before the time: the embedded alarm sound starts on time.
3. Network cut: same.
4. Mains unplugged during the night: the alarm sound starts on battery.
5. Snooze and Arrêter during the alarm sound, and during the server's alarm.
6. App restart just before the time: the alarm is not lost.
7. Alarm snoozed, then stopped, from another LMS controller: the ring screen closes, comes back
   after the server's snooze duration, then closes for good.
8. Alarm deleted while it is snoozed: it does not ring again, and the LMS web page no longer
   lists it.
9. All the player's alarms switched off from LMS, then one turned on from the screen: the others
   that were on show on again, and the alarm rings.
10. Alarm on a radio, then on an album, both picked on the screen: each plays at its time, with
    its name in the header.
11. Alarm on the built-in sound, network cut: it rings at its time, with "Alarm · Built-in
    sound", and Snooze and Arrêter act on it.
12. App killed during the ring, then during a snooze: it rings again at once, then at the end of
    the snooze.
13. Mains and battery cut during the ring: it rings again once the board is powered.
14. Wi-Fi cut during the ring, Arrêter, Wi-Fi back: the music does not go on, with a radio and
    with an album. Same with Répéter: silence, then a ring at the end of the snooze.
15. Two servers, automatic search, the usual one stopped: the other is joined, the Alarms screen
    names the absent one, and its next alarm rings on time on the built-in sound.
16. Alarm on the built-in sound, Wi-Fi off, knob turned both ways during the ring: the sound
    follows without a click and never goes silent. After Répéter it comes back at that volume.
17. Alarm on a radio, knob turned during the ring, then Arrêter: the volume of the music is the one
    from before the alarm.
18. Alarm on a radio, Répéter, music started and the knob turned down to 0 during the snooze: the
    second ring is heard at once, at the level of the first.
19. One-shot alarm with the server stopped, then the server started again within the hour: it is off
    on the LMS web page at most two minutes after the Clock shows the server back.

The full protocol, with the daylight saving, power cut and memory checks, goes with the task.
