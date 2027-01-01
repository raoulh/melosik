"""Drawer of the radio without a battery: the Amp4 of HiFiBerry on a low tray, the Luckfox over it."""

import controls
from rear import (
    REAR, USB_A_POCKET, drawer_plate, hull, jack_flange, jack_housing, jack_key, lf_standoffs, vent_slots,
)
from shapes import *  # noqa: F403

POST_LEFT, POST_RIGHT = ("front-left", "rear-left"), ("front-right", "rear-right")


def hex_pocket(x, y, flats, z0, z1):
    """Seat of a nut, a corner up in the print."""
    r = flats / 3 ** 0.5
    return prism_z([(x + r * math.sin(a), y - r * math.cos(a)) for a in (math.radians(60 * k) for k in range(6))],
                   z0, z1)


def lower_tray():
    low, right, keel = d.SHELF_MAINS, DRAWER_RIGHT, MAINS_KEELS
    s = box(low["x0"], right["x1"], low["y0"], REAR, low["z0"], low["z1"])
    s += box(low["x0"], low["x0"] + d.E, low["y0"], REAR, low["z1"], low["z1"] + TRAY_RIB)
    for x in keel["x"]:
        s += prism_x([(keel["y0"], low["z0"]), (keel["y0"] + low["z0"] - keel["z0"], keel["z0"]),
                      (REAR, keel["z0"]), (REAR, low["z0"])], x, x + keel["t"])
    t = MAINS_SLOTS
    for x in (t["x0"] + i * t["pitch"] for i in range(t["count"])):
        half = t["w"] / 2
        s -= prism_z([(x, t["y1"]), (x, t["y0"] + half), (x + half, t["y0"]), (x + 2 * half, t["y0"] + half),
                      (x + 2 * half, t["y1"])], low["z0"] - 1, low["z1"] + 1)
    return s


def fixed_posts():
    """Posts of the left holes. The front one is cut back behind the tails of the terminals: a short overhang
    above its 45 degree ramp."""
    p, a, low, top = AMP4_POST, d.AMP4, d.SHELF_MAINS["z1"], d.derived()["amp4_pcb"]
    x, y = AMP4_HOLES["front-left"]
    front, back = y - p["out"], y + p["inner"]
    ramp = a["terminals"]["y0"] + top - a["tails"] - GAP * 2 ** 0.5  # y + z along it
    s = prism_x([(front, low), (front, top), (back, top), (back, ramp - back), (ramp - low, low)],
                x - p["half"], x + p["half"])
    x, y = AMP4_HOLES["rear-left"]
    return s + box(x - p["half"], x + p["half"], y - p["inner"], REAR, low, top)


def post_outline(at, grow=0.0):
    """x0, x1, y0, y1 of a loose post: its long side goes to the edge of the board."""
    p, (x, y) = AMP4_POST, AMP4_HOLES[at]
    front, back = (p["out"], p["inner"]) if at.startswith("front") else (p["inner"], p["out"])
    return x - p["half"] - grow, x + p["half"] + grow, y - front - grow, y + back + grow


def post_rim(at):
    """Edge that holds a loose post in its place while the amp is set on it."""
    r, z = AMP4_POST["rim"], d.SHELF_MAINS["z1"]
    return (box(*post_outline(at, r["play"] + r["t"]), z, z + r["h"])
            - box(*post_outline(at, r["play"]), z, z + r["h"] + 1))


def amp_post(at="rear-right"):
    (x, y), low, top = AMP4_HOLES[at], d.SHELF_MAINS["z1"], d.derived()["amp4_pcb"]
    s = box(*post_outline(at), low, top) - cyl_z(x, y, hole(M3), low - 1, top + 1)
    return single(in_block(s), "amp-post")


def right_wall():
    right, w = DRAWER_RIGHT, MAINS_WINDOW
    s = prism_x([*MAINS_WALL, (REAR, right["z1"]), (REAR, d.SHELF_MAINS["z0"])], right["x0"], right["x1"])
    low, high = w["flat"]
    return s - prism_x([(w["y1"], w["z0"]), (w["y0"] + low - w["z0"], w["z0"]), (w["y0"], low), (w["y0"], high),
                        (w["y0"] + w["z1"] - high, w["z1"]), (w["y1"], w["z1"])], right["x0"] - 1, right["x1"] + 1)


def upper_tray():
    high, right, slot, tie = d.SHELF2, DRAWER_RIGHT, USB_SLOT, USB_TIE
    s = box(high["x0"], right["x1"], high["y0"], REAR, high["z0"], high["z1"])
    s += box(high["x0"], high["x0"] + d.E, high["y0"], REAR, high["z1"], high["z1"] + TRAY_RIB)
    s += box(tie["x0"], slot["x0"], tie["y0"], high["y0"], high["z0"], high["z1"])
    s -= box(slot["x0"], slot["x1"], high["y0"] - 1, slot["y1"], high["z0"] - 1, high["z1"] + 1)
    x, y = AMP4_HOLES["rear-right"]
    s -= cyl_z(x, y, AMP4_SCREW["access"], high["z0"] - 1, high["z1"] + 1)
    return s - box(*tie["hole"], high["z0"] - 1, high["z1"] + 1)


def trays():
    low, high = d.SHELF_MAINS, d.SHELF2
    s = lower_tray() + upper_tray() + right_wall() + jack_housing(d.JACK_MAINS) + lf_standoffs() + fixed_posts()
    for at in POST_RIGHT:
        s += post_rim(at)
    n = AMP4_SCREW
    for x, y in AMP4_HOLES.values():
        s -= cyl_z(x, y, hole(M3), low["z0"] - 1, d.derived()["amp4_pcb"] + 1)
        s -= hex_pocket(x, y, n["nut"] + n["play"], low["z0"] - 1, low["z0"] + n["seat"])
    n = LF_SCREW_MAINS
    for x, y in (*LF_HOLES.values(), LF_EMPTY_HOLE):
        s -= cyl_z(x, y, hole(M25), high["z0"] - 1, high["z1"] + 1)
        s -= hex_pocket(x, y, n["nut"] + n["play"], high["z0"] - 1, high["z0"] + n["seat"])
    return s


def plate_openings():
    """Connectors, pocket of the USB-A and air outlet: those of the other drawer, less its switch and its slits."""
    x, z0, face = d.LF["x0"], d.SHELF2["z1"], d.derived()["lf_face"]
    s = Part()
    for port, y1 in ((RJ45_HOLE, d.D + 1), (USB_A_POCKET, REAR + USB_A_POCKET["depth"])):
        s += box(x + port["x0"], x + port["x1"], REAR, y1, z0, face + port["z1"])
    jack, seat = d.JACK_MAINS, JACK_SEAT_MAINS
    s += cyl_y(jack["x"], jack["z"], hole(seat["hole"]), REAR, d.D + 1)
    s += cyl_y(jack["x"], jack["z"], hole(jack["flange"] + seat["pocket"]), jack_flange(jack) - 1,
               d.D - seat["lip"])
    return s + vent_slots(REAR - 1, d.D + 1)


def drawer_mains():
    s = drawer_plate() + (in_block(trays()) & hull(d.E + FLANK * GAP)) - in_block(plate_openings())
    under = controls.heights(hull())
    for part, name in ((KNOB, "encoder"), (STANDBY, "button")):
        s -= cyl_z(part["x"], part["y"], part["land"] + 2 * GAP, under[name] - GAP, FAR)
    return single(s, "drawer-mains")


def jack_key_mains():
    return jack_key(d.JACK_MAINS)
