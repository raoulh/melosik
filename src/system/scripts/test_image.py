#!/usr/bin/env python3
"""image.py on a fixture rootfs built from the real overlay, env.txt, post-build.sh and board
config: the good tree passes, each broken copy fails on its own message."""
import contextlib
import io
import gzip
import hashlib
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.dirname(HERE)
BOARD = os.path.join(SYSTEM, "board/pico-ultra-w")
CONFIG = os.path.join(SYSTEM, "melosik/enclosure-a.toml")
DOCKERFILE = os.path.join(SYSTEM, "container/rauc/Dockerfile")
APP_EQ = os.path.join(SYSTEM, "../app/crates/melosik/src/tests/enclosure-a-eq.toml")
APP_DEVICES = os.path.join(SYSTEM, "../app/crates/melosik/src/tests/enclosure-a-devices.toml")
with open(os.path.join(HERE, "testdata/board.dts")) as _f:
    DTS = _f.read()
CODES = """#define KEY_POWER\t\t116\t/* SC System Power Down */
#define KEY_SLEEP\t\t142
#define KEY_PLAYPAUSE\t\t164
#define KEY_MUTE\t\t113
#define KEY_MIN_INTERESTING\tKEY_MUTE
"""
KCONFIG = ("CONFIG_HID=y\nCONFIG_HID_GENERIC=y\nCONFIG_USB_HID=y\nCONFIG_SENSORS_INA2XX=y\n"
           "CONFIG_BH1750=y\nCONFIG_DW_WATCHDOG=y\n"
           "CONFIG_SND_USB_AUDIO=y\nCONFIG_USB_ACM=y\nCONFIG_DRM_PANEL_SIMPLE=y\n"
           "CONFIG_BACKLIGHT_PWM=y\nCONFIG_SND_PCM_TIMER=y\nCONFIG_TOUCHSCREEN_GOODIX=y\n"
           "CONFIG_MD=y\nCONFIG_BLK_DEV_DM=y\nCONFIG_DM_VERITY=y\nCONFIG_BLK_DEV_LOOP=y\n"
           "CONFIG_BLK_DEV_NBD=y\nCONFIG_CRYPTO_SHA256=y\nCONFIG_SQUASHFS_ZSTD=y\n")
# eudev's own file: it renames eth0 and wlan0 unless /etc overrides it.
NAME_SLOT = """ACTION=="remove", GOTO="net_name_slot_end"
SUBSYSTEM!="net", GOTO="net_name_slot_end"
NAME!="", GOTO="net_name_slot_end"

NAME=="", ENV{ID_NET_NAME_ONBOARD}!="", NAME="$env{ID_NET_NAME_ONBOARD}"
NAME=="", ENV{ID_NET_NAME_MAC}!="", NAME="$env{ID_NET_NAME_MAC}"

LABEL="net_name_slot_end"
"""
sys.path.insert(0, HERE)
import image  # noqa: E402
import test_battery_curve  # noqa: E402
import test_legal  # noqa: E402
import test_sources  # noqa: E402

LIBS = ["libasound.so.2", "libinput.so.10", "libxkbcommon.so.0", "libudev.so.1", "libgcc_s.so.1",
        "libm.so.6", "libc.so.6", "ld-linux-armhf.so.3"]


def fake_elf(needed, machine=40):
    strtab = b"\0" + b"".join(n.encode() + b"\0" for n in needed)
    offsets, pos = [], 1
    for n in needed:
        offsets.append(pos)
        pos += len(n) + 1
    base, phoff, dynoff = 0x10000, 52, 52 + 2 * 32
    dyn_entries = [(1, o) for o in offsets]
    strtab_off = dynoff + (len(dyn_entries) + 2) * 8
    dyn_entries += [(5, base + strtab_off), (0, 0)]
    dyn = b"".join(struct.pack("<iI", t, v) for t, v in dyn_entries)
    size = strtab_off + len(strtab)
    ident = b"\x7fELF\x01\x01\x01" + b"\0" * 9
    header = ident + struct.pack("<HHIIIIIHHHHHH", 3, machine, 1, 0, phoff, 0, 0x5000400, 52, 32,
                                 2, 40, 0, 0)
    load = struct.pack("<IIIIIIII", 1, 0, base, base, size, size, 5, 0x1000)
    dynamic = struct.pack("<IIIIIIII", 2, dynoff, base + dynoff, base + dynoff, len(dyn),
                          len(dyn), 6, 4)
    return header + load + dynamic + dyn + strtab


def tested_busybox():
    with open(DOCKERFILE) as f:
        return next(line.split("=")[1].strip() for line in f if line.startswith("ARG BUSYBOX_VERSION="))


BRIDGE_VERSION = "0.1.0+0123456789ab"


def fake_uf2(mark, size=700):
    payload = (mark.encode() + b"\0").rjust(size, b"\xff")
    chunks = [payload[at:at + 256].ljust(256, b"\0") for at in range(0, size, 256)]
    return b"".join(
        struct.pack("<8I", 0x0A324655, 0x9E5D5157, 0x2000, 0x10000000 + n * 256, 256, n, len(chunks),
                    0xE48BFF56) + c + bytes(220) + struct.pack("<I", 0x0AB16F30)
        for n, c in enumerate(chunks))


def write_bridge(folder, version=BRIDGE_VERSION, marks=None):
    """The two firmware builds, with their version and checksums."""
    lines = []
    for led in image.BRIDGE_LEDS:
        name = f"melosik-bridge-{led}.uf2"
        mark = (marks or {}).get(led, f"melosik-bridge-version={version}.{led}")
        data = fake_uf2(mark)
        write(os.path.join(folder, name), data, "wb")
        lines.append(f"{hashlib.sha256(data).hexdigest()}  {name}\n")
    write(os.path.join(folder, "version"), version + "\n")
    write(os.path.join(folder, "SHA256SUMS"), "".join(lines))


def make_bridge(root):
    folder = os.path.join(root, "bridge")
    os.makedirs(folder)
    write_bridge(folder)
    write(os.path.join(folder, "melosik-bridge"), fake_elf([LIBS[-1]]), "wb")
    for name, target in (("tool", "armv7-unknown-linux-gnueabihf"), ("firmware", "thumbv6m-none-eabi")):
        write(os.path.join(folder, f"NOTICES-{name}.txt"),
              f"The bridge ({target}).\n\nCRATES\na 1 | MIT | [1]\nEND\n[1] Text of: a 1\n")
    return folder


def make_tree(root):
    tree = os.path.join(root, "tree")
    shutil.copytree(os.path.join(BOARD, "rootfs-overlay"), tree, symlinks=True)
    for d in ("lib/udev/rules.d", "usr/lib", "usr/bin", "bin", "var/lib", "root", "tmp", "run",
              "proc", "sys", "dev/pts", "dev/shm"):
        os.makedirs(os.path.join(tree, d), exist_ok=True)
    # The Buildroot skeleton's own links to the tmpfs mounts.
    os.symlink("../tmp", os.path.join(tree, "var/log"))
    os.symlink("../tmp", os.path.join(tree, "var/tmp"))
    os.symlink("../run", os.path.join(tree, "var/run"))
    os.symlink("../tmp/resolv.conf", os.path.join(tree, "etc/resolv.conf"))
    for lib in LIBS:
        open(os.path.join(tree, "lib", lib), "w").close()
    for tool in image.TOOLS + image.AUDIO_TOOLS:
        open(os.path.join(tree, "usr/bin", tool), "w").close()
    write(os.path.join(tree, "lib/udev/rules.d/80-net-name-slot.rules"), NAME_SLOT)
    write(os.path.join(tree, "bin/busybox"),
          b"\x7fELF\0BusyBox v" + tested_busybox().encode() + b" (2026-12-24 10:00:00 UTC)\0", "wb")
    os.makedirs(os.path.join(tree, "sbin"))
    os.symlink("../usr/bin/timeout", os.path.join(tree, "sbin/watchdog"))
    with open(os.path.join(tree, "usr/bin/melosik"), "wb") as f:
        f.write(fake_elf(LIBS[:-1]))
    os.chmod(os.path.join(tree, "usr/bin/melosik"), 0o755)
    write(os.path.join(tree, "usr/bin/rauc"), "#!/bin/sh\n")
    os.chmod(os.path.join(tree, "usr/bin/rauc"), 0o755)
    os.makedirs(os.path.join(tree, "etc/melosik"), exist_ok=True)
    shutil.copy(CONFIG, os.path.join(tree, "etc/melosik/melosik.toml"))
    kout, fw = os.path.join(root, "kout"), os.path.join(root, "fw")
    os.makedirs(os.path.join(kout, "kmod/lib/modules/5.10.160/extra"))
    write(os.path.join(kout, "kmod/lib/modules/5.10.160/extra/aic8800_fdrv.ko"),
          "\0parm=he_on:Enable HE (Default: 1)\0parmtype=he_on:bool\0")
    os.makedirs(os.path.join(kout, "kmod/lib/modules/5.10.160/kernel/drivers"))
    write(os.path.join(kout, "kmod/lib/modules/5.10.160/kernel/drivers/goodix.ko"), "")
    os.makedirs(fw)
    open(os.path.join(fw, "fmacfw_8800dc.bin"), "w").close()
    buildroot = os.path.join(root, "buildroot-src")
    test_legal.add_sources(Path(kout), Path(buildroot))
    write(os.path.join(root, "NOTICES-std.txt"), test_legal.STD)
    keyring = os.path.join(root, "keyring.pem")
    write(keyring, "-----BEGIN CERTIFICATE-----\n-----END CERTIFICATE-----\n")
    # Buildroot's own, in a tree that a previous build has already been through.
    write(os.path.join(tree, "etc/inittab"),
          "::sysinit:/etc/init.d/rcS\nttyFIQ0::respawn:/sbin/getty -L ttyFIQ0 0 vt100\n"
          "::shutdown:/etc/init.d/rcK\n"
          "null::respawn:/usr/libexec/melosik/supervise\n")
    os.makedirs(os.path.join(tree, "etc/ssl/certs"))
    write(os.path.join(tree, "etc/ssl/certs/ca-certificates.crt"), "")
    notices = os.path.join(root, "NOTICES.txt")
    write(notices, "Melosik (armv7-unknown-linux-gnueabihf).\n\nCRATES\na 1 | MIT | [1]\nEND\n[1] Text of: a 1\n")
    env = dict(os.environ, MELOSIK_NOTICES=notices, MELOSIK_KERNEL_OUT=kout, MELOSIK_WIFI_FW=fw,
               MELOSIK_KEYRING=keyring, MELOSIK_BRIDGE=make_bridge(root),
               MELOSIK_VERSION="0.12.0+g0123abcd.dirty", MELOSIK_BUILDROOT=buildroot)
    # Set by Buildroot only: the host tests run with the Python that runs this file.
    env.pop("HOST_DIR", None)
    run = subprocess.run(["sh", os.path.join(BOARD, "post-build.sh"), tree], env=env, text=True,
                         stdout=subprocess.PIPE)
    if run.returncode != 0:
        raise SystemExit(f"FAILED: post-build.sh on the fixture\n{run.stdout}")
    return tree


def listing_of(tree):
    lines = []
    for dirpath, dirs, files in os.walk(tree):
        for name in [""] + dirs + files:
            path = os.path.join(dirpath, name) if name else dirpath
            if not name and dirpath != tree:
                continue
            rel = os.path.relpath(path, tree)
            rel = "" if rel == "." else "/" + rel
            if os.path.islink(path):
                mode = "lrwxrwxrwx"
            elif os.path.isdir(path):
                mode = "drwxr-xr-x"
            else:
                mode = "-rwxr-xr-x" if os.access(path, os.X_OK) else "-rw-r--r--"
            lines.append(f"{mode} 0/0 0 2026-12-19 00:00 squashfs-root{rel}")
    return "\n".join(lines) + "\n"


def make_flash(root, parts):
    flash = os.path.join(root, "flash")
    os.makedirs(flash, exist_ok=True)
    for img in list(image.FLASH.values()) + ["download.bin"]:
        if img != "env.img":
            with open(os.path.join(flash, img), "wb") as f:
                f.write(b"\0" * 4096)
    return flash


BB_FRAGMENT = ("CONFIG_FEATURE_BLKID_TYPE=y\nCONFIG_FEATURE_VOLUMEID_SQUASHFS=y\n"
               "# CONFIG_FEATURE_VOLUMEID_FOO is not set\n")
BB_CONFIG = ("# CONFIG_FOO is not set\nCONFIG_FEATURE_BLKID_TYPE=y\nCONFIG_FEATURE_VOLUMEID_SQUASHFS=y\n"
             "# CONFIG_FEATURE_VOLUMEID_FOO is not set\n")


def run_check(root, tree, env_img, listing_text, flash, dts=DTS, kconfig=KCONFIG,
              args_edit=None, bbconfig=BB_CONFIG):
    listing = os.path.join(root, "rootfs.list")
    with open(listing, "w") as f:
        f.write(listing_text)
    files = {}
    for name, text in (("board.dts", dts), ("codes.h", CODES), ("kconfig", kconfig),
                       ("bb.fragment", BB_FRAGMENT), ("bb.config", bbconfig)):
        files[name] = os.path.join(root, name)
        write(files[name], text)
    args = ["check", "--tree", tree, "--env", env_img, "--listing", listing, "--flash", flash,
            "--config-ref", CONFIG, "--dts", files["board.dts"], "--input-codes", files["codes.h"],
            "--kernel-config", files["kconfig"], "--busybox-fragment", files["bb.fragment"],
            "--busybox-config", files["bb.config"], "--busybox-tested", DOCKERFILE]
    if args_edit:
        args = args_edit(args)
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        rc = image.main(args)
    return rc, out.getvalue()


def write(path, text, mode="w"):
    with open(path, mode) as f:
        f.write(text)


def prepare_cases(root):
    """prepare() of S00data on file images, with e2fsck and mkfs.ext4 replaced by recorders
    that print E2FSCK and FORMATTED, so a case can say which one it must not reach."""
    # Util-linux blkid stands in for BusyBox's here: the BusyBox config is checked by image.py.
    tools = ("blkid", "mkfs.vfat", "mkfs.ext4", "e2fsck", "mkswap", "dd", "tr", "od")
    missing = [t for t in tools if not shutil.which(t)]
    if missing:
        print(f"FAILED: prepare cases need {', '.join(missing)} on the host (dosfstools, e2fsprogs, util-linux)")
        return 1
    with open(os.path.join(BOARD, "rootfs-overlay/etc/init.d/S00data")) as f:
        script = f.read()
    body = script[:script.index('case "$1" in')]
    size = 1024 * 1024 * 1024

    def zero(img, offset, length):
        with open(img, "r+b") as f:
            f.seek(offset)
            f.write(bytes(length))

    def ext4_primary_zeroed(img):
        subprocess.run(["mkfs.ext4", "-q", "-b", "4096", img], check=True, capture_output=True)
        zero(img, 1024, 1024)

    def fat_over_ext4(img):
        subprocess.run(["mkfs.ext4", "-q", "-b", "4096", img], check=True, capture_output=True)
        subprocess.run(["mkfs.vfat", img], check=True, capture_output=True)

    def recovered(img):
        fat_over_ext4(img)
        # The console recovery of system.md, with the options of S00data.
        subprocess.run(["mkfs.ext4", "-F", "-q", "-L", "data", img], check=True, capture_output=True,
                       stdin=subprocess.DEVNULL)
        subprocess.run(["e2fsck", "-fn", img], check=True, capture_output=True)

    def swap(img):
        subprocess.run(["mkswap", img], check=True, capture_output=True)

    def luks(img):
        with open(img, "r+b") as f:
            f.write(b"LUKS\xba\xbe\x00\x01" + b"\x01" * 4096)

    def interrupted_mkfs(img):
        # What a cut mke2fs leaves: blocks 2 to 31 and the inode tables written, no superblock
        # anywhere (block 0, the group descriptors and every backup still zero).
        subprocess.run(["mkfs.ext4", "-q", "-b", "4096", img], check=True, capture_output=True)
        zero(img, 0, 2 * 4096)
        for sb in (32768, 98304, 163840, 229376):
            zero(img, sb * 4096, 2 * 4096)

    def unknown_header(img):
        with open(img, "r+b") as f:
            f.seek(65536)
            f.write(b"\x01" * 512)

    # name, prepare the image, blkid absent, expected rc, expected text, forbidden text
    cases = [
        ("blank", lambda i: None, False, 0, "FORMATTED", ""),
        ("fat", lambda i: subprocess.run(["mkfs.vfat", i], check=True, capture_output=True), False,
         1, "holds a filesystem of type vfat", "FORMATTED"),
        ("ext4", lambda i: subprocess.run(["mkfs.ext4", "-q", "-b", "4096", i], check=True,
                                          capture_output=True), False, 0, "", "FORMATTED"),
        ("ext4-primary-zeroed", ext4_primary_zeroed, False, 0, "E2FSCK -p -b 32768", "FORMATTED"),
        ("fat-over-ext4", fat_over_ext4, False, 1, "holds a filesystem of type vfat",
         "FORMATTED E2FSCK"),
        ("recovered", recovered, False, 0, "", "FORMATTED E2FSCK"),
        ("swap", swap, False, 1, "holds a filesystem of type", "FORMATTED"),
        ("luks", luks, False, 1, "not formatting it", "FORMATTED"),
        ("unknown-header", unknown_header, False, 0, "FORMATTED", "E2FSCK"),
        ("interrupted-mkfs", interrupted_mkfs, False, 0, "FORMATTED", "E2FSCK"),
        ("blkid-absent", lambda i: None, True, 1, "blkid is missing", "FORMATTED"),
    ]
    # dash rejects a function named mkfs.ext4, so the stubs are executables found through PATH.
    stubs = os.path.join(root, "stubs")
    os.makedirs(stubs, exist_ok=True)
    for stub, text in (("mkfs.ext4", "echo FORMATTED"), ("e2fsck", 'echo "E2FSCK $*"')):
        write(os.path.join(stubs, stub), f"#!/bin/sh\n{text}\n")
        os.chmod(os.path.join(stubs, stub), 0o755)
    # The driver runs under dash when present: it is the sh of the CI runner, BusyBox ash the board's.
    shell = shutil.which("dash") or shutil.which("sh")
    failures = 0
    for name, make, no_blkid, want_rc, want_out, forbidden in cases:
        img = os.path.join(root, f"prepare-{name}.img")
        with open(img, "wb") as f:
            f.truncate(size)
        make(img)
        # command -v must not find blkid: a function would still be found, so the PATH is cut.
        env = dict(os.environ)
        env["PATH"] = stubs + os.pathsep + env.get("PATH", "")
        if no_blkid:
            bindir = os.path.join(root, "bin-without-blkid")
            os.makedirs(bindir, exist_ok=True)
            for t in tools:
                if t not in ("blkid", "mkfs.ext4", "e2fsck") and not os.path.exists(os.path.join(bindir, t)):
                    os.symlink(shutil.which(t), os.path.join(bindir, t))
            for t in ("sed", "head", "wc", "cat", "rm", "echo"):
                if shutil.which(t) and not os.path.exists(os.path.join(bindir, t)):
                    os.symlink(shutil.which(t), os.path.join(bindir, t))
            for t in os.listdir(stubs):
                if not os.path.exists(os.path.join(bindir, t)):
                    os.symlink(os.path.join(stubs, t), os.path.join(bindir, t))
            env["PATH"] = bindir
        driver = (body + f'DEV={img}\nFSCK_LOG={img}.fsck\nFSCK_TMP={img}.tmp\nlog() {{ echo "$*"; }}\n'
                  'prepare\n')
        proc = subprocess.run([shell, "-c", driver], capture_output=True, text=True, env=env)
        out = proc.stdout + proc.stderr
        bad = [w for w in forbidden.split() if w in out]
        if name == "fat-over-ext4":
            bad = [w for w in ("FORMATTED", "E2FSCK") if w in out]
        if proc.returncode != want_rc or want_out not in out or bad:
            print(f"FAILED: prepare {name}: rc {proc.returncode}, expected {want_rc} and "
                  f"'{want_out}', forbidden {bad}\n{out}")
            failures += 1
    return failures


def eq_of(path):
    with open(path, "rb") as f:
        return tomllib.load(f).get("eq")


def devices_of(path):
    with open(path, "rb") as f:
        config = tomllib.load(f)
    return {name: config.get(name)
            for name in ("backlight", "light_sensor", "night", "battery", "rtc", "inputs")}


def knob_of(path):
    with open(path, "rb") as f:
        knob = tomllib.load(f)["inputs"]["knob"]
    return knob.get("steps_per_notch"), knob.get("reversed")


def status_port_of(path):
    with open(path, "rb") as f:
        return tomllib.load(f)["audio"].get("status_port")


def markers_of(path):
    """What the config calls the markers S00data leaves, by key."""
    with open(path, "rb") as f:
        paths = tomllib.load(f)["paths"]
    return {key: paths.get(key) for key in ("data_unavailable", "data_repaired")}


def main():
    failures = test_battery_curve.main() + test_legal.main() + test_sources.main()
    # A property of the encoder fitted, which nothing else on the host can tell.
    if knob_of(CONFIG) != (2, True):
        print(f"FAILED: [inputs.knob] of {CONFIG} needs steps_per_notch = 2 and reversed = true")
        failures += 1
    # Without it the errors of the amp are told nowhere.
    if status_port_of(CONFIG) != "/dev/melosik-bridge":
        print(f"FAILED: audio.status_port of {CONFIG} is not the serial port of the bridge")
        failures += 1
    # The app is silent about a marker it does not know.
    with open(os.path.join(BOARD, "rootfs-overlay/etc/init.d/S00data")) as f:
        s00data = f.read()
    for key, marker in markers_of(CONFIG).items():
        if marker != "/run/" + key.replace("_", "-") or f">{marker}\n" not in s00data:
            print(f"FAILED: paths.{key} of {CONFIG} is {marker}, not a marker S00data writes")
            failures += 1
    # The response of the speaker filter is tested in the app, on its own copy of the section.
    if eq_of(CONFIG) is None or eq_of(CONFIG) != eq_of(APP_EQ):
        print(f"FAILED: [eq] of {CONFIG} and {APP_EQ} differ: change both")
        failures += 1
    # So is what the app does when one of these devices is not fitted.
    if devices_of(CONFIG) != devices_of(APP_DEVICES):
        print(f"FAILED: the devices of {CONFIG} and {APP_DEVICES} differ: change both")
        failures += 1
    with tempfile.TemporaryDirectory() as root:
        envdir = os.path.join(root, "flash")
        image.main(["env", os.path.join(BOARD, "env.txt"), envdir])
        env_img = os.path.join(envdir, "env.img")
        with open(env_img, "rb") as f:
            env = image.read_env_image(f.read())
        parts = image.parse_parts(env["blkdevparts"])
        flash = make_flash(root, parts)
        with open(os.path.join(envdir, "partitions.txt")) as f:
            table = f.read()
        if "rootfs 132672 1048576 rootfs.img" not in table or "data " not in table:
            print(f"FAILED: partitions.txt:\n{table}")
            failures += 1

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            image.main(["bootcmd", os.path.join(BOARD, "env.txt")])
        # fw_setenv -s takes the rest of the line as the value, and refuses a line without its end.
        if "\n" in env["bootcmd"] or out.getvalue() != f"bootcmd {env['bootcmd']}\n":
            print(f"FAILED: bootcmd for fw_setenv:\n{out.getvalue()}")
            failures += 1

        good = make_tree(os.path.join(root, "good"))
        rc, out = run_check(root, good, env_img, listing_of(good), flash)
        if rc != 0 or "image check: ok" not in out:
            print(f"FAILED: good fixture\n{out}")
            failures += 1

        def broken(name, expect, mutate, listing_edit=None, env_override=None, dts=DTS,
                   kconfig=KCONFIG, args_edit=None, bbconfig=BB_CONFIG):
            nonlocal failures
            base = os.path.join(root, name)
            tree = make_tree(base)
            mutate(tree)
            text = listing_of(tree)
            if listing_edit:
                text = listing_edit(text)
            e = env_img
            if env_override:
                e = os.path.join(base, "env.img")
                write(e, env_override, "wb")
            rc, out = run_check(base, tree, e, text, flash, dts, kconfig, args_edit, bbconfig)
            if rc == 0 or expect not in out:
                print(f"FAILED: {name}: expected '{expect}'\n{out}")
                failures += 1

        def sub(path, old, new):
            def f(tree):
                p = os.path.join(tree, path)
                with open(p) as fh:
                    s = fh.read()
                assert old in s, (path, old)
                write(p, s.replace(old, new))
            return f

        def env_with(**changes):
            e = dict(env)
            e.update(changes)
            return image.env_image(e)

        broken("busybox-squashfs-dropped",
               "busybox: CONFIG_FEATURE_VOLUMEID_SQUASHFS=y is in the fragment but not in the built",
               lambda tree: None,
               bbconfig="CONFIG_FEATURE_BLKID_TYPE=y\n# CONFIG_FEATURE_VOLUMEID_SQUASHFS is not set\n")
        broken("busybox-not-set-turned-on",
               "busybox: # CONFIG_FEATURE_VOLUMEID_FOO is not set is in the fragment but not in the built",
               lambda tree: None,
               bbconfig=BB_CONFIG.replace("# CONFIG_FEATURE_VOLUMEID_FOO is not set", "CONFIG_FEATURE_VOLUMEID_FOO=y"))
        broken("busybox-other-version",
               f"busybox: the image has 1.37.0, the scripts are tested under {tested_busybox()}",
               lambda t: write(os.path.join(t, "bin/busybox"), b"\0BusyBox v1.37.0 (Debian)\0", "wb"))
        broken("busybox-no-version", "busybox: no version in /bin/busybox",
               lambda t: write(os.path.join(t, "bin/busybox"), b"\x7fELF", "wb"))
        gz = "usr/share/doc/melosik/NOTICES.txt.gz"
        def licences(old, new):
            """The list of the image with one change."""
            def f(tree):
                path = os.path.join(tree, image.LICENCES.lstrip("/"))
                with gzip.open(path, "rt") as fh:
                    text = fh.read()
                assert re.search(old, text, re.M | re.S), old
                with gzip.open(path, "wt") as fh:
                    fh.write(re.sub(old, new, text, count=1, flags=re.M | re.S))
            return f

        listed = image.LICENCES.lstrip("/")
        module = "/lib/modules/5.10.160/kernel/drivers/goodix.ko"
        broken("licences-missing", f"licences: {image.LICENCES}: ", lambda t: os.remove(os.path.join(t, listed)))
        broken("licences-empty", "licences: ", lambda t: write(os.path.join(t, listed), b"", "wb"))
        broken("licences-truncated", "no FILES section", licences(r"\nFILES\n.*", "\n"))
        broken("licences-of-nothing", "lists nothing", licences(r"^COMPONENTS\n.*?^END$", "COMPONENTS\nEND"))
        broken("licences-of-another-image", "is not the one of this image",
               licences(r"0\.12\.0\+g0123abcd\.dirty", "0.11.0"))
        broken("licences-package-without-licence", "libzlib 1.4: no licence", licences(r"\| Zlib \|", "|  |"))
        broken("licences-package-unknown", "libzlib 1.4: no licence", licences(r"\| Zlib \|", "| unknown |"))
        broken("licences-package-without-reference", "libzlib 1.4: no licence text",
               licences(r"^(libzlib [^\n]* \|) \[\d+\]$", r"\1 "))
        broken("licences-package-not-saved", "libzlib 1.4: no licence", licences(r"\| Zlib \|", "| not saved |"))
        broken("licences-note-instead-of-a-text", "aic8800-driver 824b817f889c: no licence text",
               licences(r"^(aic8800-driver [^\n]* \|) \[\d+\]$", r"\1 "))
        broken("licences-no-text-without-a-note", "libzlib 1.4: no text, and no note",
               licences(r"^(libzlib [^\n]* \|) \[\d+\]$", r"\1 no text"))
        for part in image.LICENSED_ALWAYS:
            broken(f"licences-without-{part}", f"licences: {part} is not in the list",
                   licences(rf"^{part} [^\n]*\n(  note: [^\n]*\n)?", ""))
        broken("licences-without-ca-certificates", "licences: ca-certificates is not in the list",
               licences(r"^ca-certificates [^\n]*\n", ""))
        broken("licences-without-tzdata", "licences: tzdata is not in the list",
               lambda t: os.makedirs(os.path.join(t, "usr/share/zoneinfo")))
        broken("licences-without-xkeyboard-config", "licences: xkeyboard-config is not in the list",
               lambda t: os.makedirs(os.path.join(t, "usr/share/X11/xkb")))
        broken("licences-without-version", "licences: no /etc/melosik/version",
               lambda t: os.remove(os.path.join(t, "etc/melosik/version")))
        broken("licences-text-missing", "libzlib 1.4: text [",
               licences(r"\n={78}\n\[\d+\] Text of: libzlib 1\.4\n={78}\n.*?(?=\n={78}\n)", ""))
        broken("licences-text-empty", "libzlib 1.4: text [",
               licences(r"(Text of: libzlib 1\.4\n={78}\n).*?(?=\n={78}\n)", r"\1"))
        broken("licences-std-missing", "rust-std 1.100.1: NOTICES-std.txt.gz is not in the image",
               lambda t: os.remove(os.path.join(t, "usr/share/doc/melosik/NOTICES-std.txt.gz")))
        std = "usr/share/doc/melosik/NOTICES-std.txt.gz"
        broken("licences-std-empty", "rust-std 1.100.1: NOTICES-std.txt.gz is empty",
               lambda t: write(os.path.join(t, std), gzip.compress(b"\n"), "wb"))
        broken("licences-std-unreadable", "rust-std 1.100.1: NOTICES-std.txt.gz: ",
               lambda t: write(os.path.join(t, std), b"plain text", "wb"))
        broken("licences-module-not-listed", f"licences: {module} is not in the list",
               licences(rf"^{re.escape(module)} [^\n]*\n", ""))
        broken("licences-module-without-owner", f"licences: {module} belongs to no listed component",
               licences(rf"^({re.escape(module)} \|) linux$", r"\1 "))
        broken("licences-program-not-listed", "licences: /usr/bin/stray is not in the list",
               lambda t: write(os.path.join(t, "usr/bin/stray"), fake_elf([LIBS[-1]]), "wb"))
        broken("licences-firmware-not-listed", "licences: /lib/firmware/other.bin is not in the list",
               lambda t: write(os.path.join(t, "lib/firmware/other.bin"), "x"))
        broken("notices-missing", "notices:", lambda t: os.remove(os.path.join(t, gz)))
        broken("notices-empty", "notices:", lambda t: write(os.path.join(t, gz), b"", "wb"))
        broken("notices-not-notices", "holds no licence text",
               lambda t: write(os.path.join(t, gz), gzip.compress(b"hello\n"), "wb"))
        broken("notices-other-target", "is not for armv7",
               lambda t: write(os.path.join(t, gz), gzip.compress(
                   b"x (x86_64-unknown-linux-gnu).\n\nCRATES\nEND\n[1] Text of: a 1\n"), "wb"))
        for name, target in (("tool", "armv7"), ("firmware", "thumbv6m")):
            bridge_gz = f"usr/share/doc/melosik/NOTICES-bridge-{name}.txt.gz"
            broken(f"bridge-notices-{name}-missing", "notices:", lambda t: os.remove(os.path.join(t, bridge_gz)))
            broken(f"bridge-notices-{name}-other-target", f"NOTICES-bridge-{name}.txt.gz is not for {target}",
                   lambda t: write(os.path.join(t, bridge_gz), gzip.compress(
                       b"x (x86_64-unknown-linux-gnu).\n\nCRATES\nEND\n[1] Text of: a 1\n"), "wb"))
        fw = "usr/lib/melosik/bridge"
        broken("bridge-no-version", "bridge: no version in", lambda t: os.remove(os.path.join(t, fw, "version")))
        broken("bridge-version-of-another-build", "melosik-bridge-grb.uf2 does not carry the version 0.1.0+ffffffffffff.grb",
               lambda t: write(os.path.join(t, fw, "version"), "0.1.0+ffffffffffff\n"))
        broken("bridge-builds-swapped", "melosik-bridge-rgb.uf2 does not carry the version",
               lambda t: write_bridge(os.path.join(t, fw), marks={
                   "rgb": f"melosik-bridge-version={BRIDGE_VERSION}.grb"}))
        # Its start alone: the marker must end where the version does.
        broken("bridge-longer-version", "melosik-bridge-grb.uf2 does not carry the version",
               lambda t: write_bridge(os.path.join(t, fw), marks={
                   "grb": f"melosik-bridge-version={BRIDGE_VERSION}.grbx"}))
        broken("bridge-wrong-sum", "melosik-bridge-grb.uf2 does not match its line of SHA256SUMS",
               lambda t: write(os.path.join(t, fw, "melosik-bridge-grb.uf2"),
                               fake_uf2(f"melosik-bridge-version={BRIDGE_VERSION}.grb", size=900), "wb"))
        broken("bridge-no-sum", "melosik-bridge-rgb.uf2 does not match its line of SHA256SUMS",
               sub(f"{fw}/SHA256SUMS", "melosik-bridge-rgb.uf2", "other.uf2"))
        broken("bridge-one-build", "bridge: melosik-bridge-rgb.uf2:",
               lambda t: os.remove(os.path.join(t, fw, "melosik-bridge-rgb.uf2")))
        broken("bridge-not-uf2", "melosik-bridge-grb.uf2: no UF2 block at 0",
               lambda t: write(os.path.join(t, fw, "melosik-bridge-grb.uf2"), bytes(1024), "wb"))
        broken("bridge-cut-uf2", "melosik-bridge-grb.uf2: not whole UF2 blocks",
               lambda t: os.truncate(os.path.join(t, fw, "melosik-bridge-grb.uf2"), 700))
        conf = "etc/melosik/bridge.conf"
        broken("bridge-no-led", "bridge.conf must set led", sub(conf, "\nled=", "\n#led="))
        broken("bridge-bad-led", "bridge.conf must set led", sub(conf, "\nled=grb", "\nled=bgr"))
        tool = "usr/bin/melosik-bridge"
        broken("bridge-tool-missing", "bridge: /usr/bin/melosik-bridge: unreadable ELF",
               lambda t: os.remove(os.path.join(t, tool)))
        broken("bridge-tool-x86", "bridge: /usr/bin/melosik-bridge is not an ARM binary",
               lambda t: write(os.path.join(t, tool), fake_elf([], machine=62), "wb"))
        broken("bridge-tool-lib", "bridge: libusb-1.0.so.0 not in /lib or /usr/lib",
               lambda t: write(os.path.join(t, tool), fake_elf(["libusb-1.0.so.0"]), "wb"))
        init = "etc/init.d/S98bridge"
        broken("bridge-init-missing", "bridge: /etc/init.d/S98bridge missing", lambda t: os.remove(os.path.join(t, init)))
        broken("bridge-unbounded", "S98bridge does not bound the update",
               sub(init, 'timeout -k 5 "$LIMIT" ', ""))
        broken("bridge-slow", "bridge: the update may take 200 s of the 300 s",
               sub(init, "\nLIMIT=75", "\nLIMIT=200"))
        broken("busybox-missing", "busybox: /bin/busybox missing",
               lambda t: os.remove(os.path.join(t, "bin/busybox")))
        broken("busybox-tested-unknown", "busybox: no BUSYBOX_VERSION in", lambda t: None,
               args_edit=lambda a: a[:-1] + [CONFIG])
        broken("no-data-dir", "fstab: the mount point /data is not a directory of the image",
               lambda t: os.rmdir(os.path.join(t, "data")))
        broken("mount-point-is-a-file", "fstab: the mount point /dev/shm is not a directory",
               lambda t: (os.rmdir(os.path.join(t, "dev/shm")), write(os.path.join(t, "dev/shm"), "")))
        wifi = "etc/modprobe.d/aic8800.conf"
        refused = "must give aic8800_fdrv the option he_on=0"
        broken("wifi6-no-file", refused, lambda t: os.remove(os.path.join(t, wifi)))
        broken("wifi6-on", refused, sub(wifi, "he_on=0", "he_on=1"))
        broken("wifi6-misspelt-option", refused, sub(wifi, "he_on=0", "he_no=0"))
        broken("wifi6-other-module", refused, sub(wifi, "options aic8800_fdrv", "options aic8800_bsp"))
        broken("wifi6-on-again-later", refused, lambda t: write(
            os.path.join(t, "etc/modprobe.d/zz.conf"), "options aic8800-fdrv he_on=1\n"))
        broken("wifi6-commented-out", refused, sub(wifi, "aic8800_fdrv he_on=0", "aic8800_fdrv # he_on=0"))

        def in_usr_lib(value):
            def f(t):
                os.makedirs(os.path.join(t, "usr/lib/modprobe.d"), exist_ok=True)
                write(os.path.join(t, "usr/lib/modprobe.d/zz.conf"), f"options aic8800_fdrv he_on={value}\n")
            return f

        broken("wifi6-on-in-usr-lib", refused, in_usr_lib(1))
        broken("wifi6-off-in-usr-lib-only", refused,
               lambda t: (os.remove(os.path.join(t, wifi)), in_usr_lib(0)(t)))
        module = "lib/modules/5.10.160/extra/aic8800_fdrv.ko"
        unknown = "no aic8800_fdrv.ko in /lib/modules that knows he_on"
        broken("wifi6-unknown-parameter", unknown, sub(module, "he_on", "he_no"))
        broken("wifi6-no-module", unknown, lambda t: os.remove(os.path.join(t, module)))
        slot_rules = "etc/udev/rules.d/80-net-name-slot.rules"
        broken("udev-renames", "udev: 80-net-name-slot.rules renames eth0, wlan0, named by the init",
               lambda t: os.remove(os.path.join(t, slot_rules)))
        broken("udev-renames-wlan", "udev: 70-net.rules renames wlan0, named by the init",
               lambda t: write(os.path.join(t, "etc/udev/rules.d/70-net.rules"),
                               'SUBSYSTEM=="net", KERNEL=="wlan*", NAME="wifi"\n'))
        broken("udev-renames-after-comment", "udev: 70-net.rules renames wlan0, named by the init",
               lambda t: write(os.path.join(t, "etc/udev/rules.d/70-net.rules"),
                               '# Wi-Fi \\\nSUBSYSTEM=="net", KERNEL=="wlan*", NAME="wifi"\n'))
        # "\\" is dropped with nothing in its place: the match and its value may be cut anywhere.
        broken("udev-renames-continued", "udev: 70-net.rules renames wlan0, named by the init",
               lambda t: write(os.path.join(t, "etc/udev/rules.d/70-net.rules"),
                               'SUBSYSTEM=="net", KERNEL=="wl\\\nan*", \\\nNAME="wifi"\n'))
        broken("udev-renames-not-utf8", "udev: 70-net.rules renames wlan0, named by the init",
               lambda t: write(os.path.join(t, "etc/udev/rules.d/70-net.rules"),
                               b'# \xe9\nSUBSYSTEM=="net", KERNEL=="wlan*", NAME="wifi"\n', "wb"))

        def no_interface(tree):
            for d in image.WATCHED:
                for base, _, files in os.walk(os.path.join(tree, d)):
                    for path in (os.path.join(base, f) for f in files):
                        text = image.read_text(path)
                        if re.search(r"(eth|wlan)\d", text):
                            write(path, re.sub(r"(eth|wlan)\d+", "lan", text))
        broken("udev-no-interface", "udev: no interface name found in the init scripts", no_interface)
        broken("root-rw", "fstab: / must be squashfs ro", sub("etc/fstab", "squashfs\tro", "squashfs\trw"))
        broken("data-p7", "fstab: /data must be ext4 rw", sub("etc/fstab", "mmcblk0p8", "mmcblk0p7"))
        broken("tmpfs-unbounded", "fstab: tmpfs /tmp has no size", sub("etc/fstab", "mode=1777,size=32m", "mode=1777"))
        broken("init-writes-etc", "writes: /etc/init.d/S49ntp writes to /etc/ntp.drift",
               sub("etc/init.d/S49ntp", "-p pool", ">/etc/ntp.drift -p pool"))
        broken("supervise-var", "writes: /usr/libexec/melosik/supervise writes to /var/lib/melosik",
               sub("usr/libexec/melosik/supervise", "RUN=$ROOT/run/melosik", "RUN=$ROOT/var/lib/melosik"))
        supervise = "usr/libexec/melosik/supervise"
        broken("supervise-no-ready-file", "supervise: the app is started without --ready-file",
               sub(supervise, ' --ready-file "$READY"', ""))
        broken("supervise-ready-file-commented", "supervise: the app is started without --ready-file",
               sub(supervise, ' --ready-file "$READY"\n', ' # --ready-file "$READY"\n'))
        broken("supervise-ready-file-elsewhere", "supervise: the app is started without --ready-file",
               sub(supervise, 'exec "$APP" --config "$CONFIG" --ready-file "$READY"',
                   'echo --ready-file "$READY"\n\t\texec "$APP" --config "$CONFIG"'))
        broken("supervise-ready-file-on-data",
               "supervise: the ready file /data/melosik/ready is not under /run",
               sub(supervise, "READY=$RUN/ready", "READY=$ROOT/data/melosik/ready"))
        broken("supervise-not-launched", "supervise: the app is started without --ready-file",
               sub(supervise, 'exec "$APP" ', 'exec echo "$APP" '))
        respawn = "null::respawn:/usr/libexec/melosik/supervise\n"
        broken("supervise-no-respawn", "supervise: 0 respawn lines in /etc/inittab",
               sub("etc/inittab", respawn, ""))
        broken("supervise-respawn-commented", "supervise: 0 respawn lines in /etc/inittab",
               sub("etc/inittab", respawn, "#" + respawn))
        broken("supervise-respawn-once", "supervise: 0 respawn lines in /etc/inittab",
               sub("etc/inittab", respawn, respawn.replace("respawn", "once")))
        broken("supervise-respawn-twice", "supervise: 2 respawn lines in /etc/inittab",
               sub("etc/inittab", respawn, respawn * 2))
        broken("supervise-no-oom-adj", "supervise: oom_score_adj must be set to -1000",
               sub(supervise, "echo -1000 >", "echo -500 >"))
        broken("supervise-app-oom-adj", "supervise: the app's oom_score_adj must be set back to 0",
               sub(supervise, 'echo 0 >"$ROOT/proc/self/oom_score_adj"', ":"))
        app_init = "etc/init.d/S99melosik"
        broken("supervise-other-pid", "supervise: PID is /run/melosik-supervise.pid, /run/supervise.pid",
               sub(app_init, "run/melosik-supervise.pid", "run/supervise.pid"))
        broken("supervise-other-flag", "supervise: STOPPED is /run/melosik-stopped, /run/stopped",
               sub(app_init, "run/melosik-stopped", "run/stopped"))
        # Kept over a restart of the board, the flag would keep the app stopped for good.
        broken("supervise-flag-on-data", "supervise: STOPPED is /data/melosik-stopped",
               lambda t: [sub(f, "$ROOT/run/melosik-stopped", "$ROOT/data/melosik-stopped")(t)
                          for f in (supervise, app_init)])
        reboot_sh = "usr/libexec/melosik/reboot.sh"
        broken("reboot-missing", "reboot: /usr/libexec/melosik/supervise does not load",
               lambda t: os.remove(os.path.join(t, reboot_sh)))
        broken("reboot-supervise-plain", "reboot: /usr/libexec/melosik/supervise does not load",
               sub(supervise, '. "${0%/*}/reboot.sh"\n', ""))
        guard = "usr/libexec/melosik/confirm-guard"
        broken("reboot-guard-plain", "reboot: /usr/libexec/melosik/confirm-guard does not load",
               sub(guard, '. "${0%/*}/reboot.sh"\n', ""))
        broken("reboot-other-pid", "reads the watchdog's number in /run/wd.pid, written in /run/watchdog.pid",
               sub(reboot_sh, "run/watchdog.pid", "run/wd.pid"))
        broken("reboot-daemon-other-pid", "in /run/watchdog.pid, written in /run/wd.pid",
               sub("etc/init.d/S00-watchdog", "/run/watchdog.pid", "/run/wd.pid"))
        broken("no-pidof", "tools: pidof missing from the image",
               lambda t: os.remove(os.path.join(t, "usr/bin/pidof")))
        broken("unresolved", "not resolved", sub("etc/init.d/S00data", '>"$ETC/timezone.new"', ">$TZFILE"))
        broken("localtime-in-rootfs", "writes: /etc/localtime resolves",
               lambda t: (os.remove(os.path.join(t, "etc/localtime")),
                          os.symlink("../usr/share/zoneinfo/UTC", os.path.join(t, "etc/localtime"))))
        broken("no-alsa", "app: libasound.so.2 not in /lib",
               lambda t: os.remove(os.path.join(t, "lib/libasound.so.2")))
        broken("not-arm", "not an ARM binary",
               lambda t: write(os.path.join(t, "usr/bin/melosik"), fake_elf(LIBS[:-1], 62), "wb"))
        broken("no-asound-link", "does not link libasound.so.2",
               lambda t: write(os.path.join(t, "usr/bin/melosik"), fake_elf(LIBS[1:-1]), "wb"))
        broken("no-config", "config: /etc/melosik/melosik.toml missing",
               lambda t: os.remove(os.path.join(t, "etc/melosik/melosik.toml")))
        broken("config-differs", "differs from", sub("etc/melosik/melosik.toml", 'mixer = "PCM"', 'mixer = "Master"'))
        broken("healthy-absent", "healthy_command runs /usr/bin/rauc, absent from the image",
               lambda t: os.remove(os.path.join(t, "usr/bin/rauc")))
        # Without a RAUC system.conf the missing command is only a warning (the error is the conf).
        broken("healthy-absent-no-rauc", "WARNING: config: system.healthy_command runs /usr/bin/rauc, absent",
               lambda t: (os.remove(os.path.join(t, "usr/bin/rauc")),
                          os.remove(os.path.join(t, "etc/rauc/system.conf"))))
        broken("healthy-relative", "healthy_command runs rauc, not an absolute path",
               sub("etc/melosik/melosik.toml", '"/usr/bin/rauc"', '"rauc"'))
        clock = "usr/libexec/melosik/clock"
        broken("clock-command-absent", "clock_command runs /usr/libexec/melosik/clock, absent from the image",
               lambda t: os.remove(os.path.join(t, clock)))
        broken("clock-command-not-exec", "clock_command runs /usr/libexec/melosik/clock, not executable",
               lambda t: os.chmod(os.path.join(t, clock), 0o644))
        broken("clock-command-relative", "clock_command runs clock, not an absolute path",
               sub("etc/melosik/melosik.toml", f'"/{clock}"', '"clock"'))
        broken("clock-command-elsewhere", "clock_command runs /usr/bin/clock, absent from the image",
               sub("etc/melosik/melosik.toml", f'"/{clock}"', '"/usr/bin/clock"'))
        broken("cache-in-rootfs", "paths.cache_dir = /var/cache/melosik",
               sub("etc/melosik/melosik.toml", '"/data/melosik/cache"', '"/var/cache/melosik"'))
        broken("world-writable", "listing: /etc/fstab is world-writable", lambda t: None,
               lambda s: s.replace("-rw-r--r-- 0/0 0 2026-12-19 00:00 squashfs-root/etc/fstab",
                                   "-rw-rw-rw- 0/0 0 2026-12-19 00:00 squashfs-root/etc/fstab"))
        broken("not-root", "owned by 1000/1000", lambda t: None,
               lambda s: s.replace("0/0 0 2026-12-19 00:00 squashfs-root/usr/bin/melosik",
                                   "1000/1000 0 2026-12-19 00:00 squashfs-root/usr/bin/melosik"))
        broken("init-not-exec", "listing: /etc/init.d/S99melosik is not executable",
               lambda t: os.chmod(os.path.join(t, "etc/init.d/S99melosik"), 0o644))
        broken("env-crc", "env image CRC mismatch", lambda t: None,
               env_override=env_with()[:-1] + b"\1")
        broken("env-root", "sys_bootargs must have root=/dev/mmcblk0p6", lambda t: None,
               env_override=env_with(sys_bootargs="root=/dev/mmcblk0p7 rootfstype=squashfs ro"))
        broken("env-order", "env: partitions", lambda t: None,
               env_override=env_with(blkdevparts=env["blkdevparts"].replace(
                   "32M(boot),32M(boot_b)", "32M(boot_b),32M(boot)")))
        broken("env-data-bounded", "must take the rest of the disk", lambda t: None,
               env_override=env_with(blkdevparts=env["blkdevparts"].replace("-(data)", "1G(data)")))
        size = image.ENV_SIZE
        broken("env-crc-first", "env image CRC mismatch in copy 1", lambda t: None,
               env_override=b"\1" + env_with()[1:])
        broken("env-copies-differ", "env image copies differ", lambda t: None,
               env_override=env_with()[:size] + env_with(BOOT_ORDER="B A")[size:])
        cmd = env["bootcmd"]

        def bootcmd(old, new, tail=""):
            assert old in cmd, old
            return env_with(bootcmd=cmd.replace(old, new) + tail)
        broken("bootcmd-root-b", "slot B boots boot_b root=/dev/mmcblk0p6", lambda t: None,
               env_override=bootcmd("root=/dev/mmcblk0p7", "root=/dev/mmcblk0p6"))
        broken("bootcmd-kernel-b", "slot B boots boot root=/dev/mmcblk0p7", lambda t: None,
               env_override=bootcmd("setenv boot_part boot_b", "setenv boot_part boot"))
        broken("bootcmd-rw", "slot A bootargs must have ro", lambda t: None,
               env_override=bootcmd("squashfs ro rootwait panic=5 rauc.slot=A", "squashfs rw rootwait panic=5 rauc.slot=A"))
        broken("bootcmd-one-slot", "expected ['A', 'B']", lambda t: None,
               env_override=bootcmd("rauc.slot=B", "rauc.slot=A"))
        broken("bootcmd-no-slot", "without rauc.slot", lambda t: None,
               env_override=bootcmd(" rauc.slot=B", ""))
        broken("bootcmd-save-late", "must saveenv before boot_fit", lambda t: None,
               env_override=bootcmd("saveenv; if", "if", "; saveenv"))
        broken("bootcmd-attempts", "differs from the bootcmd reset value", lambda t: None,
               env_override=bootcmd("setenv BOOT_A_LEFT 3; setenv BOOT_B_LEFT 3; saveenv",
                                    "setenv BOOT_A_LEFT 5; setenv BOOT_B_LEFT 5; saveenv"))
        broken("bootcmd-no-order", "bootcmd does not use BOOT_ORDER", lambda t: None,
               env_override=env_with(bootcmd=cmd.replace("BOOT_ORDER", "ORDER")))
        broken("env-order-ab", "BOOT_ORDER starts as 'A B'", lambda t: None,
               env_override=env_with(BOOT_ORDER="A B"))
        broken("env-no-panic", "sys_bootargs must have panic", lambda t: None,
               env_override=env_with(sys_bootargs=env["sys_bootargs"].replace("panic=5", "panic=0")))
        broken("bootcmd-no-panic", "slot B bootargs must have panic", lambda t: None,
               env_override=bootcmd("panic=5 rauc.slot=B", "rauc.slot=B"))
        broken("bootcmd-fixed-list", "bootcmd must walk BOOT_ORDER", lambda t: None,
               env_override=bootcmd('for BOOT_SLOT in "${BOOT_ORDER}"; do', "for BOOT_SLOT in A B; do"))
        broken("bootcmd-wrong-counter", "take slot B only from BOOT_ORDER", lambda t: None,
               env_override=bootcmd('test "${BOOT_B_LEFT}" != 0 &&', 'test "${BOOT_A_LEFT}" != 0 &&'))
        for name, new in (("bootcmd-counter-number", "test ${BOOT_A_LEFT} -gt 0"),
                          ("bootcmd-counter-number-right", 'test 0 -lt "${BOOT_A_LEFT}"')):
            broken(name, "compares a try counter as a number", lambda t: None, env_override=bootcmd(
                'test "${BOOT_A_LEFT}" != 0 && test "${BOOT_A_LEFT}" != 0x0', new))
        broken("bootcmd-unlisted-fallback", "take slot B only from BOOT_ORDER", lambda t: None,
               env_override=bootcmd("if test -z \"${known}\"", "setenv slot B; if test -z \"${known}\""))
        broken("bootcmd-default-ab", "reset BOOT_ORDER to A, not ['\"A']", lambda t: None,
               env_override=bootcmd("then setenv BOOT_ORDER A; fi; if test -z \"${BOOT_A_LEFT}\"",
                                    "then setenv BOOT_ORDER \"A B\"; fi; if test -z \"${BOOT_A_LEFT}\""))
        conf = "etc/rauc/system.conf"
        broken("rauc-missing", "rauc: /etc/rauc/system.conf missing",
               lambda t: os.remove(os.path.join(t, conf)))
        broken("rauc-garbled", "rauc: system.conf:", sub(conf, "[keyring]", "keyring]"))
        broken("rauc-device", "rauc: rootfs.1 device /dev/mmcblk0p8",
               sub(conf, "device=/dev/mmcblk0p7", "device=/dev/mmcblk0p8"))
        broken("rauc-bootname", "rauc: rootfs.1 bootname must be B", sub(conf, "bootname=B", "bootname=A"))
        broken("rauc-parent", "rauc: boot.1 parent must be rootfs.1",
               sub(conf, "parent=rootfs.1", "parent=rootfs.0"))
        broken("rauc-attempts", "rauc: boot-attempts 5 differs",
               sub(conf, "boot-attempts=3", "boot-attempts=5"))
        broken("rauc-compatible", "rauc: compatible must be", sub(conf, "=melosik-pico-ultra-w", "=other"))
        broken("rauc-bootloader", "rauc: bootloader must be uboot", sub(conf, "=uboot", "=barebox"))
        broken("rauc-data-dir", "data-directory must be under /data",
               sub(conf, "=/data/rauc", "=/var/lib/rauc"))
        for name, new in (("rauc-no-mount", ""),
                          ("rauc-mount-rootfs", "mountprefix=/mnt/rauc"),
                          ("rauc-mount-data", "mountprefix=/data/rauc/mnt")):
            broken(name, "must be under /run, the rootfs", sub(conf, "mountprefix=/run/rauc", new))
        broken("rauc-no-keyring", "rauc: keyring /etc/rauc/keyring.pem missing",
               lambda t: os.remove(os.path.join(t, "etc/rauc/keyring.pem")))
        broken("rauc-no-verify", "rauc: [streaming] tls-no-verify weakens verification",
               sub(conf, "sandbox-user=nobody", "sandbox-user=nobody\ntls-no-verify=true"))
        broken("rauc-partial-chain", "allow-partial-chain weakens",
               sub(conf, "[keyring]", "[keyring]\nallow-partial-chain=true"))
        broken("rauc-root-sandbox", "sandbox-user must not be root",
               sub(conf, "sandbox-user=nobody", "sandbox-user=root"))
        broken("rauc-no-ca", "rauc: streaming tls-ca /etc/ssl/certs/ca-certificates.crt missing",
               lambda t: os.remove(os.path.join(t, "etc/ssl/certs/ca-certificates.crt")))
        broken("rauc-extra-slot", "rauc: slots", lambda t: write(
            os.path.join(t, conf), "\n[slot.data.0]\ndevice=/dev/mmcblk0p8\n", "a"))
        broken("fw-env-size", "fw_env: expected one entry", sub("etc/fw_env.config", "0x4000", "0x8000"))
        broken("fw-env-missing", "fw_env: /etc/fw_env.config missing",
               lambda t: os.remove(os.path.join(t, "etc/fw_env.config")))
        broken("private-key", "keys: /etc/rauc/dev.key holds a private key", lambda t: write(
            os.path.join(t, "etc/rauc/dev.key"),
            "-----BEGIN PRIVATE KEY-----\n" + "MIIJQgIBADANBgkqhkiG9w0BAQEFAASC\n" * 3))

        broken("private-key-encrypted", "keys: /etc/rauc/dev.key holds a private key", lambda t: write(
            os.path.join(t, "etc/rauc/dev.key"),
            "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n"
            "DEK-Info: AES-128-CBC,00112233445566778899AABBCCDDEEFF\n\n"
            + "MIIJQgIBADANBgkqhkiG9w0BAQEFAASC\n" * 3))
        broken("private-key-der", "keys: /etc/rauc/dev.der holds a private key", lambda t: write(
            os.path.join(t, "etc/rauc/dev.der"),
            b"\x30\x82\x04\xbe\x02\x01\x00\x30\x0d\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01"
            b"\x01\x05\x00\x04\x82\x04\xa8" + b"\0" * 64, "wb"))
        broken("private-key-der-ec", "keys: /etc/rauc/ec.der holds a private key", lambda t: write(
            os.path.join(t, "etc/rauc/ec.der"),
            b"\x30\x81\x87\x02\x01\x00\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08"
            b"\x2a\x86\x48\xce\x3d\x03\x01\x07\x04\x6d" + b"\0" * 64, "wb"))
        broken("rauc-no-min-version", "rauc: min-bundle-version must be this system's version",
               sub(conf, "min-bundle-version=", "# min-bundle-version="))
        broken("rauc-attempts-primary", "boot-attempts-primary must be one equal digit",
               sub(conf, "boot-attempts-primary=3", "boot-attempts-primary=2"))
        broken("rauc-attempts-hex", "boot-attempts-primary must be one equal digit",
               lambda t: [sub(conf, f"{k}=3", f"{k}=10")(t)
                          for k in ("boot-attempts-primary", "boot-attempts")])
        broken("version-not-semver", "is not MAJOR.MINOR.PATCH[+build]",
               lambda t: write(os.path.join(t, "etc/melosik/version"), "1379853-dirty\n"))
        broken("no-timeout", "tools: timeout missing from the image",
               lambda t: os.remove(os.path.join(t, "usr/bin/timeout")))
        wd = "etc/init.d/S00-watchdog"
        broken("watchdog-no-script", "watchdog: no init script runs watchdog on /dev/watchdog0",
               lambda t: os.remove(os.path.join(t, wd)))
        broken("watchdog-other-device", "watchdog: no init script runs watchdog on /dev/watchdog0",
               sub(wd, "/dev/watchdog0", "/dev/watchdog"))
        broken("watchdog-after-data", "watchdog: /etc/init.d/S01watchdog runs after /etc/init.d/S00backlight",
               lambda t: os.rename(os.path.join(t, wd), os.path.join(t, "etc/init.d/S01watchdog")))
        # "S00watchdog" reads as first but sorts after "S00backlight" in byte order.
        broken("watchdog-same-number", "watchdog: /etc/init.d/S00watchdog runs after /etc/init.d/S00backlight",
               lambda t: os.rename(os.path.join(t, wd), os.path.join(t, "etc/init.d/S00watchdog")))
        broken("watchdog-no-applet", "watchdog: /sbin/watchdog missing from the image",
               lambda t: os.remove(os.path.join(t, "sbin/watchdog")))
        broken("watchdog-dangling-applet", "watchdog: /sbin/watchdog missing from the image",
               lambda t: os.remove(os.path.join(t, "usr/bin/timeout")))
        broken("watchdog-rounded-up", "watchdog: -T 23 gives a hardware period of 44.7 s, above 30 s",
               sub(wd, "-T 22 -t 5", "-T 23 -t 5"))
        broken("watchdog-default-timeout", "watchdog: -T 60 gives a hardware period of 89.5 s",
               sub(wd, "-T 22 -t 5", "-t 5"))
        broken("watchdog-ms", "watchdog: -T 44 gives a hardware period of 44.7 s",
               sub(wd, "-T 22 -t 5", "-T 44000ms -t 5"))
        broken("watchdog-slow-feed", "watchdog: fed every 6 s, more than a quarter of -T 22",
               sub(wd, "-t 5", "-t 6"))
        broken("watchdog-default-feed", "watchdog: fed every 11 s, more than a quarter of -T 22",
               sub(wd, " -t 5", ""))
        broken("watchdog-garbled", "watchdog: /etc/init.d/S00-watchdog: unreadable or null -T or -t",
               sub(wd, "-T 22", "-T 22s"))
        broken("watchdog-ms-truncated", "watchdog: -T 44 gives a hardware period of 44.7 s",
               sub(wd, "-T 22 -t 5", "-T 44999ms -t 5"))
        broken("watchdog-ms-zero", "unreadable or null -T or -t", sub(wd, "-T 22", "-T 999ms"))
        broken("watchdog-stop-term", "must stop the daemon with KILL",
               sub(wd, "-K -q -s KILL", "-K -q -s TERM"))
        broken("watchdog-no-oom-adj", "must set oom_score_adj to -1000",
               sub(wd, "-1000 >", "-500 >"))
        bl = "etc/init.d/S00backlight"
        broken("backlight-no-script", "backlight: no init script raises the backlight",
               lambda t: os.remove(os.path.join(t, bl)))
        broken("backlight-not-executable", "backlight: /etc/init.d/S00backlight is not executable",
               lambda t: os.chmod(os.path.join(t, bl), 0o644))
        broken("backlight-after-data",
               "backlight: /etc/init.d/S01backlight runs after /etc/init.d/S00data",
               lambda t: os.rename(os.path.join(t, bl), os.path.join(t, "etc/init.d/S01backlight")))
        broken("backlight-before-watchdog",
               "watchdog: /etc/init.d/S00-watchdog runs after /etc/init.d/S00-backlight",
               lambda t: os.rename(os.path.join(t, bl), os.path.join(t, "etc/init.d/S00-backlight")))
        if image.seconds("22999ms") != 22 or image.seconds("999ms") != 0:
            print("FAILED: seconds() does not truncate milliseconds like BusyBox")
            failures += 1
        broken("no-confirm-guard", "listing: /usr/libexec/melosik/confirm-guard is not executable",
               lambda t: os.chmod(os.path.join(t, "usr/libexec/melosik/confirm-guard"), 0o644))

        keyed = os.path.join(root, "keyed-flash")
        shutil.copytree(flash, keyed)
        write(os.path.join(keyed, "boot.img"),
              b"\0" * 512 + b"-----BEGIN PRIVATE KEY-----\n" + b"MIIJQgIBADANBgkqhkiG9w0BAQEFAASC\n" * 3,
              "wb")
        rc, out = run_check(keyed, good, env_img, listing_of(good), keyed)
        if rc == 0 or "keys: boot.img holds a private key" not in out:
            print(f"FAILED: boot-img-key: expected 'keys: boot.img holds a private key'\n{out}")
            failures += 1

        def script(*lines):
            def f(tree):
                path = os.path.join(tree, "etc/init.d/S10extra")
                write(path, "#!/bin/sh\n" + "\n".join(lines) + "\n")
                os.chmod(path, 0o755)
            return f

        def run_green(name, mutate, listing_edit=lambda s: s):
            nonlocal failures
            base = os.path.join(root, name)
            tree = make_tree(base)
            mutate(tree)
            rc, out = run_check(base, tree, env_img, listing_edit(listing_of(tree)), flash)
            if rc != 0:
                print(f"FAILED: {name}: expected a pass\n{out}")
                failures += 1

        run_green("reads-and-tmpfs-writes",
                  script('sysctl -p /etc/sysctl.conf', 'cp /etc/a /data/b', 'mv /tmp/a /run/b',
                         'echo 1 | tee /tmp/x', 'dd if=/etc/x of=/dev/null bs=1',
                         "sed -i 's/a/b/' /data/x"),
                  lambda s: s + "drwxr-xr-x 33/33 0 2026-12-19 00:00 squashfs-root/var/www\n")
        def key_header_constant(t):
            os.makedirs(os.path.join(t, "usr/share/blob"), exist_ok=True)
            write(os.path.join(t, "usr/share/blob/parser"),
                  b"\0-----BEGIN RSA PRIVATE KEY-----\0-----BEGIN OPENSSH PRIVATE KEY-----\n\0", "wb")

        run_green("key-header-constant", key_header_constant)

        def rule_masked(t):
            path = os.path.join(t, "etc/udev/rules.d/80-net-name-slot.rules")
            os.remove(path)
            os.symlink("/dev/null", path)

        run_green("udev-rule-masked", rule_masked)
        for case, line in [("pidfile", "start-stop-daemon -S -m -p /etc/x.pid -x /bin/true"),
                           ("install", "install -m 644 /tmp/a /etc/x"),
                           ("ln", "ln -sf /tmp/a /etc/x"),
                           ("mkfifo", "mkfifo /etc/x"),
                           ("cp", "cp -a /tmp/a /etc/x"),
                           ("mv", "mv /tmp/a /etc/x"),
                           ("tee", "echo 1 | tee -a /etc/x"),
                           ("dd", "dd if=/dev/zero of=/etc/x count=1"),
                           ("sed", "sed -i 's/a/b/' /etc/x")]:
            broken(f"writes-{case}", "/etc/init.d/S10extra writes to /etc/x", script(line))
        broken("writes-root-default", "/etc/init.d/S10extra writes to /etc/x",
               script("ROOT=${MELOSIK_ROOT:-}", "X=$ROOT/etc/x", 'echo 1 >"$X"'))
        broken("writes-unknown-variable", "/etc/init.d/S10extra writes to $/x, not resolved",
               script('echo 1 >"$NOWHERE/x"'))
        broken("elf-truncated", "app: /usr/bin/melosik: unreadable ELF",
               lambda t: write(os.path.join(t, "usr/bin/melosik"), fake_elf(LIBS[:-1])[:60], "wb"))
        broken("elf-magic-only", "app: /usr/bin/melosik: unreadable ELF",
               lambda t: write(os.path.join(t, "usr/bin/melosik"), b"\x7fELF", "wb"))
        broken("not-elf", "not a 32-bit little-endian ELF",
               lambda t: write(os.path.join(t, "usr/bin/melosik"), "#!/bin/sh\n"))
        broken("no-binary", "app: /usr/bin/melosik missing",
               lambda t: os.remove(os.path.join(t, "usr/bin/melosik")))
        # Absolute links point into the host when followed naively; /bin/sh exists there.
        broken("binary-host-link", "app: /usr/bin/melosik missing",
               lambda t: (os.remove(os.path.join(t, "usr/bin/melosik")),
                          os.symlink("/bin/sh", os.path.join(t, "usr/bin/melosik"))))
        broken("lib-host-link", "app: libasound.so.2 not in /lib",
               lambda t: (os.remove(os.path.join(t, "lib/libasound.so.2")),
                          os.symlink("/bin/sh", os.path.join(t, "lib/libasound.so.2"))))
        broken("no-supervise", "listing: /usr/libexec/melosik/supervise missing",
               lambda t: os.remove(os.path.join(t, "usr/libexec/melosik/supervise")))
        broken("wifi-dhcp-not-exec", "listing: /usr/libexec/melosik/wifi-dhcp is not executable",
               lambda t: os.chmod(os.path.join(t, "usr/libexec/melosik/wifi-dhcp"), 0o644))
        broken("no-wifi-supervise", "listing: /usr/libexec/melosik/wifi-supervise missing",
               lambda t: os.remove(os.path.join(t, "usr/libexec/melosik/wifi-supervise")))
        broken("clock-not-exec", "listing: /usr/libexec/melosik/clock is not executable",
               lambda t: os.chmod(os.path.join(t, "usr/libexec/melosik/clock"), 0o644))
        broken("no-clock", "listing: /usr/libexec/melosik/clock missing",
               lambda t: os.remove(os.path.join(t, "usr/libexec/melosik/clock")))
        broken("no-hwclock", "tools: hwclock missing from the image",
               lambda t: os.remove(os.path.join(t, "usr/bin/hwclock")))
        broken("env-no-ro", "sys_bootargs must have ro", lambda t: None,
               env_override=env_with(sys_bootargs="root=/dev/mmcblk0p6 rootfstype=squashfs rw"))
        broken("env-no-squashfs", "sys_bootargs must have rootfstype=squashfs", lambda t: None,
               env_override=env_with(sys_bootargs="root=/dev/mmcblk0p6 rootfstype=ext4 ro"))
        broken("env-overlap", "partition uboot overlaps", lambda t: None,
               env_override=env_with(blkdevparts=env["blkdevparts"].replace(
                   "256K(uboot)", "256K@256K(uboot)")))
        broken("env-unaligned", "partition env not sector aligned", lambda t: None,
               env_override=env_with(blkdevparts=env["blkdevparts"].replace("32K(env)", "1000(env)")))
        def dts_sub(old, new, count=1):
            assert DTS.count(old) == count, old
            return DTS.replace(old, new)

        nothing = lambda t: None
        for case, expect, dts in [
            ("sdk-adc-keys", "dts: /adc-keys reads keys on an ADC input that is not wired",
             dts_sub("\tpanel {", "\tadc-keys {\n\t\tcompatible = \"adc-keys\";\n"
                     "\t\tio-channels = <0x7a 0x00>;\n\t};\n\n\tpanel {")),
            ("no-ina219", "battery.hwmon_name = ina219: no enabled node",
             dts_sub('"ti,ina219"', '"ti,ina226"')),
            ("bus-disabled", "battery.hwmon_name = ina219: no enabled node",
             dts_sub('status = "okay";\n\t\tpinctrl-names', 'status = "disabled";\n\t\tpinctrl-names')),
            ("no-shunt", "has no shunt-resistor", dts_sub("\t\t\tshunt-resistor = <0x2710>;\n", "")),
            ("touch-no-irq",
             "dts: /i2c@ff450000/touchscreen@14 has no irq-gpios",
             dts_sub("\t\t\tirq-gpios = <0x3d 0x03 0x00>;\n",
                     "")),
            ("touch-no-reset",
             "dts: /i2c@ff450000/touchscreen@14 has no reset-gpios",
             dts_sub("\t\t\treset-gpios = <0x3d 0x04 0x00>;\n",
                     "")),
            ("touch-reset-low",
             "dts: /i2c@ff450000/touchscreen@14 reset-gpios is active low",
             dts_sub("\t\t\treset-gpios = <0x3d 0x04 0x00>;\n",
                     "\t\t\treset-gpios = <0x3d 0x04 0x01>;\n")),
            ("touch-irq-low",
             "dts: /i2c@ff450000/touchscreen@14 irq-gpios is active low",
             dts_sub("\t\t\tirq-gpios = <0x3d 0x03 0x00>;\n",
                     "\t\t\tirq-gpios = <0x3d 0x03 0x01>;\n")),
            ("touch-irq-pin",
             "dts: /i2c@ff450000/touchscreen@14 irq-gpios is not the pin of its interrupt",
             dts_sub("\t\t\tirq-gpios = <0x3d 0x03 0x00>;\n",
                     "\t\t\tirq-gpios = <0x3d 0x02 0x00>;\n")),
            ("touch-irq-bank",
             "dts: /i2c@ff450000/touchscreen@14 irq-gpios is not the pin of its interrupt",
             dts_sub("\t\t\tirq-gpios = <0x3d 0x03 0x00>;\n",
                     "\t\t\tirq-gpios = <0x3e 0x03 0x00>;\n")),
            ("touch-reset-on-irq",
             "dts: /i2c@ff450000/touchscreen@14 reset-gpios is the pin of irq-gpios",
             dts_sub("\t\t\treset-gpios = <0x3d 0x04 0x00>;\n",
                     "\t\t\treset-gpios = <0x3d 0x03 0x00>;\n")),
            ("touch-reset-malformed",
             "dts: /i2c@ff450000/touchscreen@14 has no usable reset-gpios",
             dts_sub("\t\t\treset-gpios = <0x3d 0x04 0x00>;\n",
                     "\t\t\treset-gpios = <0x3d 0x04>;\n")),
            ("touch-address",
             "dts: /i2c@ff450000/touchscreen@14 reg is neither 0x14 nor 0x5d",
             dts_sub("reg = <0x14>;",
                     "reg = <0x15>;")),
            ("no-backlight", "dts: /panel names no backlight, the screen stays dark",
             dts_sub("\t\tbacklight = <0x91>;\n", "")),
            ("backlight-dangling", "dts: /panel names no backlight, the screen stays dark",
             dts_sub("backlight = <0x91>;", "backlight = <0x99>;")),
            ("backlight-disabled", "dts: /panel names /backlight, which is not an enabled pwm",
             dts_sub('status = "okay";\n\t\tcompatible = "pwm-backlight";',
                     'status = "disabled";\n\t\tcompatible = "pwm-backlight";')),
            ("backlight-other-node", "dts: /panel names /saradc@ff3c0000, which is not an enabled pwm",
             dts_sub("backlight = <0x91>;", "backlight = <0x7a>;")),
            ("backlight-lit", "dts: /backlight starts lit: default-brightness-level is not 0",
             dts_sub("default-brightness-level = <0x00>;", "default-brightness-level = <0xff>;")),
            ("backlight-no-level", "dts: /backlight starts lit: default-brightness-level is not 0",
             dts_sub("\t\tdefault-brightness-level = <0x00>;\n", "")),
            ("panel-disabled", "dts: no enabled simple-panel node",
             dts_sub('compatible = "simple-panel";\n\t\tstatus = "okay";',
                     'compatible = "simple-panel";\n\t\tstatus = "disabled";')),
            ("no-bh1750", "udev links /run/sensors/light to bh1750, no enabled node",
             dts_sub('"rohm,bh1750"', '"rohm,bh1721"')),
            ("same-address", "share I2C address 0x41", dts_sub("reg = <0x23>;", "reg = <0x41>;")),
            ("unbalanced", "dts: no root node or unbalanced braces", DTS[:DTS.rindex("};")]),
            ("watchdog-disabled", "dts: no enabled snps,dw-wdt watchdog node",
             dts_sub('reg = <0xff5a0000 0x100>;\n\t\tstatus = "okay";',
                     'reg = <0xff5a0000 0x100>;\n\t\tstatus = "disabled";')),
        ]:
            broken(f"dts-{case}", expect, nothing, dts=dts)
        broken("dts-no-driver", "kernel: /i2c@ff450000/light-sensor@23 is rohm,bh1750 but CONFIG_BH1750",
               nothing, kconfig=KCONFIG.replace("CONFIG_BH1750=y", "# CONFIG_BH1750 is not set"))
        broken("dts-no-backlight-driver",
               "kernel: /backlight is pwm-backlight but CONFIG_BACKLIGHT_PWM is not set", nothing,
               kconfig=KCONFIG.replace("CONFIG_BACKLIGHT_PWM=y\n", ""))
        broken("dts-no-watchdog-driver",
               "kernel: /watchdog@ff5a0000 is snps,dw-wdt but CONFIG_DW_WATCHDOG is not set", nothing,
               kconfig=KCONFIG.replace("CONFIG_DW_WATCHDOG=y\n", ""))
        broken("dts-no-touch-driver",
               "kernel: /i2c@ff450000/touchscreen@14 is goodix,gt911 but CONFIG_TOUCHSCREEN_GOODIX "
               "is not set", nothing,
               kconfig=KCONFIG.replace("CONFIG_TOUCHSCREEN_GOODIX=y\n", ""))
        broken("audio-no-pcm-timer",
               "kernel: /etc/asound.conf names a default card, opened through dmix, but "
               "CONFIG_SND_PCM_TIMER is not set", nothing,
               kconfig=KCONFIG.replace("CONFIG_SND_PCM_TIMER=y", "# CONFIG_SND_PCM_TIMER is not set"))
        broken("audio-no-tool", "tools: speaker-test missing from the image",
               lambda t: os.remove(os.path.join(t, "usr/bin/speaker-test")))
        broken("audio-card-id", "audio: audio.output names card bridge: no udev rule sets that id",
               sub("etc/udev/rules.d/60-melosik-audio.rules", 'ATTR{id}="bridge"', 'ATTR{id}="usb"'))
        broken("audio-card-commented", "audio: audio.output names card bridge: no udev rule sets",
               sub("etc/udev/rules.d/60-melosik-audio.rules", "ACTION==", "# ACTION=="))
        broken("audio-asound-card", "audio: /etc/asound.conf defaults.ctl.!card is 0, audio.output",
               sub("etc/asound.conf", "defaults.ctl.!card bridge", "defaults.ctl.!card 0"))
        broken("audio-udev-pid", "audio: audio.output names card bridge: its udev rule does not match",
               sub("etc/udev/rules.d/60-melosik-audio.rules", 'idProduct}=="0001"', 'idProduct}=="0002"'))
        broken("audio-udev-vid", "audio: audio.output names card bridge: its udev rule does not match",
               sub("etc/udev/rules.d/60-melosik-audio.rules", 'idVendor}=="1209"', 'idVendor}=="1d6b"'))
        port_rules = "etc/udev/rules.d/60-melosik-bridge-port.rules"
        no_port = "audio: audio.status_port = /dev/melosik-bridge: no udev rule links it to the bridge"
        broken("audio-no-port-rule", no_port, lambda t: os.remove(os.path.join(t, port_rules)))
        broken("audio-port-link", no_port, sub(port_rules, '+="melosik-bridge"', '+="bridge"'))
        broken("audio-port-pid", no_port,
               sub(port_rules, 'idProduct}=="0001"', 'idProduct}=="0002"'))
        broken("audio-port-subsystem", no_port,
               sub(port_rules, 'SUBSYSTEM=="tty"', 'SUBSYSTEM=="usb"'))
        broken("audio-port-kernel-name",
               "audio: audio.status_port = /dev/ttyACM0: no udev rule links it to the bridge",
               sub("etc/melosik/melosik.toml", "/dev/melosik-bridge", "/dev/ttyACM0"))
        broken("audio-no-asound", "audio: /etc/asound.conf missing",
               lambda t: os.remove(os.path.join(t, "etc/asound.conf")))
        broken("audio-asound-no-pcm", "audio: /etc/asound.conf has no defaults.pcm.!card",
               sub("etc/asound.conf", "defaults.pcm.!card bridge\n", ""))
        broken("audio-asound-no-ctl", "audio: /etc/asound.conf has no defaults.ctl.!card",
               sub("etc/asound.conf", "defaults.ctl.!card bridge\n", ""))
        for key in ("pcm", "ctl"):
            broken(f"audio-asound-{key}-plain", f"sets defaults.{key}.card without the !",
                   sub("etc/asound.conf", f"defaults.{key}.!card", f"defaults.{key}.card"))
            broken(f"audio-asound-{key}-plain-first", f"sets defaults.{key}.card without the !",
                   sub("etc/asound.conf", f"defaults.{key}.!card", f"defaults.{key}.card 0\ndefaults.{key}.!card"))
        broken("audio-usb-otg",
               "dts: audio.output is the USB card bridge, no enabled snps,dwc3 node in host mode",
               nothing, dts=DTS.replace('dr_mode = "host";', 'dr_mode = "otg";'))
        broken("audio-usb-peripheral",
               "dts: audio.output is the USB card bridge, no enabled snps,dwc3 node in host mode",
               nothing, dts=DTS.replace('dr_mode = "host";', 'dr_mode = "peripheral";'))
        broken("audio-usb-disabled",
               "dts: audio.output is the USB card bridge, no enabled snps,dwc3 node in host mode",
               nothing, dts=DTS.replace('compatible = "rockchip,rv1106-dwc3\\0rockchip,rk3399-dwc3";\n'
                                        '\t\tstatus = "okay";',
                                        'compatible = "rockchip,rv1106-dwc3\\0rockchip,rk3399-dwc3";\n'
                                        '\t\tstatus = "disabled";'))
        broken("audio-no-usb-driver",
               "kernel: audio.output is the USB card bridge but CONFIG_SND_USB_AUDIO is not set",
               nothing, kconfig=KCONFIG.replace("CONFIG_SND_USB_AUDIO=y\n", ""))
        broken("audio-no-bridge-port-driver",
               "kernel: the bridge's diagnostics port has no driver, CONFIG_USB_ACM is not set",
               nothing, kconfig=KCONFIG.replace("CONFIG_USB_ACM=y\n", ""))
        for name in ("BLK_DEV_NBD", "SQUASHFS_ZSTD"):
            broken(f"rauc-kernel-{name}", f"kernel: RAUC needs CONFIG_{name}=y", nothing,
                   kconfig=KCONFIG.replace(f"CONFIG_{name}=y\n", ""))
        broken("dts-no-udev-rule", "light_sensor.path = /run/sensors/light: no udev rule creates it",
               lambda t: os.remove(os.path.join(t, "etc/udev/rules.d/60-melosik-sensors.rules")))
        board_config = "etc/melosik/melosik.toml"
        broken("inputs-unknown-code", "inputs.snooze: unknown code KEY_SNOOZE",
               sub(board_config, '"KEY_SLEEP"', '"KEY_SNOOZE"'))
        broken("inputs-code-not-sent", "inputs.snooze: the bridge never sends KEY_MUTE",
               sub(board_config, '"KEY_SLEEP"', '"KEY_MUTE"'))
        broken("inputs-axis-not-sent", "inputs.knob: the bridge never sends REL_WHEEL",
               sub(board_config, '"REL_DIAL"', '"REL_WHEEL"'))
        broken("inputs-other-device", "inputs.standby does not read the bridge",
               sub(board_config, 'device_name = "Melosik Melosik USB-I2S bridge"\ncode = "KEY_POWER"',
                   'device_name = "panel-keys"\ncode = "KEY_POWER"'))
        broken("inputs-gpio", "inputs.knob does not read the bridge",
               sub(board_config, '[inputs.knob]\nsource = "evdev"', '[inputs.knob]\nsource = "gpio"'))

        def without_inputs(*names):
            def f(tree):
                path = os.path.join(tree, board_config)
                with open(path) as fh:
                    text = fh.read()
                for name in names:
                    text, n = re.subn(rf"^\[inputs\.{name}\]\n(?:\w.*\n)+", "", text, flags=re.M)
                    assert n == 1, name
                write(path, text)
            return f
        controls = ("snooze", "standby", "knob", "knob_button")
        for name in controls:
            broken(f"inputs-no-{name}", f"config: inputs.{name} is missing", without_inputs(name))
            # No [inputs] table at all.
            broken(f"inputs-none-{name}", f"config: inputs.{name} is missing",
                   without_inputs(*controls))
        broken("inputs-empty", "config: inputs.snooze is missing",
               lambda t: (without_inputs(*controls)(t),
                          write(os.path.join(t, board_config), "\n[inputs]\n", "a")))
        # The image check reads the firmware sources: a text it no longer finds must not pass.
        for name, const, pattern in (
                ("manufacturer", "BRIDGE_MAIN", r"config\.manufacturer = .*\n"),
                ("product", "BRIDGE_MAIN", r"config\.product = .*\n"),
                ("usages", "BRIDGE_HID", r"pub const USAGE_.*\n")):
            source = getattr(image, const)
            with open(source) as f:
                text, n = re.subn(pattern, "", f.read())
            assert n, name
            copy = os.path.join(root, f"bridge-no-{name}.rs")
            write(copy, text)
            setattr(image, const, copy)
            broken(f"bridge-no-{name}",
                   "config: no USB strings or HID usages found in the bridge firmware", nothing)
            setattr(image, const, source)
        for name in ("HID", "HID_GENERIC", "USB_HID"):
            broken(f"inputs-no-{name}",
                   f"kernel: the controls are a USB HID device but CONFIG_{name} is not set", nothing,
                   kconfig=KCONFIG.replace(f"CONFIG_{name}=y\n", ""))
        broken("dts-bad-toml", "config: /etc/melosik/melosik.toml: Expected", sub("etc/melosik/melosik.toml", "[inputs.snooze]",
                                                 "[inputs.snooze"))

        def swap(opt, value):
            def f(args):
                i = args.index(opt)
                return args[:i] + args[i + 2:] if value is None else \
                    args[:i + 1] + [value] + args[i + 2:]
            return f
        missing = os.path.join(root, "missing")
        for opt in ("--dts", "--input-codes", "--kernel-config"):
            broken(f"unreadable{opt}", f"dts: {opt} {missing} is not readable", nothing,
                   args_edit=swap(opt, missing))
        broken("no-input-codes", "dts: --input-codes is missing, it is needed with --dts", nothing,
               args_edit=swap("--input-codes", None))
        rc, out = run_check(root, good, env_img, listing_of(good), flash,
                            args_edit=swap("--kernel-config", None))
        if rc != 0 or "image check: ok" not in out:
            print(f"FAILED: check without --kernel-config\n{out}")
            failures += 1
        for img in ("rootfs.img", "download.bin"):
            partial = os.path.join(root, f"no-{img}")
            shutil.copytree(flash, partial)
            os.remove(os.path.join(partial, img))
            rc, out = run_check(root, good, env_img, listing_of(good), partial)
            if rc == 0 or f"flash: {img} missing" not in out:
                print(f"FAILED: flash without {img}\n{out}")
                failures += 1
        big = os.path.join(root, "big-flash")
        shutil.copytree(flash, big)
        with open(os.path.join(big, "boot.img"), "wb") as f:
            f.truncate(33 * 1024 * 1024)
        rc, out = run_check(root, good, env_img, listing_of(good), big)
        if rc == 0 or "flash: boot.img is larger than partition boot" not in out:
            print(f"FAILED: oversized boot.img\n{out}")
            failures += 1
        failures += prepare_cases(root)
    print(f"image check fixtures: {'FAILED' if failures else 'ok'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
