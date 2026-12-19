#!/usr/bin/env python3
"""Checks the .slint files of melosik-ui against the size rules of docs/design/ui/SPEC.md:
pixel values only in the theme, text at least 28 px and touch targets at least 88 px at
scale 1. Usage: check_slint.py <ui folder>"""
import os
import re
import sys

THEME = "theme.slint"
# Tappable components live in one file so their minimum size is checked in one place.
TAPS = "components.slint"
MIN_FONT_PX = 28
MIN_TOUCH_PX = 88

PX = re.compile(r"(?<![\w-])-?\d+(?:\.\d+)?(?:px|phx)\b")
TOKEN = re.compile(r"property\s*<length>\s*([\w-]+)\s*:\s*(-?\d+(?:\.\d+)?)px\b")
FONT_SIZE = re.compile(r"\bfont-size\s*:\s*([^;]+);")
COMPONENT = re.compile(r"\bcomponent\s+([\w-]+)")


def strip(text):
    """Comments and string literals blanked, line numbers kept."""
    def blank(m):
        return re.sub(r"[^\n]", " ", m.group(0))
    return re.sub(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"', blank, text, flags=re.S)


def line_of(text, pos):
    return text.count("\n", 0, pos) + 1


def components(text):
    """(name, body) of each top-level component, by brace depth."""
    out = []
    for m in COMPONENT.finditer(text):
        start = text.find("{", m.end())
        depth, i = 0, start
        while i < len(text):
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            if depth == 0:
                break
            i += 1
        out.append((m.group(1), text[start:i + 1]))
    return out


def check(files):
    """files: {name: content}. Returns the list of errors."""
    errors = []
    if THEME not in files:
        return [f"{THEME}: missing"]
    theme = strip(files[THEME])
    tokens = {m.group(1): float(m.group(2)) for m in TOKEN.finditer(theme)}
    fonts = {k: v for k, v in tokens.items() if k.startswith("fs-")}
    if not fonts:
        errors.append(f"{THEME}: no fs-* font size token")
    for name, px in sorted(fonts.items()):
        if px < MIN_FONT_PX:
            errors.append(f"{THEME}: {name} is {px:g}px, under {MIN_FONT_PX}px")
    if tokens.get("touch", 0) < MIN_TOUCH_PX:
        errors.append(f"{THEME}: touch token missing or under {MIN_TOUCH_PX}px")
    for m in FONT_SIZE.finditer(theme):
        errors.append(f"{THEME}:{line_of(theme, m.start())}: font-size set in the theme")

    for name, raw in sorted(files.items()):
        if name == THEME:
            continue
        text = strip(raw)
        for m in PX.finditer(text):
            errors.append(f"{name}:{line_of(text, m.start())}: pixel value {m.group(0)} outside {THEME}")
        for m in FONT_SIZE.finditer(text):
            if not re.fullmatch(r"\s*Theme\.fs-[\w-]+\s*", m.group(1)):
                errors.append(f"{name}:{line_of(text, m.start())}: font-size not from a Theme.fs-* token")
        if name != TAPS:
            for m in re.finditer(r"\bTouchArea\b", text):
                errors.append(f"{name}:{line_of(text, m.start())}: TouchArea outside {TAPS}")
            continue
        for comp, body in components(text):
            if re.search(r"\bTouchArea\b", body) and not re.search(r"\bmin-height\s*:\s*Theme\.touch\s*;", body):
                errors.append(f"{name}: {comp} has a TouchArea but no min-height: Theme.touch")
    return errors


def main(argv):
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    folder = argv[1]
    files = {}
    for f in sorted(os.listdir(folder)):
        if f.endswith(".slint"):
            with open(os.path.join(folder, f), encoding="utf-8") as fh:
                files[f] = fh.read()
    errors = check(files)
    for e in errors:
        print(f"FAILED: {e}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
