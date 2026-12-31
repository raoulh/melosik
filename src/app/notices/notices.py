#!/usr/bin/env python3
"""Writes the licence notices of the crates linked into the app, for one target.

    notices.py --target TRIPLE --out FILE     write the file (runs cargo)
    notices.py --target TRIPLE --check FILE   fail if FILE does not match cargo tree

Run from src/app. The crates come from `cargo tree`, their texts from their sources. The Rust
standard library is no crate of that tree: --out also writes NOTICES-std.txt next to FILE, from
the documentation of the toolchain.
"""
import argparse
import json
import re
import subprocess
import sys
import tomllib
from html.parser import HTMLParser
from pathlib import Path

HERE = Path(__file__).resolve().parent

# Order in which a choice between licences is made.
PREFERENCE = ["MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib",
              "Unicode-3.0", "BSL-1.0", "CC0-1.0", "MPL-2.0", "GPL-3.0-or-later",
              "GPL-3.0-only"]
# Words of a file name that tie the file to one family of licences.
NAMED = {"apache": "Apache-2.0", "0bsd": "0BSD", "bsd": "BSD", "mit": "MIT", "zlib": "Zlib",
         "unicode": "Unicode", "isc": "ISC", "mpl": "MPL", "gpl": "GPL", "cc0": "CC0",
         "unlicense": "Unlicense", "bsl": "BSL", "boost": "BSL", "licenseref": "LicenseRef"}
# A copyright or notice file alone is not a licence text.
LICENCE_FILE = re.compile(r"(?i)licen[cs]e|copying|unlicense")
EXTRA_FILE = re.compile(r"(?i)notice|copyright|third.?party")
RULE = "=" * 78


class Error(Exception):
    pass


def alternatives(expression):
    """The ways to take an SPDX expression: each is a frozenset of licences to follow at once."""
    tokens = re.findall(r"\(|\)|/|[^\s()/]+", expression)
    pos = 0

    def peek():
        return tokens[pos] if pos < len(tokens) else None

    def take():
        nonlocal pos
        pos += 1
        return tokens[pos - 1]

    def either():
        found = every()
        while peek() in ("OR", "/"):
            take()
            found = found + every()
        return found

    def every():
        found = atom()
        while peek() == "AND":
            take()
            right = atom()
            found = [a | b for a in found for b in right]
        return found

    def atom():
        token = peek()
        if token in (None, ")", "AND", "OR", "WITH", "/"):
            raise Error(f"cannot read the licence expression '{expression}'")
        take()
        if token == "(":
            found = either()
            if peek() != ")":
                raise Error(f"cannot read the licence expression '{expression}'")
            take()
            return found
        if peek() == "WITH":
            take()
            if peek() is None:
                raise Error(f"cannot read the licence expression '{expression}'")
            token = f"{token} WITH {take()}"
        return [frozenset([token])]

    found = either()
    if pos != len(tokens):
        raise Error(f"cannot read the licence expression '{expression}'")
    return found


def rank(licence):
    return PREFERENCE.index(licence) if licence in PREFERENCE else len(PREFERENCE)


def family(name):
    low = name.lower()
    return next((fam for word, fam in NAMED.items() if word in low), None)


def licence_files(root):
    """(relative name, path) of the licence and notice files a crate ships at its root."""
    found = []
    for path in sorted(root.iterdir()):
        if path.is_dir() and path.name.upper() in ("LICENSES", "LICENCES"):
            found += [(f"{path.name}/{p.name}", p) for p in sorted(path.iterdir()) if p.is_file()]
        elif path.is_file() and (LICENCE_FILE.search(path.name) or EXTRA_FILE.search(path.name)):
            found.append((path.name, path))
    return found


def is_licence(name):
    return name.upper().startswith(("LICENSES/", "LICENCES/")) or (
        bool(LICENCE_FILE.search(name)) and not EXTRA_FILE.search(name))


def choose(expression, names, allowed):
    """(licences, file names) for the preferred alternative that the files cover."""
    usable = [a for a in alternatives(expression) if a <= allowed]
    if not usable:
        raise Error(f"no allowed licence in '{expression}'")
    for chosen in sorted(usable, key=lambda a: (sorted(map(rank, a)), sorted(a))):
        kept = []
        for name in names:
            fam = family(name.rsplit("/", 1)[-1]) if is_licence(name) else None
            if fam is None or any(lic.startswith(fam) for lic in chosen):
                kept.append(name)
        families = [family(n.rsplit("/", 1)[-1]) for n in kept if is_licence(n)]
        if all(any(f is None or lic.startswith(f) for f in families) for lic in chosen):
            return " AND ".join(sorted(chosen, key=rank)), kept
    raise Error("no licence text")


def clean(text):
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


def read_text(path):
    try:
        return path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        raise Error(f"{path.name} is not UTF-8") from None


def read_exceptions(path):
    if not path.is_file():
        return {}
    found = {}
    for entry in tomllib.loads(path.read_text(encoding="utf-8")).get("crate", []):
        missing = [k for k in ("name", "version", "licence", "reason", "source", "text")
                   if not entry.get(k)]
        if missing:
            raise Error(f"{path.name}: {entry.get('name', '?')}: missing {', '.join(missing)}")
        entry["body"] = (path.parent / entry["text"]).read_text(encoding="utf-8")
        found[entry["name"], entry["version"]] = entry
    return found


def crate_notice(package, exceptions, allowed):
    """(licence chosen, texts) of one `cargo metadata` package."""
    name, version = package["name"], package["version"]
    who = f"{name} {version}"
    root = Path(package["manifest_path"]).parent
    files = dict(licence_files(root))
    if package.get("license_file"):
        files[package["license_file"]] = root / package["license_file"]
    shipped = any(is_licence(n) or n == package.get("license_file") for n in files)
    exception = exceptions.get((name, version))
    try:
        if not package.get("license"):
            raise Error("declares no licence expression")
        if exception:
            if shipped:
                raise Error("ships a licence text, remove its exception")
            declared = [" AND ".join(sorted(a, key=rank))
                        for a in alternatives(package["license"]) if a <= allowed]
            if exception["licence"] not in declared:
                raise Error(f"exception licence '{exception['licence']}' is not an allowed "
                            f"licence of '{package['license']}'")
            licence = exception["licence"]
            texts = [clean(exception["body"])]
            kept = list(files)
        else:
            licence, kept = choose(package["license"], list(files), allowed)
            texts = []
        for rel in kept:
            text = clean(read_text(files[rel]))
            if text:
                texts.append(text)
            elif is_licence(rel):
                raise Error(f"empty licence text in {rel}")
        if not texts or not all(texts):
            raise Error("empty licence text")
    except Error as error:
        raise Error(f"{who}: {error}") from None
    return licence, texts


def render(target, notices):
    """notices: [(name, version, licence, texts)] -> the file. Equal texts are written once."""
    numbers, shared = {}, []
    rows = []
    for name, version, licence, texts in sorted(notices, key=lambda n: n[:2]):
        refs = []
        for text in texts:
            if text not in numbers:
                numbers[text] = len(shared) + 1
                shared.append((text, []))
            number = numbers[text]
            if number not in refs:
                refs.append(number)
                shared[number - 1][1].append(f"{name} {version}")
        rows.append(f"{name} {version} | {licence} | " + " ".join(f"[{n}]" for n in refs))
    out = [f"Licence notices of the Rust libraries linked into Melosik ({target}).",
           "Each line: crate, version, licence taken, texts below.", "", "CRATES", *rows, "END", ""]
    for number, (text, users) in enumerate(shared, 1):
        out += [RULE, f"[{number}] Text of: {', '.join(users)}", RULE, "", text, ""]
    return "\n".join(out)


def check(content, linked):
    """Errors of a written file against the (name, version) pairs that are linked."""
    lines = content.split("\n")
    if "CRATES" not in lines or "END" not in lines:
        return ["no crate list"]
    rows = lines[lines.index("CRATES") + 1:lines.index("END")]
    sections = set(re.findall(r"(?m)^\[(\d+)\] Text of: .*\n=+\n\n.*\S", content))
    listed, errors = set(), []
    for row in rows:
        ident, _, rest = row.partition(" | ")
        name, _, version = ident.partition(" ")
        listed.add((name, version))
        refs = re.findall(r"\[(\d+)\]", rest)
        if not refs or not set(refs) <= sections:
            errors.append(f"{ident}: no text")
    errors += [f"{n} {v}: linked but not listed" for n, v in sorted(linked - listed)]
    errors += [f"{n} {v}: listed but not linked" for n, v in sorted(listed - linked)]
    return errors


def parse_tree(output):
    """(name, version) of each line of `cargo tree --prefix none -f {p}`."""
    found = set()
    for line in output.splitlines():
        parts = line.split()
        if len(parts) >= 2:
            found.add((parts[0], parts[1].removeprefix("v")))
    return found


def cargo(*args):
    return subprocess.run(["cargo", *args], check=True, capture_output=True, text=True).stdout


def linked_crates(target):
    """The third-party packages linked into the melosik binary, as `cargo metadata` gives them."""
    meta = json.loads(cargo("metadata", "--format-version", "1", "--locked",
                            "--filter-platform", target))
    members = set(meta["workspace_members"])
    app = [p for p in meta["packages"] if p["id"] in members
           and any(t["name"] == "melosik" and "bin" in t["kind"] for t in p["targets"])]
    if len(app) != 1:
        raise Error("no workspace package has the melosik binary")
    # Procedural macros run in the compiler and are not part of the binary.
    tree = cargo("tree", "-p", app[0]["name"], "--locked", "--target", target,
                 "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}")
    ours = {(p["name"], p["version"]) for p in meta["packages"] if p["id"] in members}
    pairs = parse_tree(tree) - ours
    by_pair = {(p["name"], p["version"]): p for p in meta["packages"]}
    return [by_pair[pair] for pair in sorted(pairs)]


class StdPage(HTMLParser):
    """The text of COPYRIGHT-library.html, each equal <pre> text kept once and numbered."""

    BLOCKS = {"p", "h1", "h2", "h3", "li", "div", "details"}

    def __init__(self):
        super().__init__()
        self.lines, self.texts, self.line, self.pre = [], [], "", None

    def end_line(self):
        if self.line.strip():
            self.lines.append(" ".join(self.line.split()))
        self.line = ""

    def handle_starttag(self, tag, attrs):
        if tag == "pre":
            self.pre = ""
        elif tag in self.BLOCKS:
            self.end_line()
            if tag in ("h2", "h3", "div"):
                self.lines.append("")

    def handle_endtag(self, tag):
        if tag == "pre":
            text = self.pre.strip("\n")
            if not text.strip():
                raise Error("the standard library page has an empty licence text")
            if text not in self.texts:
                self.texts.append(text)
            self.line += f" [{self.texts.index(text) + 1}]"
            self.pre = None
        elif tag == "title":
            self.line = ""
        elif tag in self.BLOCKS:
            self.end_line()

    def handle_data(self, data):
        if self.pre is None:
            self.line += data.replace("\U0001f4e6", "")
        else:
            self.pre += data


def std_notices(version, docs):
    """The notices of the Rust standard library, from share/doc/rust of its toolchain."""
    page_file = docs / "COPYRIGHT-library.html"
    if not page_file.is_file():
        raise Error(f"the toolchain has no {page_file.name}")
    page = StdPage()
    page.feed(page_file.read_text(encoding="utf-8"))
    page.close()
    page.end_line()
    crates = "Out-of-tree dependencies"
    # The first match is in the table of contents.
    if page.lines.count(crates) != 2 or not page.texts:
        raise Error(f"{page_file.name} is not laid out as expected")
    in_tree = page.lines[:len(page.lines) - page.lines[::-1].index(crates)]
    # The files of the library itself name their licences without quoting them.
    ids = {word for line in in_tree if line.startswith("License: ")
           for word in re.findall(r"[^\s()]+", line.removeprefix("License: "))}
    ids -= {"AND", "OR", "WITH"}
    if not ids:
        raise Error(f"{page_file.name} names no licence for the library")
    out = [f"The Rust standard library {version}, linked into the programs of Melosik.",
           "From the documentation of its toolchain. A number refers to a text at the end.",
           "", *page.lines, ""]
    for number, text in enumerate(page.texts, 1):
        out += [RULE, f"[{number}]", RULE, "", text, ""]
    for ident in sorted(ids):
        path = docs / "licenses" / f"{ident}.txt"
        if not path.is_file() or not path.stat().st_size:
            raise Error(f"the toolchain has no text for {ident}")
        out += [RULE, f"Text of {ident}", RULE, "", path.read_text(encoding="utf-8").strip("\n"), ""]
    return "\n".join(line.rstrip() for line in "\n".join(out).splitlines()) + "\n"


def rustc(*args):
    return subprocess.run(["rustc", *args], check=True, capture_output=True, text=True).stdout


def toolchain_std():
    version = rustc("--version").split()[1]
    return std_notices(version, Path(rustc("--print", "sysroot").strip()) / "share/doc/rust")


def allowed_licences():
    deny = HERE.parent / "deny.toml"
    if not deny.is_file():
        raise Error(f"{deny} is missing")
    return set(tomllib.loads(deny.read_text(encoding="utf-8"))["licenses"]["allow"])


def main(argv=None):
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--out", type=Path)
    mode.add_argument("--check", type=Path)
    args = parser.parse_args(argv)
    try:
        packages = linked_crates(args.target)
        if args.check:
            errors = check(args.check.read_text(encoding="utf-8"),
                           {(p["name"], p["version"]) for p in packages})
        else:
            exceptions = read_exceptions(HERE / "exceptions.toml")
            allowed = allowed_licences()
            std = toolchain_std()
            notices, errors = [], []
            for package in packages:
                try:
                    licence, texts = crate_notice(package, exceptions, allowed)
                    notices.append((package["name"], package["version"], licence, texts))
                except Error as error:
                    errors.append(str(error))
    except Error as error:
        errors = [str(error)]
    except subprocess.CalledProcessError as error:
        errors = [f"{error.cmd[0]} failed: {error.stderr.strip()}"]
    if errors:
        for error in errors:
            print(f"FAILED: notices: {error}")
        return 1
    if args.out:
        content = render(args.target, notices)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(content, encoding="utf-8")
        (args.out.parent / "NOTICES-std.txt").write_text(std, encoding="utf-8")
        print(f"summary: {args.out}: {len(content.encode())} bytes, {len(notices)} crates")
    return 0


if __name__ == "__main__":
    sys.exit(main())
