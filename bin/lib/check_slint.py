#!/usr/bin/env python3
"""Checks the .slint files of melosik-ui against the size rules of docs/design/ui/SPEC.md:
lengths only in the theme, text at least 28 px and touch targets at least 88 px at scale 1.
Usage: check_slint.py <ui folder>"""
import os
import re
import sys

THEME = "theme.slint"
# Tappable components are defined in one file so their minimum size is checked in one place.
TAPS = "components.slint"
MIN_FONT_PX = 28
MIN_TOUCH_PX = 88

# Every absolute length unit of Slint; % stays allowed, it is relative to the parent.
LENGTH = re.compile(r"(?<![\w-])-?\d+(?:\.\d+)?(?:px|phx|pt|in|mm|cm|rem)\b")
LENGTH_PROPERTY = re.compile(r"\bproperty\s*<length>\s*([\w-]+)\s*:\s*([^;]*);")
TOKEN_VALUE = re.compile(r"\s*(-?\d+(?:\.\d+)?)px\s*\*\s*scale\s*")
FONT_SIZE = re.compile(r"\bfont-size\s*(:|<=>)\s*([^;]+);")
COMPONENT = re.compile(r"\bcomponent\s+([\w-]+)(?:\s+inherits\s+([\w-]+))?")
SIZE = re.compile(r"(?<![\w-])((?:max-)?(?:width|height))\s*(:|<=>)\s*([^;]+);")


def strip(text):
    """Comments and string literals blanked, line numbers kept."""
    def blank(m):
        return re.sub(r"[^\n]", " ", m.group(0))
    return re.sub(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"', blank, text, flags=re.S)


def line_of(text, pos):
    return text.count("\n", 0, pos) + 1


def block(text, start):
    """End index (inclusive) of the brace block opening at start."""
    depth, i = 0, start
    while i < len(text):
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        if depth == 0:
            return i
        i += 1
    return len(text) - 1


def top_level(body):
    """The statements of a block at its own depth, nested blocks blanked."""
    out, depth = [], 0
    for c in body:
        if c == "}":
            depth -= 1
        out.append(c if depth <= 1 or c == "\n" else " ")
        if c == "{":
            depth += 1
    return "".join(out)


def components(text):
    """(name, base, body) of each component."""
    out = []
    for m in COMPONENT.finditer(text):
        start = text.find("{", m.end())
        out.append((m.group(1), m.group(2), text[start:block(text, start) + 1]))
    return out


def check_theme(theme):
    errors = []
    tokens = {}
    for m in LENGTH_PROPERTY.finditer(theme):
        value = TOKEN_VALUE.fullmatch(m.group(2))
        if value is None:
            errors.append(f"{THEME}:{line_of(theme, m.start())}: {m.group(1)} is not a px value times scale")
        else:
            tokens[m.group(1)] = float(value.group(1))
    for m in LENGTH.finditer(theme):
        if not m.group(0).endswith("px"):
            errors.append(f"{THEME}:{line_of(theme, m.start())}: length {m.group(0)} not in px")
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
    return tokens, errors


def tap_components(texts):
    """Components that hold a TouchArea, and every component inheriting one of them."""
    defs = {name: (base, body) for text in texts.values() for name, base, body in components(text)}
    taps = {name for name, (_, body) in defs.items() if re.search(r"\bTouchArea\b", body)}
    grown = True
    while grown:
        grown = False
        for name, (base, _) in defs.items():
            if base in taps and name not in taps:
                taps.add(name)
                grown = True
    return taps


def check_tap_sizes(name, text, taps, tokens):
    """A width or height set on a tap, where it is defined or used, cannot go under touch."""
    errors = []
    touch = tokens.get("touch", MIN_TOUCH_PX)
    pattern = re.compile(r"\b(" + "|".join(sorted(taps)) + r")\s*\{")
    for m in pattern.finditer(text):
        start = m.end() - 1
        body = top_level(text[start:block(text, start) + 1])
        for s in SIZE.finditer(body):
            token = re.fullmatch(r"\s*Theme\.([\w-]+)\s*", s.group(3))
            if s.group(2) != ":" or token is None or tokens.get(token.group(1), 0) < touch:
                errors.append(
                    f"{name}:{line_of(text, start + s.start())}: {m.group(1)} {s.group(1)} "
                    f"is not a Theme token of at least touch")
    return errors


def check(files):
    """files: {name: content}. Returns the list of errors."""
    if THEME not in files:
        return [f"{THEME}: missing"]
    tokens, errors = check_theme(strip(files[THEME]))
    texts = {name: strip(raw) for name, raw in files.items() if name != THEME}
    taps = tap_components(texts)
    windows = 0

    for name, text in sorted(texts.items()):
        for m in LENGTH.finditer(text):
            errors.append(f"{name}:{line_of(text, m.start())}: length {m.group(0)} outside {THEME}")
        for m in FONT_SIZE.finditer(text):
            if m.group(1) != ":" or not re.fullmatch(r"\s*Theme\.fs-[\w-]+\s*", m.group(2)):
                errors.append(f"{name}:{line_of(text, m.start())}: font-size not from a Theme.fs-* token")
        # A Text without font-size takes the window's default-font-size.
        for comp, base, body in components(text):
            if base == "Window":
                windows += 1
                if not re.search(r"\bdefault-font-size\s*:\s*Theme\.fs-[\w-]+\s*;", top_level(body)):
                    errors.append(f"{name}: {comp} has no default-font-size from a Theme.fs-* token")
        if taps:
            errors += check_tap_sizes(name, text, taps, tokens)
        if name != TAPS:
            for m in re.finditer(r"\bTouchArea\b", text):
                errors.append(f"{name}:{line_of(text, m.start())}: TouchArea outside {TAPS}")
            continue
        for comp, _, body in components(text):
            if not re.search(r"\bTouchArea\b", body):
                continue
            for prop in ("min-width", "min-height"):
                if not re.search(r"\b" + prop + r"\s*:\s*Theme\.touch\s*;", top_level(body)):
                    errors.append(f"{name}: {comp} has a TouchArea but no {prop}: Theme.touch")
    if windows == 0:
        errors.append("no component inherits Window")
    return errors


def main(argv):
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    folder = argv[1]
    files = {}
    for root, _, names in sorted(os.walk(folder)):
        for f in sorted(names):
            if f.endswith(".slint"):
                path = os.path.join(root, f)
                with open(path, encoding="utf-8") as fh:
                    files[os.path.relpath(path, folder)] = fh.read()
    errors = check(files)
    for e in errors:
        print(f"FAILED: {e}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
