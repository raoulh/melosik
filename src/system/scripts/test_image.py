#!/usr/bin/env python3
"""image.py on a fixture rootfs built from the real overlay, env.txt, post-build.sh and board
config: the good tree passes, each broken copy fails on its own message."""
import contextlib
import io
import os
import shutil
import struct
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.dirname(HERE)
BOARD = os.path.join(SYSTEM, "board/pico-ultra-w")
CONFIG = os.path.join(SYSTEM, "melosik/enclosure-a.toml")
sys.path.insert(0, HERE)
import image  # noqa: E402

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


def make_tree(root):
    tree = os.path.join(root, "tree")
    shutil.copytree(os.path.join(BOARD, "rootfs-overlay"), tree, symlinks=True)
    for d in ("lib", "usr/lib", "usr/bin", "var/lib", "root", "tmp", "run", "data"):
        os.makedirs(os.path.join(tree, d), exist_ok=True)
    # The Buildroot skeleton's own links to the tmpfs mounts.
    os.symlink("../tmp", os.path.join(tree, "var/log"))
    os.symlink("../tmp", os.path.join(tree, "var/tmp"))
    os.symlink("../run", os.path.join(tree, "var/run"))
    os.symlink("../tmp/resolv.conf", os.path.join(tree, "etc/resolv.conf"))
    for lib in LIBS:
        open(os.path.join(tree, "lib", lib), "w").close()
    for tool in image.TOOLS:
        open(os.path.join(tree, "usr/bin", tool), "w").close()
    with open(os.path.join(tree, "usr/bin/melosik"), "wb") as f:
        f.write(fake_elf(LIBS[:-1]))
    os.chmod(os.path.join(tree, "usr/bin/melosik"), 0o755)
    os.makedirs(os.path.join(tree, "etc/melosik"), exist_ok=True)
    shutil.copy(CONFIG, os.path.join(tree, "etc/melosik/melosik.toml"))
    kout, fw = os.path.join(root, "kout"), os.path.join(root, "fw")
    os.makedirs(os.path.join(kout, "kmod/lib/modules/5.10.160/extra"))
    os.makedirs(fw)
    open(os.path.join(fw, "fmacfw_8800dc.bin"), "w").close()
    keyring = os.path.join(root, "keyring.pem")
    write(keyring, "-----BEGIN CERTIFICATE-----\n-----END CERTIFICATE-----\n")
    os.makedirs(os.path.join(tree, "etc/ssl/certs"))
    write(os.path.join(tree, "etc/ssl/certs/ca-certificates.crt"), "")
    env = dict(os.environ, MELOSIK_KERNEL_OUT=kout, MELOSIK_WIFI_FW=fw, MELOSIK_KEYRING=keyring,
               MELOSIK_VERSION="0.12.0+g0123abcd.dirty")
    subprocess.run(["sh", os.path.join(BOARD, "post-build.sh"), tree], env=env, check=True)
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


def run_check(root, tree, env_img, listing_text, flash):
    listing = os.path.join(root, "rootfs.list")
    with open(listing, "w") as f:
        f.write(listing_text)
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        rc = image.main(["check", "--tree", tree, "--env", env_img, "--listing", listing,
                         "--flash", flash, "--config-ref", CONFIG])
    return rc, out.getvalue()


def write(path, text, mode="w"):
    with open(path, mode) as f:
        f.write(text)


def main():
    failures = 0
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

        good = make_tree(os.path.join(root, "good"))
        rc, out = run_check(root, good, env_img, listing_of(good), flash)
        if rc != 0 or "image check: ok" not in out or "healthy_command runs rauc" not in out:
            print(f"FAILED: good fixture\n{out}")
            failures += 1

        def broken(name, expect, mutate, listing_edit=None, env_override=None):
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
            rc, out = run_check(base, tree, e, text, flash)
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

        broken("root-rw", "fstab: / must be squashfs ro", sub("etc/fstab", "squashfs\tro", "squashfs\trw"))
        broken("data-p7", "fstab: /data must be ext4 rw", sub("etc/fstab", "mmcblk0p8", "mmcblk0p7"))
        broken("tmpfs-unbounded", "fstab: tmpfs /tmp has no size", sub("etc/fstab", "mode=1777,size=32m", "mode=1777"))
        broken("init-writes-etc", "writes: /etc/init.d/S49ntp writes to /etc/ntp.drift",
               sub("etc/init.d/S49ntp", "-n -p pool", "-n >/etc/ntp.drift -p pool"))
        broken("supervise-var", "writes: /usr/libexec/melosik/supervise writes to /var/lib/melosik",
               sub("usr/libexec/melosik/supervise", "RUN=/run/melosik", "RUN=/var/lib/melosik"))
        broken("unresolved", "not resolved", sub("etc/init.d/S00data", ">/data/etc/timezone", ">$TZFILE"))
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
        broken("config-differs", "differs from", sub("etc/melosik/melosik.toml", 'output = "null"', 'output = "hw:0"'))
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
               env_override=bootcmd("test ${BOOT_B_LEFT} -gt 0", "test ${BOOT_A_LEFT} -gt 0"))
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
        broken("env-no-ro", "sys_bootargs must have ro", lambda t: None,
               env_override=env_with(sys_bootargs="root=/dev/mmcblk0p6 rootfstype=squashfs rw"))
        broken("env-no-squashfs", "sys_bootargs must have rootfstype=squashfs", lambda t: None,
               env_override=env_with(sys_bootargs="root=/dev/mmcblk0p6 rootfstype=ext4 ro"))
        broken("env-overlap", "partition uboot overlaps", lambda t: None,
               env_override=env_with(blkdevparts=env["blkdevparts"].replace(
                   "256K(uboot)", "256K@256K(uboot)")))
        broken("env-unaligned", "partition env not sector aligned", lambda t: None,
               env_override=env_with(blkdevparts=env["blkdevparts"].replace("32K(env)", "1000(env)")))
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
    print(f"image check fixtures: {'FAILED' if failures else 'ok'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
