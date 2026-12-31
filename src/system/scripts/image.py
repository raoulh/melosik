#!/usr/bin/env python3
"""Board image tools: U-Boot env image and partition offsets, and the host check of a built
rootfs.

usage: image.py env <env.txt> <outdir>
       image.py bootcmd <env.txt>        (a script for fw_setenv -s)
       image.py check --tree <dir> --env <env.img> [--listing <file>] [--flash <dir>]
                      [--config-ref <toml>] [--dts <dts> --input-codes <h>
                      [--kernel-config <.config>]]
                      [--busybox-fragment <file> --busybox-config <.config>]
                      [--busybox-tested <Dockerfile>]
"""
import argparse
import configparser
import fnmatch
import glob
import gzip
import hashlib
import os
import re
import struct
import sys
import zlib

# Two copies in the 32 KiB env partition (U-Boot ENV_SIZE and ENV_OFFSET_REDUND).
ENV_SIZE = 16 * 1024
ENV_COPIES = 2
SECTOR = 512
PARTS = ["env", "idblock", "uboot", "boot", "boot_b", "rootfs", "rootfs_b", "data"]
FLASH = {"env": "env.img", "idblock": "idblock.img", "uboot": "uboot.img", "boot": "boot.img",
         "rootfs": "rootfs.img"}
# Where a running system may write; everything else is the read-only squashfs.
WRITABLE = ("/data", "/tmp", "/run", "/dev", "/proc", "/sys")
# Runtime state that must be redirected out of the rootfs.
STATE = ["/etc/localtime", "/etc/timezone", "/etc/dropbear", "/root/.ssh", "/var/lib/seedrng",
         "/etc/resolv.conf", "/var/log", "/var/tmp", "/var/run"]
WATCHED = ["etc/init.d", "usr/libexec/melosik"]
# RAUC slot -> (partition, bootname); the boot partition follows its rootfs.
SLOTS = {"rootfs.0": ("rootfs", "A"), "rootfs.1": ("rootfs_b", "B"),
         "boot.0": ("boot", None), "boot.1": ("boot_b", None)}
BOOT_PART = {"A": ("boot", "rootfs"), "B": ("boot_b", "rootfs_b")}
COMPATIBLE = "melosik-pico-ultra-w"
# What RAUC's min-bundle-version compares; pre-release versions are not used.
SEMVER = re.compile(r"\d+\.\d+\.\d+(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?")
UNITS = {"": 1, "K": 1 << 10, "M": 1 << 20, "G": 1 << 30}


class Problems:
    def __init__(self):
        self.errors, self.warnings = [], []

    def error(self, msg):
        self.errors.append(msg)

    def warn(self, msg):
        self.warnings.append(msg)


def parse_env_txt(path):
    env, pending = {}, ""
    with open(path) as f:
        for line in f:
            line = line.rstrip("\n")
            if not pending and (not line.strip() or line.lstrip().startswith("#")):
                continue
            if line.endswith("\\"):
                pending += line[:-1].strip() + " "
                continue
            line, pending = pending + (line.strip() if pending else line), ""
            key, sep, value = line.partition("=")
            if not sep:
                raise ValueError(f"{path}: not key=value: {line}")
            env[key] = value
    if pending:
        raise ValueError(f"{path}: continuation at end of file")
    return env


def env_image(env):
    body = b"".join(f"{k}={v}".encode() + b"\0" for k, v in env.items()) + b"\0"
    if len(body) > ENV_SIZE - 4:
        raise ValueError(f"env does not fit in {ENV_SIZE // 1024}K")
    body = body.ljust(ENV_SIZE - 4, b"\0")
    return (struct.pack("<I", zlib.crc32(body)) + body) * ENV_COPIES


def read_env_image(data):
    if len(data) != ENV_SIZE * ENV_COPIES:
        raise ValueError(f"env image is {len(data)} bytes, not {ENV_SIZE * ENV_COPIES}")
    copies = [data[i * ENV_SIZE:(i + 1) * ENV_SIZE] for i in range(ENV_COPIES)]
    for i, copy in enumerate(copies):
        if zlib.crc32(copy[4:]) != struct.unpack("<I", copy[:4])[0]:
            raise ValueError(f"env image CRC mismatch in copy {i + 1}")
    if any(c != copies[0] for c in copies):
        raise ValueError("env image copies differ")
    body = copies[0][4:]
    env = {}
    for entry in body.split(b"\0\0", 1)[0].split(b"\0"):
        key, _, value = entry.decode().partition("=")
        env[key] = value
    return env


def parse_size(text):
    m = re.fullmatch(r"(\d+)([KMG]?)", text)
    if not m:
        raise ValueError(f"bad size {text!r}")
    return int(m.group(1)) * UNITS[m.group(2)]


def parse_parts(blkdevparts):
    """[(name, offset, size or None for the rest of the disk)] in bytes."""
    _, _, spec = blkdevparts.partition(":")
    parts, offset = [], 0
    for item in spec.split(","):
        m = re.fullmatch(r"(-|\w+)(?:@(\w+))?\((\w+)\)", item)
        if not m:
            raise ValueError(f"bad partition {item!r}")
        size = None if m.group(1) == "-" else parse_size(m.group(1))
        if m.group(2):
            offset = parse_size(m.group(2))
        parts.append((m.group(3), offset, size))
        if size is None:
            break
        offset += size
    return parts


def cmd_env(args):
    env = parse_env_txt(args.env_txt)
    parts = parse_parts(env["blkdevparts"])
    os.makedirs(args.outdir, exist_ok=True)
    with open(os.path.join(args.outdir, "env.img"), "wb") as f:
        f.write(env_image(env))
    with open(os.path.join(args.outdir, "partitions.txt"), "w") as f:
        f.write("# name start_sector sectors image\n")
        for name, off, size in parts:
            sectors = "-" if size is None else str(size // SECTOR)
            f.write(f"{name} {off // SECTOR} {sectors} {FLASH.get(name, '-')}\n")
    return 0


def cmd_bootcmd(args):
    print("bootcmd", parse_env_txt(args.env_txt)["bootcmd"])
    return 0


def check_env(env, p):
    try:
        parts = parse_parts(env.get("blkdevparts", ""))
    except ValueError as e:
        p.error(f"env: {e}")
        return []
    names = [n for n, _, _ in parts]
    if names != PARTS:
        p.error(f"env: partitions {names}, expected {PARTS}")
    if parts and parts[-1][2] is not None:
        p.error("env: the last partition must take the rest of the disk")
    end = 0
    for name, off, size in parts:
        if off < end:
            p.error(f"env: partition {name} overlaps the one before it")
        if off % SECTOR or (size or 0) % SECTOR:
            p.error(f"env: partition {name} not sector aligned")
        end = off + (size or 0)
    args = env.get("sys_bootargs", "").split()
    if "rootfs" in names:
        want = f"root=/dev/mmcblk0p{names.index('rootfs') + 1}"
        if want not in args:
            p.error(f"env: sys_bootargs must have {want}")
    for word in ("rootfstype=squashfs", "ro"):
        if word not in args:
            p.error(f"env: sys_bootargs must have {word}")
    if not panics(args):
        p.error("env: sys_bootargs must have panic=<seconds>")
    if env.get("BOOT_ORDER") != "A":
        p.error(f"env: BOOT_ORDER starts as {env.get('BOOT_ORDER')!r}, expected 'A': slot B is empty")
    check_bootcmd(env.get("bootcmd", ""), names, p)
    return parts


def check_bootcmd(cmd, names, p):
    """Each slot boots its own kernel with its own rootfs, after the counter is saved."""
    found = re.findall(r'setenv boot_part (\w+); setenv sys_bootargs "([^"]*)"', cmd)
    slots = {}
    for part, args in found:
        words = args.split()
        slot = next((w.split("=", 1)[1] for w in words if w.startswith("rauc.slot=")), None)
        root = next((w for w in words if w.startswith("root=")), None)
        if slot not in BOOT_PART:
            p.error(f"env: bootcmd boots {part} without rauc.slot=A or B")
            continue
        boot, rootfs = BOOT_PART[slot]
        want = f"root=/dev/mmcblk0p{names.index(rootfs) + 1}" if rootfs in names else None
        if part != boot or root != want:
            p.error(f"env: bootcmd slot {slot} boots {part} {root}, expected {boot} {want}")
        for word in ("rootfstype=squashfs", "ro"):
            if word not in words:
                p.error(f"env: bootcmd slot {slot} bootargs must have {word}")
        if not panics(words):
            p.error(f"env: bootcmd slot {slot} bootargs must have panic=<seconds>")
        slots[slot] = part
    if sorted(slots) != ["A", "B"]:
        p.error(f"env: bootcmd boots slots {sorted(slots)}, expected ['A', 'B']")
    save, boot = cmd.rfind("saveenv"), cmd.find("boot_fit")
    if save < 0 or boot < 0 or save > boot:
        p.error("env: bootcmd must saveenv before boot_fit")
    for var in ("BOOT_ORDER", "BOOT_A_LEFT", "BOOT_B_LEFT"):
        if var not in cmd:
            p.error(f"env: bootcmd does not use {var}")
    if 'for BOOT_SLOT in "${BOOT_ORDER}"; do' not in cmd:
        p.error("env: bootcmd must walk BOOT_ORDER")
    # A slot missing from BOOT_ORDER may be empty or half written: it never boots.
    for slot in BOOT_PART:
        take = (f'test "x${{BOOT_SLOT}}" = "x{slot}"; then setenv known 1; '
                f'if test -z "${{slot}}" && '
                f'test "${{BOOT_{slot}_LEFT}}" != 0 && test "${{BOOT_{slot}_LEFT}}" != 0x0; then '
                f'setexpr BOOT_{slot}_LEFT ${{BOOT_{slot}_LEFT}} - 1; setenv slot {slot};')
        if take not in cmd or cmd.count(f"setenv slot {slot}") != 1:
            p.error(f"env: bootcmd must take slot {slot} only from BOOT_ORDER, on its own counter")
    number = r"-(?:eq|ne|[gl][te])"
    if re.search(rf'BOOT_[AB]_LEFT\}}?"?\s+{number}\s|\s{number}\s+"?\$\{{?BOOT_[AB]_LEFT', cmd):
        p.error("env: bootcmd compares a try counter as a number: setexpr leaves 0x2, which "
                "test reads in base 10, so as 0")
    orders = set(re.findall(r"setenv BOOT_ORDER ([^;\s]+)", cmd))
    if orders != {"A"}:
        p.error(f"env: bootcmd may only reset BOOT_ORDER to A, not {sorted(orders - {'A'})}")


def panics(words):
    """panic=0 (the SDK kernel default) hangs on a panic instead of rebooting to the
    next try."""
    return any(re.fullmatch(r"panic=[1-9]\d*", w) for w in words)


def read_text(path):
    try:
        with open(path, errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def attempts(cmd):
    return set(re.findall(r"setenv BOOT_[AB]_LEFT (\d+)", cmd))


def check_rauc(tree, env, parts, p):
    path = os.path.join(tree, "etc/rauc/system.conf")
    if not os.path.isfile(path):
        p.error("rauc: /etc/rauc/system.conf missing")
        return
    conf = configparser.ConfigParser(interpolation=None)
    try:
        conf.read(path)
    except configparser.Error as e:
        p.error(f"rauc: system.conf: {e}")
        return
    get = lambda sec, key: conf.get(sec, key, fallback=None)
    if get("system", "compatible") != COMPATIBLE:
        p.error(f"rauc: compatible must be {COMPATIBLE}")
    if get("system", "bootloader") != "uboot":
        p.error("rauc: bootloader must be uboot")
    data = get("system", "data-directory") or ""
    if not data.startswith("/data/"):
        p.error("rauc: data-directory must be under /data")
    mount = get("system", "mountprefix") or ""
    # Not /data: a mount point left there would outlive a reboot.
    if not os.path.normpath(mount).startswith("/run/"):
        p.error(f"rauc: mountprefix {mount!r} must be under /run, the rootfs is read-only")
    tries = get("system", "boot-attempts")
    if attempts(env.get("bootcmd", "")) != {tries}:
        p.error(f"rauc: boot-attempts {tries} differs from the bootcmd reset value")
    # slot.sh reads a slot as confirmed when RAUC has set its counter back to boot-attempts,
    # written in hex.
    if not re.fullmatch(r"[1-9]", tries or "") or get("system", "boot-attempts-primary") != tries:
        p.error("rauc: boot-attempts and boot-attempts-primary must be one equal digit")
    version = read_text(os.path.join(tree, "etc/melosik/version")).strip()
    if not SEMVER.fullmatch(version):
        p.error(f"rauc: /etc/melosik/version {version!r} is not MAJOR.MINOR.PATCH[+build]")
    if get("system", "min-bundle-version") != version:
        p.error(f"rauc: min-bundle-version must be this system's version {version!r}")
    keyring = get("keyring", "path")
    if not keyring or not os.path.isfile(target_path(tree, keyring)):
        p.error(f"rauc: keyring {keyring} missing from the image")
    for sec in conf.sections():
        for key in conf[sec]:
            if "no-verify" in key or "allow-partial-chain" in key:
                p.error(f"rauc: [{sec}] {key} weakens verification")
    ca = get("streaming", "tls-ca")
    if not ca or not os.path.isfile(target_path(tree, ca)):
        p.error(f"rauc: streaming tls-ca {ca} missing from the image")
    if get("streaming", "sandbox-user") in (None, "root", "0"):
        p.error("rauc: streaming sandbox-user must not be root")
    names = [n for n, _, _ in parts]
    slots = {s[len("slot."):] for s in conf.sections() if s.startswith("slot.")}
    if slots != set(SLOTS):
        p.error(f"rauc: slots {sorted(slots)}, expected {sorted(SLOTS)}")
    for slot, (part, bootname) in SLOTS.items():
        sec = f"slot.{slot}"
        if sec not in conf:
            continue
        want = f"/dev/mmcblk0p{names.index(part) + 1}" if part in names else None
        if get(sec, "device") != want:
            p.error(f"rauc: {slot} device {get(sec, 'device')}, partition {part} is {want}")
        if bootname and get(sec, "bootname") != bootname:
            p.error(f"rauc: {slot} bootname must be {bootname}")
        if not bootname and get(sec, "parent") != f"rootfs.{slot[-1]}":
            p.error(f"rauc: {slot} parent must be rootfs.{slot[-1]}")


def check_rauc_kernel(tree, kconfig_text, p):
    """Mounting a verity bundle, streamed or not, and reading its squashfs."""
    if not os.path.isfile(os.path.join(tree, "etc/rauc/system.conf")):
        return
    options = dict(re.findall(r"^CONFIG_(\w+)=(\S+)", kconfig_text, re.M))
    # Built in: nothing in the image loads a module before rauc runs.
    for name in ("MD", "BLK_DEV_DM", "DM_VERITY", "BLK_DEV_LOOP", "BLK_DEV_NBD", "CRYPTO_SHA256",
                 "SQUASHFS_ZSTD"):
        if options.get(name) != "y":
            p.error(f"kernel: RAUC needs CONFIG_{name}=y")


def check_fw_env(tree, parts, p):
    """fw_setenv writes the first copy only: U-Boot falls back to the second on a torn write."""
    path = os.path.join(tree, "etc/fw_env.config")
    if not os.path.isfile(path):
        p.error("fw_env: /etc/fw_env.config missing")
        return
    with open(path) as f:
        lines = [l.split() for l in f if l.strip() and not l.lstrip().startswith("#")]
    env = next(((off, size) for n, off, size in parts if n == "env"), None)
    want = [["/dev/mmcblk0", hex(env[0]), hex(ENV_SIZE)]] if env else None
    if lines != want:
        p.error(f"fw_env: expected one entry {want}, got {lines}")


# A PEM header followed by a base64 body, encrypted or not: dropbear and GLib carry the bare
# header as a parsing constant, which is not a key. In DER, the start of a PKCS#8 RSA or EC key.
PRIVATE_KEY = [
    re.compile(rb"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----\r?\n(?:[A-Za-z-]+: [^\r\n]*\r?\n)*"
               rb"\r?\n?[A-Za-z0-9+/=\r\n]{64}"),
    re.compile(rb"\x02\x01\x00\x30\x0d\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x01\x05\x00\x04"),
    re.compile(rb"\x02\x01\x00\x30[\x10-\x20]\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06"),
]


def holds_private_key(path):
    with open(path, "rb") as f:
        data = f.read()
    return any(rx.search(data) for rx in PRIVATE_KEY)


def check_no_private_key(tree, p):
    for root, _, files in os.walk(tree):
        for name in files:
            path = os.path.join(root, name)
            if os.path.islink(path) or not os.path.isfile(path):
                continue
            if holds_private_key(path):
                p.error(f"keys: /{os.path.relpath(path, tree)} holds a private key")


def check_flash(flash, parts, p):
    sizes = {n: s for n, _, s in parts}
    for name, img in FLASH.items():
        path = os.path.join(flash, img)
        if not os.path.isfile(path):
            p.error(f"flash: {img} missing")
        elif sizes.get(name) is not None and os.path.getsize(path) > sizes[name]:
            p.error(f"flash: {img} is larger than partition {name}")
        elif name == "boot" and holds_private_key(path):
            p.error(f"keys: {img} holds a private key")
    if not os.path.isfile(os.path.join(flash, "download.bin")):
        p.error("flash: download.bin missing")


def resolve(tree, path, depth=0):
    """Absolute path inside the target once the tree's symlinks are followed."""
    parts = [x for x in path.split("/") if x]
    cur = "/"
    for i, part in enumerate(parts):
        nxt = os.path.join(cur, part)
        host = os.path.join(tree, nxt.lstrip("/"))
        if os.path.islink(host) and depth < 20:
            target = os.readlink(host)
            base = target if target.startswith("/") else os.path.join(cur, target)
            rest = "/".join(parts[i + 1:])
            return resolve(tree, os.path.normpath(os.path.join(base, rest)), depth + 1)
        cur = nxt
    return os.path.normpath(cur)


def target_path(tree, path):
    """Host path of a target path, its symlinks followed inside the tree, not on the host."""
    return os.path.join(tree, resolve(tree, path).lstrip("/"))


def writable(path):
    return any(path == w or path.startswith(w + "/") for w in WRITABLE)


def check_fstab(tree, parts, p):
    path = os.path.join(tree, "etc/fstab")
    if not os.path.isfile(path):
        p.error("fstab: /etc/fstab missing")
        return
    mounts = {}
    with open(path) as f:
        for line in f:
            fields = line.split()
            if len(fields) >= 4 and not fields[0].startswith("#"):
                mounts[fields[1]] = fields
    root = mounts.get("/")
    if not root or root[2] != "squashfs" or "ro" not in root[3].split(","):
        p.error("fstab: / must be squashfs ro")
    data = mounts.get("/data")
    names = [n for n, _, _ in parts]
    dev = f"/dev/mmcblk0p{names.index('data') + 1}" if "data" in names else None
    if not data or data[2] != "ext4" or "rw" not in data[3].split(",") or data[0] != dev:
        p.error(f"fstab: /data must be ext4 rw on {dev}")
    for mnt, fields in mounts.items():
        if fields[2] == "tmpfs" and "size=" not in fields[3]:
            p.error(f"fstab: tmpfs {mnt} has no size")
        # The read-only root cannot get it at boot, and mount then fails.
        if mnt.startswith("/") and not os.path.isdir(target_path(tree, mnt)):
            p.error(f"fstab: the mount point {mnt} is not a directory of the image")


def join_rules(text):
    """The rules of a file, joined as eudev does: a comment line never goes on, even ending in
    "\\", and nothing replaces the "\\" of a rule that goes on."""
    rule = None
    for line in text.split("\n"):
        if rule is None and line.lstrip().startswith("#"):
            continue
        rule = (rule or "") + line
        if line.endswith("\\"):
            rule = rule[:-1]
            continue
        if rule.strip():
            yield rule
        rule = None
    if rule:
        yield rule


def udev_rules(tree):
    """Rules udevd reads, as (file, rule): a file in /etc replaces the one of the same name in
    /lib, and a link to /dev/null leaves nothing of it."""
    files = {}
    for d in ("etc/udev/rules.d", "lib/udev/rules.d", "usr/lib/udev/rules.d"):
        full = os.path.join(tree, d)
        for name in os.listdir(full) if os.path.isdir(full) else []:
            if name.endswith(".rules"):
                files.setdefault(name, os.path.join(full, name))
    for name, path in sorted(files.items()):
        if os.path.islink(path):
            path = target_path(tree, "/" + os.path.relpath(path, tree))
        for rule in join_rules(read_text(path)):
            yield name, rule


def check_interfaces(tree, p):
    """The init scripts name the kernel's interfaces: a rule that renames one leaves them
    waiting for an interface that no longer exists."""
    used = set()
    for d in WATCHED:
        full = os.path.join(tree, d)
        for name in os.listdir(full) if os.path.isdir(full) else []:
            used |= set(re.findall(r"\b(?:eth|wlan)\d+\b", read_text(os.path.join(full, name))))
    if not used:
        p.error("udev: no interface name found in the init scripts, renaming rules not checked")
    for name, rule in udev_rules(tree):
        new = re.search(r'\bNAME\s*:?=\s*"([^"]*)"', rule)
        kernel = re.search(r'\bKERNEL\s*==\s*"([^"]*)"', rule)
        globs = kernel[1].split("|") if kernel else ["*"]
        hit = sorted(i for i in used if new and new[1] != i
                     and any(fnmatch.fnmatchcase(i, g) for g in globs))
        if hit:
            p.error(f"udev: {name} renames {', '.join(hit)}, named by the init scripts: {rule.strip()}")


def check_modprobe(tree, p):
    """The driver loads with a parameter it does not know, and only the kernel log says so: a
    misspelt line or a parameter gone from a new driver would leave Wi-Fi 6 on."""
    values = {}
    # udev reads the three folders, BusyBox modprobe the first one only.
    for folder in ("etc/modprobe.d", "usr/lib/modprobe.d", "lib/modprobe.d"):
        full = os.path.join(tree, folder)
        for name in sorted(os.listdir(full)) if os.path.isdir(full) else []:
            if not name.endswith(".conf"):
                continue
            for line in read_text(os.path.join(full, name)).splitlines():
                words = line.split("#")[0].split()
                if words[:1] == ["options"] and words[1:2] and words[1].replace("-", "_") == "aic8800_fdrv":
                    values.setdefault(folder, set()).update(
                        w[len("he_on="):] for w in words[2:] if w.startswith("he_on="))
    found = set().union(*values.values())
    if values.get("etc/modprobe.d") != {"0"} or found != {"0"}:
        p.error("modprobe: /etc/modprobe.d/*.conf must give aic8800_fdrv the option he_on=0 and no "
                f"other he_on (found: {', '.join(sorted(found)) or 'none'})")
    modules = glob.glob(os.path.join(tree, "lib/modules/**/aic8800_fdrv.ko"), recursive=True)
    known = []
    for path in modules:
        with open(path, "rb") as f:
            known.append(b"parmtype=he_on:" in f.read())
    if not known or not all(known):
        p.error("modprobe: no aic8800_fdrv.ko in /lib/modules that knows he_on")


WRITE_RE = [
    re.compile(r">>?\s*\"?([$/][\w./${}-]+)"),
    re.compile(r"\bmkdir\s+(?:-p\s+)?((?:\"?[$/][\w./${}-]+\"?\s*)+)"),
    re.compile(r"\bmkfifo\s+\"?([$/][\w./${}-]+)"),
    # Pid files; "sysctl -p" reads its argument.
    re.compile(r"^(?!.*\bsysctl\b).*\s-[pP]\s+\"?([$/][\w./${}-]+)"),
    # "rauc install" takes a bundle, it writes a slot.
    re.compile(r"(?<!rauc )\binstall\s+(?:-\w+\s+\S+\s+)*\S+\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\bln\s+-s\w*\s+\S+\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\btouch\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\b(?:cp|mv)\s+(?:-\w+\s+)*\S+\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\btee\s+(?:-a\s+)?\"?([$/][\w./${}-]+)"),
    re.compile(r"\bdd\b.*\bof=\"?([$/][\w./${}-]+)"),
    re.compile(r"\bsed\s+(?:-\w+\s+)*-i\S*\s+(?:'[^']*'|\"[^\"]*\"|\S+)\s+\"?([$/][\w./${}-]+)"),
]


def expand(word, variables, depth=0):
    """Shell variables of the script, ${NAME:-default} taken as its default (the board value)."""
    word = re.sub(r"\$\{[A-Z_]+:-([^}]*)\}", r"\1", word)
    if depth > 4:
        return word
    return re.sub(r"\$\{?([A-Z_]+)\}?", lambda v: expand(variables[v.group(1)], variables, depth + 1)
                  if v.group(1) in variables else "$", word)


def shell_variables(text):
    return dict(re.findall(r"^\s*([A-Z_]+)=\"?([^\s\"]+)\"?\s*$", text, re.M))


def write_targets(text):
    variables = shell_variables(text)
    targets = []
    for line in text.splitlines():
        code = line.split("#", 1)[0] if not line.lstrip().startswith("#!") else ""
        for rx in WRITE_RE:
            for m in rx.finditer(code):
                for word in m.group(1).replace('"', " ").split():
                    word = expand(word, variables)
                    if word.startswith("/"):
                        targets.append(word)
                    elif not word.startswith("$"):
                        continue
                    else:
                        targets.append(word)
    return targets


def check_writes(tree, p):
    for path in STATE:
        host = os.path.join(tree, path.lstrip("/"))
        if os.path.lexists(host) and not writable(resolve(tree, path)):
            p.error(f"writes: {path} resolves to {resolve(tree, path)}, inside the rootfs")
    for d in WATCHED:
        base = os.path.join(tree, d)
        if not os.path.isdir(base):
            continue
        for name in sorted(os.listdir(base)):
            path = os.path.join(base, name)
            if not os.path.isfile(path):
                continue
            with open(path, errors="replace") as f:
                text = f.read()
            for target in write_targets(text):
                if target.startswith("$"):
                    p.error(f"writes: /{d}/{name} writes to {target}, not resolved")
                elif not writable(resolve(tree, target)):
                    p.error(f"writes: /{d}/{name} writes to {target}, inside the rootfs")


def elf_needed(path):
    """(machine, [DT_NEEDED]) of a 32-bit little-endian ELF, from its program headers."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:4] != b"\x7fELF" or data[4] != 1 or data[5] != 1:
        raise ValueError("not a 32-bit little-endian ELF")
    machine = struct.unpack_from("<H", data, 18)[0]
    phoff, = struct.unpack_from("<I", data, 28)
    phentsize, phnum = struct.unpack_from("<HH", data, 42)
    loads, dyn = [], None
    for i in range(phnum):
        ptype, off, vaddr, _, filesz = struct.unpack_from("<IIIII", data, phoff + i * phentsize)
        if ptype == 1:
            loads.append((vaddr, off, filesz))
        elif ptype == 2:
            dyn = (off, filesz)
    if dyn is None:
        return machine, []

    def file_offset(addr):
        for vaddr, off, size in loads:
            if vaddr <= addr < vaddr + size:
                return off + addr - vaddr
        raise ValueError(f"address {addr:#x} outside the loaded segments")

    needed, strtab = [], None
    for i in range(dyn[1] // 8):
        tag, val = struct.unpack_from("<iI", data, dyn[0] + i * 8)
        if tag == 0:
            break
        if tag == 1:
            needed.append(val)
        elif tag == 5:
            strtab = file_offset(val)
    if needed and strtab is None:
        raise ValueError("DT_NEEDED without DT_STRTAB")
    names = [data[strtab + n:data.index(b"\0", strtab + n)].decode() for n in needed]
    return machine, names


def lib_exists(tree, lib):
    return any(os.path.exists(target_path(tree, f"{d}/{lib}")) for d in ("/lib", "/usr/lib"))


def check_app(tree, p):
    binary = target_path(tree, "/usr/bin/melosik")
    if not os.path.isfile(binary):
        p.error("app: /usr/bin/melosik missing")
        return
    try:
        machine, needed = elf_needed(binary)
    except (ValueError, struct.error, IndexError) as e:
        p.error(f"app: /usr/bin/melosik: unreadable ELF ({e})")
        return
    if machine != 40:
        p.error(f"app: /usr/bin/melosik is not an ARM binary (e_machine {machine})")
    if "libasound.so.2" not in needed:
        p.error("app: /usr/bin/melosik does not link libasound.so.2")
    for lib in needed + ["libasound.so.2"]:
        if not lib_exists(tree, lib):
            p.error(f"app: {lib} not in /lib or /usr/lib")


NOTICES = "/usr/share/doc/melosik/NOTICES.txt.gz"


BRIDGE_NOTICES = "/usr/share/doc/melosik/NOTICES-bridge-{}.txt.gz"
BOARD_TARGET = "armv7-unknown-linux-gnueabihf"


def check_notices(tree, p):
    for path, target in ((NOTICES, BOARD_TARGET), (BRIDGE_NOTICES.format("tool"), BOARD_TARGET),
                         (BRIDGE_NOTICES.format("firmware"), "thumbv6m-none-eabi")):
        try:
            with gzip.open(target_path(tree, path)) as f:
                text = f.read()
        except (OSError, EOFError, zlib.error) as e:
            p.error(f"notices: {path}: {e}")
            continue
        if b"\nCRATES\n" not in text or b"Text of: " not in text:
            p.error(f"notices: {path} holds no licence text")
        elif f"({target})".encode() not in text.split(b"\n", 1)[0]:
            p.error(f"notices: {path} is not for {target}")


LICENCES = "/usr/share/doc/melosik/LICENCES.txt.gz"
# Most of these have no file of their own in the tree: a lost row would show nowhere else.
LICENSED_ALWAYS = ("aic8800-driver", "aic8800-firmware", "buildroot", "linux", "melosik", "melosik-bridge",
                   "rockchip-rkbin", "rust-std", "u-boot")
# Packages of data only: the FILES section has no line for them.
LICENSED_DATA = (("/etc/ssl/certs/ca-certificates.crt", "ca-certificates"),
                 ("/usr/share/X11/xkb", "xkeyboard-config"), ("/usr/share/zoneinfo", "tzdata"))
NUMBERED_TEXT = re.compile(r"\n={78}\n\[(\d+)\] Text of: [^\n]+\n={78}\n(.*?)(?=\n={78}\n\[\d+\] Text of: |\Z)",
                           re.S)


def legal_rows(text, section):
    """The lines of one section of LICENCES.txt, up to its END."""
    _, found, rest = text.partition(f"\n{section}\n")
    rows, end, _ = f"\n{rest}".partition("\nEND\n")
    if not found or not end:
        raise ValueError(f"no {section} section")
    return rows.splitlines()[1:]


def needs_owner(rel, path):
    """The files whose licence the list must give: programs, libraries, modules, firmware."""
    if rel.endswith((".ko", ".uf2")) or rel.startswith("/lib/firmware/"):
        return True
    with open(path, "rb") as f:
        return f.read(4) == b"\x7fELF"


def check_legal(tree, p):
    """The licence list of the image, read without the script that wrote it."""
    try:
        with gzip.open(target_path(tree, LICENCES)) as f:
            text = f.read().decode()
        components, files = legal_rows(text, "COMPONENTS"), legal_rows(text, "FILES")
    except (OSError, EOFError, zlib.error, ValueError) as e:
        p.error(f"licences: {LICENCES}: {e}")
        return
    version = os.path.join(tree, "etc/melosik/version")
    if not os.path.isfile(version):
        p.error("licences: no /etc/melosik/version to compare the list with")
    elif f" {read_text(version).strip()}." not in text.split("\n", 1)[0]:
        p.error(f"licences: {LICENCES} is not the one of this image")
    texts = {number for number, body in NUMBERED_TEXT.findall(text) if body.strip()}
    known = set()
    for at, row in enumerate(components):
        if row.startswith("  note: "):
            continue
        fields = row.split(" | ")
        if len(fields) != 5:
            p.error(f"licences: unreadable line: {row}")
            continue
        who, licence, _, source, refs = (f.strip() for f in fields)
        known.add(who.split()[0] if who else "")
        noted = components[at + 1:at + 2] and components[at + 1].startswith("  note: ")
        if licence.lower() in ("", "unknown", "not saved"):
            p.error(f"licences: {who}: no licence")
        if not source:
            p.error(f"licences: {who}: no source")
        if refs == "no text":
            if not noted:
                p.error(f"licences: {who}: no text, and no note that says why")
            continue
        if not refs:
            p.error(f"licences: {who}: no licence text")
        for ref in refs.split():
            if ref.startswith("["):
                if ref.strip("[]") not in texts:
                    p.error(f"licences: {who}: text {ref} is missing or empty")
                continue
            try:
                with gzip.open(target_path(tree, f"{os.path.dirname(LICENCES)}/{ref}.gz")) as f:
                    if not f.read().strip():
                        p.error(f"licences: {who}: {ref}.gz is empty")
            except FileNotFoundError:
                p.error(f"licences: {who}: {ref}.gz is not in the image")
            except (OSError, EOFError, zlib.error) as e:
                p.error(f"licences: {who}: {ref}.gz: {e}")
    if not known:
        p.error(f"licences: {LICENCES} lists nothing")
    data = [name for path, name in LICENSED_DATA if os.path.lexists(target_path(tree, path))]
    for name in sorted({*LICENSED_ALWAYS, *data} - known):
        p.error(f"licences: {name} is not in the list")
    owners = {}
    for row in files:
        path, _, names = row.partition(" | ")
        owners[path] = {n.strip() for n in names.split(",") if n.strip()}
    for folder, _, names in os.walk(tree):
        for name in sorted(names):
            path = os.path.join(folder, name)
            rel = "/" + os.path.relpath(path, tree)
            if os.path.islink(path) or not os.path.isfile(path) or not needs_owner(rel, path):
                continue
            if rel not in owners:
                p.error(f"licences: {rel} is not in the list")
            elif not owners[rel] or not owners[rel] <= known:
                p.error(f"licences: {rel} belongs to no listed component")


BRIDGE_DIR = "/usr/lib/melosik/bridge"
BRIDGE_CONF = "/etc/melosik/bridge.conf"
BRIDGE_INIT = "/etc/init.d/S98bridge"
BRIDGE_TOOL = "/usr/bin/melosik-bridge"
BRIDGE_LEDS = ("grb", "rgb")
UF2_BLOCK = 512


def uf2_payload(data):
    """What a UF2 file writes to the flash, its blocks taken as contiguous."""
    if not data or len(data) % UF2_BLOCK:
        raise ValueError("not whole UF2 blocks")
    out = bytearray()
    for at in range(0, len(data), UF2_BLOCK):
        magic0, magic1, _, _, size = struct.unpack_from("<5I", data, at)
        if (magic0, magic1) != (0x0A324655, 0x9E5D5157) or size > 476:
            raise ValueError(f"no UF2 block at {at}")
        out += data[at + 32:at + 32 + size]
    return bytes(out)


def check_bridge_files(tree, p):
    """The tool of the board refuses the files of an image that do not agree: found here, before
    the image reaches a board."""
    version = script_text(tree, f"{BRIDGE_DIR}/version").strip()
    if not re.fullmatch(r"[0-9]+(\.[0-9]+){2}\+[0-9a-f]{12}", version):
        p.error(f"bridge: no version in {BRIDGE_DIR}/version")
        return
    sums = {name: digest for digest, name in
            re.findall(r"^([0-9a-f]{64})  (\S+)$", script_text(tree, f"{BRIDGE_DIR}/SHA256SUMS"), re.M)}
    for led in BRIDGE_LEDS:
        name = f"melosik-bridge-{led}.uf2"
        try:
            with open(target_path(tree, f"{BRIDGE_DIR}/{name}"), "rb") as f:
                data = f.read()
            payload = uf2_payload(data)
        except (OSError, ValueError) as e:
            p.error(f"bridge: {name}: {e}")
            continue
        if hashlib.sha256(data).hexdigest() != sums.get(name):
            p.error(f"bridge: {name} does not match its line of SHA256SUMS")
        if f"melosik-bridge-version={version}.{led}\0".encode() not in payload:
            p.error(f"bridge: {name} does not carry the version {version}.{led}")


def check_bridge(tree, p):
    check_bridge_files(tree, p)
    led = re.findall(r"^led=(.*)$", script_text(tree, BRIDGE_CONF), re.M)
    if len(led) != 1 or led[0] not in BRIDGE_LEDS:
        p.error(f"bridge: {BRIDGE_CONF} must set led to one of {', '.join(BRIDGE_LEDS)}")
    try:
        machine, needed = elf_needed(target_path(tree, BRIDGE_TOOL))
        if machine != 40:
            p.error(f"bridge: {BRIDGE_TOOL} is not an ARM binary (e_machine {machine})")
        for lib in needed:
            if not lib_exists(tree, lib):
                p.error(f"bridge: {lib} not in /lib or /usr/lib")
    except (OSError, ValueError, struct.error, IndexError) as e:
        p.error(f"bridge: {BRIDGE_TOOL}: unreadable ELF ({e})")
    init = script_text(tree, BRIDGE_INIT)
    if not init:
        p.error(f"bridge: {BRIDGE_INIT} missing")
        return
    limit = re.search(r"^LIMIT=(\d+)$", init, re.M)
    delay = re.search(r"^DELAY=(\d+)$", script_text(tree, CONFIRM_GUARD), re.M)
    if not (limit and delay) or not re.search(r'^\s*timeout -k \d+ "\$LIMIT" melosik-bridge update$', init, re.M):
        p.error(f"bridge: {BRIDGE_INIT} does not bound the update")
    elif int(limit[1]) * 3 > int(delay[1]):
        p.error(f"bridge: the update may take {limit[1]} s of the {delay[1]} s a new slot has to confirm")


SUPERVISE = "/usr/libexec/melosik/supervise"
CONFIRM_GUARD = "/usr/libexec/melosik/confirm-guard"
REBOOT = "/usr/libexec/melosik/reboot.sh"
APP_INIT = "/etc/init.d/S99melosik"


def oom_values(text):
    """What a script writes to its own oom_score_adj, in order."""
    return re.findall(r"^\s*echo\s+(-?\d+)\s*>\s*\"?(?:\$ROOT)?/proc/self/oom_score_adj\"?\s*$",
                      text, re.M)


def script_text(tree, path):
    path = target_path(tree, path)
    return read_text(path) if os.path.isfile(path) else ""


def check_supervisor_returns(tree, text, p):
    """init is the only one to start supervise again, and the stop only holds if both scripts
    name the same files."""
    lines = re.findall(rf"^[^#:\n]*:[^:\n]*:respawn:{SUPERVISE}[ \t]*$",
                       script_text(tree, "/etc/inittab"), re.M)
    if len(lines) != 1:
        p.error(f"supervise: {len(lines)} respawn lines in /etc/inittab, one expected")
    if oom_values(text)[:1] != ["-1000"]:
        p.error("supervise: oom_score_adj must be set to -1000")
    # Inherited by the app: the OOM killer would have nothing left to pick.
    if oom_values(text)[1:] != ["0"]:
        p.error("supervise: the app's oom_score_adj must be set back to 0")
    init = script_text(tree, APP_INIT)
    for name in ("PID", "STOPPED"):
        ours, theirs = (expand(f"${name}", shell_variables(t)) for t in (text, init))
        if ours != theirs or not ours.startswith("/run/"):
            p.error(f"supervise: {name} is {ours}, {theirs} in {APP_INIT}")


def check_forced_reboot(tree, feeder, p):
    """A reboot that a dead eMMC cannot hang: the feeding of the hardware watchdog stops first,
    which takes the daemon's own pid file."""
    text = script_text(tree, REBOOT)
    for user in (SUPERVISE, CONFIRM_GUARD):
        if not text or not re.search(r"^\. \S*/reboot\.sh\"?[ \t]*$", script_text(tree, user), re.M):
            p.error(f"reboot: {user} does not load {REBOOT}")
    read = re.search(r"^\s*read -r feeder [^\n]*<\"?([^\s\"]+)", text, re.M)
    pid = expand(read[1], {"ROOT": ""}) if read else None
    init = re.search(r"\s-S\b[^\n]*\s-p\s+\"?([^\s\"]+)", feeder)
    init = expand(init[1], shell_variables(feeder)) if init else None
    if pid is None or pid != init:
        p.error(f"reboot: {REBOOT} reads the watchdog's number in {pid}, written in {init}")


def check_supervise(tree, p):
    """Without the ready file, supervise kills every start of the app at its limit."""
    path = target_path(tree, SUPERVISE)
    if not os.path.isfile(path):
        p.error(f"supervise: {SUPERVISE} missing")
        return
    text = read_text(path)
    check_supervisor_returns(tree, text, p)
    # On the line that launches the app: another command may name the option too.
    option = re.search(r"^[ \t]*(?:exec[ \t]+)?\"?\$\{?APP\}?\"?[ \t][^#\n]*--ready-file[ =]\"?([^\s\"]+)", text, re.M)
    if not option:
        p.error("supervise: the app is started without --ready-file")
        return
    ready = expand(option.group(1), shell_variables(text))
    if not ready.startswith("/run/"):
        p.error(f"supervise: the ready file {ready} is not under /run")


def bin_exists(tree, name):
    return any(os.path.exists(target_path(tree, f"{d}/{name}"))
               for d in ("/bin", "/sbin", "/usr/bin", "/usr/sbin"))


# Run by the init and update scripts, and by RAUC's U-Boot backend.
TOOLS = ("fw_printenv", "fw_setenv", "timeout", "logger", "reboot", "sync",
         "start-stop-daemon", "pidof", "flock", "hwclock", "ip", "arping")


# The board checks of the sound card (docs/software/audio.md#on-board-validation); a misspelt
# Buildroot option is dropped without a word, so only their absence shows it.
AUDIO_TOOLS = ("aplay", "amixer", "speaker-test")


def check_tools(tree, p):
    for name in TOOLS + AUDIO_TOOLS:
        if not bin_exists(tree, name):
            p.error(f"tools: {name} missing from the image")


def output_card(cfg):
    m = re.search(r"\bCARD=([^,]+)", cfg.get("audio", {}).get("output", ""))
    return m[1] if m else None


BRIDGE = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))), "bridge")
BRIDGE_MAIN = os.path.join(BRIDGE, "firmware/src/main.rs")
BRIDGE_HID = os.path.join(BRIDGE, "core/src/hid.rs")


def bridge_ids():
    """(VID, PID) of the USB audio bridge, as the firmware declares them."""
    try:
        with open(BRIDGE_MAIN) as f:
            text = f.read()
    except OSError:
        return None
    vid = re.search(r"const USB_VID: u16 = 0x([0-9a-fA-F]+);", text)
    pid = re.search(r"const USB_PID: u16 = 0x([0-9a-fA-F]+);", text)
    if not (vid and pid):
        return None
    return int(vid[1], 16), int(pid[1], 16)


def rule_usb_ids(rule):
    vid = re.search(r'ATTRS\{idVendor\}=="([0-9a-fA-F]+)"', rule)
    pid = re.search(r'ATTRS\{idProduct\}=="([0-9a-fA-F]+)"', rule)
    return (int(vid[1], 16), int(pid[1], 16)) if vid and pid else None


def udev_card_ids(tree, ids_of_bridge):
    """Card ids the image's udev rules set: id -> "bridge" when a rule matches the bridge's
    VID:PID, "usb" when it matches another USB device, "other" otherwise."""
    rank = {"other": 0, "usb": 1, "bridge": 2}
    ids = {}
    for _, rule in udev_rules(tree):
        kind = "other"
        if "ATTRS{idVendor}" in rule:
            found = rule_usb_ids(rule)
            kind = "bridge" if found and found == ids_of_bridge else "usb"
        for card in re.findall(r'ATTR\{id\}="([^"]+)"', rule):
            if rank[kind] >= rank[ids.get(card, "other")]:
                ids[card] = kind
    return ids


def check_audio(tree, cfg, p):
    """A card named in audio.output must keep its id whatever the probe order: the card number
    of a USB sound card is not stable."""
    card = output_card(cfg)
    if not card:
        return
    ids = bridge_ids()
    if ids is None:
        p.error(f"audio: USB_VID and USB_PID not found in {BRIDGE_MAIN}")
    kind = udev_card_ids(tree, ids).get(card)
    if kind is None:
        p.error(f"audio: audio.output names card {card}: no udev rule sets that id")
    elif kind == "usb":
        p.error(f"audio: audio.output names card {card}: its udev rule does not match the "
                f"bridge's VID:PID")
    path = os.path.join(tree, "etc/asound.conf")
    if not os.path.isfile(path):
        p.error(f"audio: /etc/asound.conf missing, audio.output is card {card}")
        return
    found = re.findall(r"^\s*defaults\.(pcm|ctl)\.(!?)card\s+(\S+)", read_text(path), re.M)
    for key in ("pcm", "ctl"):
        if any(k == key and not bang for k, bang, _ in found):
            # alsa.conf already sets it to a number; a name is another type, refused without "!",
            # and alsa-lib then drops its whole configuration.
            p.error(f"audio: /etc/asound.conf sets defaults.{key}.card without the ! that replaces "
                    f"the number of alsa.conf")
            continue
        value = next((v for k, _, v in reversed(found) if k == key), None)
        if value is None:
            p.error(f"audio: /etc/asound.conf has no defaults.{key}.!card, audio.output is card {card}")
        elif value != card:
            p.error(f"audio: /etc/asound.conf defaults.{key}.!card is {value}, "
                    f"audio.output is card {card}")


def check_status_port(tree, cfg, p):
    """The number of a serial port follows the order they appear: the config must name the
    bridge's by a link of its own."""
    port = cfg.get("audio", {}).get("status_port")
    if not port:
        return
    ids = bridge_ids()
    links = [f"/dev/{link}" for _, rule in udev_rules(tree)
             if 'SUBSYSTEM=="tty"' in rule and ids and rule_usb_ids(rule) == ids
             for value in re.findall(r'SYMLINK\+?="([^"]+)"', rule) for link in value.split()]
    if port not in links:
        p.error(f"audio: audio.status_port = {port}: no udev rule links it to the bridge")


WATCHDOG_DEV = "/dev/watchdog0"
WATCHDOG_MAX = 30
# dw_wdt periods are 2^16..2^31 cycles of its clock (xin24m on the RV1106); the driver takes the
# first one whose whole seconds reach the request, so -T 23 already gives 44.7 s.
WATCHDOG_HZ = 24_000_000


def watchdog_period(request):
    tops = [(1 << (16 + i)) / WATCHDOG_HZ for i in range(16)]
    return next((t for t in tops if int(t) >= request), tops[-1])


def seconds(text):
    m = re.fullmatch(r"(\d+)(ms)?", text or "")
    return int(m[1]) // (1000 if m[2] else 1) if m else None


def check_backlight(tree, p):
    """The device tree starts the screen dark: only this script lights it before the app, and it
    must not wait behind S00data, which may spend minutes on /data."""
    d = os.path.join(tree, "etc/init.d")
    names = sorted(n for n in os.listdir(d) if n.startswith("S") and len(n) >= 3) \
        if os.path.isdir(d) else []
    lights = [n for n in names if re.search(r"^LIGHT=\S*/sys/class/backlight/",
                                            read_text(os.path.join(d, n)), re.M)]
    if not lights:
        p.error("backlight: no init script raises the backlight, the screen starts dark")
        return
    if not os.access(os.path.join(d, lights[0]), os.X_OK):
        p.error(f"backlight: /etc/init.d/{lights[0]} is not executable")
    if "S00data" in names and names.index(lights[0]) > names.index("S00data"):
        p.error(f"backlight: /etc/init.d/{lights[0]} runs after /etc/init.d/S00data")


def check_watchdog(tree, p):
    """The watchdog must be fed from the first init script on: S00data may spend minutes on
    /data, and a hang there is the one only a hardware reset gets out of."""
    d = os.path.join(tree, "etc/init.d")
    # rcS walks S??* in byte order (BusyBox has no locale support here).
    names = sorted(n for n in os.listdir(d) if n.startswith("S") and len(n) >= 3) \
        if os.path.isdir(d) else []
    feeder = None
    for name in names:
        for line in read_text(os.path.join(d, name)).splitlines():
            words = line.split()
            prog = [i for i, w in enumerate(words) if os.path.basename(w) == "watchdog"]
            if WATCHDOG_DEV in words and prog and feeder is None:
                feeder = (name, words, prog[0])
    if feeder is None:
        p.error(f"watchdog: no init script runs watchdog on {WATCHDOG_DEV}")
        return
    name, words, i = feeder
    if names[0] != name:
        p.error(f"watchdog: /etc/init.d/{name} runs after /etc/init.d/{names[0]}")
    prog = words[i]
    if not (prog.startswith("/") and os.path.exists(target_path(tree, prog))):
        p.error(f"watchdog: {prog} missing from the image")
    opts = dict(zip(words[i + 1:], words[i + 2:]))
    timeout = seconds(opts.get("-T", "60"))
    feed = seconds(opts["-t"]) if "-t" in opts else (timeout or 0) / 2
    if not timeout or not feed:
        p.error(f"watchdog: /etc/init.d/{name}: unreadable or null -T or -t")
        return
    period = watchdog_period(timeout)
    if period > WATCHDOG_MAX:
        p.error(f"watchdog: -T {timeout:g} gives a hardware period of {period:.1f} s, "
                f"above {WATCHDOG_MAX} s")
    if feed > timeout / 4:
        p.error(f"watchdog: fed every {feed:g} s, more than a quarter of -T {timeout:g}")
    text = read_text(os.path.join(d, name))
    # A TERM leaves the kernel feeding the device, so a stuck shutdown would never reset.
    if not re.search(r"start-stop-daemon\b[^\n]*\s-K\b[^\n]*\s-s\s+KILL\b", text):
        p.error(f"watchdog: /etc/init.d/{name} must stop the daemon with KILL")
    if oom_values(text) != ["-1000"]:
        p.error(f"watchdog: /etc/init.d/{name} must set oom_score_adj to -1000")
    check_forced_reboot(tree, text, p)


def check_config(tree, ref, p):
    import tomllib
    path = os.path.join(tree, "etc/melosik/melosik.toml")
    if not os.path.isfile(path):
        p.error("config: /etc/melosik/melosik.toml missing")
        return
    with open(path, "rb") as f:
        raw = f.read()
    if ref:
        with open(ref, "rb") as f:
            if f.read() != raw:
                p.error(f"config: /etc/melosik/melosik.toml differs from {ref}")
    try:
        cfg = tomllib.loads(raw.decode())
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as e:
        p.error(f"config: /etc/melosik/melosik.toml: {e}")
        return
    for key, value in cfg.get("paths", {}).items():
        if not writable(resolve(tree, value)):
            p.error(f"config: paths.{key} = {value} is inside the read-only rootfs")
    cmd = cfg.get("system", {}).get("healthy_command")
    if cmd and not cmd[0].startswith("/"):
        p.error(f"config: system.healthy_command runs {cmd[0]}, not an absolute path")
    elif cmd and not os.path.isfile(target_path(tree, cmd[0])):
        # With a RAUC system.conf the command is what confirms a slot: absent, no update ever sticks.
        msg = f"config: system.healthy_command runs {cmd[0]}, absent from the image"
        if os.path.isfile(os.path.join(tree, "etc/rauc/system.conf")):
            p.error(msg)
        else:
            p.warn(msg)
    check_clock_command(tree, cfg, p)
    check_audio(tree, cfg, p)
    check_status_port(tree, cfg, p)


def check_clock_command(tree, cfg, p):
    # The app takes a command that does not start for a device without time settings: they would be
    # missing from the screen, with only an error in the log.
    cmd = cfg.get("system", {}).get("clock_command")
    if not cmd:
        return
    path = target_path(tree, cmd[0])
    if not cmd[0].startswith("/"):
        p.error(f"config: system.clock_command runs {cmd[0]}, not an absolute path")
    elif not os.path.isfile(path):
        p.error(f"config: system.clock_command runs {cmd[0]}, absent from the image")
    elif not os.stat(path).st_mode & 0o100:
        p.error(f"config: system.clock_command runs {cmd[0]}, not executable")


class Node:
    def __init__(self, path):
        self.path, self.props, self.children = path, {}, {}

    @property
    def name(self):
        return self.path.rsplit("/", 1)[-1].split("@")[0]


PROP_RE = re.compile(r"^([^\s=]+)\s*(?:=\s*(.*))?;$")


def parse_dts(text):
    """The dtc -O dts layout: one node header, property or closing brace per line."""
    top = Node("")
    stack = [top]
    for line in text.splitlines():
        s = line.strip()
        if not s or s.startswith(("/dts-v1/", "/memreserve/")):
            continue
        if s == "};":
            if len(stack) == 1:
                raise ValueError("unbalanced braces")
            stack.pop()
        elif s.endswith("{"):
            name = s[:-1].strip()
            parent = stack[-1]
            path = "/" if name == "/" else parent.path.rstrip("/") + "/" + name
            stack.append(parent.children.setdefault(name, Node(path)))
        elif m := PROP_RE.match(s):
            stack[-1].props[m[1]] = m[2]
    if len(stack) != 1 or "/" not in top.children:
        raise ValueError("no root node or unbalanced braces")
    return top.children["/"]


def cells(value):
    return [int(x, 0) for group in re.findall(r"<([^>]*)>", value or "")
            for x in group.split()]


def strings(value):
    return [s for q in re.findall(r'"((?:[^"\\]|\\.)*)"', value or "") for s in q.split("\\0")]


def walk(node, enabled=True):
    on = enabled and strings(node.props.get("status", '"okay"'))[:1] in (["okay"], ["ok"])
    yield node, on
    for child in node.children.values():
        yield from walk(child, on)


def parse_codes(text):
    codes = {}
    for name, value in re.findall(r"#define\s+((?:KEY|BTN)_\w+)\s+(\w+)", text):
        codes[name] = int(value, 0) if value[0].isdigit() else codes.get(value)
    return codes


# Kernel options behind each compatible the board config relies on.
DRIVERS = {"ti,ina219": "SENSORS_INA2XX",
           "rohm,bh1750": "BH1750", "snps,dw-wdt": "DW_WATCHDOG",
           "simple-panel": "DRM_PANEL_SIMPLE", "pwm-backlight": "BACKLIGHT_PWM",
           "goodix,gt911": "TOUCHSCREEN_GOODIX"}


# What drivers/hid/hid-input.c makes of the usages of the bridge's report.
HID_EVDEV = {0x30: "KEY_POWER", 0x32: "KEY_SLEEP", 0xcd: "KEY_PLAYPAUSE", 0x37: "REL_DIAL"}


def bridge_controls():
    """(evdev name, codes and axes) of the bridge's HID device, as its firmware declares them."""
    main = read_text(BRIDGE_MAIN)
    names = [re.search(rf'config\.{k} = Some\("([^"]+)"\);', main)
             for k in ("manufacturer", "product")]
    usages = re.findall(r"^pub const USAGE_\w+: u8 = (0x[0-9a-f]+);", read_text(BRIDGE_HID), re.M)
    if not (all(names) and usages):
        return None, set()
    return " ".join(m[1] for m in names), {HID_EVDEV.get(int(u, 16)) for u in usages}


CONTROLS = ("snooze", "standby", "knob", "knob_button")


def check_inputs(inputs, codes, options, p):
    """The buttons and the encoder are wired to the bridge alone, which shows them as one HID
    device: no other input of the board carries them."""
    for key in CONTROLS:
        if key not in inputs:
            p.error(f"config: inputs.{key} is missing, the enclosure has this control")
    device, sent = bridge_controls()
    if device is None:
        p.error("config: no USB strings or HID usages found in the bridge firmware")
        return
    for key, inp in inputs.items():
        if inp.get("source") != "evdev" or inp.get("device_name") != device:
            p.error(f"config: inputs.{key} does not read the bridge, the evdev device {device}")
            continue
        for want in (inp[k] for k in ("code", "axis") if k in inp):
            if want.startswith(("KEY_", "BTN_")) and codes.get(want) is None:
                p.error(f"config: inputs.{key}: unknown code {want}")
            elif want not in sent:
                p.error(f"config: inputs.{key}: the bridge never sends {want}")
    for opt in ("HID", "HID_GENERIC", "USB_HID"):
        if options is not None and options.get(opt) not in ("y", "m"):
            p.error(f"kernel: the controls are a USB HID device but CONFIG_{opt} is not set")


def check_dts(text, codes_text, kconfig_text, tree, p):
    import tomllib
    try:
        root = parse_dts(text)
    except ValueError as e:
        p.error(f"dts: {e}")
        return
    try:
        with open(os.path.join(tree, "etc/melosik/melosik.toml"), "rb") as f:
            cfg = tomllib.load(f)
    except (OSError, tomllib.TOMLDecodeError):
        # check_config reports both.
        return
    codes = parse_codes(codes_text)
    nodes = list(walk(root))
    enabled = [n for n, on in nodes if on]
    by_phandle = {c[0]: n for n, _ in nodes if (c := cells(n.props.get("phandle")))}
    by_path = {n.path: (n, on) for n, on in nodes}
    compat = lambda n: strings(n.props.get("compatible"))
    if not any("snps,dw-wdt" in compat(n) for n in enabled):
        p.error("dts: no enabled snps,dw-wdt watchdog node")

    # pwm-backlight stays off at probe when its node has a phandle, which dtc -@ gives to every
    # labelled node: only the panel driver then turns it on.
    panels = [n for n in enabled if "simple-panel" in compat(n)]
    if not panels:
        p.error("dts: no enabled simple-panel node")
    for n in panels:
        ph = cells(n.props.get("backlight"))[:1]
        light = by_phandle.get(ph[0]) if ph else None
        if light is None:
            p.error(f"dts: {n.path} names no backlight, the screen stays dark")
        elif not by_path[light.path][1] or "pwm-backlight" not in compat(light):
            p.error(f"dts: {n.path} names {light.path}, which is not an enabled pwm-backlight node")
        elif cells(light.props.get("default-brightness-level")) != [0]:
            p.error(f"dts: {light.path} starts lit: default-brightness-level is not 0")

    for n in enabled:
        if "goodix,gt911" in compat(n):
            check_gt911(n, p)

    for n in enabled:
        # No ADC input is wired: a floating one sends presses by itself.
        if "adc-keys" in compat(n):
            p.error(f"dts: {n.path} reads keys on an ADC input that is not wired")

    sensors = {}
    for n in enabled:
        for c in compat(n):
            sensors.setdefault(c.split(",")[-1], []).append(n)
    hwmon = cfg.get("battery", {}).get("hwmon_name")
    if hwmon:
        found = sensors.get(hwmon, [])
        if not found:
            p.error(f"dts: battery.hwmon_name = {hwmon}: no enabled node with that compatible")
        for n in found:
            if hwmon.startswith("ina2") and "shunt-resistor" not in n.props:
                p.error(f"dts: {n.path} has no shunt-resistor, the driver would assume one")
    light = cfg.get("light_sensor", {}).get("path")
    if light and not light.startswith("/sys/"):
        names = udev_links(tree).get(light)
        if not names:
            p.error(f"dts: light_sensor.path = {light}: no udev rule creates it")
        for name in names or []:
            if name not in sensors:
                p.error(f"dts: udev links {light} to {name}, no enabled node with that compatible")

    for n in enabled:
        if n.name == "i2c" and any(c.endswith("-i2c") for c in compat(n)):
            seen = {}
            for child in n.children.values():
                reg = cells(child.props.get("reg"))[:1]
                if reg and by_path[child.path][1]:
                    if reg[0] in seen:
                        p.error(f"dts: {child.path} and {seen[reg[0]]} share I2C address {reg[0]:#x}")
                    seen[reg[0]] = child.path

    options = dict(re.findall(r"^CONFIG_(\w+)=(\S+)", kconfig_text or "", re.M))
    check_inputs(cfg.get("inputs", {}), codes, options if kconfig_text is not None else None, p)
    card = output_card(cfg)
    kind = udev_card_ids(tree, bridge_ids()).get(card)
    if kind in ("bridge", "usb"):
        # No ID pin or role switch on this port: otg would never take the host role.
        if not any("snps,dwc3" in compat(n)
                   and strings(n.props.get("dr_mode"))[:1] == ["host"] for n in enabled):
            p.error(f"dts: audio.output is the USB card {card}, no enabled snps,dwc3 node in host mode")
        if kconfig_text is not None and options.get("SND_USB_AUDIO") not in ("y", "m"):
            p.error(f"kernel: audio.output is the USB card {card} but CONFIG_SND_USB_AUDIO is not set")
        if kind == "bridge" and kconfig_text is not None and options.get("USB_ACM") not in ("y", "m"):
            p.error("kernel: the bridge's diagnostics port has no driver, CONFIG_USB_ACM is not set")

    if kconfig_text is not None:
        # A default card is opened through dmix, which takes its clock from the PCM timer.
        asound = read_text(os.path.join(tree, "etc/asound.conf"))
        if (re.search(r"^\s*defaults\.pcm\.!?card\s", asound, re.M)
                and options.get("SND_PCM_TIMER") != "y"):
            p.error("kernel: /etc/asound.conf names a default card, opened through dmix, but "
                    "CONFIG_SND_PCM_TIMER is not set")
        for n in enabled:
            for c in compat(n):
                opt = DRIVERS.get(c)
                if opt and options.get(opt) not in ("y", "m"):
                    p.error(f"kernel: {n.path} is {c} but CONFIG_{opt} is not set")


def check_gt911(node, p):
    """The driver resets the chip into its I2C address only with both lines, and drives them by
    logical value: an active-low one inverts the sequence."""
    lines = {name: cells(node.props.get(f"{name}-gpios")) for name in ("irq", "reset")}
    for name, line in lines.items():
        if f"{name}-gpios" not in node.props:
            p.error(f"dts: {node.path} has no {name}-gpios, the touch address is left to chance")
        elif len(line) != 3:
            p.error(f"dts: {node.path} has no usable {name}-gpios")
        elif line[2] & 1:
            p.error(f"dts: {node.path} {name}-gpios is active low, the driver would invert it")
    irq = cells(node.props.get("interrupt-parent"))[:1] + cells(node.props.get("interrupts"))[:1]
    if len(lines["irq"]) == 3 and lines["irq"][:2] != irq:
        p.error(f"dts: {node.path} irq-gpios is not the pin of its interrupt")
    if len(lines["irq"]) == len(lines["reset"]) == 3 and lines["irq"][:2] == lines["reset"][:2]:
        p.error(f"dts: {node.path} reset-gpios is the pin of irq-gpios")
    if cells(node.props.get("reg"))[:1] not in ([0x14], [0x5d]):
        p.error(f"dts: {node.path} reg is neither 0x14 nor 0x5d, the chip answers at no other")


def udev_links(tree):
    """Links made by the image's udev rules: path -> IIO device names they follow."""
    links = {}
    for _, rule in udev_rules(tree):
        m = re.search(r'ATTR\{name\}=="([^"]+)"', rule)
        for target in re.findall(r"\bln -sfn? \S+ (/\S+?)\"", rule):
            if m:
                links.setdefault(target, []).append(m[1])
    return links


LIST_RE = re.compile(r"^([-dlcbps])([-rwxsStT]{9})\s+(\d+)/(\d+)\s+.*?squashfs-root(/\S*)?")
EXECUTABLES = ("/usr/bin/melosik", BRIDGE_TOOL, BRIDGE_INIT, SUPERVISE, "/usr/libexec/melosik/ntp-rtc",
               "/usr/libexec/melosik/update", "/usr/libexec/melosik/migrate-data",
               "/usr/libexec/melosik/confirm-guard", "/usr/libexec/melosik/wifi-dhcp",
               "/usr/libexec/melosik/wifi-supervise", "/usr/libexec/melosik/clock",
               "/usr/libexec/melosik/cable-watch", "/usr/libexec/melosik/log-keep")


# Buildroot's device table gives the web root to www-data; read-only, nothing runs as it.
OTHER_OWNERS = {"/var/www"}


def check_listing(listing, p):
    seen = {}
    with open(listing) as f:
        for line in f:
            m = LIST_RE.match(line)
            if not m:
                continue
            kind, mode, uid, gid, path = m.groups()
            path = path or "/"
            seen[path] = mode
            if (uid, gid) != ("0", "0") and path not in OTHER_OWNERS:
                p.error(f"listing: {path} owned by {uid}/{gid}, not root")
            if kind != "l" and mode[7] == "w" and not (kind == "d" and mode[8] in "tT"):
                p.error(f"listing: {path} is world-writable")
    for path, mode in seen.items():
        if (path in EXECUTABLES or path.startswith("/etc/init.d/S")) and mode[2] not in "xs":
            p.error(f"listing: {path} is not executable")
    for path in EXECUTABLES:
        if path not in seen:
            p.error(f"listing: {path} missing")


def check_busybox(fragment, built, p):
    """Every fragment line must survive Kconfig: it drops an option whose dependency is off."""
    texts = []
    for opt, path in (("--busybox-fragment", fragment), ("--busybox-config", built)):
        try:
            with open(path) as f:
                texts.append(f.read())
        except (OSError, TypeError):
            p.error(f"busybox: {opt} {path} is not readable (rebuild with bin/build --target image)")
            return
    have = set(texts[1].splitlines())
    for line in texts[0].splitlines():
        line = line.strip()
        # "# CONFIG_X is not set" lines count too; other comments do not.
        if line.startswith("#") and not (line.startswith("# CONFIG_") and line.endswith(" is not set")):
            continue
        if line and line not in have:
            p.error(f"busybox: {line} is in the fragment but not in the built .config")


def check_busybox_tested(tree, dockerfile, p):
    """The scripts are tested under the BusyBox built by the test container: the image must
    carry the same version."""
    try:
        with open(target_path(tree, "/bin/busybox"), "rb") as f:
            built = re.search(rb"BusyBox v(\d+(?:\.\d+)+)", f.read())
    except OSError:
        p.error("busybox: /bin/busybox missing")
        return
    tested = re.search(r"^ARG BUSYBOX_VERSION=(\S+)", read_text(dockerfile), re.M)
    if not tested:
        p.error(f"busybox: no BUSYBOX_VERSION in {dockerfile}")
    elif not built:
        p.error("busybox: no version in /bin/busybox")
    elif built[1].decode() != tested[1]:
        p.error(f"busybox: the image has {built[1].decode()}, the scripts are tested under {tested[1]}")


def cmd_check(args):
    p = Problems()
    try:
        with open(args.env, "rb") as f:
            env = read_env_image(f.read())
    except (OSError, ValueError) as e:
        p.error(f"env: {e}")
        env = {}
    parts = check_env(env, p) if env else []
    check_rauc(args.tree, env, parts, p)
    check_fw_env(args.tree, parts, p)
    check_no_private_key(args.tree, p)
    if args.flash:
        check_flash(args.flash, parts, p)
    check_fstab(args.tree, parts, p)
    check_interfaces(args.tree, p)
    check_modprobe(args.tree, p)
    check_writes(args.tree, p)
    check_app(args.tree, p)
    check_notices(args.tree, p)
    check_legal(args.tree, p)
    check_bridge(args.tree, p)
    check_supervise(args.tree, p)
    check_tools(args.tree, p)
    check_watchdog(args.tree, p)
    check_backlight(args.tree, p)
    check_config(args.tree, args.config_ref, p)
    if args.listing:
        check_listing(args.listing, p)
    if args.busybox_fragment or args.busybox_config:
        check_busybox(args.busybox_fragment, args.busybox_config, p)
    if args.busybox_tested:
        check_busybox_tested(args.tree, args.busybox_tested, p)
    if args.dts:
        texts = []
        for opt, path in (("--dts", args.dts), ("--input-codes", args.input_codes),
                          ("--kernel-config", args.kernel_config)):
            try:
                with open(path) as f:
                    texts.append(f.read())
            except (OSError, TypeError):
                texts.append(None)
                if path is None and opt != "--kernel-config":
                    p.error(f"dts: {opt} is missing, it is needed with --dts")
                elif path is not None:
                    p.error(f"dts: {opt} {path} is not readable (rebuild with bin/build --target image)")
        if texts[2] is not None:
            check_rauc_kernel(args.tree, texts[2], p)
        if texts[0] is not None and texts[1] is not None:
            check_dts(*texts, args.tree, p)
    for w in p.warnings:
        print(f"WARNING: {w}")
    for e in p.errors:
        print(f"FAILED: {e}")
    if not p.errors:
        print("image check: ok")
    return 1 if p.errors else 0


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    e = sub.add_parser("env")
    e.add_argument("env_txt")
    e.add_argument("outdir")
    b = sub.add_parser("bootcmd")
    b.add_argument("env_txt")
    c = sub.add_parser("check")
    c.add_argument("--tree", required=True)
    c.add_argument("--env", required=True)
    c.add_argument("--listing")
    c.add_argument("--flash")
    c.add_argument("--config-ref")
    c.add_argument("--dts", help="the board DTB decompiled by dtc")
    c.add_argument("--input-codes", help="the kernel's input-event-codes.h")
    c.add_argument("--kernel-config")
    c.add_argument("--busybox-fragment")
    c.add_argument("--busybox-config", help="the .config of the built BusyBox")
    c.add_argument("--busybox-tested", help="the Dockerfile whose BusyBox runs the script tests")
    args = ap.parse_args(argv)
    return {"env": cmd_env, "bootcmd": cmd_bootcmd, "check": cmd_check}[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())
