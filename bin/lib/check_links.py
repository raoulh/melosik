#!/usr/bin/env python3
"""Relative links of the markdown docs must resolve, so a renamed or moved file fails a test.

Usage: check_links.py <worktree>
"""
import pathlib
import re
import sys

LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
FENCE = re.compile(r"```.*?```", re.S)
EXTERNAL = ("http://", "https://", "mailto:", "#")


def markdown_files(root):
    yield root / "CLAUDE.md"
    yield root / "README.md"
    for top in ("docs", "hw", "src", "bin", "logo"):
        for f in sorted((root / top).glob("**/*.md")):
            # archived task files keep the links they had when they were closed
            if "archive" not in f.relative_to(root).parts:
                yield f


def main():
    root = pathlib.Path(sys.argv[1]).resolve()
    broken = []
    for f in markdown_files(root):
        if not f.is_file():
            continue
        text = f.read_text(encoding="utf-8")
        # fenced blocks quote paths that are not links; keep the line count intact
        text = FENCE.sub(lambda m: "\n" * m.group(0).count("\n"), text)
        for m in LINK.finditer(text):
            target = m.group(1)
            path = target.split("#", 1)[0]
            if target.startswith(EXTERNAL) or not path:
                continue
            if not (f.parent / path).exists():
                line = text.count("\n", 0, m.start()) + 1
                broken.append(f"{f.relative_to(root)}:{line}: broken link to {target}")
    for b in broken:
        print(b)
    print(f"{len(broken)} broken link(s)" if broken else "links: ok")
    sys.exit(1 if broken else 0)


if __name__ == "__main__":
    main()
