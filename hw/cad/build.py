"""Builds the printed parts: STL in print orientation, STEP and views, then the checks.

    python3 build.py <folder>
"""

import sys
from pathlib import Path

from build123d import Compound, export_step

import check
from envelopes import ENVELOPES
from params import d
from parts import PARTS, box
from render import mesh, render

COLOURS = [(222, 214, 200), (150, 178, 190), (200, 170, 130), (170, 190, 150), (190, 160, 180)]
BOUGHT = (120, 120, 125)


def section(shape):
    """What is left of the plane through the speaker axis, seen from the right."""
    return shape & box(-10, d.SPK["x"], -30, d.D + 30, -10, d.H + 40)


# File name: shapes shown, azimuth, elevation, transformation.
VIEWS = {
    "front": (tuple(PARTS), 30, 22, None),
    "back": (tuple(PARTS), 150, 22, None),
    "front-shell-inside": (("front-shell",), 160, 40, None),
    "screen-frame": (("front-shell", "screen-frame"), 160, 25, None),
    "chamber-back": (("chamber-back",), 25, 15, None),
    "top-below": (("top",), 20, -45, None),
    "drawer": (("drawer",), 215, 25, None),
    "chamber-section": (("front-shell", "chamber-back", "top", "speaker", "radiator"), 270, 0, section),
}


def views(parts, folder):
    colours = {name: COLOURS[i % len(COLOURS)] for i, name in enumerate(PARTS)}
    for view, (names, azimuth, elevation, change) in VIEWS.items():
        shown = []
        for name in names:
            shape = parts[name] if name in parts else ENVELOPES[name]()
            shown.append((*mesh(change(shape) if change else shape), colours.get(name, BOUGHT)))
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
    return 0 if check.run(parts, folder, vendor=True) else 1


if __name__ == "__main__":
    sys.exit(main())
