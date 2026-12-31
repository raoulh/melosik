#!/usr/bin/env python3
"""Writes the licence list of the board image: what the image holds, then each text once.

    legal.py --tree TARGET --legal-info DIR --packages-files FILE --parts legal.toml
             --notices DIR --dockerfile FILE --version VERSION --root NAME=DIR... --out FILE

Run by post-build.sh. The packages come from `make legal-info`, the rest (kernel, U-Boot, Wi-Fi,
app) from legal.toml. A component without a licence or without a text stops the build.
"""
import argparse
import csv
import re
import sys
import tomllib
from fnmatch import fnmatchcase
from pathlib import Path

RULE = "=" * 78
UNSAID = ("", "unknown", "not saved")
NO_TEXT = "no text"
PART_KEYS = {"name", "version", "licence", "where", "source", "texts", "notices", "files", "reason",
             "without_text"}
EXCEPTION_KEYS = {"name", "version", "licence", "reason", "source", "text"}


class Error(Exception):
    pass


def clean(data):
    # Old packages still carry Latin-1 names in their copyright lines.
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        text = data.decode("latin-1")
    return "\n".join(line.rstrip() for line in text.replace("\f", "\n").splitlines()).strip("\n")


def read_toml(path):
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    for kind, keys, needed in (("part", PART_KEYS, ("name", "version", "licence", "where", "source")),
                               ("exception", EXCEPTION_KEYS, tuple(EXCEPTION_KEYS))):
        for entry in data.get(kind, []):
            missing = sorted(k for k in needed if not entry.get(k))
            unknown = sorted(set(entry) - keys)
            if missing or unknown:
                raise Error(f"{path.name}: {entry.get('name', '?')}: missing {missing}, unknown {unknown}")
    return data


def one(pattern, text, what):
    found = re.search(pattern, text, re.M)
    if not found:
        raise Error(f"no {what}")
    return found[1]


def makefile_version(path):
    text = path.read_text(encoding="utf-8")
    numbers = [one(rf"^{key} *=[ \t]*(\S*)", text, f"{key} in {path.name}")
               for key in ("VERSION", "PATCHLEVEL", "SUBLEVEL")]
    return ".".join(n for n in numbers if n)


class Roots:
    """Texts are named `root:path`; a path may be a glob, and must then match something."""

    def __init__(self, dirs):
        self.dirs = dirs

    def texts(self, name):
        root, _, pattern = name.partition(":")
        if root not in self.dirs:
            raise Error(f"no root for {name}")
        found = sorted(p for p in self.dirs[root].glob(pattern) if p.is_file())
        if not found:
            raise Error(f"no licence text {name}")
        return [read_text(p, name) for p in found]


def read_text(path, name):
    text = clean(path.read_bytes())
    if not text:
        raise Error(f"empty licence text {name}")
    return text


def read_manifest(path):
    """{package: row} of a legal-info manifest."""
    if not path.is_file():
        raise Error(f"no {path.name}")
    with open(path, newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    needed = {"PACKAGE", "VERSION", "LICENSE", "LICENSE FILES", "SOURCE ARCHIVE", "SOURCE SITE"}
    if not rows or not needed <= set(rows[0]):
        raise Error(f"{path.name}: not a legal-info manifest")
    packages = {}
    for row in rows:
        if packages.setdefault(row["PACKAGE"], row) is not row:
            raise Error(f"{path.name}: {row['PACKAGE']} is there twice")
    return packages


def package_component(row, licences, exception, roots):
    """One package of a manifest, its texts taken from what legal-info saved."""
    name, version = row["PACKAGE"], row["VERSION"]
    who = f"{name} {version}".strip()
    licence = " ".join(row["LICENSE"].split())
    folder = licences / (f"{name}-{version}" if version else name)
    saved = sorted(p for p in folder.rglob("*") if p.is_file()) if folder.is_dir() else []
    known = licence.lower() not in UNSAID
    try:
        texts = [read_text(p, str(p.relative_to(folder))) for p in saved]
        note = None
        if exception:
            if known and texts:
                raise Error("states a licence and has a text, remove its exception")
            if known and licence != exception["licence"]:
                raise Error(f"is under '{licence}', its exception says '{exception['licence']}'")
            licence = exception["licence"]
            texts += roots.texts(exception["text"])
            note = f"{exception['reason']} Text from {exception['source']}"
        elif not known:
            raise Error("no licence")
        elif not texts:
            raise Error("no licence text")
        source = f"{row['SOURCE SITE'].rstrip('/')}/{row['SOURCE ARCHIVE']}"
        # A package built from a folder would put a path of the build machine in the image.
        if not re.match(r"(https?|git|ftp)://", source) or row["SOURCE ARCHIVE"].lower() in UNSAID:
            raise Error(f"no public source ({source})")
    except Error as error:
        raise Error(f"{who}: {error}") from None
    return {"name": name, "version": version, "licence": licence, "where": "rootfs.img",
            "source": source, "texts": texts, "notices": [], "note": note}


def part_component(part, values, roots, notices):
    try:
        fields = {k: part[k].format_map(values) for k in ("version", "licence", "where", "source")}
        texts = [text for name in part.get("texts", []) for text in roots.texts(name)]
        for name in part.get("notices", []):
            if not (notices / name).is_file() or not (notices / name).stat().st_size:
                raise Error(f"no {name}")
        if part.get("without_text"):
            if texts or part.get("notices"):
                raise Error("has a text, remove its without_text")
            if not part.get("reason"):
                raise Error("without_text needs a reason")
        elif not texts and not part.get("notices"):
            raise Error("no licence text")
        if fields["licence"].lower() in UNSAID:
            raise Error("no licence")
    except KeyError as error:
        raise Error(f"{part['name']}: no value for {error}") from None
    except Error as error:
        raise Error(f"{part['name']}: {error}") from None
    return {"name": part["name"], **fields, "texts": texts, "notices": part.get("notices", []),
            "note": part.get("reason")}


def covered(rel, path):
    """The files that must have an owner: programs, libraries, kernel modules and firmware."""
    if rel.endswith((".ko", ".uf2")) or rel.startswith("lib/firmware/"):
        return True
    with open(path, "rb") as f:
        return f.read(4) == b"\x7fELF"


def tree_files(tree):
    return sorted(str(p.relative_to(tree)) for p in tree.rglob("*")
                  if p.is_file() and not p.is_symlink() and covered(str(p.relative_to(tree)), p))


def package_owners(path):
    owners = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        package, _, rel = line.partition(",")
        owners.setdefault(rel.removeprefix("./"), set()).add(package)
    return owners


def file_owners(files, parts, installed, known):
    """({file: [component]}, errors)."""
    owners, errors = {}, []
    for part in parts:
        for pattern in part.get("files", []):
            hits = [f for f in files if fnmatchcase(f, pattern)]
            if not hits:
                errors.append(f"{part['name']}: no file {pattern} in the image")
            for f in hits:
                owners.setdefault(f, set()).add(part["name"])
    for f in files:
        owners.setdefault(f, set()).update(installed.get(f, set()) & known)
        if not owners[f]:
            errors.append(f"/{f}: belongs to no component of the list")
    return {f: sorted(names) for f, names in owners.items()}, errors


def render(version, components, owners):
    numbers, shared, rows = {}, [], []
    for c in sorted(components, key=lambda c: c["name"]):
        who = f"{c['name']} {c['version']}".strip()
        refs = []
        for text in c["texts"]:
            number = numbers.setdefault(text, len(shared) + 1)
            if number > len(shared):
                shared.append((text, []))
            if f"[{number}]" not in refs:
                refs.append(f"[{number}]")
                shared[number - 1][1].append(who)
        fields = [who, c["licence"], c["where"], c["source"], " ".join(refs + c["notices"]) or NO_TEXT]
        if any("|" in f or "\n" in f for f in fields):
            raise Error(f"{who}: a field holds a separator")
        rows.append(" | ".join(fields))
        if c["note"]:
            rows.append(f"  note: {c['note']}")
    out = [f"Licences of the Melosik board image {version}.",
           "Each line: component and version, licence, image file that holds it, source, texts",
           f"below or notices file of the same folder, or '{NO_TEXT}' and the reason in its note.", "",
           "COMPONENTS", *rows, "END", "",
           "Programs, libraries, kernel modules and firmware of rootfs.img, with their component.", "",
           "FILES", *(f"/{f} | {', '.join(owners[f])}" for f in sorted(owners)), "END", ""]
    for number, (text, users) in enumerate(shared, 1):
        out += [RULE, f"[{number}] Text of: {', '.join(users)}", RULE, "", text, ""]
    return "\n".join(out)


def values_of(args, roots):
    """What the entries of legal.toml may name between braces."""
    docker = args.dockerfile.read_text(encoding="utf-8")
    commit = one(r"^ARG SDK_COMMIT=(\S+)", docker, "SDK_COMMIT in the Dockerfile")
    std = (args.notices / "NOTICES-std.txt").read_text(encoding="utf-8")
    return {
        "version": args.version, "sdk_commit": commit, "sdk": commit[:12],
        "sdk_url": one(r"git remote add origin (\S+)", docker, "SDK repository in the Dockerfile"),
        "buildroot": one(r"^ARG BUILDROOT_VERSION=(\S+)", docker, "BUILDROOT_VERSION in the Dockerfile"),
        "kernel": makefile_version(roots["kernel"] / "Makefile"),
        "uboot": makefile_version(roots["uboot"] / "u-boot/Makefile"),
        "bridge": (args.tree / "usr/lib/melosik/bridge/version").read_text(encoding="utf-8").strip(),
        "rust": one(r"\AThe Rust standard library ([^\s,]+)", std, "version in NOTICES-std.txt"),
    }


def build(args):
    """(content, components, errors)."""
    data = read_toml(args.parts)
    dirs = dict(args.root, data=args.parts.parent)
    roots, parts = Roots(dirs), data.get("part", [])
    values = values_of(args, dirs)
    components, errors = [], []

    def add(make, *rest):
        try:
            components.append(make(*rest))
        except Error as error:
            errors.append(str(error))

    for part in parts:
        add(part_component, part, values, roots, args.notices)
    ours = {part["name"] for part in parts}
    exceptions = {(e["name"], e["version"]): e for e in data.get("exception", [])}
    target = read_manifest(args.legal_info / "manifest.csv")
    files, installed = tree_files(args.tree), package_owners(args.packages_files)
    for name, row in target.items():
        if name not in ours:
            exception = exceptions.pop((name, row["VERSION"]), None)
            add(package_component, row, args.legal_info / "licenses", exception, roots)
    errors += [f"{name} {version}: has an exception but is not in the image" for name, version in exceptions]
    owners, unowned = file_owners(files, parts, installed, ours | set(target))
    errors += unowned
    content = "" if errors else render(args.version, components, owners)
    return content, components, errors


def root_arg(text):
    name, _, path = text.partition("=")
    return name, Path(path)


def main(argv=None):
    parser = argparse.ArgumentParser()
    for name in ("tree", "legal-info", "packages-files", "parts", "notices", "dockerfile", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--root", type=root_arg, action="append", default=[])
    args = parser.parse_args(argv)
    try:
        content, components, errors = build(args)
    except (Error, OSError, tomllib.TOMLDecodeError) as error:
        errors = [str(error)]
    if errors:
        for error in errors:
            print(f"FAILED: legal: {error}")
        return 1
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(content, encoding="utf-8")
    noted = [c["name"] for c in components if c["note"]]
    print(f"summary: {args.out.name}: {len(content.encode())} bytes, {len(components)} components, "
          f"noted: {', '.join(noted) or 'none'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
