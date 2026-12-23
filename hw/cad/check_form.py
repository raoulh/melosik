"""The outer form in plain numbers, which the drawings are made from, against the solids."""
from math import dist

import controls
import form
import params
import snooze
from build123d import Plane, Rectangle
from front import hull
from shapes import *  # noqa: F403

# mm, under the thickness of a line. form.py rounds the edges in the plane of the section, the solid
# square to the edge: they part by a little where the section crosses the edge at a slant.
FORM_TOL = 0.1
TOP = [(at["x"], at["y"]) for at in (PAD, KNOB, STANDBY, LIGHT)] + [(20, 80), (56, 60), (205, 60), (215, 110)]
SIDES = (d.SPK["x"], KNOB["x"], 190)  # x of the sections across the width
PLANS = (d.SPK["z"], 105)  # z of the horizontal ones


def outline_gap(cut, points, axes):
    """Largest difference between the bounding boxes, then the difference of area spread along the
    outline. A shift that keeps both would go unseen: the levels of the top are compared apart."""
    box_ = cut.bounding_box()
    gaps = [abs(getattr(corner, axis) - pick(p[i] for p in points))
            for corner, pick in ((box_.min, min), (box_.max, max)) for i, axis in enumerate(axes)]
    pairs = list(zip(points, points[1:] + points[:1]))
    area = abs(sum(p[0] * q[1] - q[0] * p[1] for p, q in pairs)) / 2
    return max(*gaps, abs(area - cut.area) / sum(dist(p, q) for p, q in pairs))


def check_form(report):
    def add(what, gap):
        report.add(gap <= FORM_TOL, f"form.py, {what}: {gap:.3f} mm from the solid (maximum {FORM_TOL:g})")

    window = Rectangle(FAR, FAR)
    for where, inset in (("outside", 0), ("inside", d.E)):
        solid = hull(inset)
        add(f"top, {where}", max(abs(form.surface(x, y, inset) - controls.surface(solid, x, y)) for x, y in TOP))
        for x in SIDES:
            cut = solid & Plane.YZ.offset(x) * window
            add(f"section at x = {x:g}, {where}", outline_gap(cut, form.side(x, inset), "YZ"))
        for z in PLANS:
            cut = solid & Plane.XY.offset(z) * window
            add(f"section at z = {z:g}, {where}", outline_gap(cut, form.plan(z, inset), "XY"))

    outer = hull()
    heights = controls.heights(outer)
    pad = snooze.levels(outer)
    built = dict(heights, boss=pad["boss"], anchor=pad["anchor"], board=pad["board"],
                 standby=controls.standby_level(outer),
                 light=controls.surface(outer, LIGHT["x"], LIGHT["y"]) - TOP_ROOF)
    drawn = form.heights(params)
    report.add(drawn.keys() == built.keys(), "form.py, levels of the controls: all compared")
    for name in sorted(drawn.keys() & built.keys()):
        add(f"level of {name}", abs(drawn[name] - built[name]))
