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
