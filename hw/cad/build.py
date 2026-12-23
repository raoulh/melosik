"""Builds the printed parts: STL in print orientation, STEP and views, then the checks.

    python3 build.py <folder>
"""

import sys
from pathlib import Path

from build123d import Compound, export_step

import check
from envelopes import ENVELOPES
from params import *
from parts import PARTS
from render import mesh, render
from shapes import FAR, box

COLOURS = [(222, 214, 200), (150, 178, 190), (200, 170, 130), (170, 190, 150), (190, 160, 180),
           (160, 200, 200), (210, 150, 140), (150, 160, 210), (205, 195, 120)]
BOUGHT = (120, 120, 125)


def cut_at(x):
    """What is left of the plane at x, seen from the right."""
    return lambda shape: shape & box(-FAR, x, -FAR, FAR, -FAR, FAR)


def cut_top(shape):
    """What is below the axis of the speaker and of the screen, seen from above."""
    return shape & box(-FAR, FAR, -FAR, FAR, -FAR, d.SCREEN["z"])


SCREEN = ("screen", "screen-tail", "screen-adapter", "clamp-foam", "clamp-heads")
SPEAKER = ("speaker", "speaker-heads", "magnets", "radiator")
BOARDS = ("ups", "amp", "bridge", "rp2040", "usb-plug", "luckfox")
OPENED = tuple(name for name in PARTS if name != "rear-cap")
SECTION_X = (d.UPS["x0"] + d.UPS["x1"]) / 2

# File name: shapes shown, azimuth, elevation, transformation.
VIEWS = {
    "front": ((*PARTS, "screen", "speaker"), 30, 22, None),
    "back": ((*PARTS, *SCREEN, "speaker"), 150, 22, None),
    "back-open": ((*OPENED, *BOARDS, "radiator"), 150, 22, None),
    "under": ((*PARTS, *BOARDS), 150, -35, None),
    "chamber-back": (("chamber-back",), 160, 25, None),
    "drawer": (("drawer", "bridge-support", *BOARDS), 150, 30, None),
    "drawer-front": (("drawer", "bridge-support", *BOARDS), 30, 30, None),
    "rear-cap": (("rear-cap",), 20, 20, None),
    "plinth": (("plinth",), 30, 35, None),
    "body-inside": (("body",), 160, 40, None),
    "body-front": (("body",), 20, 15, None),
    "face-inside": (("face",), 160, 25, None),
    "speaker-ring": (("speaker-ring",), 200, 25, None),
    "screen-clamp": (("screen-clamp",), 30, 25, None),
    "screen-section": ((*PARTS, *SCREEN), 270, 0, cut_at(d.SCREEN["x"])),
    "speaker-section": ((*PARTS, *SPEAKER), 270, 0, cut_at(d.SPK["x"])),
    "electronics-section": ((*PARTS, *SCREEN, *BOARDS), 270, 0, cut_at(SECTION_X)),
    "top-section": ((*PARTS, *SCREEN, *SPEAKER, *BOARDS), 0, 89, cut_top),
}


def views(parts, folder):
    colours = {name: COLOURS[i % len(COLOURS)] for i, name in enumerate(PARTS)}
    for view, (names, azimuth, elevation, change) in VIEWS.items():
        shown = []
        for name in names:
            shape = parts[name] if name in parts else ENVELOPES[name]()
            shape = change(shape) if change else shape
            if shape.solids():
                shown.append((*mesh(shape), colours.get(name, BOUGHT)))
        render(shown, folder / f"a-{view}.png", azimuth, elevation, 700)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    parts = {name: part.build() for name, part in PARTS.items()}
    for name, shape in parts.items():
        check.write_stl(folder, name, shape)
        export_step(shape, str(folder / f"a-{name}.step"))
    export_step(Compound(label="enclosure-a", children=list(parts.values())),
                str(folder / "enclosure-a.step"))
    views(parts, folder)
    return 0 if check.run(parts, folder) else 1


if __name__ == "__main__":
    sys.exit(main())
