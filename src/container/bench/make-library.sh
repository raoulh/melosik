#!/bin/sh
# usage: make-library <dir>
# Writes the bench library: one album of three short tones and a click track with UTF-8 tags, including
# non-ASCII text, so that the tests see the names LMS read from the files.
set -eu
out=$1
album="Été à Zürich"
artist="Ørjan Núñez"
mkdir -p "$out/album"
n=0
for spec in "440:Première lueur" "523:Grüße aus Köln" "659:日の出"; do
    n=$((n + 1))
    freq=${spec%%:*}
    title=${spec#*:}
    wav=$out/album/$n.wav
    sox -n -r 44100 -c 2 -b 16 "$wav" synth 30 sine "$freq" vol 0.2
    # Without --no-utf8-convert, flac reads the tags in the locale charset: the container's C
    # locale turns every non-ASCII byte into '#'.
    flac -s -f --best --no-utf8-convert -o "$out/album/0$n.flac" \
        -T "TITLE=$title" -T "ARTIST=$artist" -T "ALBUM=$album" -T "TRACKNUMBER=$n" "$wav"
    rm -f "$wav"
done
# A 2 kHz burst of 3 ms every 500 ms, for measuring offsets between captures. The tags keep
# it last in the album: the tests that count on three titles read the first three.
wav=$out/album/4.wav
sox -n -r 44100 -c 2 -b 16 "$wav" synth 0.003 sine 2000 pad 0 0.497 repeat 59 vol 0.5
flac -s -f --best --no-utf8-convert -o "$out/album/04.flac" \
    -T "TITLE=Clicks" -T "ARTIST=$artist" -T "ALBUM=$album" -T "TRACKNUMBER=4" "$wav"
rm -f "$wav"
# A second album for the track boundary: one 440 Hz tone cut in two files at a frame that is
# not on a period, so a lost or added frame breaks the waveform, then the same tone with a
# +6 dB track gain. TRACK_PEAK keeps LMS's clipping guard from lowering the gain.
signals="Bench signals"
mkdir -p "$out/signals"
whole=$out/signals/whole.wav
sox -n -r 44100 -c 2 -b 16 "$whole" synth 6 sine 440 vol 0.2
sox "$whole" "$out/signals/1.wav" trim 0 132301s
sox "$whole" "$out/signals/2.wav" trim 132301s
sox -n -r 44100 -c 2 -b 16 "$out/signals/3.wav" synth 3 sine 440 vol 0.2
# The rate boundary: one second of the tone at 44.1 kHz, a whole number of periods, then one
# second at 48 kHz, so the second file goes on where the first stops.
sox -n -r 44100 -c 2 -b 16 "$out/signals/4.wav" synth 1 sine 440 vol 0.2
sox -n -r 48000 -c 2 -b 16 "$out/signals/5.wav" synth 1 sine 440 vol 0.2
# Two tracks for a sync group: LMS leaves a rebuffer only once every member holds 5 s of audio,
# which a shorter track never gives, and a player holds a track 10 s for a missing output.
sox -n -r 44100 -c 2 -b 16 "$out/signals/6.wav" synth 7 sine 440 vol 0.2
sox -n -r 44100 -c 2 -b 16 "$out/signals/7.wav" synth 7 sine 440 vol 0.2
for n in 1 2 3 4 5 6 7; do
    set -- -T "TITLE=Signal $n" -T "ARTIST=$artist" -T "ALBUM=$signals" -T "TRACKNUMBER=$n"
    [ $n -ne 3 ] || set -- "$@" -T "REPLAYGAIN_TRACK_GAIN=+6.00 dB" -T "REPLAYGAIN_TRACK_PEAK=0.200000"
    flac -s -f --best --no-utf8-convert -o "$out/signals/0$n.flac" "$@" "$out/signals/$n.wav"
    rm -f "$out/signals/$n.wav"
done
rm -f "$whole"
# A shelf of one-track albums, more than one page of the Browse screen, with long titles so
# that a page of albums weighs at least what a real library sends. It starts at 7 to keep the
# library at the number of songs the bench host waits for.
shelf="Ensemble Ørjan Núñez"
mkdir -p "$out/shelf"
blank=$out/shelf/blank.wav
sox -n -r 44100 -c 2 -b 16 "$blank" trim 0 0.1
i=7
while [ $i -le 240 ]; do
    n=$(printf %03d $i)
    title="Shelf $n — Variations sur un thème de Zürich pour cordes, chœur et piano préparé"
    flac -s -f --no-utf8-convert -o "$out/shelf/$n.flac" -T "TITLE=Étude $n" \
        -T "ARTIST=$shelf" -T "ALBUM=$title" -T "TRACKNUMBER=1" "$blank"
    i=$((i + 1))
done
# The last one is a minute of noise, about 9 MB that FLAC cannot reduce: the socket buffers do
# not hold it, so LMS is still sending it long after a player stopped reading.
noise=$out/shelf/noise.wav
sox -R -n -r 44100 -c 2 -b 16 "$noise" synth 60 whitenoise vol 0.2
flac -s -f --no-utf8-convert -o "$out/shelf/240.flac" -T "TITLE=Étude 240" \
    -T "ARTIST=$shelf" -T "ALBUM=$title" -T "TRACKNUMBER=1" "$noise"
rm -f "$blank" "$noise"

# An MP3 long enough to seek into: LMS seeks inside an MP3 by its own frame index.
mkdir -p "$out/seek"
sox -n -r 44100 -c 2 -b 16 "$out/seek/1.wav" synth 30 sine 440 vol 0.2
lame --quiet -b 128 --tt "Seek MP3" --ta "$artist" --tl "Bench seek" --tn 1 \
    "$out/seek/1.wav" "$out/seek/01.mp3"
rm -f "$out/seek/1.wav"

# AAC and ALAC in MP4, made beforehand: no encoder here writes them.
cp -r /usr/local/share/melosik-bench/m4a "$out/m4a"
