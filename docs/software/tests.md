# Tests and CI

Contract set by SQ-1 (D-18, [architecture.md](architecture.md)). SQ-2 builds the commands in
`bin/`; SQ-23 runs them in the remote CI, which only calls `bin/`: a local green equals a
green in CI.

## Test levels

| Level | Contents | Crates | Where |
|---|---|---|---|
| Unit | SlimProto encoding and session, Cometd session, SlimBrowse parsing, alarm rules, config loading and errors, scale and layout choice, debouncing and encoder decoding, engine with `MemoryOutput` | all logic crates | `bin/test` |
| Adapters | sysfs, IIO, hwmon and RTC trees simulated in a temporary folder; `FileOutput`; `AlsaOutput` against the ALSA `null` PCM; `HyperTransport` against a local test server | `melosik-linux`, `melosik-net` | `bin/test` |
| UI | screenshots rendered headless at several sizes (see [below](#screenshots)); models driven by `UiUpdate` | `melosik-ui` | `bin/test` |
| Integration | LMS in a container: the player plays generated files to `FileOutput`, the output is compared with a reference; sync with a reference squeezelite; the controller follows the state through Cometd | binary, `melosik-net` | `bin/verify` |
| Board | protocols run by the human (boot time, fps, underruns, buttons, alarm on battery) | — | outside CI |

- Integration tests are `#[ignore]` and run by `bin/verify` with `--ignored`, on the
  [LMS bench](#lms-bench). When the LMS container does not start, they fail; they are never
  skipped silently.
- Tests use a fake `Clock` (`melosik-testkit`): no test sleeps to wait for a timer.
- Waiting in tests: a test waits for an event with a poll and a deadline, never with one
  sleep sized for an idle machine, because the CI runner is slow and shared. The deadline is
  short enough (tens of seconds) that a real hang fails well before the CI job's timeout. A
  check that something does not happen keeps a fixed window after the last event: a slow host
  cannot make a regression pass, it can only make the check fail spuriously. A bound on the host's own timing (such as the sync control's lateness) is
  never loosened for a slow host: the test measures again and fails saying the host is too
  loaded.
- A paused tokio clock does not know that a child process or a thread is still working: resume
  it before waiting for one. A test that depends on state shared by the process (a global lock,
  the `tracing` callsite cache) shields itself from the tests beside it.
- Large audio, such as the LMS bench library, is generated at test time in the bench image,
  so no large binary sits in git. Decoder fixtures are a quarter second of sine wave, under
  50 KB each: encoded once in the bench image (`sox`, `flac`, `lame`), or with ffmpeg from a
  dated snapshot in its base image for AAC, ALAC and Vorbis, and committed under
  `tests/fixtures/` of `melosik-player`, with the command that regenerates them, so the unit
  tests need no container. No free encoder at hand makes HE-AAC: a script there (`he_aac.py`) adds
  the data of the doubled band and of the stereo to an AAC-LC core made by ffmpeg.
  Small captured frames (SlimProto, Cometd, SlimBrowse JSON) are
  committed under `tests/fixtures/` of their crate.

## What CI runs, in order

`bin/test` (fast, offline and deterministic, run at each iteration). The registry and its
order are in `bin/lib/tests.sh` (contract: `bin/README.md`):

1. the doc tests of the repository: `plan.py --check`, links, concept page
2. `cargo fmt --all --check`
3. `cargo clippy --workspace --all-targets --locked -- -D warnings`
4. the workspace tests (unit, adapter and UI), run once under cargo-llvm-cov, with the
   coverage threshold
5. `cargo deny check licenses bans sources` with `src/app/deny.toml`: licenses compatible
   with GPL-3.0-or-later, crates.io only, no wildcard version. Duplicate versions are
   reported as warnings (`multiple-versions = "warn"`), not failures.
6. the bridge workspace, `src/bridge/`: format, clippy, `cargo deny`, licence notices, version
   script, and the tests of its core and of its update tool under the same coverage threshold. The
   tool runs against a fake bootloader that keeps the flash and the order of the commands: a power
   cut after each command, wrong checksum, no device, two devices, versions older, newer and
   equal, tries used up. `update_scripts` runs `S98bridge` with the board's BusyBox shell
   (`src/system/scripts/test_bridge.sh`), `image_check` the checks of the files in the image
   and `battery_curve.py`, which makes the discharge curve of the battery
7. the `bin/` commands themselves: exit codes, how `bin/verify` shares the machine and tells its
   result, the decisions of the CI workflow, shellcheck

`bin/test` runs every step and reports each one; it does not stop at the first failure.
Its exit code is red if any step is red.

`bin/verify` (complete, on the committed SHA; on the PC before a merge, or in the CI, which runs
it without the bench and the bench in a second job, see [bin/README.md](../../bin/README.md)):

- the build of the three targets: host, `aarch64-unknown-linux-gnu`,
  `armv7-unknown-linux-gnueabihf`
- everything in `bin/test`
- `cargo deny check advisories`: it needs the network and its result changes without any
  commit, so it runs here only. An advisory that no update can remove may be ignored one by one
  in `deny.toml`, with its reason and what ends the exception
- the mutants of the task (see [Mutants](#mutants))
- the integration tests on the [LMS bench](#lms-bench): `bin/test <worktree> lms_bench`,
  a step outside the default list. The controller tests are in
  `src/app/crates/melosik-net/tests/lms_bench.rs`; the player tests, which run the `melosik`
  binary against the bench, are in `src/app/crates/melosik/tests/lms_player.rs`, the sync
  group test included; the offset between two members is measured on
  [stamped captures](#stamped-captures). `browses_the_albums_by_pages_under_the_reply_bound`
  is a client test against a real LMS, in `lms_bench.rs`: it checks the page size against the
  reply bound, not the `Browse` model.
  `a_library_track_gives_its_levels_while_it_plays_without_an_underrun`, in `lms_player.rs`, runs
  the engine inside the test: a gap of the `file:` output shows in its stamps, which is how an
  underrun is seen there.

The Buildroot image stays out of CI at first (too heavy); SQ-4 builds it in its own container.

## LMS bench

A real LMS and reference players in containers, for the `#[ignore]` integration tests.
`bin/test` never starts it; `bin/test <worktree> lms_bench` does, and `bin/verify` runs that
step as its "LMS bench" row. In CI, the job `lms-bench` runs `lms_bench` and `lms_long`, in
parallel with `bin/verify --no-bench` in the job `verify`.

One bench runs at a time on a host: `lms_bench`, `lms_long` and the bench of `bin/verify` share a
lock, and the second one says that it waits. While a `bin/verify` runs, `bin/test` stays off the
cores of its bench ([bin/README.md](../../bin/README.md#beside-a-verification)). To work on one
test, run it alone; the result is a part of the suite, which `bin/verify` does not take:

```
bin/test <worktree> lms_bench --only <part of the test name>
```

`bin/verify --report` leaves the bench out when every path the branch changes is in the list of
`bin/lib/bench_rule.sh`: files that cannot change what the bench measures. Any other path runs it.
`main` runs it after every merge.

- `bin/lib/lms_bench.sh <worktree> up` builds `src/container/bench/` (Debian, squeezelite,
  `flac` and `sox`, pinned by version from a dated `snapshot.debian.org`, base pinned by
  digest, and the C pacer built in a pinned stage; tagged with the hash of a canonical archive of the folder), generates an
  eleven-track FLAC library with non-ASCII tags (three 30 s sines and a click track: a 3 ms 2 kHz burst every 500 ms;
  a "Bench signals" album with one 6 s 440 Hz tone cut in two tracks for the gapless test,
  a 3 s tone tagged `REPLAYGAIN_TRACK_GAIN=+6.00 dB`, peak 0.2, the tone for one second
  at 44.1 kHz then one second at 48 kHz for the rate conversion test, and two 7 s tones,
  `signals/06.flac` and `07.flac`, for the [group with a missing output](#why-seven-seconds)), adds the AAC (MP4 and
  ADTS), HE-AAC (MP4), ALAC, Vorbis and Opus decoder fixtures under `codecs/`, four
  M4A tracks under `m4a/`
  (an AAC and an ALAC of 30 s to seek into, the cut tone in AAC for the gapless test; committed
  with [the command that makes them](../../src/container/bench/m4a/README.md), the image having
  neither encoder), a shelf of 234 one-track albums (`007` to `240`) of 0.1 s of silence with long accented titles, so that the albums level spans
  several Browse pages ([lms.md](lms.md#page-size)), the last one a minute of noise, about
  9 MB: the only track the socket buffers do not hold, so LMS is still sending it when a test
  drops it (`SONGS` tracks in all, set in
  `lms_bench.sh`), starts `lmscommunity/lyrionmusicserver` pinned by digest
  on an `--internal` network (no way out), waits until the library is scanned, then starts the
  control loop. Names and the `melosik.bench.run` label carry the worktree name and a hash of
  the checkout's `scratch/`, so two clones never share a bench. `down` stops the loop (TERM,
  then KILL; it fails if the loop survives) and removes the containers and the network of
  this run only, by label, never by image. The step runs `down` even when the tests fail or
  are interrupted; `up` runs it when it fails half way or is interrupted.
- The bench state lives in `scratch/bench/<worktree>/`, mode 0700, outside `scratch/cache`
  which every Rust container mounts: the LMS config and library, recreated on every `up`, the
  loop's private work folder and logs, and a copy of `lms_bench.sh` and `common.sh` that the
  loop and its actions run, so a test cannot change the code the host executes.
- LMS's own log: `SQ_BENCH_LMS_LOG` sets its categories and levels, as its `--logging` option
  takes them (`player.sync=debug,player.source=info`); a value outside that form fails `up`.
  `down` copies LMS's `server.log` to `SQ_BENCH_LOGS` (default `scratch/logs`) as
  `<worktree>-lms-server-<date>.log` and prints the path, so the log of a run survives the next
  `up`. Example: `SQ_BENCH_LMS_LOG=player.sync=debug bin/test <worktree> lms_bench`.
- The tests run in the Rust container on that network, with `MELOSIK_BENCH_LMS=lms:9000` and
  `MELOSIK_BENCH_CTL` pointing at the control folder, mounted from
  `scratch/bench/<worktree>/ctl`, the only bench folder a test sees; the worktree is mounted
  read-only for that run. `LmsBench::from_env` fails with a `BenchError` when a
  variable is missing or LMS does not answer: the test fails, it does not skip.
- No container gets the Docker socket. A test that needs a container started or stopped writes
  `<id>.req` in the control folder; the loop, on the host, answers `<id>.ok` or `<id>.err`.
  It moves the request out of the control folder before looking at it, refuses a link, a
  FIFO or anything but a regular file, reads it once with a 65-byte bound, accepts only
  `restart-lms`, `start-player <mac> [-a 16|32] [-r <rate>]` and `stop-player <mac>` (lowercase MAC; a 128-byte bound; no `-o`: the output must stay stdout for the capture, so any other option is refused), and runs each
  action in its own process with fixed arguments, under `SQ_BENCH_REQ_TIMEOUT` (120 s). A
  failure is answered `failed (rc=N)`, without host paths. The loop stops on `down`, or
  after `SQ_BENCH_TTL` (3600 s), when it also stops LMS and the players. `bin/lib/test_lms_bench.sh` (step `lms_ctl` of `bin/test`)
  checks these rules offline, with a fake `docker`.
- The reference player is squeezelite (under `stdbuf -o0`) writing raw PCM to stdout, paced to
  real time by the bench pacer (`src/container/bench/pacer.c`): ALSA's `null` device has no
  clock, so a track would end in a fraction of a second and LMS would stop on the underrun.
  The PCM goes to `<ctl>/cap/<mac without colons>.pcm` (raw S16 LE stereo, S32 with
  `-a 32`), its stamp record to `.rec` beside it, readable by the test through
  `ReferencePlayer::read_capture` and `read_stamps`, and squeezelite's own log to `.log`;
  `ReferencePlayer` stops the player and removes the three files on drop. The capture is always at `capture_rate()`, 44100 Hz unless the
  test passes `-r <rate>`: the bench squeezelite is built with the resampler, and `-r` is
  always given with the async option (`-u hX`), so every track is converted to that rate
  and the capture, and its pacing, are at it. (`-r` alone only caps the advertised
  rates and would leave the source rate.) When the test panics, the reference capture is
  copied with its record (Melosik's own output file is not) to
  `<cargo target>/bench-captures/<mac without colons>/reference.pcm`, which is host-mounted
  (`scratch/cache/target/<worktree name>/` for `bin/test`), and the path is printed. The log is
  copied there too, as `reference.log`, even when there is no capture. It holds the commands of
  LMS and the STAT answers (`slimproto=debug`), then the events of the stream, the decoder and the
  output (`info`), so it tells which member of a group ran dry (`STMo`). Nothing is logged per
  audio block, and the log never goes to stdout, which carries the audio. Melosik logs the same
  exchange with `melosik_net=debug`, one line per `strm received` (its `time` is the replay gain of
  a start, an interval or a server time otherwise) and per `STAT sent`.
- LMS volume: LMS scales the PCM by the player volume (default 50: clicks at about 3 % of full
  scale). Every bench test that reads levels first sends `mixer volume 100` to each player,
  then compares the absolute click peak with the fixture amplitude (5 % tolerance).
- melosik's `file:` output is raw S32 LE, so both captures load with
  `melosik_testkit::pcm::read_file`.
- `melosik_testkit::pcm` is pure: WAV and raw reading, `find_offset` (cross-correlation over a
  window, shifts within `max_shift`; `b[n+k] == a[n]` gives `k`; exact for any signal, by FFT in
  O(N log N); a capture shorter than `window + 2 * max_shift` is an error, a silent one is
  `Silent`), `frames_to_ms`, `zero_runs`, `rms`, `onset`, `markers`.
  `melosik_testkit::fixtures` writes sines and click tracks.
- Fake radio: a container on the `--internal` network can serve HTTP to LMS. The test
  container's hostname (`/etc/hostname`) resolves through Docker's embedded DNS on that
  network, so LMS fetches `http://<hostname>:<port>/stream` with no change to the runner.
  `melosik_testkit::FakeRadio` binds `0.0.0.0` on an ephemeral port and answers `200` with
  `icy-metaint`, and records the address of each request (`peers()`). The bench test
  `lms_probes_a_radio_url_and_melosik_then_streams_it_itself` shows two requests, one
  from LMS (probe) and one, the audio GET, from the test container, because Melosik announces
  `Model=squeezelite` and LMS tells it to direct-stream. The player must therefore fetch and
  decode the radio stream itself, including ICY metadata.
- Proven by the five controller tests: JSON-RPC and Cometd connection, playback of a library
  file with its UTF-8 tags, a volume change seen through Cometd, recovery after an LMS
  restart, a non-empty root menu.

### Why seven seconds

`a_group_plays_on_without_the_member_whose_output_is_missing` plays two 7 s tracks, then a long one.
Their length has two bounds:

- **More than 5 s.** When a member of a group reports an empty output (`STMo`), LMS pauses the whole
  group until every member holds 5 s of audio, or gives up after 30 s and restarts the track. A
  member left with one 3 s track never gets there, and the group restarts the same track for ever.
- **Less than 10 s**, the time Melosik holds the music for a missing output
  ([audio.md](audio.md#a-sound-output-that-goes-away)): the group must get past the
  first track before that limit.

## Stamped captures

A content offset between two captures is not a playback offset: each capture only holds what
its output wrote. Both outputs therefore write a stamp record beside the capture, on
`CLOCK_MONOTONIC`, which all bench containers and the test container share with the host.

- Record: one line per block, `first frames at_ns late_ns pipe_bytes`. Frames
  `first..first + frames` of the capture leave the output from `at_ns` on, one every
  `1/rate`: each frame at `at_ns + (frame - first) / rate`. `at_ns` is the time the
  schedule gives the block's first frame; `late_ns` how long after its tick the pacer read the
  block, waits for the writer to refill the pipe included; `pipe_bytes` what the writer had
  queued in the pipe before the read. Melosik writes 0 for both.
- Reference: the pacer shrinks its input pipe to one page (4096 bytes), wakes every 1 ms on
  `clock_nanosleep(TIMER_ABSTIME)`, reads only the frames scheduled by then, writes the block
  to the capture, then its line. An empty pipe restarts its schedule from now; nothing is read
  ahead.
- Melosik: the `file:` output with `audio.file_stamps` ([config](config.md)) stamps each write
  with the time its first frame leaves the modelled device buffer, on absolute
  `CLOCK_MONOTONIC`; off by default.
- Method (`melosik_testkit::stamps::stamped_offset`): `find_offset` gives which frames carry
  the same content; the records turn them into times; the offset is `tb - ta`, then each
  side's lead is taken out of its own stamps: `(tb - lead_b) - (ta - lead_a)`. squeezelite
  counts a frame as played once it is in the pipe, so the reference sounds one page later
  than its position says (1024 frames at S16, 23.2 ms at 44.1 kHz; 512 at S32). The lead is
  read from the record as the fullest pipe of the run.

Error budget of the corrected offset. Each term is the error `e` of one side's time for a
frame: its stamp minus its lead, minus the time the player meant the frame to play at (the
time its reported position gives). A positive `e` reads the side late.

| Side | Term | `e` |
|---|---|---|
| reference | the pacer reads a block 0 to 1 tick after the scheduled time it stamps, and squeezelite refills the pipe from that read | (-1, 0] ms |
| reference | the pacer's wake-up lateness, included in `late_ns`, measured and asserted | [-late, 0] |
| reference | squeezelite's wake-up after the pipe frees, included in the `late_ns` of the blocks read after a refill wait | [-late, 0] |
| reference | lead, read as one full page (4096 bytes) in steady state | 0 |
| reference | `gettime_ms` truncates to the ms below: a timed start and the time of a report fall up to 1 ms after the instant meant | [0, +1) ms |
| Melosik | stamp, the same model as the delay it reports (ns rounding) | 0 |
| both | content match, `find_offset` exact to the frame | ±0.03 ms |

The two `late_ns` terms are one bound: the largest `late_ns` over the compared window, under
1 ms. The offset `b - a` takes `e_b - e_a`, so a one-signed term cancels between two
references down to its width and stays a bias against Melosik:

- two references: (-1, +1) ms for the tick, ±late, (-1, +1) ms for `gettime_ms`, ±0.03 ms;
  ±3.03 ms with late at most 1 ms, the start error of LMS not included
  ([Control run](#control-run));
- Melosik minus a reference: [0, +1) ms for the tick (+0.5 ms on average), [0, +late],
  (-1, 0] ms for `gettime_ms`, ±0.03 ms; about -1 ms to +2 ms with late under 1 ms.

A pass is valid when, from the first click less 1000 frames to the last compared click plus one
period, each record's largest `late_ns` is at most 1 ms and its schedule did not restart: no
block stamped more than a tick away from where the block before it puts its first frame, which
`late_ns` does not show (`melosik_testkit::stamps::window`). An invalid pass measures the host,
not the players, and its offset is not judged. If "host too loaded" comes back, the number of
passes goes up, never the 1 ms bound.

Every verdict of this kind starts its panic message with `[bench-load]`: the control run, the
long run when no quiet window comes, a start offset measured on late windows, only after a
restart of the reference's schedule, or moved by stalls of the host that restarted the schedules
([Group offset](#group-offset)), and a group that does not settle, either while windows late
by more than 1 ms account for the missing clicks and LMS has not moved the group for the settle
time (in that count, a window broken by a schedule restart, or a click not finished, is not
late), or while a stalled reference kept it moving ([Group offset](#group-offset)). An offset beyond
its bound in a minute of the long run is one of them only when three things hold: Melosik is ahead;
since the last minute kept, the restarts of the reference add up to at least that offset; and those
of Melosik add up to less than 6 ms. The long run's "never quiet" also counts LMS moves, so a real
oscillation goes through the two reruns before it turns red. `bin/test lms_bench` and `lms_long` run
every test binary (`--no-fail-fast`), then run such a test again, alone, by its exact name, with the
same environment and `--test-threads=1`: at most 2 more times, and none starting 1500 s after the
first try. A rerun is only made when every test binary of the run printed its result: a binary that
never ran or died without a result keeps the run red. The tests that failed are read in the
`failures:` list that ends the run of a binary, the same with and without `--nocapture`; a list that
names fewer tests than the result counts keeps the run red. Each retry prints `RETRY <test>: try n
of 2 after: <reason>` in the step log and a `summary:` line that `bin/verify` copies to summary.md.
A failure without the marker, or a retry that fails without it, ends red at once; a test still
loaded after two retries ends red. The thresholds (6 ms, 1 ms, the settle time, the quiet minute)
are the same on every try.

The lead is one page in steady state. After a short pass (the silence of a timed start, a
pause, a skip, the end of a track) squeezelite holds less than a page in the pipe for about
one page duration, while the lead taken off is the fullest pipe of the run: a click in that
span reads early by up to the missing part. The group measurements start past the last jump
of either capture, so a move by LMS never falls inside a measured window.

### Control run

`two_grouped_references_read_in_sync_on_their_stamps` (in `lms_bench`) puts two reference
squeezelites in one LMS sync group on the click track. It proves the zero of the method between
two references: a constant error of 3 ms between the stamps of the two captures turns it red. It
proves neither the sign of the lead, since both leads are the same, nor Melosik's stamp path: the
sign is held by the host tests of `stamped_offset`, Melosik's path by the
[group offset](#group-offset).

One pass cannot tell an error of the method from the start error of LMS. LMS starts the two players
up to a few milliseconds apart: the gap is drawn once per pass, either way, and all the clicks of
the pass carry it. An error of the method comes back in every pass. Over many passes the starts
cancel and the error stays, so the verdict is taken on the mean:

- a pass counts for one value, its corrected offset furthest from zero over the four clicks; an
  invalid pass counts for nothing;
- the mean must lie within 1.5 ms of zero, half of the 3 ms to see;
- it is judged at 11 valid passes, where it can only end the run green, then at 21, which is the
  last word. It is not judged in between: each look more would be one more chance to go green with
  an error, or on luck;
- 29 passes at most. When they cannot bring the next verdict any more, or when the first eight are
  all invalid, the run ends in `[bench-load]`, never green;
- the lead of one page and the content match stay asserted on each valid pass.

A pass takes about 6 s, so 11 take about one minute. Each pass prints its validity,
its offsets, the lateness and the restarts of both sides and their leads (`control pass`); the
verdict prints the mean and the values it was taken on (`control run`). The two players of a pass
have ids of their own, and LMS is told to forget them once they are stopped: it keeps a stopped
player five minutes, and `serverstatus` is asked for 50 players.

The rule was chosen on these first series:

| Corrected offset, one value per valid pass | Runs | Valid (invalid) passes | Mean | Standard deviation | Extremes | Beyond 1.5 ms |
|---|---|---|---|---|---|---|
| 2026-12-30, quiet PC | 24 | 89 (4) | +0.02 ms | 1.21 ms | -2.47 and +2.66 ms | 19 |
| 2026-12-30, 4 cores | 12 | 44 (0) | -0.30 ms | 1.27 ms | -2.62 and +2.59 ms | 11 |
| 2026-12-30, 2 cores | 14 | 56 (6) | -0.31 ms | 1.25 ms | -2.58 and +2.43 ms | 19 |

The four clicks of a pass read the same offset. In these first series the mean of 11 passes in a row
stays between -1.12 and +1.04 ms, and the host tests replay them: every 21 passes in a row are green
at the eleventh, and red with 3 ms added either way. One start off by 6 ms, or by one of the values
that turned the control red when it judged its first valid pass alone (3.11 to 3.83 ms), leaves them
green.

The control was then run 22 times with the rule in place, on new passes. Every run was green at the
eleventh valid pass, and LMS forgot every player:

| Rule in place, one value per valid pass | Runs | Valid (invalid) passes | Mean | Standard deviation | Extremes | Beyond 1.5 ms | Means judged |
|---|---|---|---|---|---|---|---|
| 2026-12-30, quiet PC | 10 | 110 (0) | -0.10 ms | 1.51 ms | -4.77 and +3.18 ms | 41 | -0.67 to +0.17 ms |
| 2026-12-30, 4 cores | 6 | 66 (0) | -0.27 ms | 1.41 ms | -2.91 and +2.53 ms | 21 | -0.60 to -0.02 ms |
| 2026-12-30, 2 cores | 6 | 66 (9) | -0.22 ms | 1.41 ms | -2.67 and +2.68 ms | 24 | -0.56 to +0.46 ms |

The standard deviation is larger than in the first series: 1.45 ms over the 242 passes, against 1.21
to 1.27 ms. The whole control, start of LMS included, took 69 to 80 s on the quiet PC and with
4 cores, 71 to 87 s with 2 cores. No run needed the verdict at 21 passes: its duration, about two
minutes, is an estimate.

The lead was one full page (23.220 ms) on each pass of 2026-12-19.

The threshold of 6 ms on the corrected offset between two members does not depend on this verdict:
with the budget it stays under LMS's 10 ms correction floor. Not covered on the bench: the real
ALSA latency and crystal drift, which are measured on the board.

### Group offset

`melosik_and_the_reference_play_together_in_one_sync_group` (in `lms_bench`) puts Melosik in
the reference player's group on the click track and measures the corrected offset:

- at the start, within 6 ms of 0; a click heard after the reference's schedule restarted since the
  play command gets 13 ms (below), here and in the long run, whose minutes then keep 13 ms. At the
  start, a restart of Melosik keeps 6 ms for every click. With no click before the reference's
  restart and no restart of Melosik: `[bench-load]`. A click beyond its bound is `[bench-load]` only
  when the host explains all of it: the reference restarted its schedule since the play command,
  before that click; each restart of Melosik since then is within a click period (0.5 s) of one of
  the reference; and the offset, less the restarts of each side heard before its click, is within 6
  ms, with a content score above 0.9. The failure is marked only if every click beyond its bound
  meets them. Every other case is a plain failure. When Melosik restarted too and no click was heard
  before the reference's restart, the failure is marked only if every click measured meets those
  three conditions. The sizes of the restarts of the two sides are not compared: a defect of Melosik
  alone can be marked when both restart close together, which costs at most two reruns, never a
  direct pass;
- `DELAY_CHECK_NS` (3 s) after a play delay of 50 ms is set on Melosik, and 2 s after LMS's
  last move: within 13 ms of -50 ms, Melosik ahead by the delay; set back to 0, within 13 ms
  of 0;
- after a pause and a resume of the group, `RESUME_CHECK_NS` (4 s) after the resume, past
  LMS's first check, and 2 s after its last move: within 13 ms of 0.

A group that does not settle within 30 s is a `[bench-load]` verdict when the clicks still
missing are in late windows, or when a stalled reference kept it moving: between the command and
the last audio captured, the reference never went `UNSETTLED_NS` (6.3 s) without a restart of
its schedule, and each restart of Melosik lay within a click period (0.5 s) of one of them. That
span is what a group needs to be measured: the longest time measured before LMS corrects a
group, after a resume (2.3 s), `SETTLE_NS`, then the `MEASURED` clicks and the one before them.
A restart of Melosik alone keeps the failure plain, and so do two captures that end further apart
than that span. A Melosik that drifts, or plays no click, while the reference restarts often is
marked too: the two reruns alone show it, and so do the `moves` in the message when it drifts;
without a click they are empty. The message gives each side's restarts since the command.

13 ms is the bound once a side has moved (below). On the bench (2026-12-19, LMS 9.1.2,
`player.sync` at debug):

| Step | Corrected offset (Melosik minus the reference, negative when Melosik plays ahead) |
|---|---|
| start | -0.18 to -2.21 ms |
| play delay 50 ms | -50.4 ms: LMS skipped Melosik 49 ms ahead, 1.6 s after the change |
| play delay back to 0 | -1.2 ms: LMS skipped the reference 52 ms ahead |
| after the resume | -0.68 ms from 4 s to 26 s: Melosik restarted about 45 ms ahead, LMS skipped the reference 45 ms ahead 2.3 s after the resume |

Before Melosik announced `AccuratePlayPoints`, the same steps gave -22 to -48 ms after the
resume and no move within 30 s for the play delay. The LMS log showed why: LMS published no
play point for Melosik until 8 of its statuses agreed, 8 to 10 s after any change, and made
no sync check meanwhile ("bailing as no playPoint"); it then corrected the resume 8.2 s late.
`_Resume` gave both members the same start time in every run, so LMS does not hold Melosik
back at a resume: it restarts ahead by itself, and LMS corrects it at the first check
([group sync](lms.md#group-sync)).

`melosik_holds_its_group_offset_over_minutes` is the long run: five minutes kept in one group.
It is not part of the `lms_bench` test: `bin/verify` and the CI job `lms-bench` run it
after that test. It prints its offsets even when it passes:

```
bin/test <worktree> lms_long
```

Each minute it prints, per side, how many times its audio moved (a step of more than `JUMP_NS`
between two clicks: a skip, a timed pause, audio added or lost), how far it slid without
moving, and how often its stamping schedule restarted. The reference's pacer restarts its
schedule when its pipe stays empty past a tick, and Melosik's `file:` output when its buffer
runs dry: the audio after a restart is heard that much later, for good. The restarts are
taken out of each step before it is called a move. The reference's steps are mostly such
restarts, 1.7 to 7 ms each, up to three a minute on an idle host; Melosik's schedule did not
restart in any run.

LMS sees such a step late, or not at all. Both players announce `AccuratePlayPoints`, so LMS
takes each one's position from its last status (`playPoint` in `Slim/Player/Squeezebox2.pm`),
one a second; `_CheckSync` (`Slim/Player/StreamingController.pm`) checks about once a second
and moves the lagging player only past 10 ms. A restart of a stamping schedule is audio heard
later than the player reports, which no status shows. Measured 2 s after a step, the offset
holds a deviation LMS has not corrected: on the CI runner (run 50506938890) two restarts of
the reference, 20.2 ms in all, were measured as -20.2 ms before LMS reacted, when Melosik
still waited for 8 agreeing statuses (`publishPlayPoint` in `Slim/Player/Player.pm`).

So each minute is measured once both sides have been quiet for `QUIET_NS` (10 s): no move and
no restart. The bound is 6 ms until a side moves or restarts, then 13 ms (LMS's 10 ms floor
plus the stamping budget): from then on the offset is where LMS's view leaves it, and LMS does
not correct under 10 ms. A minute with no quiet window within 60 s is printed as host too
loaded and not counted, and another minute is run, so the run takes about six minutes and up
to sixteen. Past three such minutes the run fails; its message names the side that moved or
restarted last in each of them, and it is a loaded host unless that side is Melosik's.

Melosik itself is held tighter than the reference: LMS may move it at most `OWN_MOVES_MAX`
(1) time in the run beyond its own restarts, since LMS moves it only once it plays 10 ms
behind; and its slide must stay within 6 ms.

Runs on 2026-12-19 (LMS 9.1.2): two on an idle host, offsets from -8.4 to +1.0 ms, and one under
32 busy loops on the 64-core host, offsets from -8.1 to -0.1 ms; no minute left out. Every
offset past 6 ms came after restarts of the reference. Under 64 busy loops, as many as the
cores, the start measurement itself gives up as host too loaded, as the stamped captures do.

Its slide, 0.000 ms in every run, holds by construction: the `file:` output stamps its audio
on its own schedule, paced on `CLOCK_MONOTONIC`, so it only proves that no audio was added or
lost and that the schedule did not restart; it says nothing of a real device clock.

## Coverage

- Tool: cargo-llvm-cov. Line coverage over the whole workspace.
- Threshold: **90 % of lines** (D-24), blocking. The threshold then
  never decreases: a task that raises the coverage may raise it, none lowers it.
- Exclusions are listed in `src/app/coverage-exclude.txt`: one regex on the source path
  per line, each with its reason in a comment above it. The excluded file itself carries no
  comment about it. The same files are left out of cargo-mutants (`src/app/.cargo/mutants.toml`).
  The allowed exclusions are:

  | Excluded | Reason | What still tests it |
  |---|---|---|
  | `crates/melosik/src/main.rs` (wiring only) | starts threads and real devices | integration tests |
  | ALSA error recovery in `melosik-linux` (`alsa/recover.rs`) | an underrun cannot be forced on the `null` PCM | board protocol; normal paths tested on `null` |
  | ioctl wrappers of evdev, GPIO and RTC (`*/sys.rs`) | need real devices | board protocol; the logic above is tested with fakes |
  | code generated by Slint | not ours | UI screenshots |
  | `src/bridge/firmware/`, and `main.rs` and `usb.rs` of `src/bridge/update/` (named in `bin/lib/tests.sh`) | need the RP2040, the USB bus or a serial port | board protocol; `src/bridge/core/` and the rest of the tool are tested, the bus replaced by a fake |
  | `src/app/tools/` | measurement tools, not shipped | run by hand (SQ-3, SQ-7) |

  Any other exclusion needs a line here and in `coverage-exclude.txt`, added by its task and
  accepted in review.
- Left uncovered without an exclusion: the success branch of `set_realtime`
  (`melosik-linux/src/system.rs`) and the `spin-audio` test fault, which need `SCHED_FIFO`
  and so a privilege the CI does not have. The board protocol checks both.

## Cheap screen tests

A line of our crates counts its executions under coverage, and all the test threads share the
counters: a loop over pixels costs far more there than the drawing itself. A new screen test:

- takes its screens from `scenes` and its pictures from `Art::covers` and `Art::thumb`, which
  compute each picture once for the whole process; it never derives a cover or fills a picture
  by itself;
- loops over pixels only where it looks: some rows, one zone, and stops as soon as it knows;
- walks many screens or many sizes as several tests, one per size or per part of the list, each
  under 20 s under coverage while the whole binary runs;
- keeps no state from one test to the next: only pictures are shared, and each test gets its
  own buffer. Slint takes the same buffer for an unchanged image and does not draw it again.

## Mutants

Two mechanisms, both in `bin/verify`:

- **Task mutants (blocking).** A task marked `mutation: true` has its
  `docs/tasks/<ID>.mut.json` (format: `../rules/tasks.md`). Each mutant is applied to a copy
  of `src/app`, then its expected tests run. A surviving mutant, a missing `old` text or a
  mutant that does not compile turns verify red. A mutant found equivalent is removed from
  `mut.json`, with its reason written in the review.
- **cargo-mutants `--in-diff` (information).** It runs on the lines of `src/app` changed since
  `main`. Its survivors are listed in `summary.md` and judged by the review
  (`../rules/review.md`); they never turn verify red.

Crates where task files are expected to write mutants:

- `melosik-slimproto`: encoding and decoding;
- `melosik-player`: session and engine state (source switching, pause, underrun handling);
- `melosik-lms`: Cometd session, SlimBrowse parsing;
- `melosik-alarm`: all rules;
- `melosik-hal`: debouncing and encoder decoding;
- `melosik-config`: precedence and validation.

The invariants of a task file become mutants written by another agent after the
implementation (see `../rules/tasks.md`).

## Screenshots

Rendered headless by the software renderer, with the same fonts as the board
(`melosik-capture`, SQ-7). For each screen and component:

| Size | Layout | Check |
|---|---|---|
| 720×720 | `Square` | read by ui-reviewer; no pixel comparison yet |
| 480×480 | `Square` | no overflow: no text clipped, no element outside the screen |
| 1080×1080 | `Square` | no overflow |
| 1280×400 | `Strip` | every page and what opens over one in its [strip form](ui.md#strip-layout); no overflow |
| 800×480 | `Wide` | no crash; no overflow on the pages with a [wide form](ui.md#wide-layout) |
| 1280×720, 1024×600, 1280×800 | `Wide` | every page, what opens over one in its wide form, and a slide between two pages; no overflow |

No reference capture is committed until a pixel comparison with a tolerance is decided.
ui-reviewer reads the captures of a commit in `scratch/verify/melosik-<sha>/captures/`, written
by `bin/verify`.
