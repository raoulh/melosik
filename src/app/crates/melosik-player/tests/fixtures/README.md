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
