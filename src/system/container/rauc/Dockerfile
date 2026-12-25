# Host RAUC for signing bundles and checking them in bin/test: the target's version, built
# without network or service so that it needs no daemon and no privileges.
# BusyBox: the board's shell for the tests of its scripts, with the version and the patches of the
# image; Debian's version differs in the signals. alsa-lib reads the board's asound.conf.
# The build context is src/system, for the patches.
FROM debian:trixie-slim@sha256:62bd423aeee912639ca8ee681c2b762cb3e25137e0a92b20be455898a9f034ad
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates curl xz-utils bzip2 meson ninja-build make patch gcc pkg-config \
        libc6-dev libglib2.0-dev libssl-dev openssl squashfs-tools alsa-utils \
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
# Version and hash of package/busybox in the Buildroot of ../Dockerfile, whose mirror stands in
# for busybox.net. The defaults have the board's shell options that matter to scripts; tc does not
# build with current kernel headers and no script uses it.
ARG BUSYBOX_VERSION=1.38.0
ARG BUSYBOX_SHA256=34f9ea6ff8636f2c9241153b9114eefa9e65674a45318ae1ef95bb5f31c53bb2
COPY patches/busybox/ /tmp/busybox-patches/
RUN f="busybox-$BUSYBOX_VERSION.tar.bz2" \
    && { curl -fsSL --connect-timeout 20 -o /tmp/bb.tar.bz2 "https://www.busybox.net/downloads/$f" \
        || curl -fsSL -o /tmp/bb.tar.bz2 "https://sources.buildroot.net/busybox/$f"; } \
    && echo "$BUSYBOX_SHA256  /tmp/bb.tar.bz2" | sha256sum -c - \
    && tar -C /tmp -xf /tmp/bb.tar.bz2 \
    && cd "/tmp/busybox-$BUSYBOX_VERSION" \
    && for p in /tmp/busybox-patches/*.patch; do \
        [ -e "$p" ] || continue; patch --fuzz=0 -p1 <"$p" || exit 1; done \
    && make defconfig >/dev/null \
    && sed -i 's/^CONFIG_TC=y$/# CONFIG_TC is not set/' .config \
    && { make -j"$(nproc)" busybox >/dev/null 2>/tmp/bb.log || { tail -30 /tmp/bb.log; exit 1; }; } \
    && install -m 0755 busybox /usr/bin/busybox \
    && rm -rf /tmp/b*
