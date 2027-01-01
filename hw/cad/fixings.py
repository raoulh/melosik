"""What the body carries for the parts behind it: drawer, chamber back, rear cap, plinth, light sensor."""

import controls
from shapes import *  # noqa: F403

FLOOR = d.FORM["z0"]
INSIDE_FLOOR = FLOOR + d.E
REACH = INSERT["depth"] + INSERT["wall"]
DRAWER_Y = d.D - d.E + d.BLOCK[0]  # front face of the rear plate of the drawer


def drawer_bosses():
    """Bosses the rear plate of the drawer closes on, with a 45 degree start towards the front."""
    add, r = Part(), BOSS / 2
    for x, z in DRAWER_SCREWS:
        side = -1 if x < d.UPS["x0"] else 1
        near, far = x - side * r, d.DIV_X[1] - 1 if side < 0 else d.FORM["x1"]
        front = DRAWER_Y - REACH
        points = [(near, DRAWER_Y), (near, front), (far, front - abs(far - near)), (far, DRAWER_Y)]
        add += prism_z(points, z - r, z + r)
    return add


def plinth_bosses():
    """On the chamber side the floor is thick enough for the inserts, on the other side it is not."""
    add, r, top = Part(), BOSS / 2, FLOOR + REACH
    for x, y in PLINTH_SCREWS:
        if x > d.DIV_X[1]:
            rise = top - INSIDE_FLOOR
            add += prism_x([(y - r - rise, INSIDE_FLOOR), (y - r, top), (y + r, top), (y + r, INSIDE_FLOOR - 1),
                            (y - r - rise, INSIDE_FLOOR - 1)], x - r, x + r)
    return add


def light_roof(outer):
    """Underside of the wall above the light sensor: top of the slot of its board."""
    return controls.surface(outer, LIGHT["x"], LIGHT["y"]) - d.E


def light_seat(outer):
    """(added, removed): two grooves along Y, in which the board slides from the rear. The left one
    is in the material above the chamber."""
    g, t = LIGHT_SEAT, LIGHT_SEAT["lip_t"]
    roof = light_roof(outer)
    x0, x1 = LIGHT["x"] - g["w"] / 2, LIGHT["x"] + g["w"] / 2
    front, rear = g["y0"], g["y1"]
    low = roof - g["h"]
    right = x1 + g["wall"]
    rail = prism_x([(front - t - roof + low - t, roof + 1), (front - t, low - t), (rear, low - t), (rear, roof + 1)],
                   x1 - g["lip"], right)
    return rail, box(x0, x1, front, FAR, low, roof)


def light_relief(outer):
    """What the sandpaper takes from the roof of the slot."""
    r, roof = LIGHT_RELIEF, light_roof(outer)
    return box(r["x0"], r["x1"], r["y0"], FAR, roof - 1, roof + r["depth"])


def fixings(outer, light_sensor=True):
    """(material added inside the outer form, material removed), with the seat of the light sensor or not."""
    rail, slot = light_seat(outer) if light_sensor else (Part(), Part())
    add = (drawer_bosses() + plinth_bosses() + rail) & outer
    cut = slot
    for x, z in DRAWER_SCREWS:
        cut += cyl_y(x, z, INSERT["d"], DRAWER_Y - INSERT["depth"], DRAWER_Y + 1)
    for x, y in PLINTH_SCREWS:
        cut += cyl_z(x, y, INSERT["d"], FLOOR - 5, FLOOR + INSERT["depth"])
    seat = d.CHAMBER["y1"]
    for x, z in BACK_SCREWS:
        cut += cyl_y(x, z, INSERT["d"], seat - INSERT["depth"], seat + 1)
    for x, z in CAP_PEGS["body"]:
        cut += cyl_y(x, z, MAGNET_SEAT["d"], seat - MAGNET_SEAT["depth"], seat + 1)
    i = INLET
    for n in range(i["count"]):
        x = i["x0"] + n * i["pitch"]
        cut += box(x, x + i["w"], i["y0"], i["y1"], FLOOR - 5, INSIDE_FLOOR + 1)
    return add, cut
