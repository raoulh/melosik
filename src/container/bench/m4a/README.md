# M4A tracks of the bench library

A 440 Hz tone, stereo at 44.1 kHz, tagged like a file of a library. The bench image has no AAC nor
ALAC encoder, so these are committed and `make-library` copies them.

- `01.m4a` (AAC-LC) and `02.m4a` (ALAC), 30 s each: long enough to seek into.
- `03.m4a` and `04.m4a` (AAC-LC): 6 s of the tone cut after 132301 frames, not on a period, like
  the two FLAC tracks of the album "Bench signals".

From this directory, with the ffmpeg of the
[decoder fixtures](../../../app/crates/melosik-player/tests/fixtures/README.md):

```
docker run --rm -e OWNER="$(id -u):$(id -g)" -v "$PWD:/out" -w /out \
  debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e \
  sh -c '
  rm -f /etc/apt/sources.list.d/debian.sources &&
  echo "deb http://snapshot.debian.org/archive/debian/20261201T000000Z bookworm main" \
    >/etc/apt/sources.list.d/snapshot.list &&
  apt-get -o Acquire::Check-Valid-Until=false update -qq &&
  apt-get install -y -qq --no-install-recommends ffmpeg=7:5.1.9-0+deb12u1 &&
  tone="0.2*sin(2*PI*440*t)" &&
  ff() { n=$1 title=$2 len=$3 cut=$4; shift 4
    ffmpeg -nostdin -loglevel error -y -f lavfi -i "aevalsrc=$tone|$tone:s=44100:d=$len" \
      -af "$cut" "$@" -movflags +faststart -fflags +bitexact -flags:a +bitexact \
      -metadata title="$title" -metadata artist="Ørjan Núñez" -metadata album="Bench M4A" \
      -metadata track="$n" "$n.m4a"; } &&
  ff 01 "Seek AAC" 30 anull -c:a aac -b:a 64k &&
  ff 02 "Seek ALAC" 30 anull -c:a alac -sample_fmt s16p &&
  ff 03 "Tone, first part" 6 atrim=end_sample=132301 -c:a aac -b:a 128k &&
  ff 04 "Tone, second part" 6 atrim=start_sample=132301,asetpts=PTS-STARTPTS \
    -c:a aac -b:a 128k &&
  chown "$OWNER" 01.m4a 02.m4a 03.m4a 04.m4a'
```
