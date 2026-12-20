#!/usr/bin/env python3
"""Board image tools: U-Boot env image and partition offsets, and the host check of a built
rootfs.

usage: image.py env <env.txt> <outdir>
       image.py check --tree <dir> --env <env.img> [--listing <file>] [--flash <dir>]
                      [--config-ref <toml>] [--dts <dts> --input-codes <h>
                      [--kernel-config <.config>]]
                      [--busybox-fragment <file> --busybox-config <.config>]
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
    try:
        cfg = tomllib.loads(raw.decode())
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as e:
        p.error(f"config: /etc/melosik/melosik.toml: {e}")
        return
    for key, value in cfg.get("paths", {}).items():
        if not writable(resolve(tree, value)):
            p.error(f"config: paths.{key} = {value} is inside the read-only rootfs")
    cmd = cfg.get("system", {}).get("healthy_command")
    if cmd and not bin_exists(tree, cmd[0]):
        p.warn(f"config: system.healthy_command runs {cmd[0]}, absent from the image")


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


KEY_DRIVERS = ("adc-keys", "gpio-keys", "gpio-keys-polled", "rotary-encoder")
# Kernel options behind each compatible the board config relies on.
DRIVERS = {"adc-keys": "KEYBOARD_ADC", "gpio-keys": "KEYBOARD_GPIO",
           "gpio-keys-polled": "KEYBOARD_GPIO_POLLED",
           "rotary-encoder": "INPUT_GPIO_ROTARY_ENCODER", "ti,ina219": "SENSORS_INA2XX",
           "rohm,bh1750": "BH1750"}


def evdev_name(node):
    # adc-keys and rotary-encoder take the platform device name, which is the node name here.
    label = strings(node.props.get("label"))
    if {"gpio-keys", "gpio-keys-polled"} & set(strings(node.props.get("compatible"))) and label:
        return label[0]
    return node.name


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

    channels = {}
    for n in enabled:
        if "adc-keys" in compat(n):
            ch = tuple(cells(n.props.get("io-channels")))
            if ch in channels:
                p.error(f"dts: {n.path} and {channels[ch]} read the same ADC channel")
            channels[ch] = n.path
            adc = by_phandle.get(ch[0]) if ch else None
            if adc is None or not by_path[adc.path][1]:
                p.error(f"dts: {n.path} reads an ADC that is missing or disabled")
            check_ladder(n, codes.get("KEY_POWER"), p)

    inputs = cfg.get("inputs", {})
    for key, inp in inputs.items():
        if inp.get("source") == "evdev" and "device_name" in inp:
            check_evdev(key, inp, enabled, codes, p)
        elif inp.get("source") == "gpio" and "chip" in inp:
            check_gpio(key, inp, root, nodes, by_phandle, by_path, p)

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

    if kconfig_text is not None:
        options = dict(re.findall(r"^CONFIG_(\w+)=(\S+)", kconfig_text, re.M))
        for n in enabled:
            for c in compat(n):
                opt = DRIVERS.get(c)
                if opt and options.get(opt) not in ("y", "m"):
                    p.error(f"kernel: {n.path} is {c} but CONFIG_{opt} is not set")


def check_ladder(node, power, p):
    """adc-keys reports the key whose threshold is nearest each sample, without debounce: a
    sample taken while the level moves to a far key reads as the keys in between, so KEY_POWER
    must be the farthest from rest."""
    rest = cells(node.props.get("keyup-threshold-microvolt"))
    keys = [(cells(c.props.get("press-threshold-microvolt")), cells(c.props.get("linux,code")), c)
            for c in node.children.values()]
    if not rest:
        p.error(f"dts: {node.path} has no keyup-threshold-microvolt")
        return
    seen = {}
    for level, _, c in keys:
        if not level:
            p.error(f"dts: {c.path} has no press-threshold-microvolt")
        if level and level[0] >= rest[0]:
            p.error(f"dts: {c.path} threshold is not below the rest level")
        if level and level[0] in seen:
            p.error(f"dts: {c.path} and {seen[level[0]]} share a threshold")
        if level:
            seen[level[0]] = c.path
    far = min((level[0] for level, _, _ in keys if level), default=None)
    for level, code, c in keys:
        if power is not None and code == [power] and level and level[0] != far:
            p.error(f"dts: {c.path} is KEY_POWER but another key sits farther from rest")


def check_evdev(key, inp, enabled, codes, p):
    name = inp["device_name"]
    found = [n for n in enabled if set(strings(n.props.get("compatible"))) & set(KEY_DRIVERS)
             and evdev_name(n) == name]
    if len(found) != 1:
        p.error(f"dts: inputs.{key}: {len(found)} input nodes named {name}")
        return
    if "code" in inp:
        code = codes.get(inp["code"])
        if code is None:
            p.error(f"dts: inputs.{key}: unknown code {inp['code']}")
        elif all(cells(c.props.get("linux,code")) != [code] for c in found[0].children.values()):
            p.error(f"dts: inputs.{key}: {name} has no key with {inp['code']}")


def check_gpio(key, inp, root, nodes, by_phandle, by_path, p):
    """Each line must be muxed as a GPIO by an enabled node, by none to another function, and
    not pulled down: the board pulls its inputs up."""
    aliases = root.children.get("aliases")
    bank = None
    for alias, value in (aliases.props.items() if aliases else []):
        if alias == inp["chip"] and (m := re.fullmatch(r"gpio(\d+)", alias)):
            target = by_path.get(strings(value)[0])
            bank = int(m[1]) if target and target[1] else None
    if bank is None:
        p.error(f"dts: inputs.{key}: no enabled GPIO bank behind the alias {inp['chip']}")
        return
    lines = [inp[k] for k in ("line", "line_a", "line_b") if isinstance(inp.get(k), int)]
    muxes = {}
    for n, on in nodes:
        if not on:
            continue
        for prop, value in n.props.items():
            if not re.fullmatch(r"pinctrl-\d+", prop):
                continue
            for ph in cells(value):
                group = by_phandle.get(ph)
                c = cells(group.props.get("rockchip,pins")) if group else []
                for b, pin, func, conf in zip(c[0::4], c[1::4], c[2::4], c[3::4]):
                    muxes.setdefault((b, pin), []).append((n.path, func, by_phandle.get(conf)))
    for line in lines:
        users = muxes.get((bank, line), [])
        where = f"inputs.{key}: {inp['chip']} line {line}"
        if not any(func == 0 for _, func, _ in users):
            p.error(f"dts: {where} is not muxed as a GPIO")
        for path, func, conf in users:
            if func != 0:
                p.error(f"dts: {where} is taken by {path}")
            elif conf is not None and "bias-pull-down" in conf.props:
                p.error(f"dts: {where} is pulled down")


def udev_links(tree):
    """Links made by the image's udev rules: path -> IIO device names they follow."""
    links = {}
    for d in ("etc/udev/rules.d", "lib/udev/rules.d", "usr/lib/udev/rules.d"):
        full = os.path.join(tree, d)
        for name in sorted(os.listdir(full)) if os.path.isdir(full) else []:
            with open(os.path.join(full, name)) as f:
                for rule in f:
                    m = re.search(r'ATTR\{name\}=="([^"]+)"', rule)
                    for target in re.findall(r"\bln -sfn? \S+ (/\S+?)\"", rule):
                        if m:
                            links.setdefault(target, []).append(m[1])
    return links


LIST_RE = re.compile(r"^([-dlcbps])([-rwxsStT]{9})\s+(\d+)/(\d+)\s+.*?squashfs-root(/\S*)?")
EXECUTABLES = ("/usr/bin/melosik", "/usr/libexec/melosik/supervise", "/usr/libexec/melosik/ntp-rtc")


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
    if args.busybox_fragment or args.busybox_config:
        check_busybox(args.busybox_fragment, args.busybox_config, p)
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
    args = ap.parse_args(argv)
    return cmd_env(args) if args.cmd == "env" else cmd_check(args)


if __name__ == "__main__":
    sys.exit(main())
