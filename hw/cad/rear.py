"""Parts behind the body: chamber back, drawer and its board support, rear cap, plinth."""

import math

import controls
from fixings import DRAWER_Y, FLOOR, light_seat
from front import hull
from shapes import *  # noqa: F403

REAR = d.D - d.E  # front face of the rear plate, in the coordinates of the boards
SPLIT = d.FORM["split"]
PLATE = DRAWER_Y + d.E  # rear face of the drawer
CAP_FLOOR = d.FORM["rear"] - CAP_T
SOCKET = PLATE - CAP_PEG["socket"]  # bottom of the sockets of the drawer


# --- chamber back -------------------------------------------------------------------------------
def radiator_screws():
    r = d.PR["bolt"] / 2 / math.sqrt(2)
    return [(d.PR["x"] + i * r, d.PR["z"] + j * r) for i in (-1, 1) for j in (-1, 1)]


def chamber_back():
    y0 = d.CHAMBER["y1"]
    s = box(-FAR, BACK_SEAT_X - BACK_GAP, y0, SPLIT, -FAR, FAR) & hull(BACK_SEAT + FLANK * BACK_GAP)
    for x, z in radiator_screws():
        s += cyl_y(x, z, BOSS, SPLIT - PR_HOLE - INSERT["wall"], y0 + 1)
    for x, z in radiator_screws():
        s -= cyl_y(x, z, INSERT["d"], SPLIT - PR_HOLE, SPLIT + 1)
    s -= cyl_y(d.PR["x"], d.PR["z"], d.PR["cut"] + 1, y0 - 1, SPLIT + 1)
    for x, z in BACK_SCREWS:
        s -= Pos(x, SPLIT, z) * Rot(-90, 0, 0) * countersink(hole(M3), M3_HEAD)
    for x, z in CAP_PEGS["body"]:
        s -= cyl_y(x, z, CAP_PEG["d"] + 2 * CAP_PEG["play"], y0 - 1, SPLIT + 1)
    # The light board leaves past this corner without unsealing the plate.
    slot = light_seat(hull())[1].bounding_box()
    s -= box(slot.min.X + LIGHT_SEAT["play"] - GAP, FAR, y0 - 1, SPLIT + 1, slot.min.Z + LIGHT_SEAT["play"] - GAP, FAR)
    return single(s, "chamber-back")


# --- drawer -------------------------------------------------------------------------------------
def drawer_plate():
    """Rear plate, with the sockets of the two pegs of the cap that fall on it.

    The sockets are sunk from the rear: the plate prints rear face on the bed, nothing may stand out of it.
    """
    s = box(d.DIV_X[1] + BACK_GAP, FAR, DRAWER_Y, PLATE, -FAR, FAR)
    p = CAP_PEG
    inner = p["d"] + 2 * p["play"]
    for x, z in CAP_PEGS["drawer"]:
        s += cyl_y(x, z, inner + 2 * p["rim"], SOCKET - MAGNET_SEAT["depth"] - p["wall"], PLATE)
    s &= hull(d.E + FLANK * GAP)
    for x, z in CAP_PEGS["drawer"]:
        s -= cyl_y(x, z, inner, SOCKET, PLATE + 1)
        s -= cyl_y(x, z, MAGNET_SEAT["d"], SOCKET - MAGNET_SEAT["depth"], PLATE + 1)
    for x, z in DRAWER_SCREWS:
        s -= Pos(x, PLATE, z) * Rot(-90, 0, 0) * countersink(hole(M3), M3_HEAD)
    return s


def ups_tray():
    """Two rails under the UPS module, on a floor open between them for the air."""
    u, t, (dx, dy) = d.UPS, UPS_TRAY, UPS_HOLES
    x, y = (u["x0"] + u["x1"]) / 2, (u["y0"] + u["y1"]) / 2
    z1 = t["z0"] + d.E
    s = box(t["x0"], DRAWER_RIGHT["x1"], u["y0"], REAR, t["z0"], z1)
    s -= box(x - dx / 2 + UPS_RAIL_W, x + dx / 2 - UPS_RAIL_W, u["y0"] + t["rim"], REAR - t["rim"], t["z0"] - 1, z1 + 1)
    for i in (-1, 1):
        at = x + i * dx / 2
        s += box(at - UPS_RAIL_W / 2, at + UPS_RAIL_W / 2, u["y0"], REAR, z1, u["z0"])
        for j in (-1, 1):
            s -= Pos(at, y + j * dy / 2, t["z0"]) * Rot(180, 0, 0) * countersink(hole(M3), M3_HEAD)
    return s


def lf_standoffs():
    """The rear ones end in the plate, for the print. The front ones are cut back to clear the tails
    of the pin headers, which leaves a short overhang above their 45° ramp."""
    lf, half = d.LF, LF_STANDOFF / 2
    low, high = d.SHELF2["z1"], d.derived()["lf_pcb"]
    front, rear = lf["y0"] + LF_HOLE_INSET, lf["y1"] - LF_HOLE_INSET
    tails, diagonal = LF_TAILS, GAP * 2 ** 0.5
    back = lf["y0"] + tails["outer_y"] - GAP
    ramp = lf["y0"] + tails["outer_y"] + high - tails["down"] - diagonal  # y + z along it
    corner = sum(tails["inner"]) - 2 * LF_HOLE_INSET - diagonal  # |x| + y from the hole
    posts = Part()
    for x in (lf["x0"] + LF_HOLE_INSET, lf["x1"] - LF_HOLE_INSET):
        post = prism_x([(front - half, low), (front - half, high), (back, high),
                        (back, ramp - back), (ramp - low, low)], x - half, x + half)
        posts += post & prism_z([(x - corner - half, front - half), (x, front + corner),
                                 (x + corner + half, front - half)], low, high)
        posts += box(x - half, x + half, lf["y0"] + LF_REAR_PARTS + GAP, REAR, low, high)
        for y in (front, rear):
            posts -= cyl_z(x, y, hole(M25), low - 1, high + 1)
    return posts


def trays():
    """Everything in front of the rear plate, in the coordinates of the boards."""
    low, high, left, right = d.SHELF1, d.SHELF2, DRAWER_LEFT, DRAWER_RIGHT
    s = box(left["x0"], right["x1"], low["y0"], REAR, low["z0"], low["z1"])
    s += box(high["x0"], right["x1"], high["y0"], REAR, high["z0"], high["z1"])
    s += box(high["x0"], high["x0"] + d.E, high["y0"], REAR, high["z1"], high["z1"] + TRAY_RIB)
    s += box(left["x0"], left["x1"], low["y0"], REAR, DRAWER_WALL_Z0, left["z1"])
    step, z0 = high["y0"] - low["y0"], UPS_TRAY["z0"]
    s += prism_x([(low["y0"], z0), (low["y0"], right["front_z"]),
                  (high["y0"], right["front_z"] + step), (high["y0"], right["z1"]),
                  (REAR, right["z1"]), (REAR, z0)], right["x0"], right["x1"])
    s += ups_tray() + lf_standoffs()
    c = SWITCH_CABLE
    s -= box(right["x0"] - 1, right["x1"] + 1, c["y0"], c["y1"], c["z0"], c["z1"])

    h = d.AMP_HEADER
    s -= box(h["x0"] - GAP, h["x1"] + GAP, h["y0"] - GAP, h["y1"] + GAP, low["z0"] - 1, low["z1"] + 1)
    for x, y, dia in AMP_PRO_HOLES + [(x, y, M25) for x, y in BRIDGE_HOLES] + WIRING_HOLES:
        s -= cyl_z(x, y, hole(dia), low["z0"] - 1, low["z1"] + 1)
    lf = d.LF
    for x in (lf["x0"] + LF_HOLE_INSET, lf["x1"] - LF_HOLE_INSET):
        for y in (lf["y0"] + LF_HOLE_INSET, lf["y1"] - LF_HOLE_INSET):
            s -= cyl_z(x, y, hole(M25), high["z0"] - 1, high["z1"] + 1)
    return s


def vent_slots(y0, y1):
    """Both rows of slots of the air outlet, in the coordinates of the boards."""
    return sum((box(x, x + v["w"], y0, y1, v["z0"], v["z1"]) for v in (d.VENTS, VENTS_HIGH)
                for x in (v["x0"] + i * v["pitch"] for i in range(v["count"]))), start=Part())


def plate_openings():
    """Connectors and air outlet, in the coordinates of the boards."""
    lf = d.LF
    s = box(lf["x0"] + PORTS["x0"], lf["x0"] + PORTS["x1"], REAR, d.D + 1, d.SHELF2["z1"],
            d.derived()["lf_face"] + PORTS["z1"])
    for part in (d.JACK, d.SWITCH):
        s += cyl_y(part["x"], part["z"], hole(part["d"]), REAR - 1, d.D + 1)
    return s + vent_slots(REAR - 1, d.D + 1)


def drawer():
    s = drawer_plate() + (in_block(trays()) & hull(d.E + FLANK * GAP)) - in_block(plate_openings())
    # The lands of the knob and of the standby button hang below the top wall.
    under = controls.heights(hull())
    for part, name in ((KNOB, "encoder"), (STANDBY, "button")):
        s -= cyl_z(part["x"], part["y"], part["land"] + 2 * GAP, under[name] - GAP, FAR)
    return single(s, "drawer")


def bridge_support():
    """Two columns on one foot, held with the bridge board by its own two screws."""
    r, z0 = BRIDGE_COLUMN / 2, d.SHELF1["z1"]
    (xa, y), (xb, _) = BRIDGE_HOLES
    s = box(xa, xb, y - r, y + r, z0, z0 + d.E)
    for x in (xa, xb):
        s += cyl_z(x, y, BRIDGE_COLUMN, z0, d.BRIDGE["z0"])
    for x in (xa, xb):
        s -= cyl_z(x, y, hole(M25), z0 - 1, d.BRIDGE["z0"] + 1)
    return single(in_block(s), "bridge-support")


# --- rear cap -----------------------------------------------------------------------------------
def rounded_y(x0, x1, y0, y1, z0, z1, r):
    return Pos((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2) * Rot(90, 0, 0) * extrude(
        RectangleRounded(x1 - x0, z1 - z0, r), (y1 - y0) / 2, both=True)


def grille_holes():
    """(x, z, diameter) of the holes behind the radiator, smaller towards the edge."""
    g, holes = GRILLE, []
    for j in range(-12, 13):
        for i in range(-12, 13):
            x, z = (i + 0.5 * (j % 2)) * g["pitch"], j * g["pitch"] * math.sqrt(3) / 2
            r = math.hypot(x, z)
            dia = g["centre"] - g["fall"] * (r / g["r"]) ** g["power"]
            if r + dia / 2 <= g["r"]:
                holes.append((d.PR["x"] + x, d.PR["z"] + z, dia))
    return holes


def rear_cap():
    behind = box(-FAR, FAR, SPLIT, FAR, -FAR, FAR)
    s = (hull() - hull(CAP_T)) & behind
    n, t = NICHE, NICHE["t"]
    room = rounded_y(n["x0"], n["x1"], 0, FAR, n["z0"], n["z1"], n["r"])
    around = rounded_y(n["x0"] - t, n["x1"] + t, PLATE + GAP, CAP_FLOOR + 1, n["z0"] - t, n["z1"] + t, n["r"] + t)
    s = s + around - room
    p = CAP_PEG
    for seat, places in ((d.CHAMBER["y1"], CAP_PEGS["body"]), (SOCKET, CAP_PEGS["drawer"])):
        for x, z in places:
            s += cyl_y(x, z, p["d"], seat + p["end"], CAP_FLOOR + 2) & hull()
        for x, z in places:
            s -= cyl_y(x, z, MAGNET_SEAT["d"], seat - 1, seat + p["end"] + MAGNET_SEAT["depth"])
    s -= [cyl_y(x, z, dia, CAP_FLOOR - 1, d.FORM["rear"] + 1) for x, z, dia in grille_holes()]
    return single(s, "rear-cap")


# --- plinth -------------------------------------------------------------------------------------
def plinth():
    """Its top follows the rounded underside of the body. The air of the electronics comes in through
    its opening, which the feet keep clear of the table."""
    p = PLINTH
    s = (Pos((p["x0"] + p["x1"]) / 2, (p["y0"] + p["y1"]) / 2, FLOOR - p["h"])
         * extrude(RectangleRounded(p["x1"] - p["x0"], p["y1"] - p["y0"], p["r"]), p["h"] + 8)) - hull()
    a = PLINTH_AIR
    s -= box(a["x0"], a["x1"], a["y0"], a["y1"], FLOOR - p["h"] - 1, FAR)
    for x, y in PLINTH_SCREWS:
        s -= Pos(x, y, FLOOR - p["h"]) * Rot(180, 0, 0) * countersink(hole(M3), M3_HEAD)
    return single(s, "plinth")
