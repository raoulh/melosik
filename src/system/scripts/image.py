#!/usr/bin/env python3
"""Board image tools: U-Boot env image and partition offsets, and the host check of a built
rootfs.

usage: image.py env <env.txt> <outdir>
       image.py check --tree <dir> --env <env.img> [--listing <file>] [--flash <dir>]
                      [--config-ref <toml>]
"""
import argparse
import os
import re
import struct
import sys
import zlib

ENV_SIZE = 32 * 1024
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
UNITS = {"": 1, "K": 1 << 10, "M": 1 << 20, "G": 1 << 30}


class Problems:
    def __init__(self):
        self.errors, self.warnings = [], []

    def error(self, msg):
        self.errors.append(msg)

    def warn(self, msg):
        self.warnings.append(msg)


def parse_env_txt(path):
    env = {}
    with open(path) as f:
        for line in f:
            line = line.rstrip("\n")
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            key, sep, value = line.partition("=")
            if not sep:
                raise ValueError(f"{path}: not key=value: {line}")
            env[key] = value
    return env


def env_image(env):
    body = b"".join(f"{k}={v}".encode() + b"\0" for k, v in env.items()) + b"\0"
    if len(body) > ENV_SIZE - 4:
        raise ValueError("env does not fit in 32K")
    body = body.ljust(ENV_SIZE - 4, b"\0")
    return struct.pack("<I", zlib.crc32(body)) + body


def read_env_image(data):
    if len(data) != ENV_SIZE:
        raise ValueError(f"env image is {len(data)} bytes, not {ENV_SIZE}")
    crc, body = struct.unpack("<I", data[:4])[0], data[4:]
    if zlib.crc32(body) != crc:
        raise ValueError("env image CRC mismatch")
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
    return parts


def check_flash(flash, parts, p):
    sizes = {n: s for n, _, s in parts}
    for name, img in FLASH.items():
        path = os.path.join(flash, img)
        if not os.path.isfile(path):
            p.error(f"flash: {img} missing")
        elif sizes.get(name) is not None and os.path.getsize(path) > sizes[name]:
            p.error(f"flash: {img} is larger than partition {name}")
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
    re.compile(r"\binstall\s+(?:-\w+\s+\S+\s+)*\S+\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\bln\s+-s\w*\s+\S+\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\btouch\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\b(?:cp|mv)\s+(?:-\w+\s+)*\S+\s+\"?([$/][\w./${}-]+)"),
    re.compile(r"\btee\s+(?:-a\s+)?\"?([$/][\w./${}-]+)"),
    re.compile(r"\bdd\b.*\bof=\"?([$/][\w./${}-]+)"),
    re.compile(r"\bsed\s+(?:-\w+\s+)*-i\S*\s+(?:'[^']*'|\"[^\"]*\"|\S+)\s+\"?([$/][\w./${}-]+)"),
]


def write_targets(text):
    variables = dict(re.findall(r"^\s*([A-Z_]+)=\"?([^\s\"]+)\"?\s*$", text, re.M))
    targets = []
    for line in text.splitlines():
        code = line.split("#", 1)[0] if not line.lstrip().startswith("#!") else ""
        for rx in WRITE_RE:
            for m in rx.finditer(code):
                for word in m.group(1).replace('"', " ").split():
                    word = re.sub(r"\$\{?([A-Z_]+)\}?", lambda v: variables.get(v.group(1), "$"), word)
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
EXECUTABLES = ("/usr/bin/melosik", "/usr/libexec/melosik/supervise")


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
    if args.flash:
        check_flash(args.flash, parts, p)
    check_fstab(args.tree, parts, p)
    check_writes(args.tree, p)
    check_app(args.tree, p)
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
