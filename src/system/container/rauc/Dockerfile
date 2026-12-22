# Host RAUC for signing bundles and checking them in bin/test: the target's version, built
# without network or service so that it needs no daemon and no privileges.
# BusyBox: the board's shell, for the tests of its scripts.
FROM debian:trixie-slim@sha256:62bd423aeee912639ca8ee681c2b762cb3e25137e0a92b20be455898a9f034ad
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates curl xz-utils meson ninja-build gcc pkg-config libc6-dev \
        libglib2.0-dev libssl-dev openssl squashfs-tools busybox \
    && rm -rf /var/lib/apt/lists/*
ARG RAUC_VERSION=1.15.2
ARG RAUC_SHA256=127a24cde208c65b837ae978c695a00730f1094ee8b6c7d48cf58ef846eae340
RUN curl -fsSL -o /tmp/rauc.tar.xz \
        "https://github.com/rauc/rauc/releases/download/v$RAUC_VERSION/rauc-$RAUC_VERSION.tar.xz" \
    && echo "$RAUC_SHA256  /tmp/rauc.tar.xz" | sha256sum -c - \
    && tar -C /tmp -xf /tmp/rauc.tar.xz \
    && cd "/tmp/rauc-$RAUC_VERSION" \
    && meson setup build -Dprefix=/usr -Dservice=false -Dnetwork=false -Dstreaming=false \
        -Djson=disabled -Dgpt=disabled -Dtests=false -Dhtmldocs=false \
    && ninja -C build install \
    && rm -rf /tmp/rauc*
