"""Shapes shared by the printed parts and the envelopes, in the coordinate system of hw/README.md.

On the tilted front, n is the distance inward from the plane of the speaker gasket and s the height
along the face.
"""

import math

from build123d import (
    Box, Cone, Cylinder, Part, Plane, Polygon, Pos, RectangleRounded, Rot, Solid, extrude,
)

from params import *  # noqa: F403

FAR = 900.0  # beyond any part



def box(x0, x1, y0, y1, z0, z1):
    return Pos((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2) * Box(x1 - x0, y1 - y0, z1 - z0)


def prism_x(points, x0, x1):
    """Polygon given as (y, z), extruded along X. The normal of a face depends on the winding of
    its points, hence the explicit direction."""
    return extrude(Plane.YZ.offset(x0) * Polygon(*points, align=None), x1 - x0, dir=(1, 0, 0))


def prism_y(points, y0, y1):
    """Polygon given as (x, z), extruded along Y."""
    return extrude(Plane.XZ.offset(-y0) * Polygon(*points, align=None), y1 - y0, dir=(0, 1, 0))


def prism_z(points, z0, z1):
    return extrude(Plane.XY.offset(z0) * Polygon(*points, align=None), z1 - z0, dir=(0, 0, 1))


def cyl_x(y, z, dia, x0, x1):
    return Pos((x0 + x1) / 2, y, z) * Rot(0, 90, 0) * Cylinder(dia / 2, x1 - x0)


def cyl_y(x, z, dia, y0, y1):
    return Pos(x, (y0 + y1) / 2, z) * Rot(90, 0, 0) * Cylinder(dia / 2, y1 - y0)


def cyl_z(x, y, dia, z0, z1):
    return Pos(x, y, (z0 + z1) / 2) * Cylinder(dia / 2, z1 - z0)


def in_block(shape):
    return Pos(0, *d.BLOCK) * shape


def panel(x, z):
    """Frame of the front panel: X, down the panel, then inward from the outside face."""
    return Plane(origin=(x, d.face_y(z), z), x_dir=(1, 0, 0), z_dir=(0, *d.INWARD)).location


def on_panel(x, z, dx, s, n0, n1, shape):
    """shape(length) placed at dx and s (upwards) from (x, z), between the depths n0 and n1."""
    return panel(x, z) * Pos(dx, -s, (n0 + n1) / 2) * shape(n1 - n0)


def panel_cyl(x, z, dx, s, dia, n0, n1):
    return on_panel(x, z, dx, s, n0, n1, lambda h: Cylinder(dia / 2, h))


def panel_box(x, z, dx, s, w, h, n0, n1):
    return on_panel(x, z, dx, s, n0, n1, lambda t: Box(w, h, t))


def countersink(dia, head, bore=1):
    """Clearance hole with its countersink, head at Z 0, going down. Above it, the way of the head over `bore`."""
    depth = (head - dia) / 2
    return (Pos(0, 0, -20) * Cylinder(dia / 2, 40)
            + Pos(0, 0, -depth / 2) * Cone(dia / 2, head / 2, depth)
            + Pos(0, 0, bore / 2) * Cylinder(head / 2, bore))


def hole(dia):
    return dia + HOLE_ALLOWANCE


def single(shape, label):
    solids = shape.solids()
    if len(solids) != 1:
        raise ValueError(f"{label}: {len(solids)} separate solids")
    solid = Solid(solids[0].wrapped)
    solid.label = label
    return solid


def slab(n0, n1):
    return face_box(-FAR, FAR, -FAR, FAR, n0, n1)


def face_box(x0, x1, s0, s1, n0, n1):
    return Rot(-math.degrees(d.TILT), 0, 0) * box(x0, x1, n0, n1, s0, s1)


def face_cyl(x, s, dia, n0, n1):
    return Rot(-math.degrees(d.TILT), 0, 0) * cyl_y(x, s, dia, n0, n1)


def face_prism(sketch, n0, n1):
    """Sketch in (x, s), extruded between the depths n0 and n1."""
    turned = extrude(Plane.XZ * sketch, amount=n1 - n0)
    return Rot(-math.degrees(d.TILT), 0, 0) * Pos(0, n1, 0) * turned


def face_square(x, s, side, corner, n0, n1):
    return face_prism(Pos(x, s) * RectangleRounded(side, side, corner), n0, n1)


def around_speaker(dia, count, first=30.0):
    """(x, s) of count points on a circle, from the angle first, clear of the wires at 0 degrees."""
    x, s = d.SPK["x"], d.SPK["z"] / d.COS
    angles = [math.radians(first + 360 * k / count) for k in range(count)]
    return [(x + dia / 2 * math.cos(a), s + dia / 2 * math.sin(a)) for a in angles]
