#!/bin/sh
# Reference player for the bench: bench-player <mac> <name> <capture> [-a <16|32>] [-r <rate>].
# ALSA's null device has no clock: squeezelite drains a track in a fraction of a second, reports
# an underrun and LMS stops. Raw stereo PCM on stdout, paced to real time, plays; the pacer
# writes it to <capture> and the time each block left to <capture minus .pcm>.rec. -a is the
# sample width of that output. -r is the output rate (default 44100): the X (async) resampler
# converts every track to it, so the capture format never depends on the source.
# squeezelite never flushes stdout: without stdbuf, stdio would hold a 4 KiB block on top of
# the pipe and the lead the stamps account for would be unknown.
# squeezelite's log goes to <capture minus .pcm>.log: its exchanges with LMS and the events of its
# stream, decoder and output, nothing per audio block, which would disturb the pacing.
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
log=${capture%.pcm}.log
# squeezelite appends: the log of an earlier player with this MAC would stay in front.
: >"$log"
# The pacer is PID 1 and ignores SIGTERM: `docker stop` would wait its full timeout, so the
# bench removes players with `docker rm -f`.
exec pacer "${rate:-44100}" "$((2 * bits / 8))" "$capture" "${capture%.pcm}.rec" \
    stdbuf -o0 squeezelite -s lms -m "$mac" -n "$name" -o - -a "$bits" -r "${rate:-44100}" -u hX \
    -d slimproto=debug -d stream=info -d decode=info -d output=info -f "$log"
