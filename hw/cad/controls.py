"""Openings of the top of the body: snooze pad, knob, standby button, light sensor."""

from build123d import Axis, Cone, Pos, RectangleRounded, Plane, extrude

from shapes import *  # noqa: F403


def surface(outer, x, y):
    """Height of the outer form above (x, y)."""
    # A line, not a thin cylinder: that boolean sometimes comes out empty, and reads as 0 high.
    crossed = outer.intersect(Axis((x, y, 0), (0, 0, 1)))
    if not crossed:
        raise ValueError(f"no outer form above ({x}, {y})")
    return max(vertex.Z for vertex in crossed.vertices())


def lowest(outer, at, offsets):
    return min(surface(outer, at["x"] + dx, at["y"] + dy) for dx, dy in offsets)


def heights(outer):
    """Undersides of the material around the pad and the button, floor of the dish and plane on
    which the encoder is fixed. The surface slopes: each one follows from its lowest point."""
    dx, dy = PAD["half_l"] + PAD["rim"], PAD["half_w"] + PAD["rim"]
    pad = lowest(outer, PAD, [(i * dx, j * dy) for i in (-1, 0, 1) for j in (-1, 1)])
    r = STANDBY["land"] / 2
    button = lowest(outer, STANDBY, [(i * r, j * r) for i in (-1, 1) for j in (-1, 1)])
    r = d.ENC["knob"] / 2 + KNOB["gap"] + DISH_PROBE
    dish = lowest(outer, KNOB, [(0, 0), (r, 0), (-r, 0), (0, r), (0, -r)]) - KNOB["dish"]
    return dict(pad=pad - TOP_ROOF, button=button - TOP_ROOF, dish=dish, encoder=dish - KNOB["panel"])


def pill(at, grow, z0, z1):
    w, h = 2 * (at["half_l"] + grow), 2 * (at["half_w"] + grow)
    # A radius of exactly half the width leaves no straight end, which build123d refuses.
    sketch = Pos(at["x"], at["y"]) * RectangleRounded(w, h, h / 2 - 0.01)
    return extrude(Plane.XY.offset(z0) * sketch, amount=z1 - z0)


def openings(outer):
    """(material added under the outer form, material removed)."""
    z = heights(outer)
    knob, button = (KNOB["x"], KNOB["y"]), (STANDBY["x"], STANDBY["y"])
    add = pill(PAD, PAD["rim"], z["pad"], FAR)
    add += cyl_z(*knob, KNOB["land"], z["encoder"], FAR)
    add += cyl_z(*button, STANDBY["land"], z["button"], FAR)
    add &= outer

    depth = KNOB["dish"] + 12
    r = d.ENC["knob"] / 2 + KNOB["gap"]
    cut = pill(PAD, 0, z["pad"] - 20, FAR)
    cut += Pos(*knob, z["dish"] + depth / 2) * Cone(r, r + KNOB["flare"] * depth, depth)
    cut += cyl_z(*knob, hole(ENC_HOLE), z["encoder"] - 1, z["dish"] + 1)
    cut += cyl_z(*button, STANDBY["hole"], z["button"] - 20, FAR)
    roof = surface(outer, LIGHT["x"], LIGHT["y"]) - TOP_ROOF - 3
    cut += cyl_z(LIGHT["x"], LIGHT["y"], LIGHT["d"], roof, FAR)
    return add, cut
