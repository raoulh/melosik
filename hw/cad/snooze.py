"""Snooze pad under the opening of the top, and the frame that stops it.

The four leaves of the base guide the pad and push it up, its block resting under the roof. Pressed,
it works the two switches through two thin tabs, then lands on the frame: whatever the push, a switch
takes no more than what bends its tab."""

import math

from build123d import Cylinder, Part, Plane, Pos, RectangleRounded, Rot, Sphere, extrude

import controls
from shapes import *  # noqa: F403

T = TOUCH
ANCHORS = [(PAD["x"] + i * T["anchor"][0], PAD["y"] + j * T["anchor"][1]) for i in (-1, 1) for j in (-1, 1)]
PRELOAD = 0.3  # the leaves are bent by this much at rest: they hold the pad against the roof


def levels(outer):
    """Heights: anchors of the leaves (underside), base of the pad at rest, top of its block, upper
    face of the board."""
    boss = min(controls.surface(outer, x, y) for x, y in ANCHORS) - INSERT["depth"] - INSERT["wall"]
    anchor = boss - T["leaf_t"]
    return dict(boss=boss, anchor=anchor, base=anchor - PRELOAD, roof=controls.heights(outer)["pad"],
                board=anchor - T["post"])


def bosses(outer):
    z = levels(outer)["boss"]
    parts = [controls.hanging(outer, x, y, z) for x, y in ANCHORS]
    add, cut = parts[0]
    for boss, insert in parts[1:]:
        add, cut = add + boss, cut + insert
    return add, cut


def rounded(x0, x1, y0, y1, corner, z0, z1):
    sketch = Pos((x0 + x1) / 2, (y0 + y1) / 2) * RectangleRounded(x1 - x0, y1 - y0, corner)
    return extrude(Plane.XY.offset(z0) * sketch, amount=z1 - z0)


def hollow(outer):
    """What is taken off the top of the pad: a trough 1 mm deep on its axis, for the finger."""
    x, y = PAD["x"], PAD["y"]
    r = (PAD["half_w"] - 1) ** 2 / 2 + 0.5
    slope = math.degrees(math.atan((controls.surface(outer, x, y + 8) - controls.surface(outer, x, y - 8)) / 16))
    half = PAD["half_l"] - PAD["half_w"]
    trough = Rot(0, 90, 0) * Cylinder(r, 2 * half)
    trough += Pos(-half, 0, 0) * Sphere(r)
    trough += Pos(half, 0, 0) * Sphere(r)
    return Pos(x, y, controls.surface(outer, x, y)) * Rot(slope, 0, 0) * Pos(0, 0, r - T["hollow"]) * trough


def leaf(x, y, z):
    """From an anchor to the lug at the middle of the pad. z: height of the anchor above the base."""
    side = 1 if x > PAD["x"] else -1
    root, tip = x, PAD["x"] + side * (T["lug"] / 2 - 0.5)
    # Bent, it is drawn straight between its ends: at 1.6 mm over 22, the error is a few hundredths.
    flat = x - side * BOSS / 2
    lower = [(root, z), (flat, z), (PAD["x"] + side * T["lug"] / 2, 0), (tip, 0)]
    points = lower + [(px, pz + T["leaf_t"]) for px, pz in reversed(lower)]
    return prism_y(points, y - T["leaf_w"] / 2, y + T["leaf_w"] / 2)


def tabs(base):
    """Beams held at both ends in the base of the pad, one over each plunger."""
    half, w = T["tab_len"] / 2, T["tab_w"] / 2
    return [box(PAD["x"] + dx - half, PAD["x"] + dx + half, PAD["y"] - w, PAD["y"] + w, base, base + T["tab_t"])
            for dx in T["plungers"]]


def snooze_pad(outer, bend=PRELOAD, with_tabs=True):
    """bend: height of the anchors above the base, 0 as printed. The base stays at its height at
    rest: the anchors move."""
    z = levels(outer)
    x, y, base = PAD["x"], PAD["y"], z["base"]
    s = rounded(x - T["half_x"], x + T["half_x"], y - T["half_y"], y + T["half_y"], T["corner"], base, z["roof"])
    # Beside its land the roof dips lower toward the edges: the corners of the block stay under it.
    skin = z["roof"] - T["relief"]
    s -= rounded(x - 40, x + 40, y - 30, y + 30, 1, skin, z["roof"] + 1) - controls.pill(PAD, PAD["rim"], skin - 1, FAR)
    s += (controls.pill(PAD, -T["play"], base, FAR) & outer) - hollow(outer)
    side = T["tab_w"] / 2 + T["tab_side"]
    for dx in T["plungers"]:
        half = T["tab_len"] / 2
        s -= box(x + dx - half, x + dx + half, y - side, y + side, base - 1, base + T["tab_t"] + T["tab_room"])
    if with_tabs:
        for tab in tabs(base):
            s += tab
    for i in (-1, 1):
        strip = y + i * T["anchor"][1]
        near, far = y + i * (T["half_y"] - 0.5), strip + i * T["leaf_w"] / 2
        s += box(x - T["lug"] / 2, x + T["lug"] / 2, min(near, far), max(near, far), base, base + T["leaf_t"])
    for ax, ay in ANCHORS:
        s += cyl_z(ax, ay, BOSS, base + bend, base + bend + T["leaf_t"])
        s += Pos(0, 0, base) * leaf(ax, ay, bend)
    for ax, ay in ANCHORS:
        s -= cyl_z(ax, ay, hole(M3), base - 1, base + 5)
    return single(s, "snooze-pad")


def snooze_stop(outer):
    f, z = TOUCH_FRAME, levels(outer)["board"]
    wx, wy = f["window"]
    s = rounded(f["x0"], f["x1"], f["y0"], f["y1"], f["corner"], z, z + T["stop"])
    for x, y in ANCHORS:
        s += cyl_z(x, y, BOSS, z, z + T["post"])
    s -= box(PAD["x"] - wx, PAD["x"] + wx, PAD["y"] - wy, PAD["y"] + wy, z - 1, z + 20)
    for x, y in ANCHORS:
        s -= cyl_z(x, y, hole(M3), z - 1, z + 20)
    return single(s, "snooze-stop")


def snooze_circuit(outer) -> Part:
    f, z = TOUCH_FRAME, levels(outer)["board"]
    s = rounded(f["x0"], f["x1"], f["y0"], f["y1"], f["corner"], z - STRIP_T, z)
    for x, y in ANCHORS:
        s -= cyl_z(x, y, M3, z - STRIP_T - 1, z + 1)
    return s
