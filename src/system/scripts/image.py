#!/usr/bin/env python3
"""Board image tools: U-Boot env image and partition offsets, and the host check of a built
rootfs.

usage: image.py env <env.txt> <outdir>
       image.py check --tree <dir> --env <env.img> [--listing <file>] [--flash <dir>]
                      [--config-ref <toml>]
"""
import argparse
import configparser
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
                f'if test -z "${{slot}}" && test ${{BOOT_{slot}_LEFT}} -gt 0; then '
                f'setexpr BOOT_{slot}_LEFT ${{BOOT_{slot}_LEFT}} - 1; setenv slot {slot};')
        if take not in cmd or cmd.count(f"setenv slot {slot}") != 1:
            p.error(f"env: bootcmd must take slot {slot} only from BOOT_ORDER, on its own counter")
    orders = set(re.findall(r"setenv BOOT_ORDER ([^;\s]+)", cmd))
    if orders != {"A"}:
        p.error(f"env: bootcmd may only reset BOOT_ORDER to A, not {sorted(orders - {'A'})}")


def panics(words):
    """panic=0 (the SDK kernel default) hangs on a panic instead of rebooting to the
    next try."""
    return any(re.fullmatch(r"panic=[1-9]\d*", w) for w in words)


def read_text(path):
    try:
        with open(path) as f:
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


def write_targets(text):
    variables = dict(re.findall(r"^\s*([A-Z_]+)=\"?([^\s\"]+)\"?\s*$", text, re.M))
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
        if not any(os.path.exists(target_path(tree, f"{d}/{lib}")) for d in ("/lib", "/usr/lib")):
            p.error(f"app: {lib} not in /lib or /usr/lib")


def bin_exists(tree, name):
    return any(os.path.exists(target_path(tree, f"{d}/{name}"))
               for d in ("/bin", "/sbin", "/usr/bin", "/usr/sbin"))


# Run by the update scripts and by RAUC's U-Boot backend.
TOOLS = ("fw_printenv", "fw_setenv", "timeout", "logger", "reboot", "sync",
         "start-stop-daemon")


def check_tools(tree, p):
    for name in TOOLS:
        if not bin_exists(tree, name):
            p.error(f"tools: {name} missing from the image")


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
    cfg = tomllib.loads(raw.decode())
    for key, value in cfg.get("paths", {}).items():
        if not writable(resolve(tree, value)):
            p.error(f"config: paths.{key} = {value} is inside the read-only rootfs")
    cmd = cfg.get("system", {}).get("healthy_command")
    if cmd and not bin_exists(tree, cmd[0]):
        p.warn(f"config: system.healthy_command runs {cmd[0]}, absent from the image")


LIST_RE = re.compile(r"^([-dlcbps])([-rwxsStT]{9})\s+(\d+)/(\d+)\s+.*?squashfs-root(/\S*)?")
EXECUTABLES = ("/usr/bin/melosik", "/usr/libexec/melosik/supervise", "/usr/libexec/melosik/update",
               "/usr/libexec/melosik/migrate-data", "/usr/libexec/melosik/confirm-guard")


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
    check_writes(args.tree, p)
    check_app(args.tree, p)
    check_tools(args.tree, p)
    check_config(args.tree, args.config_ref, p)
    if args.listing:
        check_listing(args.listing, p)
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
    c = sub.add_parser("check")
    c.add_argument("--tree", required=True)
    c.add_argument("--env", required=True)
    c.add_argument("--listing")
    c.add_argument("--flash")
    c.add_argument("--config-ref")
    args = ap.parse_args(argv)
    return cmd_env(args) if args.cmd == "env" else cmd_check(args)


if __name__ == "__main__":
    sys.exit(main())
