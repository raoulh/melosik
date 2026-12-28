"""Body and front of the enclosure: outer form, face, screen clamp, magnetic ring."""

from functools import cache

from build123d import (
    Axis, Edge, Face, Plane, Polygon, Pos, PositionMode, RectangleRounded, Rot, Vector, Wire, fillet, loft, revolve,
)

import controls
import fixings
import snooze
from shapes import *  # noqa: F403

F = d.FORM
BACK = d.FRONT + d.FACE["t"]  # back of the face, on the wall of the body
GLASS = dict(x=d.SCREEN["x"], s=d.SCREEN["z"] / d.COS)
GLASS.update(x0=GLASS["x"] - d.SCREEN["glass"] / 2, x1=GLASS["x"] + d.SCREEN["glass"] / 2,
             s0=GLASS["s"] - d.SCREEN["glass"] / 2, s1=GLASS["s"] + d.SCREEN["glass"] / 2)
MODULE = dict(x0=GLASS["x0"] + d.SCREEN["mod_left"], s0=GLASS["s0"] + d.SCREEN["mod_low"])
MODULE.update(x1=MODULE["x0"] + d.SCREEN["mod_w"], s1=MODULE["s0"] + d.SCREEN["mod_h"])
SPK_AT = d.SPK["x"], d.SPK["z"] / d.COS


# --- outer form ---------------------------------------------------------------------------------
def outline(inset):
    """Section of the front in (x, s)."""
    return (Pos((F["x0"] + F["x1"]) / 2, F["z"])
            * RectangleRounded(F["x1"] - F["x0"] - 2 * inset, (F["z1"] - F["z0"]) / d.COS - 2 * inset,
                               F["r_face"] - inset))


@cache
def hull(inset=0.0):
    """Solid form of the enclosure, or the same moved inwards: a pill in front, squarer behind."""
    start = d.FRONT + inset
    front = Rot(-math.degrees(d.TILT), 0, 0) * Pos(0, start - 2, 0) * (Plane.XZ * outline(inset))
    rear = Pos(0, F["rear"] - inset, 0) * (Plane.XZ * (
        Pos((F["x0"] + F["x1"]) / 2, (F["z0"] + F["z1"]) / 2)
        * RectangleRounded(F["x1"] - F["x0"] - 2 * inset, F["z1"] - F["z0"] - 2 * inset, F["r_rear"] - inset)))
    s = loft([front, rear], ruled=True) & slab(start, FAR)
    s = fillet(s.faces().sort_by(Axis.Y)[0].edges(), F["edge_front"] - inset)
    return fillet(s.faces().sort_by(Axis.Y)[-1].edges(), F["edge_rear"] - inset)


@cache
def cap_hull():
    """hull() behind the split, its rear edge finished by a 45 degree facet from the point where the
    rounding reaches that slope: the cap prints on its outer face, where the end of the rounding
    would hang over the bed."""
    drop = F["edge_rear"] * (1 - math.sqrt(0.5))
    s = hull() & box(-FAR, FAR, F["split"], F["rear"] - drop, -FAR, FAR)
    base = s.faces().sort_by(Axis.Y)[-1]

    def inwards(edge, t):
        at, along = edge.position_at(t, PositionMode.PARAMETER), edge.tangent_at(t, PositionMode.PARAMETER)
        across = Vector(along.Z, 0, -along.X)
        return at + across * math.copysign(drop, across.dot(base.center() - at)) + Vector(0, drop, 0)

    # Ruled along the normals of the outline. extrude(taper=45) rules the corners askew, and leaves
    # slopes from 42 to 47 degrees there.
    steps = [i / 24 for i in range(25)]
    end = [Edge.make_spline([inwards(edge, t) for t in steps], tangents=(edge % 0, edge % 1), parameters=steps)
           for edge in base.outer_wire().order_edges()]
    return s + loft([base, Face(Wire(end))], ruled=True)


def before_split():
    return box(-FAR, FAR, -FAR, F["split"], -FAR, FAR)


def pane(inset, n0, n1):
    return face_prism(outline(inset), n0, n1)


# --- body ---------------------------------------------------------------------------------------
def chamber_room():
    c = d.CHAMBER
    return box(c["x0"], c["x1"], -FAR, c["y1"], c["z0"], c["z1"]) & slab(c["n0"], FAR) & hull(d.E)


def electronics_room():
    return box(d.DIV_X[1], FAR, -FAR, FAR, -FAR, FAR) & slab(d.FRONT_ROOM, FAR) & hull(d.E)


def push_holes():
    """(x, s) of the holes behind the free edges of the glass, on each side of the module."""
    gap = MODULE_GAP["face"]
    xs = ((GLASS["x0"] - GLASS_GAP + MODULE["x0"] - gap) / 2, (MODULE["x1"] + gap + GLASS["x1"] + GLASS_GAP) / 2)
    return [(x, GLASS["s"] + k * PUSH["s"]) for x in xs for k in (-1, 1)]


def clamp_screws():
    return [(GLASS["x"] + k * CLAMP["screw_x"], s) for k in (-1, 1)
            for s in (GLASS["s0"] - CLAMP["screw_low"], GLASS["s1"] + CLAMP["screw_top"])]


def body():
    seat = box(-FAR, BACK_SEAT_X, d.CHAMBER["y1"], F["split"], -FAR, FAR) & hull(BACK_SEAT)
    s = (hull() & before_split()) - chamber_room() - electronics_room() - seat
    screws = around_speaker(SPK_BOLT, SPK_SCREWS)
    for at in screws:
        s += face_cyl(*at, BOSS, d.E - 1, SPK_BOSS_N)
    # The holes last: a boss would otherwise stand in the opening next to it.
    parts = [part(hull()) for part in (controls.openings, controls.fixings_on_top, snooze.bosses, fixings.fixings)]
    for add, _ in parts:
        s += add & before_split()
    for _, cut in parts:
        s -= cut

    front = d.FRONT - 1
    s -= pane(d.FACE["inset"] - d.FACE["gap"], front, BACK)
    s -= face_cyl(*SPK_AT, SPK_CUT, front, SPK_BOSS_N + 1)
    s -= face_cyl(*SPK_AT, SPK_FLANGE, front, 0)
    for at in screws:
        s -= face_cyl(*at, INSERT["d"], front, INSERT["depth"])
    gap = MODULE_GAP["body"]
    s -= face_box(MODULE["x0"] - gap, MODULE["x1"] + gap, GLASS["s0"] - WINDOW_LOW, MODULE["s1"] + WINDOW_TOP,
                  BACK - 1, d.FRONT_ROOM + 1)
    for at in push_holes():
        s -= face_cyl(*at, PUSH["body"], front, d.FRONT_ROOM + 1)
    for at in clamp_screws():
        s -= face_cyl(*at, hole(M3), front, d.FRONT_ROOM + 1)
    s -= cyl_x(WIRE_HOLE["y"], WIRE_HOLE["z"], hole(WIRE_HOLE["d"]), d.DIV_X[0] - 1, d.DIV_X[1] + 1)
    return single(s, "body")


# --- face ---------------------------------------------------------------------------------------
def face():
    front, back = d.FRONT - 1, BACK + 1
    s = pane(d.FACE["inset"], d.FRONT, BACK)
    s -= face_cyl(*SPK_AT, d.RING["outer"] + 2 * RING_GAP, front, back)
    # The corners of the glass are square: a larger radius here stops the glass on them.
    s -= face_square(GLASS["x"], GLASS["s"], d.SCREEN["glass"] + 2 * GLASS_GAP, GLASS_GAP, front, d.FRONT + POCKET)
    gap, lip = MODULE_GAP["face"], d.FRONT + LIP_T
    s -= face_box(MODULE["x0"] - gap, MODULE["x1"] + gap, GLASS["s0"] - GLASS_GAP, MODULE["s1"] + gap, lip, back)
    s -= face_box(GLASS["x"] + d.TAIL["x0"] - GAP, GLASS["x"] + d.TAIL["x1"] + GAP,
                  GLASS["s0"] - FOLD_ROOM, GLASS["s0"] + 1, lip, back)
    for at in push_holes():
        s -= face_cyl(*at, PUSH["face"], front, back)
    for at in clamp_screws():
        s -= face_cyl(*at, CLAMP["tap"], BACK - CLAMP["bite"], back)
    return single(s, "face")


# --- screen clamp -------------------------------------------------------------------------------
def clamp_pads():
    """(x0, x1) of the two pads, on the free strips of the back of the module."""
    return [(MODULE["x0"] + a, MODULE["x0"] + b) for a, b in CLAMP_PADS]


def pad_span():
    return MODULE["s0"] + CLAMP_PAD_END[0], MODULE["s1"] - CLAMP_PAD_END[1]


def screen_clamp():
    """Frame behind the wall: it opens onto the screen adapter and its flexes."""
    x0, x1 = MODULE["x0"] + CLAMP_X[0], MODULE["x1"] - CLAMP_X[1]
    low, top = GLASS["s0"] - CLAMP_LOW[0], GLASS["s1"] + CLAMP_TOP[1]
    n0, n1 = d.FRONT_ROOM, d.FRONT_ROOM + CLAMP["t"]
    s = face_box(x0, x1, low, top, n0, n1)
    s -= face_box(x0 + CLAMP_SIDES[0], x1 - CLAMP_SIDES[1], GLASS["s0"] - CLAMP_LOW[1],
                  GLASS["s1"] + CLAMP_TOP[0], n0 - 1, n1 + 1)
    for a, b in clamp_pads():
        s += face_box(a, b, *pad_span(), n0 - PAD_H, n0)
    # The lower corner on the encoder side would touch the rounded wall of the body. That wall leans:
    # an inset measured in the plane of the face leaves less across it, hence the 0.2.
    s &= hull(d.E + GAP + 0.2)
    for at in clamp_screws():
        s -= face_cyl(*at, M3, n0 - 1, n1 + 1)
    return single(s, "screen-clamp")


# --- magnetic ring ------------------------------------------------------------------------------
def speaker_ring():
    """It bears on the flange of the speaker. Bevelled outside, hollowed towards the cone."""
    outer, inner = d.RING["outer"] / 2, d.RING["inner"] / 2
    back, front, proud = -d.RING["n1"], -d.FRONT + d.RING["proud"], d.RING["proud"]
    # (radius, height forwards)
    profile = Polygon((inner, back), (outer, back), (outer, front - proud + 0.6), (outer - proud + 0.6, front),
                      (outer - proud - 1.0, front), (inner + 0.8, front - 1.6), (inner, front - 2.4), align=None)
    s = revolve(Plane.XZ * profile, Axis.Z)
    s = Rot(-math.degrees(d.TILT), 0, 0) * Pos(SPK_AT[0], 0, SPK_AT[1]) * Rot(90, 0, 0) * s
    end = d.RING["n1"] + 1
    for at in around_speaker(RING_HEAD["bolt"], SPK_SCREWS):
        s -= face_cyl(*at, RING_HEAD["d"], RING_HEAD["n0"], end)
    for at in around_speaker(MAGNET_BOLT, SPK_SCREWS):
        s -= face_cyl(*at, MAGNET_HOLE["d"], MAGNET_HOLE["n0"], end)
    return single(s, "speaker-ring")
