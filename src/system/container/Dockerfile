# Board image builder: Buildroot for the rootfs, the Luckfox SDK for kernel, U-Boot and the
# Wi-Fi driver. Ubuntu 22.04 is the host the SDK documents; its old U-Boot and kernel host
# tools are not checked against newer compilers.
FROM ubuntu:22.04@sha256:f8094bc50f643efc04935a4bc01e4050c7e117cfaefc6653c8215aa876f7762f

ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
        bc bison build-essential ca-certificates ccache cpio device-tree-compiler expect file \
        flex g++ gawk git gzip libelf-dev libncurses-dev libssl-dev lz4 make patch perl \
        python2-minimal python3 python-is-python3 python3-pyelftools rsync squashfs-tools unzip wget xz-utils \
        zstd e2fsprogs fakeroot kmod u-boot-tools \
    && rm -rf /var/lib/apt/lists/*

# Pinned by commit: the commit hash is the integrity check. Only the trees the image needs are
# checked out (the full SDK carries several GB of prebuilt media libraries).
ARG SDK_COMMIT=824b817f889c2cbff1d48fcdb18ab494a68f69d1
RUN git init -q /opt/luckfox-sdk \
    && cd /opt/luckfox-sdk \
    && git remote add origin https://github.com/LuckfoxTECH/luckfox-pico.git \
    && git sparse-checkout set --no-cone \
        /sysdrv/source/kernel /sysdrv/source/uboot /sysdrv/drv_ko/wifi/aic8800dc \
        /tools/linux/toolchain/arm-rockchip830-linux-uclibcgnueabihf \
    && git fetch -q --depth 1 --filter=blob:none origin "$SDK_COMMIT" \
    && git checkout -q FETCH_HEAD \
    && test "$(git rev-parse HEAD)" = "$SDK_COMMIT" \
    && rm -rf .git \
    && chmod -R a+rX /opt/luckfox-sdk

ARG BUILDROOT_VERSION=2026.11
ARG BUILDROOT_SHA256=55ca95e9c864403ebd87e346110a68d8c079644e9922cd886872674e4797d616
RUN wget -q -O /tmp/br.tar.xz "https://buildroot.org/downloads/buildroot-$BUILDROOT_VERSION.tar.xz" \
    && echo "$BUILDROOT_SHA256  /tmp/br.tar.xz" | sha256sum -c - \
    && mkdir /opt/buildroot && tar -xJf /tmp/br.tar.xz -C /opt/buildroot --strip-components=1 \
    && rm /tmp/br.tar.xz && chmod -R a+rX /opt/buildroot

ENV MELOSIK_SDK=/opt/luckfox-sdk MELOSIK_BUILDROOT=/opt/buildroot
