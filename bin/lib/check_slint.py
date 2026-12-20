#!/usr/bin/env python3
"""Checks the .slint files of melosik-ui against the size rules of docs/design/ui/SPEC.md:
lengths only in the theme, text at least 28 px and touch targets at least 88 px at scale 1.
What a text scan cannot see is listed in docs/software/ui.md.
Usage: check_slint.py <ui folder>"""
import os
import posixpath
import re
import sys

THEME = "theme.slint"
# Tappable components are defined in one file so their minimum size is checked in one place.
TAPS = "components.slint"
MIN_FONT_PX = 28
MIN_TOUCH_PX = 88

# Every absolute length unit of Slint; % stays allowed, it is relative to the parent.
LENGTH = re.compile(r"(?<![\w-])-?\d+(?:\.\d+)?(?:px|phx|pt|in|mm|cm|rem)\b")
LENGTH_PROPERTY = re.compile(r"\b(?:(in-out|in|out|private)\s+)?property\s*<\s*length\s*>\s*([\w-]+)([^;]*);")
TOKEN_VALUE = re.compile(r"\s*:\s*(-?\d+(?:\.\d+)?)px\s*\*\s*scale\s*")
# A binding, an alias or an assignment in a handler; never a comparison.
OP = r"(<=>|:(?!=)|[-+*/]?=(?!=))"
FONT_SIZE = re.compile(r"\bfont-size\s*" + OP + r"\s*([^;]+);")
FONT_ALIAS = re.compile(r"<=>\s*[\w.-]*\bfont-size\b")
LENGTH_ALIAS = re.compile(r"\bproperty\s*<\s*length\s*>\s*[\w-]+\s*<=>")
COMPONENT = re.compile(r"\bcomponent\s+([\w-]+)(?:\s+inherits\s+([\w-]+))?")
SIZE_NAME = r"(?:min-|max-)?(?:width|height)"
# A dot before the name is a member read (`a ? -parent.width : 0`), not a binding.
SIZE = re.compile(r"(?<![\w.-])(" + SIZE_NAME + r")\s*" + OP + r"\s*([^;]+);")
ASSIGN = re.compile(r"(?<![\w.-])(?:self\.)?(" + SIZE_NAME + r")\s*([-+*/]?=(?!=))\s*([^;]+);")
HANDLER = re.compile(r"(?:=>|\bfunction\b[^{;]*)\s*\{")
GEOMETRY = re.compile(r"(?<![\w.-])(x|y|" + SIZE_NAME + r")\s*(:|<=>)")
IMPORT = re.compile(r"\b(?:import|export)\s*((?:\{[^}]*\}|\*)\s*from\s*)?\"([^\"]*)\"")
# Tap and Text rules know components by name: a renamed one would escape them.
RENAME = re.compile(r"\b(?:import|export)\s*\{[^}]*\bas\b")
GLOBAL_THEME = re.compile(r"\bglobal\s+Theme\b")
TEXT_BASES = {"Text", "TextInput"}


def strip(text, strings=False):
    """Comments (and string literals unless strings is set) blanked, line numbers kept."""
    def blank(m):
        if strings and m.group(0).startswith('"'):
            return m.group(0)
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


def enclosing(text, pos):
    """Index of the brace that opens the block holding pos, or None at file level."""
    depth = 0
    for i in range(pos - 1, -1, -1):
        depth += {"}": 1, "{": -1}.get(text[i], 0)
        if depth < 0:
            return i
    return None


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
    """(name, base, start, body) of each component."""
    out = []
    for m in COMPONENT.finditer(text):
        start = text.find("{", m.end())
        out.append((m.group(1), m.group(2), start, text[start:block(text, start) + 1]))
    return out


def active_touch(body):
    """A TouchArea that can act. An empty one with no id has no handler and no state anyone can
    read: it only stops the pointer from reaching what lies beneath."""
    for m in re.finditer(r"\bTouchArea\b", body):
        empty = re.match(r"TouchArea\s*\{\s*\}", body[m.start():])
        if not empty or re.search(r":=\s*$", body[:m.start()]):
            return True
    return False


def evaluate(expr, tokens):
    """Value in px at scale 1 of an expression made of Theme tokens and numbers, else None."""
    unknown = []

    def value(m):
        if m.group(1) not in tokens:
            unknown.append(m.group(1))
        return repr(tokens.get(m.group(1), 0.0))
    expr = re.sub(r"\bTheme\.([\w-]+)", value, expr)
    if unknown or not re.fullmatch(r"[\d.\s+\-*/()]+", expr):
        return None
    try:
        return float(eval(expr, {"__builtins__": {}}))  # only digits, operators and brackets
    except (ArithmeticError, SyntaxError):
        return None


def check_theme(theme):
    errors = []
    tokens = {}
    for m in LENGTH_PROPERTY.finditer(theme):
        value = TOKEN_VALUE.fullmatch(m.group(3))
        where = f"{THEME}:{line_of(theme, m.start())}: {m.group(2)}"
        if value is None:
            errors.append(f"{where} is not a px value times scale")
        elif m.group(1) != "out":
            errors.append(f"{where} is not an out property")
        else:
            tokens[m.group(2)] = float(value.group(1))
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
    return tokens, fonts, errors


def closure(defs, seeds):
    """seeds plus every component inheriting one of them."""
    out = set(seeds)
    grown = True
    while grown:
        grown = False
        for name, (base, _) in defs.items():
            if base in out and name not in out:
                out.add(name)
                grown = True
    return out


def instances(names):
    return re.compile(r"(?<![\w-])(" + "|".join(sorted(names)) + r")\s*\{")


def kinds(texts):
    """Tap components (an active TouchArea, or inheriting one), holders (components that hold a
    tap or a holder) and Text-based components."""
    defs = {name: (base, body) for text in texts.values() for name, base, _, body in components(text)}
    taps = closure(defs, {n for n, (base, body) in defs.items() if base == "TouchArea" or active_touch(body)})
    holders = set()
    grown = True
    while grown:
        grown = False
        held = instances(taps | holders)
        for name, (_, body) in defs.items():
            if name not in taps and name not in holders and held.search(body):
                holders.add(name)
                grown = True
    holders = closure(defs, holders) - taps
    texts_based = closure(defs, TEXT_BASES) - TEXT_BASES
    return defs, taps, holders, texts_based


def size_errors(name, text, pos, what, sizes, tokens, strict):
    """Strict: each size is a Theme token of at least touch. Otherwise: a size that evaluates
    under touch."""
    errors = []
    touch = tokens.get("touch", MIN_TOUCH_PX)
    for prop, op, value in sizes:
        if strict:
            token = re.fullmatch(r"\s*Theme\.([\w-]+)\s*", value)
            bad = op != ":" or token is None or tokens.get(token.group(1), 0) < touch
            msg = "is not a Theme token of at least touch"
        else:
            px = evaluate(value, tokens)
            bad = px is not None and px < touch
            msg = "is under touch"
        if bad:
            errors.append(f"{name}:{line_of(text, pos)}: {what} {prop} {msg}")
    return errors


def sizes_in(body, offset):
    """Sizes bound in a block, and assigned to it (self or bare name) by its own handlers."""
    out = [(offset + s.start(), s.group(1), s.group(2), s.group(3)) for s in SIZE.finditer(top_level(body))]
    for h in HANDLER.finditer(body):
        start = h.end() - 1
        if enclosing(body, start) == 0:
            code = body[start:block(body, start) + 1]
            out += [(offset + start + a.start(), a.group(1), a.group(2), a.group(3)) for a in ASSIGN.finditer(code)]
    return out


def check_tap_sizes(name, text, taps, holders, tokens):
    """Where a tap or a holder is used or inherited, and in the element around it."""
    errors = []
    for m in instances(taps | holders).finditer(text):
        kind = m.group(1)
        strict = kind in taps
        what = kind if strict else f"{kind} (holds a tap)"
        start = m.end() - 1
        for pos, prop, op, value in sizes_in(text[start:block(text, start) + 1], start):
            errors += size_errors(name, text, pos, what, [(prop, op, value)], tokens, strict)
        ident = re.search(r"(?<![\w-])([\w-]+)\s*:=\s*$", text[:m.start()])
        if ident:
            for s in re.finditer(r"(?<![\w.-])" + re.escape(ident.group(1)) + r"\.(" + SIZE_NAME
                                 + r")\s*" + OP + r"\s*([^;]+);", text):
                errors += size_errors(name, text, s.start(), what, [s.groups()], tokens, strict)
        if text[:m.start()].rstrip().endswith("inherits " + kind):
            continue
        parent = enclosing(text, m.start())
        if parent is not None:
            for pos, prop, op, value in sizes_in(text[parent:block(text, parent) + 1], parent):
                errors += size_errors(name, text, pos, f"parent of {kind}", [(prop, op, value)], tokens, False)
    return errors


def check_imports(name, raw, files):
    errors = []
    code, bare = strip(raw, strings=True), strip(raw)
    for m in RENAME.finditer(bare):
        errors.append(f"{name}:{line_of(raw, m.start())}: renamed import or export")
    for m in re.finditer(r"std-widgets", code):
        errors.append(f"{name}:{line_of(raw, m.start())}: std-widgets used")
    # The tokens are validated in theme.slint only: another Theme would bypass them.
    themes = list(GLOBAL_THEME.finditer(bare))
    if name == THEME and not themes:
        errors.append(f"{THEME}: no global Theme")
    for m in themes[1:] if name == THEME else themes:
        errors.append(f"{name}:{line_of(raw, m.start())}: a second global Theme")
    for m in IMPORT.finditer(code):
        path = m.group(2)
        target = posixpath.normpath(posixpath.join(posixpath.dirname(name), path))
        if (m.group(1) or path.endswith(".slint")) and target not in files:
            errors.append(f"{name}:{line_of(raw, m.start())}: import of {path}, not a file of the ui folder")
    return errors


def check(files):
    """files: {name: content}. Returns the list of errors."""
    if THEME not in files:
        return [f"{THEME}: missing"]
    tokens, fonts, errors = check_theme(strip(files[THEME]))
    texts = {name: strip(raw) for name, raw in files.items() if name != THEME}
    defs, taps, holders, text_based = kinds(texts)
    windows = 0

    for name, raw in sorted(files.items()):
        errors += check_imports(name, raw, files)
    for name, text in sorted(texts.items()):
        for m in LENGTH.finditer(text):
            errors.append(f"{name}:{line_of(text, m.start())}: length {m.group(0)} outside {THEME}")
        for m in FONT_SIZE.finditer(text):
            token = re.fullmatch(r"\s*Theme\.([\w-]+)\s*", m.group(2))
            if m.group(1) != ":" or token is None or token.group(1) not in fonts:
                errors.append(f"{name}:{line_of(text, m.start())}: font-size not from a Theme.fs-* token")
        for m in FONT_ALIAS.finditer(text):
            errors.append(f"{name}:{line_of(text, m.start())}: property bound to a font-size")
        for comp, base, start, body in components(text):
            if comp in text_based:
                for m in LENGTH_ALIAS.finditer(top_level(body)):
                    errors.append(f"{name}:{line_of(text, start + m.start())}: {comp} is a Text with a "
                                  f"<=> length property")
            # A Text without font-size takes the window's default-font-size.
            if base == "Window":
                windows += 1
                if not re.search(r"\bdefault-font-size\s*:", top_level(body)):
                    errors.append(f"{name}: {comp} has no default-font-size from a Theme.fs-* token")
        if taps:
            errors += check_tap_sizes(name, text, taps, holders, tokens)
        if name != TAPS:
            for m in re.finditer(r"\bTouchArea\b", text):
                errors.append(f"{name}:{line_of(text, m.start())}: TouchArea outside {TAPS}")
            continue
        for m in re.finditer(r"\bTouchArea\s*\{", text):
            start = m.end() - 1
            if GEOMETRY.search(top_level(text[start:block(text, start) + 1])):
                errors.append(f"{name}:{line_of(text, m.start())}: TouchArea with its own geometry")
        for comp, base, start, body in components(text):
            if comp not in taps or base in taps:
                continue
            for prop in ("min-width", "min-height"):
                if not re.search(r"\b" + prop + r"\s*:\s*Theme\.touch\s*;", top_level(body)):
                    errors.append(f"{name}: {comp} has a TouchArea but no {prop}: Theme.touch")
            for pos, prop, op, value in sizes_in(body, start):
                errors += size_errors(name, text, pos, comp, [(prop, op, value)], tokens, True)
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
                    files[os.path.relpath(path, folder).replace(os.sep, "/")] = fh.read()
    errors = check(files)
    for e in errors:
        print(f"FAILED: {e}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
