#!/usr/bin/env python3
"""Tests of check_slint.py: one accepted set of files, one rejected case per rule."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check_slint  # noqa: E402

THEME = """export global Theme {
    in property <float> scale: 1.0;
    // A comment with 3px is ignored.
    out property <length> fs-body: 28px * scale;
    out property <length> fs-big: 80px * scale;
    out property <length> touch: 88px * scale;
    out property <length> gap: 24px * scale;
}
"""
COMPONENTS = """import { Theme } from "theme.slint";
export component Tap inherits Rectangle {
    callback clicked;
    min-height: Theme.touch;
    TouchArea { clicked => { root.clicked(); } }
}
export component Label inherits Text {
    font-size: Theme.fs-body;
    text: "12px in a string";
}
"""
SCREEN = """import { Theme } from "theme.slint";
export component Screen inherits Rectangle {
    width: Theme.gap * 2;
    Text { font-size: Theme.fs-big; }
}
"""
GOOD = {"theme.slint": THEME, "components.slint": COMPONENTS, "screen.slint": SCREEN}


def edit(name, old, new):
    files = dict(GOOD)
    assert old in files[name], old
    files[name] = files[name].replace(old, new)
    return files


class CheckSlint(unittest.TestCase):
    def test_accepts_the_good_files(self):
        self.assertEqual(check_slint.check(GOOD), [])

    def assert_rejected(self, files, text):
        errors = check_slint.check(files)
        self.assertTrue(any(text in e for e in errors), errors)

    def test_rejects_a_pixel_value_outside_the_theme(self):
        self.assert_rejected(edit("screen.slint", "Theme.gap * 2", "40px"), "screen.slint:3: pixel value 40px")
        self.assert_rejected(edit("screen.slint", "Theme.gap * 2", "-2.5phx"), "pixel value -2.5phx")

    def test_rejects_text_under_the_minimum(self):
        self.assert_rejected(edit("theme.slint", "fs-body: 28px", "fs-body: 26px"), "fs-body is 26px, under 28px")

    def test_rejects_a_theme_without_font_tokens(self):
        files = edit("theme.slint", "fs-body: 28px", "body: 28px")
        files["theme.slint"] = files["theme.slint"].replace("fs-big", "big")
        self.assert_rejected(files, "no fs-* font size token")

    def test_rejects_a_font_size_not_from_a_token(self):
        self.assert_rejected(edit("screen.slint", "Theme.fs-big;", "Theme.gap;"), "font-size not from a Theme.fs-* token")
        self.assert_rejected(edit("theme.slint", "    in property", "    font-size: 12px;\n    in property"), "font-size set in the theme")

    def test_rejects_a_small_or_missing_touch_token(self):
        self.assert_rejected(edit("theme.slint", "touch: 88px", "touch: 64px"), "touch token missing or under 88px")
        self.assert_rejected(edit("theme.slint", "touch: 88px", "tap: 88px"), "touch token missing")

    def test_rejects_a_touch_area_outside_the_components(self):
        self.assert_rejected(edit("screen.slint", "    Text {", "    TouchArea {}\n    Text {"), "screen.slint:4: TouchArea outside")

    def test_rejects_a_touch_area_without_the_minimum_height(self):
        self.assert_rejected(edit("components.slint", "    min-height: Theme.touch;\n", ""), "Tap has a TouchArea but no min-height")

    def test_rejects_a_missing_theme(self):
        files = dict(GOOD)
        del files["theme.slint"]
        self.assert_rejected(files, "theme.slint: missing")


if __name__ == "__main__":
    unittest.main()
