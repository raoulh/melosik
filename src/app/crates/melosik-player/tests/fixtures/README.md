# Decoder fixtures

0.25 s of a 440 Hz / 660 Hz stereo sine at half scale, 44.1 kHz, 16 bits. `sine.raw` is the
reference (signed little-endian); the lossless files encode the same samples, so every decoder
must give back `sine.raw` bit for bit.

`sine.mp3` is lossy: its reference is `sine.mp3.raw`, the same file decoded by lame, which
trims the encoder delay and padding from the LAME tag.

`sine32.mp3` is 2 s of the same sine at 32 kbit/s, which lame resamples to 16 kHz: a
low-bitrate stream, whose reference is the decode of the whole file by the player itself.

Generated in the bench image (sox, flac and lame), from this directory:

```
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/out" -w /out --entrypoint sh \
  melosik-bench:<tag> -c '
  sox -n -r 44100 -c 2 -b 16 -e signed-integer -L sine.raw synth 0.25 sine 440 sine 660 vol 0.5 &&
  sox -r 44100 -c 2 -b 16 -e signed-integer -L sine.raw sine.wav &&
  flac -s -f --best --force-raw-format --endian=little --sign=signed --channels=2 --bps=16 \
    --sample-rate=44100 -o sine.flac sine.raw &&
  sox -r 44100 -c 2 -b 16 -e signed-integer -L sine.raw -B sine.aiff &&
  lame --quiet --cbr -b 192 sine.wav sine.mp3 &&
  lame --quiet --decode -t sine.mp3 sine.mp3.raw &&
  sox -n -r 44100 -c 2 -b 16 -e signed-integer -L /tmp/s.raw synth 2 sine 440 sine 660 vol 0.5 &&
  sox -r 44100 -c 2 -b 16 -e signed-integer -L /tmp/s.raw /tmp/s.wav &&
  lame --quiet --cbr -b 32 /tmp/s.wav sine32.mp3'
```

`sine-alac.m4a` is lossless (ALAC in MP4). `sine-aac.m4a` (AAC-LC in MP4, moov first),
`sine.aac` (the same as ADTS frames) and `sine.ogg` (Vorbis) are lossy: they are checked by
their length, rate, channels and the frequency of each channel. ffmpeg tells the priming of
`sine-aac.m4a` in its edit list, and the padding by the length of its last sample.
`sine-moov-end.m4a` is `sine-aac.m4a` with its moov atom after the audio, which a stream cannot
decode.

`sine.opus` (Opus in Ogg) is lossy too. libopus only encodes at 48 kHz, so ffmpeg resamples
the source first: the file holds 12000 frames at 48 kHz after a pre-skip of 312, and its
OpusHead names 48 kHz as the input rate.

The bench image has no AAC, Vorbis or Opus encoder: these fixtures come from the pinned image
below, with ffmpeg, from this directory:

```
docker run --rm -e OWNER="$(id -u):$(id -g)" -v "$PWD:/out" -w /out \
  debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e \
  sh -c '
  rm -f /etc/apt/sources.list.d/debian.sources &&
  echo "deb http://snapshot.debian.org/archive/debian/20261201T000000Z bookworm main" \
    >/etc/apt/sources.list.d/snapshot.list &&
  apt-get -o Acquire::Check-Valid-Until=false update -qq &&
  apt-get install -y -qq --no-install-recommends ffmpeg=7:5.1.9-0+deb12u1 &&
  ff() { ffmpeg -nostdin -loglevel error -y -f s16le -ar 44100 -ac 2 -i sine.raw \
    -map_metadata -1 -fflags +bitexact -flags:a +bitexact "$@"; } &&
  ff -c:a aac -b:a 128k -movflags +faststart sine-aac.m4a &&
  ff -c:a aac -b:a 128k -f adts sine.aac &&
  ff -c:a alac -movflags +faststart sine-alac.m4a &&
  ff -c:a libvorbis -q:a 4 -page_duration 50000 sine.ogg &&
  ff -c:a aac -b:a 128k sine-moov-end.m4a &&
  ff -c:a libopus -b:a 96k -page_duration 50000 sine.opus &&
  chown "$OWNER" sine-aac.m4a sine.aac sine-alac.m4a sine.ogg sine-moov-end.m4a sine.opus'
```

`sine-aac-sought.m4a` and `sine-alac-sought.m4a` are what LMS sends for a seek to 100 ms in
`sine-aac.m4a` and `sine-alac.m4a`: the MP4 header Audio::Scan rebuilds for the seek point,
then the file from the offset it returns (`Slim/Formats/Movie.pm`). The header lacks
two empty boxes that its sizes and offsets still count: a player has to put them back. They
come from the bench LMS image, from this directory:

```
docker run --rm -u "$(id -u):$(id -g)" -v "$PWD:/f" -w /f --entrypoint perl \
  lmscommunity/lyrionmusicserver:9.1.2@sha256:260891cfdd507d67eff7da38bb4bf012fdb2c5a2f7700916760c6bdba7e53b38 \
  -I/lms/CPAN/arch/5.36/x86_64-linux-thread-multi -I/lms/CPAN/arch/5.36 -I/lms/CPAN -e '
  use Audio::Scan;
  for my $n ("sine-aac", "sine-alac") {
    open(my $fh, "<", "$n.m4a") or die;
    my $i = Audio::Scan->find_frame_fh_return_info(mp4 => $fh, 100);
    seek($fh, $i->{seek_offset}, 0); local $/; my $rest = <$fh>;
    open(my $o, ">", "$n-sought.m4a") or die; binmode $o; print $o $i->{seek_header}, $rest;
  }'
```

`steps.*` are 5.12 s of a 440 Hz tone, stereo at 44.1 kHz, in four parts of 1.28 s: a silence, a
quiet part, one eight times louder, and the quiet part again. The FLAC and the MP3 come from the
bench image above, from this directory:

```
docker run --rm --network none --user "$(id -u):$(id -g)" -v "$PWD:/out" -w /out \
  --entrypoint sh melosik-bench:<tag> -c '
  part() { sox -n -r 44100 -c 2 -b 16 -e signed-integer /tmp/$1.wav \
    synth 1.28 sine 440 sine 440 vol $2; } &&
  part silence 0 && part quiet 0.1 && part loud 0.8 &&
  sox -D /tmp/silence.wav /tmp/quiet.wav /tmp/loud.wav /tmp/quiet.wav /tmp/steps.wav &&
  flac -s -f --best -o steps.flac /tmp/steps.wav &&
  lame --quiet --cbr -b 64 /tmp/steps.wav steps.mp3'
```

The others come from `steps.flac`, in the Debian image and with the ffmpeg given above:

```
ff() { ffmpeg -nostdin -loglevel error -y -i steps.flac \
  -map_metadata -1 -fflags +bitexact -flags:a +bitexact "$@"; } &&
ff -c:a aac -b:a 64k -movflags +faststart steps.m4a &&
ff -c:a aac -b:a 64k -f adts steps.aac &&
ff -c:a libvorbis -q:a 0 steps.ogg &&
ff -c:a libopus -b:a 48k steps.opus
```

`sine-he.*` are HE-AAC v1 and `sine-he2.*` HE-AAC v2: the core of `sine.raw` at 22.05 kHz, to
which `he_aac.py` adds the high band, a noise 33 dB below the sine between 11 and 22 kHz, and
for v2 the stereo. v2 takes the left channel only, and plays it 10 dB louder on the left than
on the right. The noise is there because a sine gives SBR nothing to copy up: without SBR
decoding, nothing is heard above 11 kHz. The `.aac` files do not say that they hold SBR; the
`.m4a` ones do, and their media clock counts at the played rate, or at the core's for
`-core.m4a`. `sine-core.aac` is the core of `sine-he.*`, plain AAC-LC. Every frame describes
the bands of its SBR data, but in `sine-he-once.aac`, where only the first one does: radios send
that header now and then.

An encoder writes 1024 frames of priming at the core rate, to which SBR adds 962 at the played
rate: 3010 frames in all, or 1505 at the core rate. The MP4 files hold 11025 frames after it,
11024 for the `-core` ones, whose clock counts by two.

In the Debian image given above, with `python3` added to its packages, from this directory:

```
core() { ffmpeg -nostdin -loglevel error -y -f s16le -ar 44100 -ac 2 -i sine.raw \
  -map_metadata -1 -fflags +bitexact -flags:a +bitexact -c:a aac -aac_coder fast -b:a 64k \
  -ar 22050 -f adts "$@"; } &&
core sine-core.aac && core -af "pan=mono|c0=c0" /tmp/mono.aac &&
for v in "he sine-core.aac" "he2 /tmp/mono.aac"; do
  set -- $v &&
  python3 he_aac.py $2 sine-$1.aac &&
  python3 he_aac.py $2 sine-$1.m4a 11025 &&
  python3 he_aac.py $2 sine-$1-core.m4a 11024 core || exit 1
done &&
python3 he_aac.py sine-core.aac sine-he-once.aac once
```
