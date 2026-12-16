# LMS test bench helper: the reference squeezelite and the tools that generate the tagged FLAC
# library. Never part of the Rust image nor of the board image.
FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e

# squeezelite is the reference the controller and player tests compare against: pinned, like
# the tools whose output the library fixture depends on.
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      squeezelite=1.9.9-1414+git20221121.dbe69eb-1 flac=1.4.2+ds-2 sox=14.4.2+git20190427-3.5 \
      pv=1.6.20-1 \
 && rm -rf /var/lib/apt/lists/*

COPY make-library.sh /usr/local/bin/make-library
COPY bench-player.sh /usr/local/bin/bench-player
