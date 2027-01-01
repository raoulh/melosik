"""Builds the printed parts: STL in print orientation, STEP and views, then the checks.

    python3 build.py <folder>
"""

import sys
from pathlib import Path

from build123d import Compound, export_step

import check
from envelopes import ENVELOPES
from params import *
from parts import BODIES, PARTS, PRINTED, kept
from render import mesh, render
from shapes import FAR, Pos, box

COLOURS = [(222, 214, 200), (150, 178, 190), (200, 170, 130), (170, 190, 150), (190, 160, 180),
           (160, 200, 200), (210, 150, 140), (150, 160, 210), (205, 195, 120),
           (235, 150, 90), (140, 190, 150)]
BOUGHT = (120, 120, 125)


def cut_at(x):
    """What is left of the plane at x, seen from the right."""
    return lambda name, shape: shape & box(-FAR, x, -FAR, FAR, -FAR, FAR)


def cut_top(name, shape):
    """What is below the axis of the speaker and of the screen, seen from above."""
    return shape & box(-FAR, FAR, -FAR, FAR, -FAR, d.SCREEN["z"])


def cut_snooze(name, shape):
    """What stands behind the middle of the snooze pad, under the top only."""
    return shape & box(-FAR, FAR, PAD["y"], FAR, 90, FAR)


SCREEN = ("screen", "screen-tail", "screen-adapter", "clamp-foam", "clamp-heads")
SPEAKER = ("speaker", "speaker-heads", "magnets", "radiator")
BOARDS = ("ups", "ups-posts", "cell-plate", "plate-screws", "amp", "amp-fuse", "amp-wires", "bridge", "button-plug", "button-wires",
          "rp2040", "usb-plug", "usb-joints", "usb-cable", "luckfox", "luckfox-plug")
CONTROLS = ("encoder", "knob", "snooze-circuit", "snooze-plug", "snooze-switches", "snooze-screws",
            "standby-circuit", "standby-plug", "standby-switch", "standby-screws", "light-board", "light-wires")
CLOSED = (*PARTS, *CONTROLS, "screen", "speaker", "feet")
OPENED = tuple(name for name in PARTS if name != "rear-cap")
# How far each part stands from its place in the exploded view.
APART = {
    "speaker-ring": (0, -230, 0), "face": (0, -130, 0), "speaker": (0, -65, 0),
    "screen": (0, -65, 0), "screen-clamp": (0, -65, -170), "chamber-back": (0, 90, 0),
    "radiator": (0, 160, 0), "drawer": (0, 190, 0),
    "amp-spacer": (0, 190, 0), "jack-key": (0, 190, 0),
    **{name: (0, 190, 0) for name in BOARDS}, "rear-cap": (0, 330, 0), "plinth": (0, 0, -80),
    "feet": (0, 0, -110),
    "knob": (0, 0, 130), "encoder": (0, 0, 105), "snooze-pad": (0, 0, 130),
    "snooze-switches": (0, 0, 95), "snooze-circuit": (0, 0, 95), "snooze-plug": (0, 0, 95), "snooze-stop": (0, 0, 70),
    "standby-cap": (0, 0, 130), "standby-switch": (0, 0, 105), "standby-circuit": (0, 0, 105),
    "standby-plug": (0, 0, 105),
}


def explode(name, shape):
    return Pos(*APART.get(name, (0, 0, 0))) * shape


SECTION_X = (d.UPS["x0"] + d.UPS["x1"]) / 2

# File name: shapes shown, azimuth, elevation, transformation.
VIEWS = {
    "front": (CLOSED, 30, 22, None),
    "back": (CLOSED, 150, 22, None),
    "top": (CLOSED, 0, 89, None),
    "side": (CLOSED, 90, 0, None),
    "exploded": ((*PARTS, *(name for name in APART if name not in PARTS)), 55, 25, explode),
    "back-open": ((*OPENED, *BOARDS, *CONTROLS, "radiator"), 150, 22, None),
    "under": ((*PARTS, *BOARDS, "feet"), 150, -35, None),
    "chamber-back": (("chamber-back",), 160, 25, None),
    "drawer": (("drawer", "amp-spacer", "jack-key", *BOARDS), 150, 30, None),
    "drawer-front": (("drawer", "amp-spacer", "jack-key", *BOARDS), 30, 30, None),
    "amp-supply": (("drawer", "ups", "amp", "amp-fuse", "amp-wires"), 35, 25, None),
    "cell-plate": (("drawer", "ups", "ups-posts", "cell-plate", "plate-screws"), 40, 12, None),
    "jack-section": (("drawer", "jack-key", "jack", "charger-plug", "rear-cap"), 270, 0, cut_at(d.JACK["x"])),
    "jack-inside": (("drawer", "jack-key", "jack"), 325, 25, None),
    "rear-cap": (("rear-cap",), 20, 20, None),
    "plinth": (("plinth",), 30, 35, None),
    "body-inside": (("body",), 160, 40, None),
    "body-front": (("body",), 20, 15, None),
    "face-inside": (("face",), 160, 25, None),
    "speaker-ring": (("speaker-ring",), 200, 25, None),
    "screen-clamp": (("screen-clamp",), 30, 25, None),
    "snooze-pad": (("snooze-pad",), 30, -35, None),
    "snooze-stop": (("snooze-stop",), 30, 35, None),
    "standby-cap": (("standby-cap",), 30, 35, None),
    "standby-section": (("body", "standby-cap", *CONTROLS), 270, 0, cut_at(STANDBY["x"])),
    "controls-under": (("snooze-pad", "snooze-stop", "standby-cap", *CONTROLS), 150, -30, None),
    "controls-section": (("body", "snooze-pad", "snooze-stop", *CONTROLS), 270, 0,
                         cut_at(PAD["x"])),
    "snooze-section": (("body", "snooze-pad", "snooze-stop", *CONTROLS), 0, 0, cut_snooze),
    "screen-section": ((*PARTS, *SCREEN), 270, 0, cut_at(d.SCREEN["x"])),
    "speaker-section": ((*PARTS, *SPEAKER), 270, 0, cut_at(d.SPK["x"])),
    "electronics-section": ((*PARTS, *SCREEN, *BOARDS, *CONTROLS), 270, 0, cut_at(SECTION_X)),
    "top-section": ((*PARTS, *SCREEN, *SPEAKER, *BOARDS), 0, 89, cut_top),
}


# Of each other body, without the parts it leaves out.
BODY_VIEWS = ("top", "body-inside", "controls-section", "snooze-section")


def views(parts, folder):
    for view in VIEWS:
        draw(parts, VIEWS[view], folder / f"a-{view}.png")
    for name in BODIES:
        mine = kept(name, parts | {"body": PRINTED[name].shape()})
        for view in BODY_VIEWS:
            names, *how = VIEWS[view]
            draw(mine, (kept(name, dict.fromkeys(names)), *how), folder / f"a-{name}-{view.removeprefix('body-')}.png")


def draw(parts, view, path):
    names, azimuth, elevation, change = view
    colours = {name: COLOURS[i % len(COLOURS)] for i, name in enumerate(PARTS)}
    shown = []
    for name in names:
        shape = parts[name] if name in parts else ENVELOPES[name]()
        shape = change(name, shape) if change else shape
        if shape.solids():
            shown.append((*mesh(shape), colours.get(name, BOUGHT)))
    render(shown, path, azimuth, elevation, 700)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    parts = {name: part.shape() for name, part in PARTS.items()}
    for name, part in PRINTED.items():
        check.write_stl(folder, name, part.flat())
        export_step(part.flat(), str(folder / f"a-{name}.step"))
    export_step(Compound(label="enclosure-a", children=list(parts.values())),
                str(folder / "enclosure-a.step"))
    views(parts, folder)
    return 0 if check.run(parts, folder) else 1


if __name__ == "__main__":
    sys.exit(main())
