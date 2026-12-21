# Rust image of the app and of the RP2040 bridge firmware: host and cross builds, tests,
# coverage, mutants, licenses, UF2 images.
# bin/ tags it with a hash of this file, so any change here builds a new image.
FROM rust:1.100.1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85

# Bookworm rather than trixie: glibc 2.36 instead of 2.41, closer to the board's. The symbol
# versions the armv7 binary needs are checked by bin/build against SQ_ARMV7_GLIBC_MAX.
# The :arm64 and :armhf libraries are those linked by the linuxkms backend (libinput) and by
# the ALSA output (libasound).
RUN dpkg --add-architecture arm64 && dpkg --add-architecture armhf \
 && apt-get update \
 && apt-get install -y --no-install-recommends \
      file pkg-config \
      gcc-aarch64-linux-gnu libc6-dev-arm64-cross \
      gcc-arm-linux-gnueabihf libc6-dev-armhf-cross \
      libinput-dev libudev-dev libxkbcommon-dev libfontconfig-dev libasound2-dev \
      libinput-dev:arm64 libudev-dev:arm64 libxkbcommon-dev:arm64 libasound2-dev:arm64 \
      libinput-dev:armhf libudev-dev:armhf libxkbcommon-dev:armhf libasound2-dev:armhf \
 && rm -rf /var/lib/apt/lists/*

RUN rustup component add rustfmt clippy llvm-tools-preview \
 && rustup target add aarch64-unknown-linux-gnu armv7-unknown-linux-gnueabihf thumbv6m-none-eabi

ARG CARGO_LLVM_COV=0.9.4
ARG CARGO_MUTANTS=27.1.0
ARG CARGO_DENY=0.22.3
ARG ELF2UF2=2.2.0
RUN cargo install --locked --root /usr/local \
      cargo-llvm-cov@${CARGO_LLVM_COV} cargo-mutants@${CARGO_MUTANTS} cargo-deny@${CARGO_DENY} \
      elf2uf2-rs@${ELF2UF2} \
 && rm -rf /usr/local/cargo/registry /usr/local/cargo/git

ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER=arm-linux-gnueabihf-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    CC_armv7_unknown_linux_gnueabihf=arm-linux-gnueabihf-gcc \
    PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_LIBDIR_aarch64_unknown_linux_gnu=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig \
    PKG_CONFIG_LIBDIR_armv7_unknown_linux_gnueabihf=/usr/lib/arm-linux-gnueabihf/pkgconfig:/usr/share/pkgconfig
