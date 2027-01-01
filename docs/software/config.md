# Config file and command-line options

Contract set by SQ-1 ([architecture.md](architecture.md)); implemented by `melosik-config`
(SQ-22). The board values come from SQ-17. Values that a later task still has to fix are
marked "proposed".

## Where the config comes from

1. `--config <file>`: this file only. A missing file is an error.
2. Otherwise `$XDG_CONFIG_HOME/melosik/melosik.toml` (`~/.config/melosik/melosik.toml` when
   the variable is unset), if it exists.
3. Otherwise `/etc/melosik/melosik.toml`, if it exists. The board image installs it there,
   read-only.
4. Otherwise the built-in defaults: a desktop without hardware (see [below](#built-in-defaults)).

Precedence, highest first: command-line option > environment variable (`SLINT_BACKEND`,
`MELOSIK_LOG`) > config file > built-in default. `--print-default-config` prints the built-in
defaults as TOML; `--check-config` loads, validates, prints the result and exits.

Example files in the repository, both parsed by the tests of `melosik-config`:

| File | Use |
|---|---|
| `src/app/config/desktop.toml` | desktop without hardware ([example](#desktop-without-hardware)) |
| `src/system/melosik/enclosure-a.toml` | enclosure A board, installed as `/etc/melosik/melosik.toml` by the image (SQ-4) ([example](#enclosure-a-board)) |

## Rules

- Format: TOML, UTF-8. The first key is `version = 1`; another value is an error.
- **Section absent, feature disabled.** The hardware sections (`[display]`, `[backlight]`,
  `[light_sensor]`, `[battery]`, `[rtc]`, `[eq]`, each `[inputs.<control>]`) turn on their
  feature when present. Without them:

  | Absent | Effect |
  |---|---|
  | `[display]` | headless: player only, no UI |
  | `[backlight]` | no brightness control; night mode only darkens the colors |
  | `[light_sensor]` | night mode follows the time, unless the user chose otherwise (`from` and `to` of [`[night]`](#night)) |
  | `[battery]` | no battery indicator, no low-battery behavior |
  | `[rtc]` | no wake by RTC; the local alarm sounds only if the app runs |
  | `network.wpa_socket` | no Wi-Fi: no list, no join |
  | `network.wired` | the cable is not shown |
  | both `[network]` keys | the "Network" row of the settings is not shown |
  | `[eq]` | no equalizer, no limiter: the signal is untouched |
  | `[inputs.<control>]` | the control does not exist; the touch screen stays the fallback |

  The other sections (`[player]`, `[server]`, `[audio]`, `[alarm]`, `[night]`, `[paths]`,
  `[ui]`, `[log]`, `[system]`) always apply, with the defaults below for the missing keys.
- An unknown section or key is an error (`deny_unknown_fields`): a typo must not silently
  disable a feature.
- A device that is configured but missing at start (no file, no GPIO line, no ALSA device)
  logs a `WARN` naming the key and the path, disables that feature, and the app goes on. The
  audio output is retried every second. So one config serves radios built with fewer parts:
  [parts left out](#parts-left-out).
- Paths are absolute. `~` and variables are not expanded, except the XDG defaults computed by
  the app.

### Parts left out

The config of the board describes every part. A radio built without one of them keeps that config,
and the log names once per start each missing part that it can detect.

| Missing | What the radio does |
|---|---|
| battery gauge | no battery on the screen, no low battery, no choice of bar or percentage. `WARN battery: none found`. It is still looked for every `battery.poll_s`, and taken up if it answers later |
| light sensor | as without `[light_sensor]`: the night follows the hours or the choice of the user, the brightness is fixed, and the settings offer neither "room" nor following the light |
| Snooze button | nothing to detect, its key never comes: the screen repeats an alarm and stops it, Standby stops it |

A gauge that breaks while the radio is off looks the same as no gauge: only the log tells. One that
stops answering once it has, or that is there but cannot be read, shows as
[not responding](architecture.md#battery) after three failed readings, with one `WARN`.

### Error messages

A malformed file stops the app with exit code 2 and one line per error on stderr:

```text
melosik: config error: /etc/melosik/melosik.toml:14:9: inputs.knob.source: unknown value "gpi", expected one of "evdev", "gpio", "keyboard"
melosik: config error: /home/me/.config/melosik/melosik.toml:3:1: displya: unknown section
melosik: config error: --scale: 7.0 is outside [0.5, 3]
melosik: config error: /tmp/x.toml: cannot read: No such file or directory
```

Format: `melosik: config error: <file>[:<line>:<col>]: <key>: <problem>`, or
`<option>: <problem>` for a command-line option. The key is the full dotted path.

Exit codes: 0 normal stop, 1 other error, 2 config or command-line error, 70 internal
watchdog ([architecture.md](architecture.md#watchdog-and-app-alive)).

## Schema

Types: `string`, `int`, `float`, `bool`, `path`, `duration` in the unit named by the key.

### Top level

| Key | Type | Default | Meaning |
|---|---|---|---|
| `version` | int | required in a file | config format version, `1` |

### `[player]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `name` | string | host name | player name shown in LMS; a rename done in LMS wins ([identity](architecture.md#persistent-data)) |
| `mac` | string `ab:cd:ef:12:34:56` | from `identity.toml`, otherwise random and saved | player ID for LMS |

### `[server]`

Without `host`, the server is the one chosen on the screen, kept in `settings.toml`, or the
first one found. With `host`, here or by the `-s` option, that server is always used: the choice
kept is ignored but not erased, and the LMS server page says that it cannot be changed
([lms.md](lms.md#server-discovery)).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `host` | string | absent | LMS host name or address, which locks the choice on the screen; absent: the server chosen there, or UDP discovery on port 3483 |
| `slimproto_port` | int | 3483 | SlimProto port |
| `http_port` | int | 9000 | JSON-RPC, Cometd and cover art port, of `host` and of a server found by the automatic search; a server chosen on the screen has its own |

### `[audio]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `output` | string | `"default"` | ALSA PCM name (`hw:…`, `plughw:…`, a name from `asound.conf`); `plughw:` and `default` convert and resample in alsa-lib on the audio thread, so on the board use `hw:` with `rates`; `"file:<path>"` writes what is played at real-time pace, WAV if the path ends in `.wav`, raw S32 little-endian otherwise, rewritten at each track open, size unbounded, a test tool to point at the data partition; `"null"` discards it at real-time pace. The file is created when the output is built, so a bad path shows at start; an output that cannot be built is logged as a `WARN` naming `audio.output` and retried every 5 s, the app keeps running ([audio.md](audio.md#outputs)) |
| `file_stamps` | path | absent | with a `file:` output, also writes when each write's first frame leaves the virtual buffer, on `CLOCK_MONOTONIC`, rewritten with the file; a test tool, format in [tests.md](tests.md#stamped-captures) |
| `alsa_buffer_ms` | int | 40 | ALSA buffer time (squeezelite `ALSA_BUFFER_TIME`), asked as a nearest value; also the virtual buffer of `file:` and `null` |
| `alsa_periods` | int | 4 | ALSA period count (squeezelite `ALSA_PERIOD_COUNT`), asked as a nearest value |
| `stream_buffer_kb` | int ≥ 64 | 2048 | compressed stream buffer (squeezelite `STREAMBUF_SIZE`, 2 MiB); below 64 KiB a full buffer drains before the stream reader rechecks it (100 ms) and FLAC underruns |
| `output_buffer_kb` | int | 3445 | decoded audio buffer (squeezelite `OUTPUTBUF_SIZE`, 3 528 000 bytes, 10 s at 44.1 kHz) |
| `rates` | list of int | absent | sample rates the output accepts; a track at another rate is converted (see `resample`); absent: nothing is converted, and a rate the device refuses is an output error (with `hw:`, list its rates) |
| `mixer` | string | absent | ALSA simple control for the volume, `name` or `name,index`, on the card of `output`; absent: software volume. A missing control is logged once per track opening and the volume falls back to software; under the built-in alarm sound it is asked again every second ([audio.md](audio.md#outputs), Mixer) |
| `realtime_priority` | int 1–99 | absent | `SCHED_FIFO` priority of the audio thread; absent: normal priority; refused (no right): a warning, normal priority |
| `close_idle_s` | int | absent | close the output after this many seconds stopped or paused, reopen it at the next sound; absent or 0: keep it open. While it is closed another ALSA client can take a `hw:` device, and the next sound, the local alarm included, waits until it is free (retried every 5 s) |
| `output_delay_ms` | int 0–500 | 0 | what the hardware adds after the sound card and ALSA does not see, in ms: counted in the elapsed time and in a timed start of a sync group, never in the wait for the output to be empty ([audio.md](audio.md#output-delay)) |
| `status_port` | absolute path | absent | serial port on which the bridge of the amp writes its status lines. The app only listens to it, and tells the errors of the amp in the log ([audio.md](audio.md#errors-of-the-amp-in-the-log)); absent: nothing is opened. A port that is missing or goes away is logged once and tried again every 2 s; one that stays open without a status line for 10 s is logged once. For a USB port give a link of udev: the kernel numbers `ttyACM` in the order the devices appear |
| `resample` | `"auto"`, `"off"` | `"auto"` | `auto`: a track at a rate missing from `rates` is converted to the nearest higher rate of `rates`, else the highest; a track at a listed rate is played bit for bit. `off`: such a track is an output error when the device refuses its rate. Without `rates` nothing is converted ([audio.md](audio.md#rate-conversion)) |

### `[alarm]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `sound` | path | built-in sound | file played by the local alarm; unreadable: built-in sound, error logged |
| `fallback_delay_s` | int | 30 | delay D after the alarm time before the local sound plays if no server stream is heard (a stream at volume 0 is not) |
| `catch_up_max_min` | int | 10 | at start or after a clock jump, an alarm missed by less than this sounds; a ring no longer counts once the clock is set back by more than this, see [alarm.md](alarm.md) |
| `snooze_min` | int ≥ 1 | 9 | snooze duration until the server has told its own (`alarmSnoozeSeconds`) |
| `ring_max_min` | int ≥ 1 | 60 | an alarm nobody stops or snoozes ends by itself after this long |
| `volume` | int 0–100 | 50 | local alarm sound volume of an alarm without its own, while no server ever gave a default alarm volume ([alarm.md](alarm.md#sources-of-truth)) |

### `[eq]` (absent: no equalizer)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `filters` | list of tables | `[]` | biquads in order: `{ type, freq_hz, q, gain_db }`, `type` in `lowpass`, `highpass`, `peaking`, `lowshelf`, `highshelf`, `notch`; `freq_hz` 1 to 384 000, and under half the lowest rate of `audio.rates`; `q` 0.1 to 100; `gain_db` −24 to 24, read by `peaking` and the two shelves only |
| `preamp_db` | float | 0.0 | gain before the filters, −24 to 24 |
| `limiter.threshold_db` | float | required in `limiter` | peak no sample leaves above, −60 to 0 dBFS |
| `limiter.release_ms` | int | 100 | time constant of the return to unity gain, 1 to 10 000 ms |

The section applies to the server stream and to the local alarm sound, before the volume. A
value out of its range stops the app with the key named, and so does a `limiter` without
`threshold_db`: `release_ms` alone would leave the speaker without a limiter and say nothing. No
`limiter` key at all means no limiter. Without `audio.rates` the rate is only
known when a track opens the output: a filter at or above half of it is left out of that track,
with a warning, and the others run. With an equalizer the volume, in software or on
`audio.mixer`, never goes above unity, so that nothing leaves above the threshold.

The chain, its order and its limits: [audio.md](audio.md#equalization). The values for the
RS100-4 speaker: [hardware/audio.md](../hardware/audio.md#high-pass-filter).

### `[display]` (absent: headless)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `backend` | string `auto`, `linuxkms`, `winit` | `auto` | Slint backend; `auto` follows `SLINT_BACKEND`, then Slint's choice. `linuxkms` is refused when `/dev/dri` has no `card*` and neither `SLINT_DRM_DEVICE` nor `SLINT_BACKEND_LINUXFB` is set; a window that cannot open is logged as an error and the player and the alarm run without a screen |
| `size` | string `WxH` | screen size | window size on a desktop; ignored by `linuxkms` |
| `fullscreen` | bool | false | full screen on a desktop |
| `diagonal_mm` | float | absent | screen diagonal, for the scale ([architecture.md](architecture.md#adaptable-ui-d-16)). It does not enlarge the keys of a strip, whose size follows from its height alone |
| `scale` | float 0.5–3 | computed | forces the scale; without effect on a strip |
| `rotation` | int 0, 90, 180, 270 | 0 | screen rotation on `linuxkms`, passed as `SLINT_KMS_ROTATION` unless that variable is already set; no effect on `winit` |

### `[backlight]` (absent: no brightness control)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `path` | path | required | sysfs backlight directory (`/sys/class/backlight/<name>`) |
| `min_percent` | int | 5 | lowest level of the night Clock, so the screen never goes fully dark by accident, and its level until the user chooses one; also of the pages, the day level and the slider preview (a page never goes under 5 %); at most `night.max_percent` |
| `in_settings` | bool | true | offers the two levels of the screen in the settings; see [what the screen offers](#what-the-screen-offers) |

### `[light_sensor]` (absent: night mode by the time)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `path` | path | required | IIO device directory (`/sys/bus/iio/devices/iio:deviceN`) |
| `channel` | string | `"in_illuminance"` | channel prefix; `_input` is used if present, otherwise `_raw`, `_offset` and `_scale`, read again at each poll |
| `poll_ms` | int | 1000 | read interval, at least 100 |
| `in_settings` | bool | true | offers what the sensor allows in the settings: following the light of the room, and the night when the room is dark; see [what the screen offers](#what-the-screen-offers) |

### `[night]`

When the night Clock shows, and how bright it is: [ui.md](ui.md#night-mode).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `dark_lux` | float 0–120000 | 2.0 | it is night at or below this reading |
| `light_lux` | float 0–120000 | 6.0 | it is day at or above this reading; above `dark_lux` |
| `bright_lux` | float 0–120000 | 200.0 | the screen that follows the room reaches its day level at this reading; above `light_lux` |
| `hold_s` | int 1–3600 | 30 | how long the readings must stay past a threshold before the screen follows |
| `from` | string `HH:MM` | `"22:00"` | start of the night, local time, when the hours decide: without a sensor, while it is silent, or when the user chose the hours |
| `to` | string `HH:MM` | `"07:00"` | end of the night; the window may cross midnight, and equal to `from` it is empty |
| `idle_s` | int 5–3600 | 60 | without a touch for that long at night, the night Clock shows |
| `max_percent` | int 1–100 | 20 | highest level of the night Clock, whatever the user chooses and whatever the light of the room |

**`dark_lux`, `light_lux`, `bright_lux` and `max_percent` are starting values**, not measurements
(`backlight.min_percent` of enclosure A, 8, is measured: its panel is black below). The sensor of
enclosure A sits under its top, behind a window whose transmission is not known yet, so the light
it reads is lower than that of the room. They are to be set from readings on the board. The night starts with the **day** Clock on, at its day
level, and ends with the **night** Clock on:
- `dark_lux` above the reading in the darkest room with the day Clock on;
- `light_lux` below the reading with a bedside lamp on and the night Clock showing.

If the first reading exceeds the second, the screen lights its own sensor and no setting works.
`bright_lux` is the reading in the room lit as for a normal evening or by daylight, from which the
screen needs all its light.

#### What the user chooses

The screen changes the values below. They are kept in `settings.toml`
([architecture.md](architecture.md#persistent-data)) and win over the config; a missing key was
never chosen.

| Key of `settings.toml` | Value | Never chosen |
|---|---|---|
| `day_percent` | int 5–100: the pages and the day Clock | 100 |
| `night_percent` | int from `backlight.min_percent` to `night.max_percent`: the night Clock | `backlight.min_percent` |
| `follow_room` | bool: the level goes from the night one to the day one with the light of the room | true with a light sensor |
| `night_mode` | `"hours"`, `"room"`, `"always"`, `"never"` | `"room"` with a light sensor, otherwise `"hours"` |
| `night_from`, `night_to` | string `HH:MM` | `from` and `to` of `[night]` |
| `battery_level` | `"bar"`, `"percent"`: how the charge shows on battery | `"bar"` |
| `time_format` | `"24h"`, `"12h"`: how every page writes a time | `"24h"` |
| `date_format` | `"long-month-first"`, `"long-day-first"`, `"day-month-year"`, `"iso"`: how every page writes the date | the long date in the order of the language |

- A level out of its bounds is brought back to the nearest one, never refused.
- A value that cannot be read counts as never chosen, and the log says so once.
- `"room"` without a light sensor counts as never chosen.

#### What the screen offers

`in_settings = false` is for a platform whose backlight, sensor or battery is there but must not be
set by the user. The setting is not shown, a value saved before is ignored, and the config alone decides.

| Hidden | Not offered, and ignored in `settings.toml` |
|---|---|
| `backlight.in_settings = false` | `day_percent`, `night_percent`, `follow_room` |
| `light_sensor.in_settings = false` | `follow_room`, and `"room"` in `night_mode` |
| `battery.in_settings = false` | `battery_level`: the charge shows as a bar |

A hidden sensor is still used: the screen follows the room and the night shows when the room is
dark, until the user chooses the hours, always or never. The indicator of a hidden battery still
shows. Without `[backlight]`, `[light_sensor]` or `[battery]`, or without the sensor or the gauge
they describe, nothing is offered for them either.

### `[battery]` (absent: no battery indicator)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `hwmon_name` | string | required, not empty | `name` file of the hwmon device to look for (the `hwmonN` number changes between boots) |
| `voltage` | string | `"in1_input"` | bus voltage file, mV |
| `current` | string | absent | current file, mA; absent: the app cannot tell battery from mains, the state stays unknown |
| `current_sign` | string `charge-positive`, `discharge-positive` | `charge-positive` | sign convention of the current |
| `curve_mv` | list of int | required without the two below | the pack voltages under load at 0, 10, … 100 %: eleven, each above the one before it. Straight lines in between, 0 % under the first, 100 % above the last. How to record it: [system.md](system.md#discharge-curve-of-the-battery) |
| `empty_mv` | int | required without `curve_mv`, refused with it | pack voltage read as 0 %, on one straight line up to `full_mv` |
| `full_mv` | int | required without `curve_mv`, refused with it | pack voltage read as 100 %, above `empty_mv` |
| `poll_s` | int | 10 | read interval, at least 1 |
| `low_percent` | int | 20 | 1 to 50; the battery is low at or below this charge, until it is more than 3 points above it. Only judged on battery, or in the unknown state |
| `low_light_percent` | int | 50 | 5 to 100; the most the pages and the day Clock are lit at while the battery is low. A lower level chosen by the user stays; the night Clock and a ringing alarm do not change |
| `in_settings` | bool | true | offers the choice between a bar and a percentage in the settings; false hides that row, not the indicator: [what the screen offers](#what-the-screen-offers) |

What the app makes of the readings: [architecture.md](architecture.md#battery).

### `[rtc]` (absent: no wake by RTC)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `device` | path | required | RTC device whose wake alarm is set (`/dev/rtcN`) |
| `wake` | bool | true | program the next alarm as the RTC wake time |

### `[network]` (absent: networks managed outside the app)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `wpa_socket` | path | absent: no Wi-Fi | control socket of `wpa_supplicant` for the Wi-Fi interface (`<ctrl_interface>/<interface>`); its config must have `update_config=1`, or a joined network is lost at the next start |
| `wired` | string | absent: no wired row | name of the wired interface, 15 bytes at most |

Left out on a desktop: the app then neither reads nor changes the networks of the machine. A
socket that does not exist yet is not an error: the app tries again while a screen shows the
networks. See [system.md](system.md#network).

### `[inputs.<control>]` (absent: control missing)

Controls: `snooze` (snooze bar), `standby` (standby button), `knob` (rotary encoder) and
`knob_button` (encoder push: plays or pauses, see [ui.md](ui.md#press-of-the-knob)). Each one picks
a `source`. An `evdev` or `gpio` device that is
missing at boot or goes away is opened again every 2 s, so it is read at most about 2 s after
it comes back; a wrong setting (unknown key or code, bad line) disables the control. The log
has one line when the device is lost and one when it is back.

| `source` | Keys | Meaning |
|---|---|---|
| `evdev` | `device` (path) or `device_name` (string); `code` (key name, `KEY_…` or `BTN_…`) for a button; knob: `axis` (`REL_…`), `steps_per_notch` (int, 1: steps of the axis for one notch), `reversed` (bool, false: the other direction) | a kernel driver (gpio-keys, rotary-encoder), a USB HID device or any other input device. `/dev/input/eventN` may be renumbered on replug: prefer `device_name` or a `/dev/input/by-path/…` or `by-id/…` path |
| `gpio` | `chip` (path or label); `line` (int) or `line_name` (string); `active_low` (bool, false); `debounce_ms` (int, 20); knob: `line_a`, `line_b`, `steps_per_notch` (int, 4) | GPIO lines read through the kernel character device, debounced and decoded in the app |
| `keyboard` | `key` (string, Slint key name); knob: `keys = ["Up", "Down"]` | keys of the window, desktop only; needs `[display]` |

### `[paths]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `data_dir` | path | `$XDG_DATA_HOME/melosik` (`~/.local/share/melosik`) | settings, alarms, identity, last searches, versions confirmed ([architecture.md](architecture.md#persistent-data)), and the backlight level for the next start ([ui.md](ui.md#night-mode)); the board config sets `/data/melosik` |
| `cache_dir` | path | `$XDG_CACHE_HOME/melosik` (`~/.cache/melosik`) | cover art cache; the board config sets `/data/melosik/cache` |
| `cover_cache_mb` | int | 32 | size limit of the cover art cache, kept in `cache_dir/covers` (one file per cover and side). Every file in that folder counts in the bound and is evicted oldest first, except `.server`, which names the server the covers come from ([lms.md](lms.md#server-discovery)), and the `.part` files: a `.part` is a cover being written, neither counted nor evicted, renamed or removed by its writer even when the fetch is cancelled; the ones a power cut left are removed at start, which then trims a folder over the bound. The folder is read at start, then its size is counted at each write, a cancelled one included; over the bound, the files written first go until the folder is an eighth below it. The bound is cut to a quarter of the filesystem's size, and a cover that would leave less than 2 MiB free on it first evicts older ones: see below |
| `data_unavailable` | path | absent | marker file: when it exists at start, `data_dir` is a stand-in lost at the next restart, and the Settings page says so. The board config sets `/run/data-unavailable`, written by the image when the data partition cannot be mounted ([system.md](system.md#pico-ultra-w-image)) |
| `data_repaired` | path | absent | marker file: when it exists at start, the data partition was repaired and files may have been lost; the Settings page says so until the restart, and changes are still kept. `data_unavailable` wins when both exist. The board config sets `/run/data-repaired`, written by the image after a forced repair ([system.md](system.md#pico-ultra-w-image)) |

The cover cache shares its filesystem with the alarm copy, the identity and the settings,
a few KiB together. On the board, `/data` falls back to a 16 MiB tmpfs when the partition
cannot be mounted (see [system.md](system.md#pico-ultra-w-image)): a quarter is 4 MiB, a
dozen covers at 720 px, and the 2 MiB reserve keeps room for the state files, whose atomic
write needs a second copy while it is renamed. On a desktop or the eMMC partition the
quarter is far above 32 MiB and `cover_cache_mb` decides.

When a cover does not fit with the reserve, the covers written first are evicted until it does
or none is left, and the write is tried once more. A cover that still does not fit is shown,
only not cached. A cover is synced before it takes its name, so a power cut never leaves a
truncated one; the folder itself is not synced, and a cut may lose the last covers, which are
fetched again. A cached file over 8 MiB, the bound of a cover read, is removed without being
kept in memory.

### `[ui]`

Where the settings of the screen start from. A setting changed on the screen is kept in
`settings.toml` and wins over the config; one never changed follows the config, even when the
config changes later (see
[architecture.md](architecture.md#persistent-data)).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `waveform` | bool | `true` | draws the progress bar of a library track as its waveform, computed in the background from a second download of the file ([ui.md](ui.md#waveform-levels)); `false` computes and downloads nothing and shows the plain bar. The Playback waveform setting of the screen, once changed, wins over this key; off, it does the same |

### `[log]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `level` | string `error`, `warn`, `info`, `debug`, `trace` | `info` | global level |
| `filter` | string | absent | `tracing` filter (`melosik_net=debug,…`), instead of `level`; `MELOSIK_LOG` wins |
| `format` | string `text`, `json` | `text` | log format on stderr |
| `metrics` | bool | false | periodic measurements: fps, underruns, CPU, RSS |
| `metrics_interval_s` | int | 10 | measurement interval |

The decoders (`symphonia`) log each corrupt packet, which on a bad radio never stops. They are
silent unless `level` is `debug` or `trace`, or `filter` names them (`info,symphonia=warn`);
the player reports a failed track by itself. The records that the libraries write through the
`log` crate, theirs included, are cut to 10 a second, the rest being dropped without a trace.

With `metrics` (or `--metrics`), one `INFO` line of `melosik::metrics` per interval, about what
happened since the previous line:

```text
metrics interval_s=10.0 frames=11 moving=10 runs=1 fps=50.0 fps_slowest=50.0 draw_p95_ms=12.3
draw_max_ms=12.3 wait_mean_ms=4.6 underruns=1 starvations=0 cpu_percent=23.5 rss_kib=40960
rss_peak_kib=45678
```

| Field | Meaning |
|---|---|
| `interval_s` | time covered by the line |
| `frames` | frames shown |
| `frames_missed` | frames shown but not measured, the queue being full; absent when there are none |
| `moving` | frames in motion: started less than 100 ms after the previous one, in a run of at least five |
| `runs` | runs of such frames: a slide, a scroll, a fade |
| `fps`, `fps_slowest` | mean rate over all the runs, and rate of the slowest run |
| `draw_p95_ms`, `draw_max_ms` | time to draw one frame and copy it to the display, in motion or not: 95th percentile and longest |
| `wait_mean_ms` | mean time to hand a frame to the display, which is mostly the wait for the vertical sync; always near 0 on `/dev/fb0`, where nothing waits |
| `underruns`, `starvations` | gaps in the sound: [architecture.md](architecture.md#logs-and-metrics) |
| `cpu_percent` | CPU time of the process, in percent of one core: over 100 with several |
| `rss_kib`, `rss_peak_kib` | memory of the process, and its highest since the start |

A field without a value is left out rather than written as zero: `fps` when nothing moved, the
times when no frame was drawn, the CPU and the memory where `/proc` does not give them. On a
display whose frames are not counted (a window on a desktop, `--headless`), a line says once
`frames are not measured on this display` and the frame fields are absent.

A motion that a line cuts in two counts as two runs, one per line, each needing its five frames.

On the board, turn the measurements on for a trial, not permanently: by hand, with the log in
`/tmp` ([ui.md](ui.md#reading-the-frames-of-the-app)). In the log of the system
([system.md](system.md#logs)), their lines fill the 128 KiB ring in memory and push the useful
ones out of it. As the ring then always changes, it is also copied to `/data` every ten minutes,
where a quiet board writes nothing. To leave them on for longer, lengthen the interval, to 300 s
for example.

### `[system]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `healthy_command` | list of string | absent | command run once the app is healthy and has stayed so until `max(60 s, 2 x watchdog_s)` after the start; for a version confirmed before, once it has run for at least 5 s (board: `["/usr/bin/rauc", "status", "mark-good"]`); no shell, 3 attempts; see architecture, "Watchdog and app alive" |
| `clock_command` | list of string | absent | command that reads and changes the time settings of the device (board: `["/usr/libexec/melosik/clock"]`). The app adds `status`, `zone <name>`, `network on` or `off`, or `set <Unix seconds>`; no shell, 8 s per call. `status` prints `zone=<name>`, `network_time=on` or `off`, `synced=yes` or `no`, one per line. Absent: no time settings; see architecture, "Time settings and time zone" |
| `watchdog_s` | int ≥ 3 | 10 | internal watchdog, checked every second: a thread (audio, io, UI) stuck longer stops the app with code 70 |
| `version_file` | path | absent | file whose one line is the version of the system, shown as "System" on the About page and read at start. It also decides the level asked for the confirmation ([architecture.md](architecture.md#watchdog-and-app-alive)); without it, healthy is always required. Absent key: no such line. A file that is missing, empty, longer than a line or than 32 characters, or not printable ASCII gives no line either, and one log line says why. The board image writes `/etc/melosik/version` |

## Command-line options

Short options are those of squeezelite when they mean the same thing; the other options are
long only.

| Option | Config key | Notes |
|---|---|---|
| `-n <name>` | `player.name` | same as squeezelite |
| `-m <mac>` | `player.mac` | same as squeezelite |
| `-s <host>[:<port>]` | `server.host`, `server.slimproto_port` | same as squeezelite |
| `-o <output>` | `audio.output` | ALSA name; squeezelite's `-` (stdout) is replaced by `file:<path>` |
| `-a <ms>:<periods>` | `audio.alsa_buffer_ms`, `audio.alsa_periods` | only these two fields; squeezelite's format and mmap fields and the size in bytes are refused with a message |
| `-b <stream>:<output>` | `audio.stream_buffer_kb`, `audio.output_buffer_kb` | KB, same as squeezelite |
| `-r <rates>` | `audio.rates` | list or range, same as squeezelite; the `:<delay>` part is refused |
| `-p <priority>` | `audio.realtime_priority` | same as squeezelite |
| `-V <control>` | `audio.mixer` | same as squeezelite |
| `-C <timeout>` | `audio.close_idle_s` | same as squeezelite |
| `-u`, `-R` | `audio.resample` | set `auto`; squeezelite's recipe (`-u vLE`, `-RhX`…) is refused with a message: the filter is fixed and only a rate missing from `rates` is converted, as squeezelite's `E` flag; squeezelite's default of converting every track to the highest rate is not offered |
| `-l` | — | lists the ALSA outputs and exits |
| `--config <file>` | — | no short form: `-c` means codecs in squeezelite |
| `--data-dir <dir>`, `--cache-dir <dir>` | `paths.data_dir`, `paths.cache_dir` | |
| `--headless` | — | no UI, even with `[display]` |
| `--ready-file <path>` | — | absolute path of a file that exists from `running` until the app decides to end, for the program that starts it; put it on a tmpfs. Not writable: a `WARN`, the app goes on. See architecture, "Watchdog and app alive" |
| `--backend <name>`, `--size <WxH>`, `--scale <f>` | `display.backend`, `display.size`, `display.scale` | |
| `--log-level <level>`, `--log-format <fmt>`, `--metrics` | `log.level`, `log.format`, `log.metrics` | |
| `--check-config`, `--print-default-config` | — | see [above](#where-the-config-comes-from) |
| `--version`, `--help` | — | |

squeezelite options that are **not** kept (D-25):

| squeezelite | Why not |
|---|---|
| `-c`, `-e` (codec list) | the player announces what it decodes; LMS transcodes the rest |
| `-d`, `-f` (log levels, log file) | replaced by `--log-level`, `MELOSIK_LOG`; logs go to stderr |
| `-N <file>` (name file) | replaced by `identity.toml` in `paths.data_dir` |
| `-M <model>` | the model name is fixed by the app |
| `-z` (daemon), `-P` (PID file) | the supervisor runs the app in the foreground |
| `-D` (DSD), `-v` (visualizer), `-L`, `-U`, `-X`, `-t` | not needed by the radio alarm clock |

## Built-in defaults

Without a config file, the app behaves as this file (printed by `--print-default-config`):

```toml
version = 1

[display]
backend = "auto"
size = "720x720"

[inputs.snooze]
source = "keyboard"
key = "S"

[inputs.standby]
source = "keyboard"
key = "P"

[inputs.knob]
source = "keyboard"
keys = ["Up", "Down"]

[inputs.knob_button]
source = "keyboard"
key = "Return"
```

The other sections take the defaults of the tables above: default ALSA output, discovery of
the server, XDG paths, no equalizer, no battery, no RTC.

## Examples

### Desktop without hardware

`src/app/config/desktop.toml`:

```toml
version = 1

[player]
name = "Melosik desktop"

[server]
host = "127.0.0.1"              # the test LMS container; remove for discovery

[audio]
output = "default"

[display]
backend = "winit"
size = "720x720"
diagonal_mm = 101.6             # same scale as the 4-inch screen

[inputs.snooze]
source = "keyboard"
key = "S"

[inputs.standby]
source = "keyboard"
key = "P"

[inputs.knob]
source = "keyboard"
keys = ["Up", "Down"]

[inputs.knob_button]
source = "keyboard"
key = "Return"

[log]
level = "debug"
```

### Enclosure A board

`src/system/melosik/enclosure-a.toml`, installed as `/etc/melosik/melosik.toml`. Every value
marked `SQ-17` is to be read off by SQ-17 on the board; the file is valid TOML as is, but the
app must not ship before these values are filled.

```toml
version = 1

[player]
name = "Melosik"

[audio]
output = "hw:CARD=bridge,DEV=0"  # USB audio bridge, card id set by a udev rule
rates = [44100, 48000]
mixer = "PCM"                   # bridge volume, -100 to 0 dB, and its mute switch
realtime_priority = 45          # squeezelite default
status_port = "/dev/melosik-bridge"  # diagnostics of the bridge, link set by a udev rule

[eq]
preamp_db = 0.0
filters = [
  { type = "highpass", freq_hz = 60.0, q = 0.5412, gain_db = 0.0 },   # 4th-order Butterworth,
  { type = "highpass", freq_hz = 60.0, q = 1.3066, gain_db = 0.0 },   # protects the speaker
]
limiter.threshold_db = -9.5     # a sine under 12 W with the AMP Pro, from its measured volts
limiter.release_ms = 100

[display]
backend = "linuxkms"
diagonal_mm = 101.6             # 4-inch 720x720 panel
rotation = 0                    # SQ-17: mounting orientation

[backlight]
path = "/sys/class/backlight/backlight"          # SQ-17
min_percent = 8

[light_sensor]
path = "/sys/bus/iio/devices/iio:device0"        # SQ-17

[night]                         # starting values, to be set from readings on the board
dark_lux = 2.0
light_lux = 6.0
bright_lux = 200.0
max_percent = 20

[battery]
hwmon_name = "ina219"           # SQ-17: gauge driver name
voltage = "in1_input"
current = "curr1_input"
current_sign = "charge-positive"                 # SQ-17
# 3S pack at 0, 10, … 100 %, measured on the board, 2026-12-28/29 (docs/software/system.md,
# "Discharge curve of the battery").
curve_mv = [8500, 9720, 10200, 10490, 10710, 10900, 11220, 11550, 11840, 12070, 12260]

[rtc]
device = "/dev/rtc0"            # SQ-17

[network]
wpa_socket = "/run/wpa_supplicant/wlan0"
wired = "eth0"

[inputs.snooze]
source = "evdev"
device_name = "Melosik Melosik USB-I2S bridge"   # USB HID function of the bridge
code = "KEY_SLEEP"

[inputs.standby]
source = "evdev"
device_name = "Melosik Melosik USB-I2S bridge"   # USB HID function of the bridge
code = "KEY_POWER"

[inputs.knob]
source = "evdev"
device_name = "Melosik Melosik USB-I2S bridge"   # USB HID function of the bridge
axis = "REL_DIAL"
# The encoder fitted gives two steps a detent, and -1 when turned clockwise.
steps_per_notch = 2
reversed = true

[inputs.knob_button]
source = "evdev"
device_name = "Melosik Melosik USB-I2S bridge"   # USB HID function of the bridge
code = "KEY_PLAYPAUSE"

[paths]
data_dir = "/data/melosik"
cache_dir = "/data/melosik/cache"
data_unavailable = "/run/data-unavailable"
data_repaired = "/run/data-repaired"

[log]
level = "info"

[system]
healthy_command = ["/usr/bin/rauc", "status", "mark-good"]
clock_command = ["/usr/libexec/melosik/clock"]
version_file = "/etc/melosik/version"
```

`battery.curve_mv` is for the 3S battery of [../hardware/power.md](../hardware/power.md). Its
values are measured on the board, 2026-12-28/29:
[system.md](system.md#discharge-curve-of-the-battery) says how, and how to record another pack.
`battery.low_percent` keeps its default, 20.
