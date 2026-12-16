#!/bin/sh
# Reference player for the bench: bench-player <mac> <name> <capture> [-a <16|32>] [-r <rate>].
# ALSA's null device has no clock: squeezelite drains a track in a fraction of a second, reports
# an underrun and LMS stops. Raw stereo PCM on stdout, paced to real time, plays; the pacer
# writes it to <capture>. -a is the sample width of that output. -r is the output rate (default
# 44100): the X (async) resampler converts every track to it, so the capture format never
# depends on the source.
set -eu
mac=$1
name=$2
capture=$3
shift 3
bits=16
rate=
while [ $# -gt 0 ]; do
    case $1 in
        -a) bits=$2 ;;
        -r) rate=$2 ;;
        *) echo "bench-player: unknown option $1" >&2; exit 2 ;;
    esac
    shift 2
done
squeezelite -s lms -m "$mac" -n "$name" -o - -a "$bits" -r "${rate:-44100}" -u hX |
    pv -q -L "$((${rate:-44100} * 2 * bits / 8))" >"$capture"
