"""Top of the body: openings of the snooze pad, the knob, the standby button and the light sensor,
what holds the encoder and the board of the button under the roof, and the cap of the button."""

from build123d import Axis, Box, Cone, Pos, RectangleRounded, Plane, Sphere, extrude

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


def openings(outer, snooze=True, light_sensor=True):
    """(material added under the outer form, material removed), without what an option leaves out."""
    z = heights(outer)
    knob, button = (KNOB["x"], KNOB["y"]), (STANDBY["x"], STANDBY["y"])
    add = pill(PAD, PAD["rim"], z["pad"], FAR) if snooze else Part()
    add += cyl_z(*knob, KNOB["land"], z["encoder"], FAR)
    add += cyl_z(*button, STANDBY["land"], z["button"], FAR)
    add &= outer

    depth = KNOB["dish"] + 12
    r = d.ENC["knob"] / 2 + KNOB["gap"]
    cut = pill(PAD, 0, z["pad"] - 20, FAR) if snooze else Part()
    cut += Pos(*knob, z["dish"] + depth / 2) * Cone(r, r + KNOB["flare"] * depth, depth)
    cut += cyl_z(*knob, hole(ENC_HOLE), z["encoder"] - 1, z["dish"] + 1)
    cut += cyl_z(*button, STANDBY["hole"], z["button"] - 20, FAR)
    if light_sensor:
        roof = surface(outer, LIGHT["x"], LIGHT["y"]) - TOP_ROOF - 3
        cut += cyl_z(LIGHT["x"], LIGHT["y"], LIGHT["d"], roof, FAR)
    return add, cut


def hanging(outer, x, y, z):
    """Boss under the roof for an insert put in from below, down to z: (material, hole)."""
    r, top = BOSS / 2, surface(outer, x, y)
    if top - z < INSERT["depth"] + INSERT["wall"]:
        raise ValueError(f"{top - z:.2f} mm of material for the insert at ({x}, {y})")
    # The body is printed on its front: the boss starts at 45 degrees from the roof.
    rise = top - z
    boss = cyl_z(x, y, BOSS, z, top)
    boss += prism_x([(y, z), (y - r, z), (y - r - rise, top), (y, top)], x - r, x + r)
    return boss & outer, cyl_z(x, y, INSERT["d"], z - 1, z + INSERT["depth"])


def rim(outer):
    """Heights of the surface around the hole of the standby button."""
    r, turns = STANDBY["hole"] / 2, [math.radians(15 * i) for i in range(24)]
    return [surface(outer, STANDBY["x"] + r * math.cos(a), STANDBY["y"] + r * math.sin(a)) for a in turns]


def standby_level(outer):
    """Upper face of the board of the standby button."""
    return heights(outer)["button"] - STANDBY_CAP["lift"] - STANDBY_CAP["flange"] - B3F["top"]


def standby_cap(outer):
    """Cap at rest on the plunger. It goes in from below, before the board."""
    x, y, cap = STANDBY["x"], STANDBY["y"], STANDBY_CAP
    low, top = standby_level(outer) + B3F["top"], min(rim(outer))
    r, edge = STANDBY["hole"] / 2 - cap["play"], cap["chamfer"]
    s = cyl_z(x, y, STANDBY["hole"] + 2 * cap["lap"], low, low + cap["flange"])
    s += cyl_z(x, y, 2 * r, low, top - edge)
    s += Pos(x, y, top - edge / 2) * Cone(r, r - edge, edge)
    # Hollow for the fingertip, which has to follow the cap below the surface.
    half = r - 2 * edge
    ball = (half ** 2 + cap["hollow"] ** 2) / (2 * cap["hollow"])
    return s - Pos(x, y, top - cap["hollow"] + ball) * Sphere(ball)


def standby_circuit(outer):
    b, z = STANDBY_BOARD, standby_level(outer)
    s = box(b["x0"], b["x1"], b["y0"], b["y1"], z - STRIP_T, z)
    for x, y in b["screws"]:
        s -= cyl_z(x, y, M3, z - STRIP_T - 1, z + 1)
    return s


def fixings_on_top(outer):
    """(material, holes): seat against the rotation of the encoder, bosses of the standby board."""
    z = heights(outer)["encoder"]
    w, h = (side + 2 * ENC_FIT for side in ENC_BODY)
    x0, x1 = KNOB["x"] - w / 2, KNOB["x"] + w / 2
    y0, y1, wall = KNOB["y"] - h / 2, KNOB["y"] + h / 2, ENC_FRAME["wall"]
    # Open at the rear, where a fourth side would touch the plate of the drawer.
    add = box(x0 - wall, x1 + wall, y0 - wall, y1, z - ENC_FRAME["h"], z)
    add -= box(x0, x1, y0, y1 + 1, z - ENC_FRAME["h"] - 1, z + 1)
    cut = None
    for x, y in STANDBY_BOARD["screws"]:
        boss, insert = hanging(outer, x, y, standby_level(outer))
        add += boss
        cut = insert if cut is None else cut + insert
    return add, cut
