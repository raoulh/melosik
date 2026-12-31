# Audio

Chain on the board: LMS → app (built-in player) → ALSA → USB → RP2040 bridge → I2S → amp →
speaker (D-30). The hardware (amp, bridge, speaker, power supply) is described in
[../hardware/README.md](../hardware/README.md). The bridge has not been tried on a Luckfox
yet.
Roles and structure of the app: [architecture.md](architecture.md).

## Built-in player

The app is itself the LMS player (D-17): it replaces squeezelite. It speaks SlimProto to the
server, reads the HTTP stream the server points it to, decodes, buffers and writes to ALSA.
The ALSA device is set in the config (D-15): a name like `default` on a desktop, the amp board
on the Luckfox. The output sits behind a trait, so tests write to a file or to memory.

Expected parity with squeezelite, in priority order:

| Priority | Feature | Task |
|---|---|---|
| 1 | SlimProto: announce, playback commands, state, volume, player name | SQ-20, SQ-27 |
| 1 | HTTP stream, buffer, FLAC, MP3 and PCM (WAV, AIFF) decoding | SQ-20, SQ-27 |
| 1 | ALSA output, recovery after a buffer underrun | SQ-20, SQ-28 |
| 2 | gapless, transitions and fades requested by the server | SQ-31, SQ-32 |
| 2 | group sync with other players: timed commands ([lms.md](lms.md#group-sync)); offset and drift | SQ-37; SQ-38 |
| 2 | replay gain, ICY metadata of radios | SQ-31, SQ-34 |
| 2 | AAC, ALAC and Vorbis; Opus; HE-AAC | SQ-35; SQ-36; SQ-223 |
| 3 | resampling to the rates accepted by the output | SQ-33 |

- squeezelite is no longer in the image. It remains only the reference player for tests:
  sync, output compared on the same files, behavior against the server.
- Protocol references: the LMS code (`Slim/Networking/Slimproto.pm`) and the squeezelite code
  (`slimproto.c`). Exact formats are read off these sources, not from memory.
- Decoding and ALSA libraries: symphonia and the `alsa` crate
  ([comparison](architecture.md#library-comparison)).
- Buffers and priority: the RV1106 has only one core, shared with the UI. The audio thread
  never blocks on the network or on the UI. Buffer sizes and its priority are to be tuned on
  the board so that UI scrolling does not make the sound crackle.

### Formats

The player announces in its HELO the formats it decodes, and LMS streams a file as is only
when its format is announced (`convert.conf`, `- ` rules); otherwise it transcodes it, to
FLAC when it can. Every letter of `strm` maps to one format, and every format announced has
its letter (`FORMATS` in `melosik-player`, checked by the host tests in both directions).

| `strm` letter | HELO capability | Container and codec | symphonia 0.6.1 feature | Encoder delay |
|---|---|---|---|---|
| `f` | `flc` | FLAC | `flac` | none |
| `m` | `mp3` | MP3 (MPEG layers I to III) | `mp3` | trimmed from the LAME tag |
| `p` | `pcm` | raw PCM, WAV, AIFF | `pcm`, `wav`, `aiff` | none |
| `a` | `aac` | AAC-LC, HE-AAC v1 and v2, in MP4 (`mp4`, `m4a`) or as ADTS frames (`aac`) | `aac`, `isomp4`; HE-AAC decoded by our copy of `ruaac` 0.2.0 | MP4: priming and padding trimmed by the player, from the iTunes tag or the header ([below](#aac-in-mp4-without-a-gap)). ADTS: not trimmed, the priming (1024 frames in AAC-LC, about 3000 in HE-AAC) and the padding of the last frame play |
| `l` | `alc` | ALAC in MP4 | `alac`, `isomp4` | none |
| `o` | `ogg` | Vorbis in Ogg | `vorbis`, `ogg` | trimmed from the granule positions |
| `u` | `ops` | Opus in Ogg | `ogg`; decoder from the `symphonia-opus` 0.1.3 crate | pre-skip and end padding trimmed by the player |

Every decoder comes from symphonia (MPL-2.0, compatible with GPL-3.0-or-later), except those of
[HE-AAC](#he-aac) and Opus. For Opus, symphonia 0.6.1 has none, and `symphonia-opus` (same license,
pure Rust, built on
`symphonia-core`) is registered next to its codecs. It is pinned to `=0.1.3`, a young crate
whose updates are read before they are taken. If it is abandoned, or too slow on the board,
`opus-pure` 0.2.6 takes its place behind the same symphonia `AudioDecoder` trait, with no
change elsewhere. It sits behind the default `opus` feature of `melosik-player`; without it,
`ops` is not announced and LMS transcodes Opus files. symphonia recognises a stream by its
content, not by the letter: the letter only says which formats LMS may send.

- HE-AAC v1 and v2 (SBR, and PS for v2) play at their full band, described
  [below](#he-aac). LMS sends such a file or radio as is: the capability is `aac` and its rules
  do not tell AAC-LC from HE-AAC.
- AAC as ADTS frames is not gapless: nothing in the stream tells the priming, which makes a
  short silence at each track change. It is about 23 ms for AAC-LC at 44.1 kHz. HE-AAC adds the
  delay of its own filters: 68 ms at 44.1 kHz on the test fixtures (3010 frames).
- MP4 on a stream: the reader needs the `moov` atom (the index) before the audio. LMS knows
  it: a file whose `mdat` comes first is typed `mp4x` or `alcx` by `Slim/Formats.pm` and only
  has transcoding rules (to FLAC with faad), so it never reaches the player as `a` or `l`. If
  one does, the decoder fails with `isomp4: missing moov atom` and the track ends in error.
  On a seek, LMS sends a rebuilt `moov` before the audio ([Seek](#seek)).
- The whole `moov`, cover art included, must fit in the stream buffer
  (`audio.stream_buffer_kb`, 2 MiB by default): a larger header ends the track with
  `stream header larger than the stream buffer` and the track is skipped. Such files (large
  cover art, long audiobooks) were transcoded to FLAC by LMS before AAC and ALAC were
  announced; they are now skipped. The tables take about 190 bytes per second of AAC at
  44.1 kHz: without a cover, a file of about 3 hours is the longest that plays.
- Memory of an MP4 header: symphonia keeps the tables unpacked for the whole track, 1.0 to
  1.6 times their size in the file. A table of 2 MiB takes 2.2 MiB as `stsz` or `stco`, 3.2 MiB
  as `co64`, `stsc` or `stts`; the tables of 90 minutes of AAC take 1.2 MiB
  (`melosik-player/tests/levels_memory.rs`, decoder and samples included). The player adds a
  copy of the header, 2 MiB at most, freed once it is read. At a track change it frees the
  reader of the finished track before it opens the next one. The [waveform](ui.md#waveform-levels)
  opens one more: two at once at most.
  - A real file, up to the longest that plays: under 9 MiB for both readers and the copy.
  - A crafted file has only the 2 MiB of its header as a bound. Runs of chunks that do not
    exist (`stsc`) take 4.2 MiB per reader, measured by the same test. An edit list (`elst`)
    and such runs together take about 7 MiB, computed from their entries, not measured: about
    16 MiB for both readers and the copy.
- Before each decode, the player waits for as many bytes as the next packet may hold, since a
  reader that runs dry inside a packet cannot resume: for ADTS the bytes up to the end of the
  next frame, read from its header (symphonia is handed one frame at a time, so none sits
  unseen in its buffer); for AAC in MP4, 768 bytes per channel of the core; for ALAC the larger of the
  cookie's largest frame and a verbatim frame (frame length × channels × sample bytes), since
  an encoder may leave the former at zero; for Opus 48 frames of 1275 bytes with their
  lengths per stream (RFC 6716 caps a packet at 120 ms, so about 60 KiB per stream); and for
  Vorbis nothing while the reader holds a whole packet, else the bytes up to the end of the
  Ogg page that completes the next one (symphonia is handed one page at a time). A
  worst-case bound would hold the last frames of a file while the server keeps the stream
  open, and the output starves. MP4 keeps a 64 KiB floor, as its reader may read the samples
  of other tracks. A 32 kb/s AAC radio thus sounds within a second; a Vorbis one also waits
  for its setup header (about 5.5 KB on the test fixture).
- The Ogg walk counts only the packets symphonia returns, or the decoder would wait on a packet
  it has not been handed. It tells the codec by content, whatever the letter LMS sent: it
  follows the first stream of a chain whose BOS page starts with `\x01vorbis` or `OpusHead`,
  whose first three or two packets are headers the reader keeps (Skeleton and other
  multiplexed streams are discarded by the reader). It skips zero-length packets, and drops
  the first packet end of a continuation page when no packet is in progress (a radio joined
  mid-packet). Bytes that are not a page are skipped up to the next `OggS`. Like the reader,
  it checks each page's CRC and does not count the packets of a page that fails it, and drops
  a packet in progress across a sequence gap. On a bad page it still trusts the length the
  page declares, where the reader rescans for the next `OggS`: a damaged length field can put
  the two apart until the next page both find. Symphonia's probe reads ahead to a page of
  every logical stream and seeks back in its own buffer; with a Skeleton stream whose next
  page lies past the first audio page, the walk is fed ahead of the reader and an open stream
  may not start (not yet seen on a real radio).
- The ADTS walk skips an ID3v2 tag before the first frame, as the reader does, and rejects a
  header with a reserved sample rate. A tag or a false syncword met later loses the walk, and
  the player falls back to the worst-case AAC packet (768 bytes per channel) for the rest of
  the stream: up to about half a second more latency at 32 kb/s, not a stop. The walk also
  rejects a header announcing several raw data blocks, which the reader refuses, and an empty
  frame, which would leave the reader no room and read as the end of the stream. A header the
  ADTS reader rejects (`DecodeError` or `Unsupported`) skips to the next frame instead of
  ending the track, lost walk or not; an MP4 reader error still ends it.
- An Ogg radio starts a new chain, with its own headers, at each title: the decoder is
  rebuilt for it. A chain in another rate or channel count ends the track, since the output
  is opened for the first one.
- Opus always decodes at 48 kHz, whatever input rate its header names (RFC 7845, section
  5.1): an output without 48 kHz in `audio.rates` goes through the [rate
  conversion](#rate-conversion). symphonia's Ogg reader gives the pre-skip of the header as
  the track delay and the padding of the last page as the packet's end trim, but
  `symphonia-opus` trims neither: the player drops both, so a track holds exactly its granule
  length (12000 frames for the fixture, after a pre-skip of 312).
- An Opus packet the decoder rejects ends the track with a decode error, as squeezelite does
  (libopus through opusfile), where the other decoders skip such a packet. A page whose CRC
  fails is dropped by the Ogg reader before the decoder: its packets are lost, and playback
  goes on after it.
- The host tests decode a 0.25 s sine encoded by ffmpeg in each format
  (`melosik-player/tests/fixtures/`): ALAC gives back the source bit for bit; AAC and Vorbis
  keep their rate, channels and frequencies, and their length is checked to the frame (that of
  the source for AAC in MP4); Opus
  also its 48 kHz output, its pre-skip and a corrupt or truncated packet. A cut or corrupt
  file never panics or loops: MP4, Ogg and ALAC end the track with a decode error, while ADTS
  skips the corrupt frames and resynchronizes, so one damaged frame does not stop a radio
  (squeezelite with faad does the same). The LMS bench plays each fixture through the server.
- ffmpeg has no HE-AAC encoder. The HE-AAC fixtures are an AAC-LC core encoded by ffmpeg, to which
  `tests/fixtures/he_aac.py` adds SBR and PS data that it writes bit by bit. They cover v1 and v2, in
  ADTS and in MP4, with the data told by the header or not, and times at either rate. No recorded
  radio is in the repository.
- A panic inside a decoder, the rate conversion or the equalizer, while it is opened, used or
  dropped, ends the track as a decode error (STMn): the log names the codec and says it was a panic. What
  panicked is never used again, the next track starts from a new decoder. The output is
  written outside the caught sections. The tracks around it keep their start and their replay
  gain: a filter shared with the track before still gives out what it holds of it, unless the
  filter itself failed.
- What is no unwinding panic is not caught: a crash in libopus, which is C code, a stack
  overflow, a failed allocation, or a second panic raised while the first unwinds. Each ends
  the process, and the supervisor restarts the app.

### Outputs

`melosik-linux` holds the three outputs of the `AudioOutput` trait (config: `[audio] output`).

- The binary builds the output off the audio thread. An output that cannot be built (no such
  ALSA device, a `file:` path that cannot be created) logs a `WARN` naming `audio.output` and
  is retried every second; the player connects to LMS meanwhile and holds the track until the output
  exists ([below](#a-sound-output-that-goes-away)). It never exits for it.

- ALSA: the PCM is opened at the first track, not at start, so a device that appears later
  is picked up. It is opened non-blocking, so a device held by another program fails at open
  instead of hanging the audio thread; writes then wait for room with `snd_pcm_wait` (poll,
  no busy wait), which is the audio thread's pace. One wait lasts three buffer times, at
  most 500 ms. The write fails once 1 s has passed without a frame taken, however the waits
  end (timeout, signal, or a device that wakes the poll and still takes nothing), so the
  engine thread keeps its commands and beats flowing. The sample format is the first the
  device takes among S32, S24 (in 32 bits), S24_3 and S16, little-endian; the rate and
  channel count are asked with `set_rate_near` and read back, so `open` returns what the
  device applied and the engine closes it if it differs. Buffer time and period count come
  from `alsa_buffer_ms` and `alsa_periods`, periods set before buffer time as squeezelite's
  `alsa_open` does.
- No software parameters are set, as in squeezelite: the stream starts on the first frame
  written. A start threshold of a full buffer would leave a track shorter than the buffer
  unplayed, its delay would never drain and the end of the track would never reach LMS.
- Device names: `plughw:` and `default` go through alsa-lib's plug layer, which converts
  the format and resamples on the audio thread's CPU; `open` then reports the plug's format,
  not the hardware's. On the board, use `hw:` and list what the card takes in `rates`: the
  player then converts a track the card does not take ([rate conversion](#rate-conversion)),
  and LMS, told the highest of them as `MaxSampleRate`, transcodes a track above it when it
  can.
- A slice that ends inside a frame is refused (`AudioError::PartialFrame`) by every output,
  without writing any of it.
- Underrun (`EPIPE`): `prepare` and the write goes on. Suspend (`ESTRPIPE`): `resume`, else
  `prepare`. Both are counted and handed to the engine by `take_xruns`. `snd_pcm_recover` is
  not used: it waits for the resume by polling once per second. After 8 recoveries without a
  single frame written, the write fails and the engine reopens the device.
- A write that comes after a gap longer than the buffer (pause, starved stream) drops and
  prepares the device first: `prepare` alone fails with `EBUSY` on a device that has not
  noticed its underrun yet. That xrun is not counted, since the engine already knows it
  stopped writing. `take_xruns` counts only the xruns met while writes keep up, and hands
  each one over once.
- `close` drops the pending frames instead of draining them, as squeezelite does: a close is
  a stop or a format change, and a drain would hold the audio thread for a whole buffer. The
  engine waits for the end of the previous track before the close of a format change
  ("Track boundaries" below).
- Mixer: the simple control named by `mixer` on the card of the output (`hw:1` for
  `plughw:1,0`; other names are used as the control device). Set in dB when the control has
  a dB scale, in raw steps otherwise; its switch mutes at gain 0. Pending mixer events are
  read before each set, so a change made by `amixer` is not overwritten with a stale value.
  A missing control is reported once per `open`, then the volume stays in software until
  the next `open`. A control that worked and fails is attached again once, and the new one
  takes the volume: a USB card plugged in again leaves the old control dead, and the new one at
  the level of its firmware. If the control cannot be attached or fails again, it is given up as
  a missing one. If setting a gain fails halfway (one channel set, not the other), the
  control given up is put back to unity before falling back to software, so the two gains do
  not stack.
- Mixer, under the built-in alarm sound: a control that fails keeps its level, the one of the music
  or of a card just plugged in, and could leave the ring too low to wake anybody. It is therefore
  attached and set to 0 dB again every second, counted from the end of the last try, for as long as
  that sound plays: one `WARN` at the first failure, one line each time it is taken, both with the
  time the try took (`took`). A try runs on the audio thread: one longer than the buffer of the
  output (`alsa_buffer_ms`) cuts the sound. One that fails after more than 200 ms is therefore the
  last one until the output opens again, or another alarm sound starts, and its `WARN` says so: a
  ring too low is better than a ring silent most of the time. An output without a hardware volume
  says so, which is no failure, and is not asked again. A control given up for the music is tried
  again as soon as the sound starts. If it still refuses when the sound stops, the music goes on in
  software until the next `open`.
- `null` and `file:`: paced by a clock, with a virtual buffer of `alsa_buffer_ms`, so that a
  track lasts its duration. ALSA's own `null` PCM does not pace writes.
- `file:` is a test tool, not a recorder. The file is rewritten at each `open`, including the
  reopen of a format change in the middle of a track, so it holds only the last stretch
  played. WAV when the path ends in `.wav`, with its sizes fixed only at close (a file read
  while it is written, or left by a power cut, has a zero-length header); raw S32
  little-endian otherwise. Each write is flushed, so a test can read the file while it is
  open. Its size is not bounded (about 21 MB per minute in S32 at
  44.1 kHz stereo): point it at the data partition, never at the read-only rootfs.

### A sound output that goes away

A USB sound card can be unplugged, or come up after the app. LMS answers a track that fails with the
next one, so telling it would run through the whole queue in silence. The engine keeps the track
instead (D-60).

- **Missing** is a device that does not open, or a write that fails or is short, whatever the reason
  ALSA gives. A rate, a sample format or a channel count the device does not take is a **refusal**:
  that track is dropped, LMS gets one `STMn` and goes on with the next.
- While the device is missing, the stream, the decoded audio and the track are kept, `STMt` goes on
  and the elapsed time stands still. LMS gets no `STMs` for a track that has not started and no
  `STMn`.
- The engine tries again after 200 ms, then twice as long each time up to 3.2 s. With no track nor
  ring waiting, it tries every 30 s. A Play, a ring, or a card that appears for the first time
  since the start is tried at once, and the wait starts from 200 ms again.
- A card that is not there when the app starts is known as missing before the first track.
- What libasound writes to stderr at each failed open is dropped: the app logs the failure once.
- The device back, a track that had not started plays from its first sample, whole. A track that was
  playing goes on after the last write the device took.
- A pause, a stop, a skip or a new stream works at once meanwhile.
- An output lost at rest is noticed at the next track only: nothing is open to fail.

**In a sync group** the engine reads the track at the pace of the clock without playing it. LMS counts
the start of a group's track on one member only: held there, the other rooms would stop at the end of
the track. The device back, the player joins the music about where the others are, and LMS corrects
the rest ([lms.md](lms.md#group-sync)). The equalizer and the volume are not applied to what nobody
hears.

**After 10 s** with a held track, `melosik/src/held.rs` asks LMS to pause, then to stop if it still
says that it plays, by the same code as the ring of an alarm. LMS does not pause a track it still
waits for, which is the case of one that never started. The music comes back only when somebody asks:
a card plugged in hours later must not wake a room.

| Case | What the 10 s do |
|---|---|
| alone | LMS paused or stopped, message on the screen |
| in a sync group | nothing asked, the other rooms play on; message on the screen; LMS is asked again every 60 s whether the player is still in the group |
| an alarm rings or is snoozed here | nothing: the ring is held, and heard when the device is back |
| Play asked while the device is missing | counted from there; message at once |
| device back, alarm begun or Play asked, while LMS answers whether it is grouped | nothing asked; a Play has its own 10 s |
| no server, or no answer | logged once per absence, asked again 10 s later |

The message is in [ui.md](ui.md#track-error).

Limits:
- What the card still held when it went away is lost, up to its buffer (`alsa_buffer_ms`). A write
  that failed half way is sent again whole: up to one write may be heard twice.
- The engine knows a group by the start time of its unpause, and LMS does not send one for every
  track. A player taken out of its group during a track is still in a group for the engine until a
  stop, a flush, or a resume without a start time. If the device goes away in between, the track
  is read in silence instead of held, until the player is paused.
- With a card plugged back in the last seconds before the pause (up to about 4 s), the music can
  still be paused: the engine sees the card at its next try.
- A device that is there but lastingly refuses a setting other than the sample format when it opens
  is taken for a missing one: the track is held, not skipped, and the message says "not found".
- LMS counts the members of a group that are switched off. A player grouped only with rooms that are
  off is taken for a group: it stays silent and is never paused.
- In a group, a track that reaches a player whose output is missing after a gap in the music counts
  as a Play asked: the message may show again.

### Track boundaries and replay gain

- Gapless: the next track is decoded into the same queue as soon as the current one is fully
  decoded; a boundary is a position in that queue. Two tracks of one format share the open
  output: no frame of silence between them, and no reopen. `TrackStarted` fires once per
  track when the output reaches its first frame; the elapsed time restarts from 0 there.
- Format change at a boundary (rate, channels or sample size): the next track is decoded
  only once the queue is empty, then the engine waits for the output delay to fall before it
  closes and reopens the device, since ALSA drops what the device still holds. That wait is
  not reported to LMS as an underrun. A device whose delay never falls is reopened after its
  nominal delay plus `drain_ms` (100 ms), with a warning. The change is logged at INFO with
  both formats. squeezelite switches the rate at the track start (`output.c`) and can add a
  silence of `-D` milliseconds around it, off by default; Melosik has no such option. The
  drain is not yet checked on the board. A rate converted to one the output already plays is
  no change: with `rates = [48000]`, 44.1 and 48 kHz tracks follow on one open output.
- Replay gain: LMS sends it in the `replay_gain` field of `strm 's'`, 16.16 fixed point,
  already computed from the player's `replayGainMode` (off by default; track, album or
  smart) and limited by its `preventClipping` preference to `-20·log10(peak)`. As in
  squeezelite 1.9.9 (`slimproto.c` keeps it as the next gain, `output.c` makes it current at
  the track start):
  - 0 means unity, not silence;
  - it takes effect at the first frame of its track and ends with it: a track queued
    behind keeps its own gain;
  - it multiplies the volume gain (`audg`): the 16.16 product is bounded below 2^31 as
    squeezelite's `gain()`, then each sample is clipped at full scale instead of wrapping;
  - it is applied in software even when the volume goes to a hardware mixer, since the
    mixer carries only the volume;
  - the local alarm sound ignores it ([alarm.md](alarm.md)).
- Volume (`audg`): its `gain` pair, 16.16, is the volume only when `adjust` is set;
  `adjust` 0 means unity and the pair is ignored. `old_gain` and `preamp` are ignored. This is
  what squeezelite 1.9.9 does (`slimproto.c`, `process_audg`).
- Bench: `bin/test <wt> lms_bench` plays the "Bench signals" album to Melosik and to the
  reference squeezelite: no gap at a same-format boundary, and a track tagged +6 dB (peak
  0.2) is 6.0 dB louder than the reference unity, on its own track only. It also measures
  each transition below against the reference.

### Transitions

What LMS sends, read in `Slim/Player/Squeezebox.pm` of LMS 9.1.2 (`stream_s`) and checked on
the bench:
- `strm 's'` carries `transition_type` as an ASCII digit and `transition_period` as one byte
  of whole seconds (`pack 'aaaaaaaCCCaCCCNnN'`). Types: `'0'` none, `'1'` crossfade, `'2'`
  fade in, `'3'` fade out, `'4'` fade in and out, `'5'` immediate crossfade (lines 36-41).
- Type and period come from the player preferences `transitionType` and
  `transitionDuration`, 0 and 10 s by default (`Squeezebox2.pm` lines 44-46); the period is
  capped at `maxTransitionDuration`, 10 s (`Squeezebox2.pm` line 85). `'5'` is sent only
  for a `crossFade` request parameter (line 936); squeezelite does not implement it and
  Melosik logs it at INFO and plays no transition.
- LMS sends no transition when `transitionSmart` (on by default) sees two tracks of one
  album, when a sleep ends with the track, or, under `transitionSampleRestriction`, for a
  crossfade between two rates (lines 943-998). With nothing playing, a fade in becomes none
  and a fade in and out becomes a fade out (lines 1003-1009): the bench sees the first track
  of a play sent with `'3'` and a one-second period, like the next one.
- A track shorter than twice the period gets a third of its length (line 1011), whose whole
  seconds go in the byte: a track under 3 s gets a period of 0, so no transition.

What the player does with it, as squeezelite 1.9.9 (`slimproto.c` lines 380-381 keep type and
period at `strm 's'`, `decode.c` line 103 and `output.c` `_checkfade` apply them):
- The period is `transition_period × rate` frames of the incoming track. Type `'4'` uses half
  of it for each fade.
- Fade in (`'2'`, and `'4'`): the first frames of the track are scaled up from 0 as they are
  decoded.
- Fade out (`'3'`, and `'4'`): when the track is fully decoded, its last frames still queued
  are scaled down to 0. A track that ends in a decode error is not faded.
- Crossfade (`'1'`): when the incoming track starts decoding, its first frames are mixed in
  place into the end of the outgoing track still queued: `out × (1 − k) + in × k`, each side
  with its own replay gain, then clipped. With an [equalizer](#equalization), the part of the
  replay gains above unity is left out of the mix and applied to it before the filters: the
  limiter holds the peaks, nothing is clipped. The overlap is the period or what is queued of the
  outgoing track, the shorter. Once the output has started, playing or paused, the mix leaves
  it a lead of queued audio, the larger of the restart level (`restart_ms`) and a tenth of
  the output buffer: the overlap shrinks by that much, and a track with less queued than the
  lead gets a plain boundary, logged at INFO ("no queued audio left to crossfade over"). A
  pause keeps the lead because a resume can follow the decision at once, before the incoming
  track has decoded past the lead. Only an output not yet started leaves the whole queue
  open to the mix. A shortened overlap is logged at DEBUG with the period asked and the
  frames kept. The output does not play past the mixed part until it is complete: a wait
  there is reported as starvation, as any empty queue, and the published output fill counts
  only the part that can play. An incoming track that ends, fails to decode or is replaced
  before the end of the overlap leaves the outgoing one to fade out alone. Two formats (rate,
  channels or sample size) are never crossfaded: the INFO log says so and the tracks follow
  as without a transition. The format compared is the one after rate conversion, so two
  tracks converted to the output rate do crossfade (when LMS asks for it, see
  `transitionSampleRestriction` above).
- Eight track starts can be queued unplayed, as without transitions; the second boundary a
  crossfade adds to a track does not count, so each crossfaded track keeps its
  `TrackStarted` and its replay gain.
- No buffer is allocated for a transition: fades and the mix work on the decoded block and
  on the queue, and the envelopes are computed per frame.

Deviations from squeezelite 1.9.9:
- The gain is linear per frame; squeezelite steps it once per output chunk (`to_gain`).
- squeezelite holds a single pending fade, which the next track replaces as soon as it is
  decoded. With tracks shorter than its output buffer, the fade out of the first track is
  lost: on the bench the reference plays it at full level while Melosik fades it. Melosik
  fades each track.
- `'4'` fades each track in at its start; squeezelite fades in only when its buffer is empty,
  and fades down then up otherwise.
- squeezelite caps the overlap at 90 % of its output buffer; Melosik leaves the output the
  lead above instead. Both are bound by the buffer at high rates: the default 3445 KiB holds
  about 10 s of 16-bit 44.1 kHz stereo but about 2.3 s at 24/192, so a crossfade begun while
  playing overlaps about 1.3 s there.
- A mix that stalls because the incoming stream is late keeps the output waiting at the end
  of the mixed part, reported as starvation, until the stream catches up or ends;
  squeezelite aborts the crossfade when too few samples are buffered and plays on.
- A fade in longer than its track never reaches unity: the track ends on the way up.
- The mix saturates where squeezelite wraps.
- Bench (`bin/test <wt> lms_bench`, two tracks of a 440 Hz tone, one-second period): the
  crossfade stays within 1 % of the tone level (reference: 5 %, its chunk steps) and keeps
  the length of the reference; fade in and fade out are measured at 10, 50 and 90 % of the
  period and stay within 1 dB of the linear ramp (reference: 2 dB, its chunk steps lift the
  tail of its fade-out by about 1.6 dB). The reference's first track keeps its level in the
  fade-out test, as stated above.

### Endless streams

- A radio never ends: the decoder only completes when the stream body ends, so no
  `DecodeComplete` (hence no `STMd`) is sent while the connection is alive. The alarm still
  sees the stream as playing (`TrackStarted`) and keeps the server stop as an answer.
- ICY metadata never reaches the decoder: the network side takes it out
  ([lms.md](lms.md#radios-icy-metadata-and-dropped-streams)).
- A lost or corrupt byte costs the MP3 decoder a few frames while it resyncs, not the stream:
  the host test removes one byte in 110 frames and loses at most 3 of them.
- The elapsed time sent to LMS is a 32-bit count of milliseconds: it stops at about 49.7
  days of one stream and stays there instead of wrapping to 0.

### Seek

On a `time` request inside a track, LMS opens a new stream that starts at a byte offset of
the file, after the head its format module builds (`Slim/Player/Protocols/File.pm` and
`Slim/Formats/*.pm`, LMS 9.1.2). LMS adds the seek point to the elapsed time the player
reports, so the player counts from 0 at the start of the new stream, as for any track.

| Format | What LMS sends | Player |
|---|---|---|
| FLAC | frames from a frame boundary, no `fLaC` nor STREAMINFO | plays |
| MP3 | the first frame of the file (often the Xing or LAME frame), then frames from the seek point | plays |
| AAC ADTS | frames from the first `FF F1` sync word after the offset, no head | plays |
| AAC in MP4, ALAC | an `ftyp` and `moov` rebuilt by Audio::Scan, then the `mdat` from the seek point | plays |
| Ogg Vorbis, Opus | the header pages, then pages from the one holding the seek point | plays |
| WAV | the header with its data size cut to what is sent, then the data | plays |
| AIFF | the header with its SSND size cut, then the data | plays |

- FLAC: as in squeezelite, which drives libFLAC without metadata, the decoder takes the
  stream parameters from the first frame header and builds a STREAMINFO from it. A cut inside
  a frame resyncs on the next frame header whose CRC-8 holds. A frame header that leaves the
  rate or the sample size to the STREAMINFO is refused (libFLAC refuses it too), and so is a
  stream with no frame header in its first 64 KiB.
- MP3: the decoder trims the encoder delay of the Info frame again at the seek point, as mad
  does in squeezelite. The first frames after the cut lean on the bit reservoir of frames not
  sent, so the host test compares from the tenth frame on.
- AAC: the decoder seeds its noise generator per stream, so a sought AAC stream is not
  bit-identical to the same samples decoded from the start; the host test checks its length
  and its tone.
- Opus: the pre-skip of the header is applied again at the start of the sought stream,
  312 samples at 48 kHz.
- AIFF: LMS cuts the SSND size by the bytes skipped but leaves out its 8 bytes of offset and
  block size, so the last 2 frames of a 16-bit stereo track are not played.
- MP4: Audio::Scan cuts the tables at the seek point but loses the empty boxes of the file (an
  empty `free` before the audio, an empty `ilst`), while the chunk offsets and the box sizes
  still count them: the first chunk is said to start 8 bytes too far for each. The player puts
  as many empty boxes back before the `mdat` header (`melosik-player/src/mp4.rs`), which also
  frees that header from a `moov` said too long.
  - A sought stream is told by its lengths: Audio::Scan cuts the `stts` table and leaves the
    duration of the media header (`mdhd`). A file read from its start, where both agree, is
    left as it is, even when its first chunk really starts further.
  - Limit: a whole file whose `mdhd` is longer than its `stts` by a packet (1024 samples in AAC,
    2048 in HE-AAC, 4096 in ALAC) or more passes for a sought one.
    In AAC, part or all of its priming is heard.
    In both, a gap of 8 to 128 bytes before its first chunk, if it is really there, is filled
    wrongly. The reverse: with an `mdhd` of 0, a sought stream passes for a whole file. Its boxes
    are not put back, and in AAC its music loses the length of the priming at the start.
  - The boxes are put back only for a gap of 8 to 128 bytes, a multiple of 8. A larger one is
    left as it is: the sound is wrong, or the track ends with a decode error.
  - Limit: an empty box lost in the middle of a box that others follow shifts these, and the
    stream is refused with a decode error.
  - The `mdat` still announces the length of the whole file: the track ends at the last sample
    of its tables, not at the end of the box.
  - AAC: the first packet leans on the one before it, which is not sent, so its frames
    (1024, or 2048 in HE-AAC) differ from the whole file. The rest is the same.
  - Host fixtures: `sine-aac-sought.m4a`, `sine-alac-sought.m4a`.

### HE-AAC

HE-AAC is an AAC-LC core at half the rate, with data that rebuilds the treble (SBR). HE-AAC v2 has
a mono core, with data that rebuilds the stereo (PS). symphonia 0.6.1 decodes neither: it refuses
the header that tells of them, and plays the core alone, without its treble, when only the frames
do. One symphonia `AudioDecoder` of ours (`melosik-player/src/aac.rs`) is registered for AAC before
symphonia's. It hands AAC-LC to symphonia, and HE-AAC to `ruaac`, whose copy without `unsafe` is in
`src/app/vendor/` ([why and what changed](../../src/app/vendor/README.md)). Each packet is played
by one of them only.

**How it is found.** The header says it (object type 5 or 29, or the extension at its end). When the
header says nothing, which is always so in ADTS, the first four packets of the track are decoded
once to look for the data.

- Four packets are 93 ms of AAC-LC at 44.1 kHz: about 1 KiB at 48 kb/s, 3.7 KiB at 320 kb/s. The
  server and the player already wait for more than that before a stream starts, so a radio does not
  start later. An encoder puts the data in each packet.
- The packets read to look are then played: nothing is lost. A stream that runs dry during the look
  is opened again once it has more bytes.
- The look costs one more decoder at the opening of each AAC-LC track that says nothing: 15 to 20 ms
  by the figures below. The first opening of a run on the RV1106 took 41 ms on an AAC-LC stream,
  though, and the output holds 40 ms (`audio.alsa_buffer_ms`): not measured in the player yet. The
  `decoder opened` line of the log, at the `debug` level, gives the time in ms.

**The format does not change inside a track.** From its opening, an HE-AAC track is said to be at the
doubled rate and in stereo, whatever its core: elapsed, seek, rate conversion, crossfade, group sync
and the waveform use that format. A mono core is opened as HE-AAC v2, and plays the same on both
channels until its stereo data comes, if it does. A packet without SBR data plays its core at the
doubled rate.

**Damaged packets.** An error, a sample that is not a number or a peak above 2.0 drops the packet, as
for the other codecs, and a new decoder is opened before the next one. The `reset` of `ruaac` is not
enough: it keeps the last SBR header, and a damaged one makes every packet after it wrong until the
next header. A new decoder plays the core alone until that header, then all of it. What is played is
held within full scale.

- Opening a decoder took 5 to 8 ms on the RV1106. A step of the engine takes at most two packets
  that give no sound, in any format, then serves the output, the commands and the local alarm: a
  buffered run of damaged packets costs 11 to 21 ms per step, the decoding of the refused ones
  included. A step writes 21 ms of sound at 48 kHz, 23 ms at 44.1 kHz. These costs are computed from
  the decoder run alone, not measured in the player.
- The dearest pattern, computed in the same way, is one good packet for two refused after their
  decoding: 18.8 ms per step in v1 and 24.0 ms in v2, for 21 ms of sound at 48 kHz. The sound may
  break up there. The thread sleeps all the same: a step that met packets without sound waits 1 ms
  even when it wrote.
- After 200 packets refused in a row, about 9 s of HE-AAC at 44.1 kHz, the track ends with a decode
  error. A good one starts the count again. AAC-LC has no such limit.

**Cost.** On the RV1106, decoding one second takes 49 ms (v1) or 54 ms (v2), against 15 ms for AAC-LC
with symphonia, and 2.8 ms at most for one packet. These figures come from the same decoder run
alone on the board, not from the player. Decoding a file takes about 350 KiB of heap, against
160 KiB for AAC-LC in MP4 (`melosik-player/tests/levels_memory.rs`). A good packet allocates
nothing, except the first that brings a new element or an SBR header. After a damaged one, the new
decoder and the old one are both in memory for a moment.

The queue holds 10 s of sound, 490 to 540 ms of processor to decode. While playback waits for its
start or is paused, no write blocks the thread, and the system ends the app after 500 ms of
processor without a wait. So a step that writes nothing, or that met a packet without sound, is
always followed by a wait, 1 ms when there is more to decode: about 0.1 s more to fill the queue. It
holds for every format, and also for a skip and for a group that catches up its track without its
device.

**Limits.**

- The parametric stereo is the baseline one: finer data is averaged on 20 bands and the phases are
  ignored. The stereo image is a little less exact than with ffmpeg.
- A radio that starts in AAC-LC and turns to HE-AAC later, without a new stream, keeps the format it
  was opened with: its core alone plays, without its treble.
- A damaged packet that still decodes at a level below that peak is played as it is.
- Not supported: AAC-LD, AAC-ELD, xHE-AAC, HE-AAC with more than two channels, and frames of 960
  samples. An AAC file or radio whose header leaves its channels to the stream (channel
  configuration 0) is refused, AAC-LC included.

### AAC in MP4, without a gap

An AAC encoder adds silence before the music (the priming) and after it (the padding).
symphonia 0.6.1 plays both, so the player drops them (`melosik-player/src/mp4.rs`). The numbers
come from, in this order:

1. the iTunes tag `iTunSMPB`: priming, padding, and frames of music;
2. the edit list (`elst`) for the priming, and the length of the last sample in the `stts`
   table for the padding, as ffmpeg writes them.

A file with neither plays whole. A value that makes no sense is ignored: more than four packets
at one end (4096 frames, 8192 in HE-AAC), or more frames than the file holds.

HE-AAC files count their times at the rate of the core or at the doubled one, depending on the
encoder. The player compares the rate of the media header (`mdhd`) with that of the core to tell
which. The iTunes tag may use the other one: it is tried at the doubled rate, then at the rate of
the core, and the first that fits the length of the file is kept.

- After a seek, what the seek skipped is taken off the priming: nothing more is lost at the
  start, and the padding is still dropped at the end.
- The frames are dropped before the rate conversion and the queue: elapsed, the end of the
  track and the crossfades count the music only.
- ALAC has no priming: its packets are never cut, the short last one included.
- Limit: the duration of the edit list is not read.

### Rate conversion

A track whose rate is missing from `audio.rates` is converted by the player
([config.md](config.md), keys `rates` and `resample`).

- Target: the lowest listed rate above the track's, else the highest listed one. 44.1 kHz
  on a 48 kHz only card goes to 48 kHz; 96 kHz on `[44100, 48000]` goes to 48 kHz.
- A track at a listed rate is not touched: it reaches the output bit-exact (host test). With
  `rates` unset nothing is converted, since the output does not report its rates; a rate the
  device refuses is then an output error, as with `resample = "off"`.
- The stage sits between the decoder and the queue, on the audio thread. Fades, crossfades,
  track boundaries and replay gain all work at the output rate, so a converted track and one
  at the output rate share one open output, without the drain and reopen of a format change.
- Tracks at the same rate and channel count go on through one converter: a boundary between
  them is seamless, its output equal within 1 LSB to the conversion of both tracks joined,
  whatever the decoded block sizes, and the boundary stays at its frame (host tests).
  The converter is flushed, and its output closed, only at a real end, at a change of rate
  or channels, at a stop or a flush, and before a fade-in or a crossfade, whose incoming
  track gets its own converter. squeezelite with soxr flushes at every track instead.
- A flushed converter holds its frames times the ratio, within one frame, and starts at its
  first frame (the filter delay is dropped). The flush sees silence after the last frame, so
  a boundary where the conversion changes (44.1 kHz then 48 kHz or 96 kHz, into 48 kHz)
  carries the filter's ringing: on a peak of a 1 kHz tone it dips the tone by 59 % of its
  amplitude at the boundary, against 0.004 % at the same rates (host test). No frame is
  lost or silent; the bench checks the step between two frames at such a boundary.
- The local alarm sound is converted once, at load and off the audio thread, to the rate a
  track at its rate would get; with `resample = "off"` a rate missing from `rates` is logged at
  start-up. The beeps are made at the rate a 44.1 kHz track is converted to; those that
  replace a sound the output refuses try each rate of `rates`, then the common formats
  ([alarm.md](alarm.md)).
- Without `rates` nothing is converted and no rate is probed: on `hw:`, a track at a rate the
  device refuses is an output error, whose message asks to list the device's rates in
  `audio.rates`.
- `-u` and `-R` set `resample = "auto"` and take no recipe; squeezelite's conversion of every
  track to the highest rate is not offered ([config.md](config.md)).
- Measured on the host (unit tests): a 44.1 kHz tone converted to 48 kHz keeps its frequency
  within 1 Hz and its level within 0.5 dB, with less than -60 dB beside it, at 1 and 15 kHz,
  and from 96 kHz; a 96 kHz tone above 24 kHz is removed to below -60 dB. Once a track is
  open the converter allocates nothing (counting allocator test).
- The bench plays a 44.1 kHz second then a 48 kHz second through LMS to an output with
  `rates = [48000]`, captured at 48 kHz: 96000 frames, as the files hold, no silent frame;
  the cut tone converted in its two halves gives 288000 frames.
- CPU on the RV1106: not yet measured on the board.

Crate: rubato 5.1.1 (MIT OR Apache-2.0), its synchronous FFT resampler (`Fft`, 1024-frame
chunks, both sides fixed). Compared:

| Crate | Licence | armv7 and aarch64 | Allocation per block | Verdict |
|---|---|---|---|---|
| rubato 5.1.1 | MIT OR Apache-2.0 | pure Rust, builds like the workspace | none: buffers sized when the track opens | chosen |
| dasp_interpolate | MIT OR Apache-2.0 | pure Rust | none | per-sample sinc, too slow for one Cortex-A7 core |
| samplerate | BSD-2-Clause (libsamplerate) | builds the C library with cmake for each target | none | a C build in the cross chain |
| soxr | LGPL-2.1 binding to libsoxr | needs libsoxr built for each target | none | a C library in the image, for no gain over rubato |

## Amp and bridge

The RGB screen takes the I2S0 pins of the Pico Ultra W ([system.md](system.md)), so the audio
leaves the board over USB (D-30): the RP2040 bridge is a USB Audio Class 1 device that drives
the amp in I2S and sets it up over I2C ([src/bridge/README.md](../../src/bridge/README.md)).
Both amps of D-28, the AMP Pro (MA12070P) then the Amp4 (TAS5756M), hang off the bridge: no
amp driver runs on Linux, only `snd-usb-audio`.

| | Board side |
|---|---|
| Kernel | DWC3 controller in host mode on the USB-A port, `CONFIG_SND_USB_AUDIO=y` ([system.md](system.md#pico-ultra-w-image)) |
| Card | id `bridge`, set by a udev rule from the bridge's VID:PID, whatever the card number |
| PCM | `hw:CARD=bridge,DEV=0`: S16_LE and S24_3LE, 44100 and 48000 Hz; the player opens S24_3LE, the first of its formats the card takes |
| Volume | simple control `PCM`, -100 to 0 dB in 1 dB steps, with its mute switch; on the MA12070P, -64 dB and below is muted |
| Default device | `/etc/asound.conf` points `aplay`, `amixer` and `speaker-test` at the bridge; card 0 is the SoC's codec, unused |
| Board config | `[audio]` of `src/system/melosik/enclosure-a.toml`: `output`, `rates = [44100, 48000]`, `mixer = "PCM"`, `close_idle_s = 5` |

The USB-A and USB-C ports share one USB connection through a switch chip, and USB-C wins
whenever it is powered
([Luckfox wiki, Pico Ultra USB page](https://wiki.luckfox.com/Luckfox-Pico-Ultra/USB), read on
2026-12-21): the bridge is seen only while the board takes its 5 V from the pins, as in the
enclosure.

Power order: the bench brings the amp supply up first, then plugs the USB. The enclosure
cannot keep that order: the UPS brings both rails up together, and a nearly empty battery may
drop the amp rail first. The answer is in the bridge firmware: it holds the I2S lines, booster
pin 11 and the other control lines low until it sees the amp supplied, and again once the supply
is lost ([how and how fast](../../src/bridge/README.md#is-the-amp-supplied)). Not yet checked on
the board: until [the bench protocol](../../src/bridge/README.md#supplies-in-any-order) has
passed, the bench order stays and the radio is not used closed. The protocol also measures what
still flows into the unpowered AMP Pro: the two I2C pull-ups, 1.2 mA each (computed).

### Rates

The bridge takes 44.1 and 48 kHz, on the AMP Pro too. The board config lists both, so a track
at either rate plays bit for bit and the player converts the others
([rate conversion](#rate-conversion)); LMS is told 48 kHz as `MaxSampleRate`. The CPU cost
of a conversion on the A7 core is not yet measured.

### Output delay

The bridge keeps a ring of about 3 ms (its target) between USB and I2S, and the amp adds its
own latency; ALSA sees neither, so the delay the player reads leaves them out. Two settings
tell it, and they add up:

| | `audio.output_delay_ms` of the config | `playDelay` of LMS |
|---|---|---|
| Kept in | the config of the device | the LMS server, per player (`playerpref playDelay <ms>`, or the player's synchronization settings) |
| Effect | the player adds it to the delay of its output: a timed start leaves the output sooner by that much, and the elapsed time told to LMS is the one heard | LMS moves the player ahead by that much in a sync group; the elapsed time of the player does not know it |
| Use it for | a delay **measured** on the device: it is the same for every radio built this way, and follows the device to any server | what depends on the place or on the other players: a distance, a group member that is itself late |

The same milliseconds are never entered in both: the player would play that much too early.

`output_delay_ms` changes what is told and timed, not what the engine waits for: a format change,
the equalizer and the end of a track still wait for the delay of the output alone.

The value of enclosure A is absent from its config: it is **to be measured** with step 11 of
the bridge README (expected 3 to 5 ms plus the amp latency), and a value guessed would hide
the error it makes. Until then the radio plays late by that sum in a group.

### Errors of the amp in the log

The bridge writes a status line a second on its serial port, and one at each change
([fields and events](../../src/bridge/README.md#diagnostics)). With `audio.status_port` the app
listens to it and logs what goes wrong. It writes nothing to the port, shows nothing on the
screen, and never acts on the amp: the bridge alone starts, checks and stops it.

| Level | When |
|---|---|
| `WARN` | the events `fault`, `error line fell`, `amplifier reset` and `I2C failed during …`; the state that becomes `fault` or `missing`; `underruns`, `overruns`, `resets` or `i2c-failed` that goes up |
| `INFO` | `amplifier: ok again`, once, when the state is `ok` after a warning that left it otherwise |

A warning gives the reasons, then the state, the error register in words and the /ERROR line. A
counter shows its value and what it gained since it was last told. A state the app does not know,
from a later firmware, is written as received, 32 characters at most:

    amplifier: fault, i2c-failed 7 (+2); state fault, errors 0x08 (bit 3 PVDD under-voltage), error line low

- A trouble that lasts is told once. An amp without supply is `missing` for as long as the
  device runs on USB alone: one warning, whatever the bridge tries meanwhile. During a `fault`, the
  events and counters are still told.
- One that comes back is told at most once a minute per reason. What happened in between is
  counted and told with the next one: `error line fell (12 times)`.
- A counter that goes down is a bridge that restarted, not an error. The first line read only
  gives the starting point: errors counted before the app started are not told.
- A port that is absent, or lost when the bridge is unplugged or restarts, is told once, then
  `back` when its lines return. It is tried again every 2 s.
- A port that opens but gives no status line for 10 s, though the bridge writes one a second, is
  told once per opening. It stays open: the lines are read if they come.

The port is read on the io thread and opened on the blocking pool: neither the sound nor the
screen waits for it.

### Start, stop and pops

The bridge mutes the amp on its own at power-up, while no stream runs, when the host stops the
stream and across a rate change; it unmutes once its ring plays again, and sends zeros on I2S
when idle. What that leaves to the app:

- Two tracks of one format: nothing. They share the open PCM (gapless), the stream never stops.
- A format change: the engine lets the device drain, then closes and reopens it
  ([track boundaries](#track-boundaries-and-replay-gain)). The close stops the stream, so the
  bridge mutes, flushes and changes its clock, then unmutes on the new stream. No fade needed.
- A stop: the close stops the stream and the bridge mutes.
- A pause: the app stops writing and the PCM stays open, so the stream underruns without
  stopping; the bridge keeps the amp unmuted through an underrun and plays zeros. A pause in
  the middle of loud audio is therefore a cut to silence on an unmuted amp: whether it clicks
  is checked on the board. The board config sets `close_idle_s = 5`: the PCM closes after a
  pause of that length, which lets the bridge mute the amp.

## Equalization

Correction of the Dayton RS100-4 speaker and the passive radiator, a high-pass filter at 60 Hz,
4th order ([hardware/audio.md](../hardware/audio.md#tuning)), a limiter to protect the speaker.
It runs in the player (D-23), from the `[eq]` section of the config
([config.md](config.md#eq-absent-no-equalizer)). Without that section, or with an empty one, the
samples are not touched.

### Chain

On the audio thread, for the server stream and for the local alarm sound, at the rate the output
is opened at (after the [rate conversion](#rate-conversion)):

replay gain × preamp → filters, in the order of the config → limiter → volume

The limiter comes after everything that can raise the level: a replay gain above unity or a
boosted band is held at the threshold instead of clipping. The volume comes last, in software or
on `audio.mixer`, and only lowers: with an equalizer, a gain above unity counts as unity in both.
No sample leaves above the threshold, at any volume.

- **Filters**: the six types of the
  [Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/), in `f64`. At 48 kHz a 60 Hz
  section in `f32` leaves a noise floor of −85 to −103 dBFS and moves the response by up to
  0.006 dB; in `f64` the floor is under −245 dBFS, far below a 24-bit track.
- **Limiter**: on sample peaks, one gain for both channels, so the stereo image does not move.
  No look-ahead, so nothing is added to the output delay: the gain drops on the very sample that
  goes over, then comes back with the time constant `limiter.release_ms`. The price is a bent
  first wave. For a tone 6 dB over the threshold and a 100 ms release:

  | Tone | Distortion, first wave | Distortion, held |
  |---|---|---|
  | 60 Hz | 13.4 % | 2.1 % |
  | 100 Hz | 13.7 % | 1.4 % |
  | 1 kHz | 14.4 % | 0.2 % |

  Clipping the same tone at the threshold gives 23 % (computed) for as long as it lasts. The
  peaks between two samples, rebuilt by the DAC, are not measured: they may pass the threshold.

### Continuity

A filter remembers the last samples. Forgetting them in the middle of a sound clicks, and so does
keeping them across a silence they did not hear.

| Event | Filters |
|---|---|
| Gapless track change, crossfade, volume change, skip | go on; a crossfade is filtered once mixed |
| Alarm sound starting or stopping over a stream in the same format | go on |
| Pause, stop or starved stream long enough for the output to run dry | start again from silence |
| Same, but the output still held sound when the next block comes | go on |
| Underrun reported by the output while blocks keep coming | go on: it is only known once the next block is filtered and written |
| Timed silence (`PauseFor`, group sync) | go on through the silence: the tail rings out |
| Output opened again: rate change, error, `close_idle_s` | start again, coefficients recomputed |

A pause cuts the sound where it is, as it does without an equalizer. When the output takes only
part of a block of the alarm sound, the rest is sent again as it is, not filtered twice.

### Limits

- Without `audio.rates`, a filter at or above half the rate of a track is left out of it, with a
  warning: the cookbook formulas are not stable there.
- The start log says what runs: the number of filters, the preamp and the limiter, or that there
  is no equalizer.
- A value that is not a number never stays in a filter, and the filters settle at zero after a
  sound: denormal numbers would cost CPU time.
- No memory is taken per block. CPU cost on the board: to be measured there. The filters are
  scalar VFP code on a Cortex-A7, whose NEON unit has no `f64`.

### Options compared

| Option | Pros | Cons |
|---|---|---|
| In the player (chosen) | cascaded filters and limiter in the audio thread, same config on every machine, no extra process or loopback | filters and limiter to write and test |
| CamillaDSP behind the player | proven tool, external config | ALSA loopback (`snd-aloop`) and one more process on a single core |

Afterwards, maybe: load the same filters into the TAS5756M's DSP over I2C, which frees the
CPU. Tool and coefficient format to be studied.

## Volume

- The knob sends the volume to LMS (controller side). The server sends the gain back to the
  built-in player, which applies it digitally. Where the player knows the curve of LMS, it plays
  that gain at once, without waiting for the answer
  ([lms.md](lms.md#a-notch-heard-before-lms-answers)). Both take the queue of the engine: the
  replay gain, the limiter and the ramp apply to them alike.
- A write to a hardware mixer may take milliseconds of the audio thread (USB). Of the volumes that
  follow each other in the queue only the last is written, and one equal to the last written is not
  written again, except after a failure or when the output is opened again. A level changed on the
  card by another program (`amixer`) therefore stays until the gain changes or the output reopens.
- On the board the player sets it on the bridge's `PCM` control (`audio.mixer`), in dB: the
  bridge maps it to the amp's digital volume, which keeps the resolution of the samples at
  low levels. Gain 0 sets the control's mute switch.
- The local alarm sound, without a server, sets its own volume in the samples
  ([alarm.md](alarm.md#volume-of-a-ring)), with the hardware volume at 0 dB. A hardware volume that
  refuses is tried again while that sound plays ([Outputs](#outputs), Mixer), never for the music:
  raised while samples at full scale wait in the card, it would give a burst.

## Options

Outside the prototype, to be evaluated once the base is stable: shairport-sync (AirPlay),
librespot (Spotify Connect), BlueZ (the board's Bluetooth 5.2). Each must share the output
with the app without blocking it, or blocking the alarm sound.

## On-board validation

1. `aplay -l` lists `Melosik USB-I2S bridge` as card `bridge` with the RGB screen on;
   `speaker-test -c 2 -t wav` plays on both channels.
2. A 44.1 kHz then a 48 kHz FLAC, decoded to WAV, each played by `aplay` for 30 minutes:
   no crackle, no `xrun`.
3. `amixer sset PCM` changes the level; mute and unmute.
4. No pop at start, stop or pause, from `aplay` and from the app.
5. The bridge unplugged and plugged back while playing: the card comes back as `bridge`.
6. On the battery at 9 V, maximum volume for 5 minutes: the amp does not shut down.
7. The app against the network's LMS: the player appears in LMS, plays an album, and the LMS
   volume moves the `PCM` control.
8. UI scrolling during playback: no crackle.
