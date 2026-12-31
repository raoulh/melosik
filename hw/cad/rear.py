"""Parts behind the body: chamber back, drawer, rear cap, plinth."""

import math

import controls
from fixings import DRAWER_Y, FLOOR, light_seat
from front import cap_hull, hull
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


def ups_front_holes():
    """Centres of the two front holes of the UPS module, under the standoffs of its plate."""
    u, (dx, dy) = d.UPS, UPS_HOLES
    return [((u["x0"] + u["x1"] + i * dx) / 2, (u["y0"] + u["y1"] - dy) / 2) for i in (-1, 1)]


def ups_tray():
    """Two rails and two front seats under the UPS module, on a floor open between them for the air.
    Its rear edge is held by a slit of the plate, its front one by two screws."""
    u, t, r, (dx, dy) = d.UPS, UPS_TRAY, UPS_RAILS, UPS_HOLES
    x0, x1, y0, z0, under = u["x0"], u["x1"], u["y0"], t["z0"], u["z0"]
    top = z0 + d.E
    s = box(t["x0"], DRAWER_RIGHT["x1"], y0 - t["lead"], REAR, z0, top)
    s -= box(x0 + r["open"], x1 - r["open"], y0 + t["rim"], REAR - t["rim"], z0 - 1, top + 1)
    s += box(x0, x0 + r["left"], y0, REAR, top, under)
    s += box(x1 - r["right"], x1, y0 + r["right_y"], REAR, top, under)
    lead = y0 - t["lead"]
    ramp = [(lead, top), (lead, under), (y0 + r["pad_top"], under), (y0 + r["pad_top"] + under - top, top)]
    for left in (x0 - r["pad_out"], x1 - r["pad"]):
        s += prism_x(ramp, left, left + r["pad"] + r["pad_out"])
    y, half, head, seat = (y0 + u["y1"] - dy) / 2, hole(M3) / 2, M3_HEAD / 2, under - UPS_SCREW["seat"]
    # The bore and the cone of the head, stretched along Y like the hole. countersink() alone opens 1 mm of bore.
    cone = [(-head, z0 - 1), (head, z0 - 1), (head, seat), (half, seat + head - half), (half, under + 1),
            (-half, under + 1), (-half, seat + head - half), (-head, seat)]
    f = FUSE_SLOTS
    for i in (-1, 1):
        at = (x0 + x1 + i * dx) / 2
        for end in (y - r["slot"], y + r["slot"]):
            s -= Pos(at, end, seat) * Rot(180, 0, 0) * countersink(hole(M3), M3_HEAD)
            s -= cyl_z(at, end, M3_HEAD, z0 - 1, seat)
        s -= prism_y([(at + x, z) for x, z in cone], y - r["slot"], y + r["slot"])
        inner, outer = sorted((AMP_FUSE["x"] + i * f["x0"], AMP_FUSE["x"] + i * f["x1"]))
        s -= box(inner, outer, f["y"] - f["w"] / 2, f["y"] + f["w"] / 2, z0 - 1, top + 1)
    return s - box(AMP_FUSE["x"] - f["x1"], AMP_FUSE["x"] + f["x1"], f["y"] - f["w"] / 2, f["y"] + f["w"] / 2,
                   z0 - 1, z0 + f["groove"])


def ups_slots():
    """Ways of the rear edges of the UPS module and of the plate over its cells, that hold them down."""
    u = d.UPS
    return sum((box(u["x0"] - GAP, u["x1"] + GAP, REAR - 1, d.D + 1, z0, z1)
                for z0, z1 in ((u["z0"], u["z0"] + u["pcb"] + UPS_SLOT["play"]), CELL_SLOT)), start=Part())


def jack_flange():
    """y of the back of the flange of the jack, its front against the lip."""
    return d.D - JACK_SEAT["lip"] - d.JACK["flange_t"]


def key_section(back, front, play):
    """Section of the key along X, or of its groove with the play."""
    k, z = JACK_KEY, d.JACK["z"]
    wide, narrow = k["wide"] + play, k["narrow"] + play
    return [(back, z - wide), (back, z + wide), (front + wide - narrow, z + wide), (front, z + narrow),
            (front, z - narrow), (front + wide - narrow, z - wide)]


def jack_key():
    """Fork behind the flange of the jack, a prong along each flat of its thread. The UPS module, once in,
    leaves it no way out."""
    k, j, x, z = JACK_KEY, d.JACK, d.JACK["x"], d.JACK["z"]
    back = jack_flange() - JACK_SEAT["axial"]
    front = back - k["t"]
    s = prism_x(key_section(back, front, 0), k["x0"], k["x1"])
    half = j["flats"] / 2 + k["flat"]
    slot = cyl_y(x, z, j["d"] + 2 * k["flat"], front - 1, back + 1)
    slot += box(x, k["x1"] + 1, front - 1, back + 1, z - FAR, z + FAR)
    s -= slot & box(x - FAR, x + FAR, front - 1, back + 1, z - half, z + half)
    n = k["nick"]
    s -= box(k["x0"] + n, k["x0"] + 2 * n, front - 1, front + n, z - FAR, z + FAR)
    return single(in_block(s), "jack-key")


def jack_housing():
    """Groove of the key, in front of the plate. Its lips narrow at 45 degrees, for the print."""
    k, play = JACK_KEY, JACK_KEY["play"]
    back = jack_flange()
    front = back - JACK_SEAT["axial"] - k["t"] - play
    s = box(k["x0"], DRAWER_RIGHT["x0"], front - k["lip"], REAR, k["z0"], d.SHELF1["z0"])
    s -= prism_x(key_section(back, front, play), k["x0"] - 1, k["x1"] + play)
    z, half = d.JACK["z"], k["narrow"] + play
    return s - box(k["x0"] - 1, k["x1"] + play, front - k["lip"] - 1, front + 1, z - half, z + half)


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


def amp_seats():
    """What the AMP Pro rests on behind, both grown from the rear plate for the print: a support for its
    left screw, with the slot of the nut, and a seat under a lip that holds the right corner down."""
    r, n, lip = AMP_REST, AMP_NUT, AMP_LIP
    z0, z1, half = d.SHELF1["z1"], d.derived()["amp_pcb"], r["neck"] / 2
    x, y = AMP_PRO_HOLES["rear"]
    s = box(x - r["post"] / 2, x + r["post"] / 2, y - half, REAR, z0, z1 - r["neck_h"])
    s += box(x - half, x + half, y - half, REAR, z1 - r["neck_h"], z1)
    s -= box(x - n["w"] / 2, x + n["w"] / 2, y - half - 1, y + n["w"] / 2 + 0.6,
             n["slot_z"], n["slot_z"] + n["slot_h"])
    s -= cyl_z(x, y, hole(M25), z0 - 1, z1 + 1)
    x, y = AMP_PRO_HOLES["seat"]
    front = d.AMP_HEADER["y1"] + GAP
    edge, under, c = d.AMP["y1"] - lip["bite"], z1 + d.AMP["pcb"] + lip["play"], lip["chamfer"]
    s += box(x - half, x + half, front, REAR, z0, z1)
    s += prism_x([(edge, under + c), (edge + c, under), (REAR, under), (REAR, under + lip["t"]),
                  (edge, under + lip["t"])], x - half, x + half)
    return s + box(x - half, x + half, d.AMP["y1"] + GAP, REAR, z1, under)


def amp_spacer():
    """Loose spacer of the front left hole. It slides in with the amp: fixed, it would stop the parts
    under the board on their way."""
    r, (x, y) = AMP_REST, AMP_PRO_HOLES["front"]
    z0, z1 = d.SHELF1["z1"], d.derived()["amp_pcb"]
    s = cyl_z(x, y, r["foot"], z0, z1 - r["neck_h"]) + cyl_z(x, y, r["neck"], z0, z1)
    return single(in_block(s - cyl_z(x, y, hole(M25), z0 - 1, z1 + 1)), "amp-spacer")


def trays():
    """Everything in front of the rear plate, in the coordinates of the boards."""
    low, high, left, right = d.SHELF1, d.SHELF2, DRAWER_LEFT, DRAWER_RIGHT
    s = box(left["x0"], right["x1"], low["y0"], REAR, low["z0"], low["z1"])
    s += box(high["x0"], right["x1"], high["y0"], REAR, high["z0"], high["z1"])
    s += box(high["x0"], high["x0"] + d.E, high["y0"], REAR, high["z1"], high["z1"] + TRAY_RIB)
    slot, tie = USB_SLOT, USB_TIE
    s += box(tie["x0"], slot["x0"], tie["y0"], high["y0"], high["z0"], high["z1"])
    s -= box(slot["x0"], slot["x1"], high["y0"] - 1, slot["y1"], high["z0"] - 1, high["z1"] + 1)
    s -= box(*tie["hole"], high["z0"] - 1, high["z1"] + 1)
    s += box(left["x0"], left["x1"], low["y0"], REAR, DRAWER_WALL_Z0, left["z1"])
    step, z0 = high["y0"] - low["y0"], UPS_TRAY["z0"]
    s += prism_x([(low["y0"], z0), (low["y0"], right["front_z"]),
                  (high["y0"], right["front_z"] + step), (high["y0"], right["z1"]),
                  (REAR, right["z1"]), (REAR, z0)], right["x0"], right["x1"])
    s += ups_tray() + jack_housing() + lf_standoffs()
    c = SWITCH_CABLE
    s -= box(right["x0"] - 1, right["x1"] + 1, c["y0"], c["y1"], c["z0"], c["z1"])

    # Open to the front edge: the bridge board only leaves with the amp, whose header hangs in the tray.
    h = d.AMP_HEADER
    s -= box(h["x0"] - GAP, h["x1"] + GAP, low["y0"] - 1, h["y1"] + GAP, low["z0"] - 1, low["z1"] + 1)
    s += amp_seats()
    x, y = AMP_PRO_HOLES["rear"]
    s -= cyl_z(x, y, hole(M25), low["z0"] - 1, low["z1"] + 1)
    # Slot of the loose spacer, open to the front, and the groove under it that keeps its nut from turning.
    x, y = AMP_PRO_HOLES["front"]
    half = hole(M25) / 2
    s -= box(x - half, x + half, low["y0"] - 1, y, low["z0"] - 1, low["z1"] + 1)
    s -= cyl_z(x, y, 2 * half, low["z0"] - 1, low["z1"] + 1)
    half = AMP_NUT["w"] / 2
    s -= box(x - half, x + half, low["y0"] - 1, y + half + 0.6, low["z0"] - 1, low["z0"] + AMP_NUT["groove"])
    for x, y, dia in WIRING_HOLES:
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
    """Connectors, pocket of the USB-A and air outlet, in the coordinates of the boards."""
    x, z0, face = d.LF["x0"], d.SHELF2["z1"], d.derived()["lf_face"]
    s = Part()
    for port, y1 in ((RJ45_HOLE, d.D + 1), (USB_A_POCKET, REAR + USB_A_POCKET["depth"])):
        s += box(x + port["x0"], x + port["x1"], REAR, y1, z0, face + port["z1"])
    jack, seat = d.JACK, JACK_SEAT
    s += cyl_y(jack["x"], jack["z"], hole(seat["hole"]), REAR, d.D + 1)
    s += cyl_y(jack["x"], jack["z"], hole(jack["flange"] + seat["pocket"]), jack_flange() - 1, d.D - seat["lip"])
    s += cyl_y(d.SWITCH["x"], d.SWITCH["z"], hole(d.SWITCH["d"]), REAR - 1, d.D + 1)
    return s + vent_slots(REAR - 1, d.D + 1) + ups_slots()


def drawer():
    s = drawer_plate() + (in_block(trays()) & hull(d.E + FLANK * GAP)) - in_block(plate_openings())
    # The lands of the knob and of the standby button hang below the top wall.
    under = controls.heights(hull())
    for part, name in ((KNOB, "encoder"), (STANDBY, "button")):
        s -= cyl_z(part["x"], part["y"], part["land"] + 2 * GAP, under[name] - GAP, FAR)
    return single(s, "drawer")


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
    s = cap_hull() - hull(CAP_T)
    n, t = NICHE, NICHE["t"]
    room = rounded_y(n["x0"], n["x1"], 0, FAR, n["z0"], n["z1"], n["r"])
    around = rounded_y(n["x0"] - t, n["x1"] + t, PLATE + GAP, CAP_FLOOR + 1, n["z0"] - t, n["z1"] + t, n["r"] + t)
    s = s + around - room
    # The plate over the cells stands out of the drawer at the foot of the left wall.
    free = CELL_PLATE["cap"]
    s -= in_block(box(d.UPS["x0"] - FAR, n["x0"] + GAP, d.D, d.UPS["y1"] + free, CELL_PLATE["low"] - free,
                      CELL_PLATE["high"] + d.UPS_PLATE["t"] + free)) & around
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
