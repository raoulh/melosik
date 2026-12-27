"""Outer form of the enclosure as plain numbers, for the drawings: the same surface as hull() and
cap_hull() of hw/cad/front.py, without the CAD kernel. hw/cad/check.py compares both.

Straight lines join each point of the outline of the front to its point on the outline of the rear.
The roundings of the front and rear edges are added in the plane of a section: exact where the
surface is straight across it, close elsewhere.
"""

import math

from dims import COS, FORM as F, FRONT, SIN

STEPS = 48  # points per corner
FACET = math.radians(45)  # what the rounding of the rear edge leaves to a straight facet, see cap_hull()
CX = (F["x0"] + F["x1"]) / 2


def at_face(n, s):
    """(y, z) of the point at depth n behind the front and height s along it."""
    return n * COS + s * SIN, s * COS - n * SIN


def depth(y, z):
    return y * COS - z * SIN


def face_y(z, n=0.0):
    """y, at height z, of the plane at depth n behind the front."""
    return (n + z * SIN) / COS


def rounded(cx, cy, half_w, half_h, r):
    """Outline of a rounded rectangle, counterclockwise from the middle of its right side."""
    out = []
    for q, (sx, sy) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
        for i in range(STEPS + 1):
            a = math.pi / 2 * (q + i / STEPS)
            out.append((cx + sx * (half_w - r) + r * math.cos(a), cy + sy * (half_h - r) + r * math.sin(a)))
    return out


def front_outline(inset=0.0):
    """(x, s) on the plane of the front, before its edge is rounded."""
    return rounded(CX, F["z"], (F["x1"] - F["x0"]) / 2 - inset, (F["z1"] - F["z0"]) / COS / 2 - inset,
                   F["r_face"] - inset)


def rear_outline(inset=0.0):
    """(x, z) on the rear plane, before its edge is rounded."""
    return rounded(CX, (F["z0"] + F["z1"]) / 2, (F["x1"] - F["x0"]) / 2 - inset,
                   (F["z1"] - F["z0"]) / 2 - inset, F["r_rear"] - inset)


def lines(inset=0.0):
    front = [(x, *at_face(FRONT + inset - 2, s)) for x, s in front_outline(inset)]
    return list(zip(front, [(x, F["rear"] - inset, z) for x, z in rear_outline(inset)]))


def section_y(y, inset=0.0):
    """(x, z) of the outline cut across the depth."""
    out = []
    for (xa, ya, za), (xb, yb, zb) in lines(inset):
        k = (y - ya) / (yb - ya)
        out.append((xa + k * (xb - xa), za + k * (zb - za)))
    return out


def rear_face():
    """(x, z) of the outline of the flat outer face, where the facet of the rear edge ends."""
    r = F["edge_rear"]
    outline = section_y(F["rear"] - r)
    out = []
    for i, ((xa, ya, za), (xb, yb, zb)) in enumerate(lines()):
        (x0, z0), (x1, z1) = outline[i - 1], outline[(i + 1) % len(outline)]
        nx, nz = (z0 - z1) / math.dist((x0, z0), (x1, z1)), (x1 - x0) / math.dist((x0, z0), (x1, z1))
        slope = ((xb - xa) * nx + (zb - za) * nz) / (yb - ya)
        # The centre of the rounding is at r from the flank, measured square to its slope.
        by = r * math.hypot(1, slope) - r * math.tan(FACET / 2)
        out.append((outline[i][0] + by * nx, outline[i][1] + by * nz))
    return out


def crossings(outline, value, axis):
    """Smallest and largest coordinate of a closed outline on the line where the other is value."""
    hits = []
    for p, q in zip(outline, outline[1:] + outline[:1]):
        a, b = p[axis] - value, q[axis] - value
        if a * b <= 0 and a != b:
            hits.append(p[1 - axis] + a / (a - b) * (q[1 - axis] - p[1 - axis]))
    if not hits:
        raise ValueError(f"no outer form at {value}")
    return min(hits), max(hits)


def surface(x, y, inset=0.0):
    """Height of the top above (x, y)."""
    return min(crossings(section_y(y, inset), x, 0)[1], (y * COS - FRONT - inset) / SIN)


def round_corner(before, at, after, r, left=0.0, steps=10):
    """Points of the arc of radius r tangent to the two sides of a corner. It stops at the angle left
    before the second side, and goes on straight to it."""
    def unit(p, q):
        length = math.dist(p, q)
        return (q[0] - p[0]) / length, (q[1] - p[1]) / length
    u, v = unit(at, before), unit(at, after)
    half = math.acos(u[0] * v[0] + u[1] * v[1]) / 2
    bis = unit((0, 0), (u[0] + v[0], u[1] + v[1]))
    c = (at[0] + bis[0] * r / math.sin(half), at[1] + bis[1] * r / math.sin(half))
    reach = r / math.tan(half)
    p, q = ((at[0] + w[0] * reach, at[1] + w[1] * reach) for w in (u, v))
    a, b = (math.atan2(e[1] - c[1], e[0] - c[0]) for e in (p, q))
    turn = (b - a + math.pi) % (2 * math.pi) - math.pi
    along = math.copysign(r * math.tan(left / 2), turn)
    turn -= math.copysign(left, turn)
    arc = [(c[0] + r * math.cos(a + turn * i / steps), c[1] + r * math.sin(a + turn * i / steps))
           for i in range(steps + 1)]
    end = a + turn
    return arc + [(arc[-1][0] - along * math.sin(end), arc[-1][1] + along * math.cos(end))] * (left > 0)


def side(x, inset=0.0, rounded_edges=True):
    """(y, z) of the section across the width, from the bottom of the front, clockwise from the left."""
    rear, start = F["rear"] - inset, FRONT + inset
    ys = [i * rear / 40 for i in range(41)]
    low, top = [], []
    for y in ys:
        lo, hi = crossings(section_y(y, inset), x, 0)
        low.append((y, lo))
        top.append((y, hi))
    return close(cut_front(low, start), cut_front(top, start), inset, rounded_edges)


def plan(z, inset=0.0, rounded_edges=True):
    """(x, y) of the section at a height: left side from the front, then right side back to it."""
    rear = F["rear"] - inset
    first = face_y(z, FRONT + inset)
    ys = [first + i * (rear - first) / 40 for i in range(41)]
    left, right = [], []
    for y in ys:
        lo, hi = crossings(section_y(y, inset), z, 1)
        left.append((lo, y))
        right.append((hi, y))
    return close(left, right, inset, rounded_edges)


def cut_front(points, start):
    """Keep what is behind the plane of the front, with the point where the line crosses it."""
    for i, (p, q) in enumerate(zip(points, points[1:])):
        a, b = depth(*p) - start, depth(*q) - start
        if a <= 0 < b:
            k = a / (a - b)
            return [(p[0] + k * (q[0] - p[0]), p[1] + k * (q[1] - p[1]))] + points[i + 1:]
    # The line starts behind the front: carry it on up to it.
    p, q = points[:2]
    a, b = depth(*p) - start, depth(*q) - start
    k = a / (a - b)
    return [(p[0] + k * (q[0] - p[0]), p[1] + k * (q[1] - p[1]))] + points


def close(one, two, inset, rounded_edges):
    """One closed outline from its two sides, each from front to rear."""
    if not rounded_edges:
        return one + two[::-1]
    front, rear = F["edge_front"] - inset, F["edge_rear"] - inset

    def side_of(a, b):
        arc_f = round_corner(b[0], a[0], a[1], front)
        arc_r = round_corner(a[-2], a[-1], b[-1], rear, 0 if inset else FACET)
        mid = [p for p in a if between(arc_f[-1], p, arc_r[0])]
        return arc_f + mid + arc_r

    def between(p, m, q):
        span = (q[0] - p[0], q[1] - p[1])
        t = (m[0] - p[0]) * span[0] + (m[1] - p[1]) * span[1]
        return 0 < t < span[0] ** 2 + span[1] ** 2
    return side_of(one, two) + side_of(two, one)[::-1]


def heights(p):
    """Levels of the controls hung under the top, by the rules of hw/cad (p: its params module).
    The surface slopes and is crowned: each level follows from the lowest point it covers."""
    def lowest(at, points):
        return min(surface(at["x"] + a, at["y"] + b) for a, b in points)

    pad, touch = p.PAD, p.TOUCH
    dx, dy = pad["half_l"] + pad["rim"], pad["half_w"] + pad["rim"]
    roof = lowest(pad, [(i * dx, j * dy) for i in (-1, 0, 1) for j in (-1, 1)]) - p.TOP_ROOF
    r = p.STANDBY["land"] / 2
    button = lowest(p.STANDBY, [(i * r, j * r) for i in (-1, 1) for j in (-1, 1)]) - p.TOP_ROOF
    r = p.d.ENC["knob"] / 2 + p.KNOB["gap"] + p.DISH_PROBE
    dish = lowest(p.KNOB, [(0, 0), (r, 0), (-r, 0), (0, r), (0, -r)]) - p.KNOB["dish"]
    ax, ay = touch["anchor"]
    boss = (lowest(pad, [(i * ax, j * ay) for i in (-1, 1) for j in (-1, 1)])
            - p.INSERT["depth"] - p.INSERT["wall"])
    anchor = boss - touch["leaf_t"]
    standby = button - p.STANDBY_CAP["lift"] - p.STANDBY_CAP["flange"] - p.B3F["top"]
    return dict(pad=roof, button=button, dish=dish, encoder=dish - p.KNOB["panel"],
                boss=boss, anchor=anchor, board=anchor - touch["post"], standby=standby,
                light=surface(p.LIGHT["x"], p.LIGHT["y"]) - p.TOP_ROOF)
