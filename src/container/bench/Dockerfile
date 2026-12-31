# LMS test bench helper: the reference squeezelite and the tools that generate the tagged FLAC
# library and the decoder fixtures. Never part of the Rust image nor of the board image.
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS base

# A dated snapshot, just after the base image: the pinned versions stay installable once
# Debian drops them from its mirrors.
ARG SNAPSHOT=20261201T000000Z
RUN rm -f /etc/apt/sources.list.d/debian.sources \
 && printf 'deb http://snapshot.debian.org/archive/%s/%s %s main\n' \
      debian "$SNAPSHOT" bookworm debian-security "$SNAPSHOT" bookworm-security \
      >/etc/apt/sources.list.d/snapshot.list

# The pacer that clocks the reference player's output and stamps it; the compiler stays out of
# the final image.
FROM base AS pacer
RUN apt-get -o Acquire::Check-Valid-Until=false update \
 && apt-get install -y --no-install-recommends gcc-12=12.2.0-14+deb12u1 \
      libc6-dev=2.36-9+deb12u14 \
 && rm -rf /var/lib/apt/lists/*
COPY pacer.c /src/pacer.c
RUN gcc-12 -O2 -Wall -Wextra -Werror -o /usr/local/bin/pacer /src/pacer.c

FROM base
# squeezelite is the reference the controller and player tests compare against: pinned, like
# the tools whose output the library and decoder fixtures depend on. Snapshot Release files
# are expired.
RUN apt-get -o Acquire::Check-Valid-Until=false update \
 && apt-get install -y --no-install-recommends \
      squeezelite=1.9.9-1414+git20221121.dbe69eb-1 flac=1.4.2+ds-2 sox=14.4.2+git20190427-3.5 \
      lame=3.100-6 \
 && rm -rf /var/lib/apt/lists/*

COPY make-library.sh /usr/local/bin/make-library
COPY m4a/*.m4a /usr/local/share/melosik-bench/m4a/
COPY bench-player.sh /usr/local/bin/bench-player
COPY --from=pacer /usr/local/bin/pacer /usr/local/bin/pacer
