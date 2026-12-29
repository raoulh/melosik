#!/usr/bin/env python3
"""Dimensioned drawings of enclosure A, drawn to scale from the numbers of the 3D model.

Usage: python3 hw/enclosure-a/plan.py [--check]
Rewrites the blocks between <!-- plan-a:NAME:start --> and <!-- plan-a:NAME:end --> of
docs/concept/index.html and prints the clearances between parts.
--check writes nothing: it fails if a clearance is under 1 mm or if the page is out of date.

The parts come from dims.py, what holds them from hw/cad/params.py, the outer form from
form.py. A clearance against a curved or cut-out printed part is only known on the solids:
hw/cad/check.py measures those.

Frame in mm: X left to right seen from the front, Y front to back, Z up. The origin is on the
plane the speaker gasket sits on, tilted by 9°; the visible front is 8 mm in front of it.
"""
import math
import pathlib
import re
import sys

# Isolated mode (python3 -I) leaves the script's folder out of the module path.
HERE = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "cad")]
import form
import params as P
from dims import (ADAPTER, AMP, AMP_HEADER, BLOCK, BRIDGE, BRIDGE_SOCKET, CHAMBER, CHARGER,
                  CHAMBER_DISPLACEMENT_L, COS, D, DIV_X, E, ENC, FACE, FOOT, FORM, FRONT, GASKET, JACK, LF,
                  LF_RJ45, LF_USB_A, LIGHT_BOARD, PR, RING, RP2040, SCREEN, SHELF1, SHELF2, SIN, SPK, SWITCH,
                  UPS, UPS_PLATE, USB_C, VENTS, derived, ring_section)

PAGE = HERE.parents[1] / "docs" / "concept" / "index.html"

S = 2.0  # px per mm, same scale as the other sheets of the page
Z_TOP = 146.0  # above the knob


def placed(part):
    """A part of the electronics block, whose numbers are written before the block is moved."""
    dy, dz = BLOCK
    return {k: v + dy if k[0] == "y" else v + dz if k in ("z", "z0", "z1") else v for k, v in part.items()}


UPS, AMP, AMP_HEADER, BRIDGE, BRIDGE_SOCKET, RP2040, USB_C, LF, SHELF1, SHELF2, JACK, SWITCH, VENTS = map(
    placed, (UPS, AMP, AMP_HEADER, BRIDGE, BRIDGE_SOCKET, RP2040, USB_C, LF, SHELF1, SHELF2, JACK, SWITCH, VENTS))
LEVEL = {k: v + BLOCK[1] for k, v in derived().items() if k in (
    "ups_top", "cell_plate", "amp_pcb", "amp_top", "lf_pcb", "lf_face", "lf_top", "lf_bottom")}
LEVEL["bridge_top"] = BRIDGE["z0"] + BRIDGE["pcb"] + BRIDGE["top"]
CONTROL = form.heights(P)

SPLIT = FORM["split"]
CAP_FLOOR = FORM["rear"] - P.CAP_T
CAP_R = P.STANDBY["hole"] / 2 - P.STANDBY_CAP["play"]
PLATE = (D - E + BLOCK[0], D + BLOCK[0])  # rear plate of the drawer


# --- clearances -----------------------------------------------------------------

def chamber_volume(step=0.5):
    """Air of the chamber in litres, inside its walls, before the parts in it."""
    total = 0.0
    y = form.face_y(CHAMBER["z0"], CHAMBER["n0"]) + step / 2
    while y < CHAMBER["y1"]:
        outline = form.section_y(y, 3)
        low = max(CHAMBER["z0"], min(z for _, z in outline))
        high = min(CHAMBER["z1"], max(z for _, z in outline), (y * COS - CHAMBER["n0"]) / SIN)
        z = low + step / 2
        while z < high:
            x0, x1 = form.crossings(outline, z, 1)
            total += max(0.0, min(x1, CHAMBER["x1"]) - max(x0, CHAMBER["x0"])) * step * step
            z += step
        y += step
    return total / 1e6


def clearances(d):
    magnet_n = SPK["depth"] - GASKET
    nut_top = PR["z"] + PR["nut"] / 2
    nut_travel = SPLIT + GASKET - PR["depth"] + PR["flange_t"] - PR["xmax"]
    pins = CONTROL["encoder"] - ENC["body"] - ENC["pins"]
    plate = PLATE[0]
    wall, niche = P.DRAWER_RIGHT, P.NICHE
    socket = P.CAP_PEG["d"] / 2 + P.CAP_PEG["play"] + P.CAP_PEG["rim"]
    grip = CHARGER["grip"] / 2
    plate_low, plate_top = P.CELL_PLATE["low"] + BLOCK[1], LEVEL["cell_plate"] + UPS_PLATE["t"]
    switch = max(SWITCH["body"], SWITCH["flange"]) / 2
    corner = math.dist((JACK["x"], JACK["z"]), (niche["x1"] - niche["r"], niche["z0"] + niche["r"]))
    return {
        "Clamp of the screen / UPS module": UPS["y0"] - form.face_y(plate_top, P.CLAMP["t"] - 1),
        "UPS module, cells included / amp shelf": SHELF1["z0"] - LEVEL["ups_top"],
        "Plate over the cells / amp shelf": SHELF1["z0"] - plate_top,
        "Screws of the plate over the cells / amp shelf": SHELF1["z0"] - plate_top - UPS_PLATE["head_k"],
        "Slit of the UPS module / slit of the plate over the cells":
            plate_low - P.CELL_PLATE["play"] - UPS["z0"] - UPS["pcb"] - P.UPS_SLOT["play"],
        "Tall parts of the UPS module / drawer plate": plate - UPS["y0"] - UPS["cells"][1],
        "Rear edge of the UPS module / wall of the niche": niche["z0"] - niche["t"] - UPS["z0"] - UPS["pcb"],
        "Header of the AMP Pro, downwards / plate over the cells": LEVEL["amp_pcb"] - AMP_HEADER["down"] - plate_top,
        "Tallest part of the AMP Pro / Luckfox shelf": SHELF2["z0"] - LEVEL["amp_top"],
        "AMP Pro / drawer plate": plate - AMP["y1"],
        "Tall parts of the AMP Pro / bridge board, sideways": BRIDGE["x0"] - AMP["tall_x1"],
        "AMP Pro / RP2040 module": RP2040["x0"] - AMP["x1"],
        "Bridge board and its parts / Luckfox shelf": SHELF2["z0"] - LEVEL["bridge_top"],
        "Underside of the Luckfox / its shelf": LEVEL["lf_bottom"] - SHELF2["z1"],
        "Luckfox / drawer plate": plate - LF["y1"],
        "Top of the Luckfox / encoder pins": pins - LEVEL["lf_top"],
        "Top of the Luckfox / screws of the snooze board": CONTROL["board"] - 1.6 - P.M3_CAP["h"] - LEVEL["lf_top"],
        "Key of the jack / UPS module": P.JACK_KEY["x0"] - UPS["x1"],
        "Plug of the charger / edge of the niche": min(niche["x1"] - JACK["x"], niche["r"] - corner) - grip,
        "Switch / wall of the drawer": SWITCH["x"] - switch - wall["x1"],
        "Switch / sockets of the cap pegs": min(abs(SWITCH["z"] - z) for _, z in P.CAP_PEGS["drawer"]) - switch - socket,
        "Knob / standby cap": P.STANDBY["x"] - P.KNOB["x"] - ENC["knob"] / 2 - CAP_R,
        "Radiator at full travel / speaker magnet": nut_travel - form.at_face(magnet_n, (nut_top + magnet_n * SIN) / COS)[0],
        "Radiator at full travel / rear cap": CAP_FLOOR - (SPLIT + GASKET + PR["flange_t"] + PR["xmax"] + 1),
        "Net volume of the chamber (L)": chamber_volume() - CHAMBER_DISPLACEMENT_L,
    }


# --- SVG helpers ----------------------------------------------------------------

def f(v):
    return f"{v:.1f}".rstrip("0").rstrip(".")


def pts(points):
    return " ".join(f"{f(x)},{f(y)}" for x, y in points)


def poly(points, cls):
    return f'<polygon class="{cls}" points="{pts(points)}"/>'


def rect(x0, y0, x1, y1, cls, rx=0):
    x, y = min(x0, x1), min(y0, y1)
    w, h = abs(x1 - x0), abs(y1 - y0)
    r = f' rx="{f(rx)}"' if rx else ""
    return f'<rect class="{cls}" x="{f(x)}" y="{f(y)}" width="{f(w)}" height="{f(h)}"{r}/>'


def circle(cx, cy, r, cls):
    return f'<circle class="{cls}" cx="{f(cx)}" cy="{f(cy)}" r="{f(r)}"/>'


def path(d, cls):
    return f'<path class="{cls}" d="{d}"/>'


def text(x, y, s, cls="lab", anchor=None, rotate=None):
    # A style, because the anchor of a class wins over the attribute.
    a = f' style="text-anchor:{anchor}"' if anchor else ""
    t = f' transform="rotate({rotate} {f(x)} {f(y)})"' if rotate is not None else ""
    return f'<text class="{cls}" x="{f(x)}" y="{f(y)}"{a}{t}>{s}</text>'


def dim_h(x0, x1, y, label, below=True):
    ty = y + 16 if below else y - 6
    return (path(f"M{f(x0)},{f(y)} H{f(x1)} M{f(x0)},{f(y-5)} V{f(y+5)} M{f(x1)},{f(y-5)} V{f(y+5)}", "dim")
            + text((x0 + x1) / 2, ty, label, "dimt"))


def dim_v(x, y0, y1, label, left=True):
    tx = x - 8 if left else x + 14
    my = (y0 + y1) / 2
    return (path(f"M{f(x)},{f(y0)} V{f(y1)} M{f(x-5)},{f(y0)} H{f(x+5)} M{f(x-5)},{f(y1)} H{f(x+5)}", "dim")
            + text(tx, my, label, "dimt", rotate=-90))


def leader(px, py, lx, ly, label, side="right"):
    anchor = "start" if side == "right" else "end"
    tx = lx + 4 if side == "right" else lx - 4
    return (path(f"M{f(px)},{f(py)} L{f(lx)},{f(ly)}", "lead") + circle(px, py, 1.8, "tip")
            + text(tx, ly + 4, label, "lab", anchor))


def key(x, y, n):
    return f'<g class="key" transform="translate({f(x)},{f(y)})"><circle r="9"/><text y="3.5">{n}</text></g>'


class View:
    """Projection of an enclosure plane onto the sheet."""

    def __init__(self, ox, oy, u, v, k=S):
        self.ox, self.oy, self.u, self.v, self.k = ox, oy, u, v, k

    def p(self, a, b):
        return (self.ox + self.k * self.u(a), self.oy + self.k * self.v(b))


def side(ox, oy, k=S):
    return View(ox, oy, lambda y: y, lambda z: Z_TOP - z, k)


def front(ox, oy, k=S):
    return View(ox, oy, lambda x: x, lambda z: Z_TOP - z, k)


def rear(ox, oy, k=S):
    return View(ox, oy, lambda x: FORM["x1"] - x, lambda z: Z_TOP - z, k)


def top(ox, oy, k=S):
    return View(ox, oy, lambda x: x, lambda y: FORM["rear"] - y, k)


def oval(cx, cy, rx, ry, cls):
    return f'<ellipse class="{cls}" cx="{f(cx)}" cy="{f(cy)}" rx="{f(rx)}" ry="{f(ry)}"/>'


def shape(v, points, cls):
    return poly([v.p(*q) for q in points], cls)


def box(v, a0, b0, a1, b1, cls, rx=0):
    return rect(*v.p(a0, b0), *v.p(a1, b1), cls, rx)


def line(v, *points, cls="ring"):
    return path("M" + " L".join(f"{f(x)},{f(y)}" for x, y in (v.p(*q) for q in points)), cls)


def tag(v, a, b, lx, ly, label, side="right"):
    return leader(*v.p(a, b), lx, ly, label, side)


def arrow(v, *points):
    """An air stream, with its head at the last point."""
    (x0, y0), (x1, y1) = v.p(*points[-2]), v.p(*points[-1])
    r = math.hypot(x1 - x0, y1 - y0)
    ux, uy = (x1 - x0) / r, (y1 - y0) / r
    head = [(x1 - 6 * ux + e * 3.5 * uy, y1 - 6 * uy - e * 3.5 * ux) for e in (-1, 1)]
    d = "M" + " L".join(f"{f(x)},{f(y)}" for x, y in (v.p(*q) for q in points))
    return path(d + f" M{f(head[0][0])},{f(head[0][1])} L{f(x1)},{f(y1)} L{f(head[1][0])},{f(head[1][1])}", "dim")


def clip(points, keep):
    """Part of a polygon where keep, linear in the coordinates, is positive."""
    out = []
    for p, q in zip(points, points[1:] + points[:1]):
        a, b = keep(p), keep(q)
        if a >= 0:
            out.append(p)
        if a * b < 0:
            t = a / (a - b)
            out.append((p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])))
    return out


def tilted(n0, n1, s0, s1):
    """Section of a part flat against the front, from depth n0 to n1."""
    return [form.at_face(n, s) for n, s in ((n0, s0), (n1, s0), (n1, s1), (n0, s1))]


def on_front(outline, n=FRONT):
    return [(x, form.at_face(n, s)[1]) for x, s in outline]


def figure(o, caption):
    return ('<figure class="flow plan">\n      <div class="plate scroll">\n        '
            + "\n        ".join(o) + f"\n      </div>\n      <figcaption>{caption}</figcaption>\n    </figure>")


PANE = form.front_outline(7)  # the black face, in the recess of the body
FACE_BOTTOM, FACE_TOP = min(s for _, s in PANE), max(s for _, s in PANE)
GLASS_S = SCREEN["z"] / COS
SPK_S = SPK["z"] / COS
KNOB_Z = CONTROL["dish"] + ENC["knob_gap"]
RADIATOR_Y = SPLIT + GASKET
PAD_X = P.PAD["half_l"] + P.PAD["half_w"]


# --- sheet 1: overview ----------------------------------------------------------

def plate_overview(d):
    fv = front(75, 48)
    sv = side(650, 48)
    o = []
    o.append('<svg viewBox="0 0 990 416" role="img" aria-label="Enclosure A. Front view: a rounded case with a black face that carries the bare 10 cm speaker in its ring on the left and the square screen on the right, the snooze pad, the knob and the standby button on top. Side view: the front tilted by 9 degrees, the rear cap in place, the electronics drawer and the passive radiator in dashed line.">')
    o.append('<defs><pattern id="dots" width="6" height="6" patternUnits="userSpaceOnUse"><circle cx="3" cy="3" r="1.15" class="dot"/></pattern>'
             '<pattern id="fabric" width="5" height="5" patternUnits="userSpaceOnUse"><path d="M0,5 L5,0" class="fab"/></pattern>'
             '<linearGradient id="art" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2d5d8a"/><stop offset="0.55" stop-color="#7a4a7e"/><stop offset="1" stop-color="#ffb24a"/></linearGradient></defs>')
    o.append(text(46, 22, "FRONT", "view"))
    o.append(text(632, 22, "SIDE", "view"))

    knob, stand = P.KNOB, P.STANDBY
    r = ENC["knob"] / 2
    plinth = P.PLINTH
    base = FORM["z0"] - plinth["h"]
    table = base - FOOT["h"]

    o += feet(fv, 0)
    o.append(box(fv, plinth["x0"], FORM["z0"] + 3, plinth["x1"], base, "part"))
    o.append(box(fv, knob["x"] - r, KNOB_Z, knob["x"] + r, KNOB_Z + ENC["knob_h"], "part", 4))
    o.append(shape(fv, form.section_y(129.5), "case"))
    o.append(shape(fv, on_front(form.front_outline()), "ring"))
    o.append(shape(fv, on_front(PANE), "glass"))
    pad = P.PAD
    o.append(box(fv, pad["x"] - PAD_X, CONTROL["pad"], pad["x"] + PAD_X, form.surface(pad["x"], pad["y"]), "hid", 2))

    cx, cy = fv.p(SPK["x"], form.at_face(FRONT, SPK_S)[1])
    for dia, cls in ((RING["outer"], "part"), (RING["inner"], "case"), (SPK["cut"], "ring")):
        o.append(oval(cx, cy, S * dia / 2, S * dia / 2 * COS, cls))
    o.append(oval(cx, cy, S * 13, S * 13 * COS, "ring"))

    half = SCREEN["glass"] / 2
    g = [fv.p(SCREEN["x"] + e * half, form.at_face(FRONT, GLASS_S + e * half)[1]) for e in (-1, 1)]
    o.append(rect(*g[0], *g[1], "ring"))
    half = SCREEN["window"] / 2
    w = [fv.p(SCREEN["x"] + e * half, form.at_face(FRONT, GLASS_S + e * half)[1]) for e in (-1, 1)]
    mx, my = (w[0][0] + w[1][0]) / 2, w[1][1]
    o.append(text(mx, my + 34, "MON NOV 30", "sdim", "middle").replace('class="sdim"', 'class="sdim" font-size="9"'))
    o.append(text(mx, my + 92, "22:41", "glow clock", "middle").replace('class="glow clock"', 'class="glow clock" font-size="46"'))
    o.append(text(mx, my + 120, "Alarm 06:45 · FIP", "sfg", "middle").replace('class="sfg"', 'class="sfg" font-size="9"'))
    o.append(rect(mx - 30, w[0][1] - 14, mx + 30, w[0][1] - 11, "sbar", 1.5))

    x0, x1 = FORM["x0"], FORM["x1"]
    o.append(dim_h(fv.p(x0, 0)[0], fv.p(x1, 0)[0], 382, f"{f(x1 - x0)} mm"))
    height = max(z for _, z in form.side(form.CX)) - table
    o.append(dim_v(26, fv.p(0, table + height)[1], fv.p(0, table)[1], f"{f(height)} mm"))

    o.append(key(fv.p(pad["x"] - 26, 0)[0], fv.p(0, 141)[1], 1))
    o.append(key(fv.p(stand["x"] + 14, 0)[0], fv.p(0, 141)[1], 2))
    o.append(key(fv.p(knob["x"], 0)[0], fv.p(0, 151)[1], 3))
    o.append(key(w[1][0] - 8, w[0][1] - 12, 4))
    o.append(key(*fv.p(SPK["x"], SPK["z"] - 28), 5))
    o.append(key(*fv.p(109, 112), 10))
    o.append(key(fv.p(plinth["x1"], 0)[0] + 14, fv.p(0, base)[1] - 1, 12))

    # side view, from the screen side
    o.append(box(sv, knob["y"] - r, KNOB_Z, knob["y"] + r, KNOB_Z + ENC["knob_h"], "part", 4))
    o += feet(sv, 1)
    o.append(box(sv, plinth["y0"], FORM["z0"] + 3, plinth["y1"], base, "part"))
    o.append(shape(sv, tilted(FRONT - RING["proud"], FRONT, SPK_S - RING["outer"] / 2, SPK_S + RING["outer"] / 2), "part"))
    shell = form.side(form.CX)
    o.append(shape(sv, shell, "case"))
    low, high = form.crossings([(z, y) for y, z in shell], SPLIT, 1)
    o.append(line(sv, (SPLIT, low), (SPLIT, high)))
    o.append(shape(sv, tilted(FRONT, P.CLAMP["t"] - 1, GLASS_S - SCREEN["glass"] / 2, GLASS_S + SCREEN["glass"] / 2), "hid"))
    o.append(box(sv, UPS["y0"], UPS["z0"] - UPS["under"], UPS["y1"], LEVEL["ups_top"], "hid", 3))
    o.append(box(sv, SHELF1["y0"], SHELF1["z0"], PLATE[1], LEVEL["lf_top"], "hid", 3))
    o.append(box(sv, RADIATOR_Y, PR["z"] - PR["flange"] / 2, RADIATOR_Y + PR["flange_t"], PR["z"] + PR["flange"] / 2, "hid", 1))
    ports = SHELF2["z1"], LEVEL["lf_face"] + P.RJ45_HOLE["z1"]
    o.append(box(sv, PLATE[1], ports[0], PLATE[1] + 3, ports[1], "hid"))
    o.append(box(sv, PLATE[1], SWITCH["z"] - SWITCH["d"] / 2, PLATE[1] + 3, SWITCH["z"] + SWITCH["d"] / 2, "hid"))
    y0, y1 = min(y for y, _ in shell), FORM["rear"]
    o.append(dim_h(sv.p(y0, 0)[0], sv.p(y1, 0)[0], 382, f"{f(y1 - y0)} mm"))
    o.append(text(sv.p(form.face_y(100, FRONT), 0)[0] - 18, sv.p(0, 100)[1], "9°", "dimt"))
    o.append(key(sv.p(y1, 0)[0] + 18, sv.p(0, 100)[1], 11))
    o.append(key(*sv.p(RADIATOR_Y + 1.5, PR["z"]), 6))
    o.append(key(*sv.p(62, 21), 7))
    o.append(key(*sv.p(PLATE[1] - 10, 27), 8))
    o.append(key(*sv.p(62, 72), 9))
    o.append("</svg>")
    return '<div class="plate scroll">\n      ' + "\n      ".join(o) + "\n    </div>"


# --- sheet 2: sections seen from the side ----------------------------------------

def shell_section(v, x, room):
    """Body and rear cap cut at x; room: the inside of the body. The cap opens on its niche."""
    outer = form.side(x)
    cap = clip(outer, lambda q: q[0] - SPLIT)
    inside = clip(clip(form.side(x, P.CAP_T), lambda q: q[0] - SPLIT), lambda q: CAP_FLOOR - q[0])
    o = [shape(v, clip(outer, lambda q: SPLIT - q[0]), "wall"), shape(v, room, "void")]
    n = P.NICHE
    if not n["x0"] < x < n["x1"]:
        return o + [shape(v, cap, "wall"), shape(v, inside, "void")]
    for e, edge in ((-1, n["z0"]), (1, n["z1"])):
        beyond = lambda q, z=edge, e=e: e * (q[1] - z)
        o += [shape(v, clip(cap, beyond), "wall"),
              shape(v, clip(inside, lambda q: beyond(q) - n["t"]), "void"),
              box(v, PLATE[1] + 1, edge, SPLIT, edge + e * n["t"], "wall")]
    return o


def feet(v, axis, cls="part"):
    """The feet seen along Y (axis 0) or along X (axis 1)."""
    low, r = FORM["z0"] - P.PLINTH["h"], FOOT["d"] / 2
    seen = sorted({foot[axis] for foot in P.FEET})
    pairs = [sorted((at - r, at + r), key=lambda a: v.p(a, 0)[0]) for at in seen]
    return [box(v, a, low, b, low - FOOT["h"], cls) for a, b in pairs]


def plinth_section(v):
    top_z, low = FORM["z0"], FORM["z0"] - P.PLINTH["h"]
    air = P.PLINTH_AIR
    return [box(v, P.PLINTH["y0"], low, air["y0"], top_z, "part"),
            box(v, air["y1"], low, P.PLINTH["y1"], top_z, "part")]


def electronics_section(v):
    x = P.PAD["x"]
    room = clip(clip(form.side(x, 3, False), lambda q: SPLIT - q[0]), lambda q: form.depth(*q) + 1)
    o = shell_section(v, x, room)

    # what the front holds
    glass0, glass1 = GLASS_S - SCREEN["glass"] / 2, GLASS_S + SCREEN["glass"] / 2
    back = FRONT + SCREEN["thick"]
    o.append(shape(v, tilted(FRONT, FRONT + FACE["t"], FACE_BOTTOM, FACE_TOP), "glass"))
    o.append(shape(v, tilted(FRONT, -1, glass0 - P.CLAMP["bite"] + 2.8, glass1 + P.CLAMP["bite"] - 2.8), "void"))
    o.append(shape(v, tilted(FRONT, FRONT + SCREEN["rim"], glass0, glass1), "glass"))
    mod0 = glass0 + SCREEN["mod_low"]
    o.append(shape(v, tilted(FRONT + SCREEN["rim"], back, mod0, mod0 + SCREEN["mod_h"]), "pcb"))
    o.append(shape(v, tilted(back, back + ADAPTER["t"], glass0 + ADAPTER["low"], glass0 + ADAPTER["low"] + ADAPTER["h"]), "pcb"))
    for s in (glass0 - P.CLAMP["screw_low"], glass1 + P.CLAMP["screw_top"]):
        o.append(shape(v, tilted(-1, P.CLAMP["t"] - 1, s - 5, s + 5), "shelf"))
        o.append(shape(v, tilted(P.CLAMP["t"] - 1, P.CLAMP["t"] - 1 + P.CLAMP["head_k"], s - 2.75, s + 2.75), "spacer"))

    # controls under the top
    pad, y0 = P.PAD, P.PAD["y"]
    hw = pad["half_w"]
    skin = form.surface(x, y0)
    frame = P.TOUCH_FRAME
    o.append(box(v, y0 - hw - .5, skin - P.TOP_ROOF - 1, y0 + hw + .5, skin + 1.5, "void"))
    o.append(box(v, y0 - 17.5, CONTROL["anchor"] - .3, y0 + 17.5, CONTROL["pad"] - .7, "part"))
    o.append(box(v, y0 - hw, CONTROL["anchor"], y0 + hw, form.surface(x, y0), "part", 2))
    o.append(box(v, frame["y0"], CONTROL["board"], frame["y1"], CONTROL["board"] + P.TOUCH["stop"], "shelf"))
    o.append(box(v, y0 - 9, CONTROL["board"], y0 + 9, CONTROL["board"] + P.TOUCH["stop"], "spacer"))
    o.append(box(v, frame["y0"], CONTROL["board"] - 1.6, frame["y1"], CONTROL["board"], "pcb"))
    for y in (y0 - P.TOUCH_SCREW, y0 + P.TOUCH_SCREW):
        o.append(box(v, y - 2.75, CONTROL["board"] - 1.6 - P.M3_CAP["h"], y + 2.75, CONTROL["board"] - 1.6, "spacer"))
    y0, r = P.KNOB["y"], ENC["knob"] / 2
    land, rim = P.KNOB["land"] / 2, r + P.KNOB["gap"]
    skin = form.surface(x, y0)
    o.append(box(v, y0 - land, CONTROL["encoder"], y0 + land, skin - 1, "wall"))
    o.append(shape(v, [(y0 - rim, CONTROL["dish"]), (y0 + rim, CONTROL["dish"]),
                       (y0 + rim + 3, skin + .4), (y0 - rim - 3, skin + .4)], "void"))
    o.append(box(v, y0 - 3, CONTROL["dish"] - 2, y0 + 3, KNOB_Z, "part"))
    o.append(box(v, y0 - r, KNOB_Z, y0 + r, KNOB_Z + ENC["knob_h"], "part", 3))
    body = CONTROL["encoder"] - ENC["body"]
    o.append(box(v, y0 - ENC["body_w"] / 2, body, y0 + ENC["body_w"] / 2, CONTROL["encoder"], "pcb"))
    o.append(box(v, y0 - 3, body - ENC["pins"], y0 + 3, body, "spacer"))

    # drawer, with its shelves and boards
    behind = form.crossings(form.section_y(PLATE[0], P.CAP_T + 1.6), x, 0)
    low, high = behind
    o.append(box(v, PLATE[0], low, PLATE[1], high, "shelf"))
    for w in (VENTS, P.VENTS_HIGH):
        o.append(box(v, PLATE[0], w["z0"], PLATE[1], w["z1"], "void"))
    for s in (SHELF1, SHELF2):
        o.append(box(v, s["y0"], s["z0"], PLATE[0], s["z1"], "shelf"))
    tray = P.UPS_TRAY["z0"] + BLOCK[1]
    o.append(box(v, UPS["y0"] - P.UPS_TRAY["lead"], tray, PLATE[0], tray + 3, "shelf"))
    o.append(box(v, PLATE[0], UPS["z0"], PLATE[1], UPS["z0"] + UPS["pcb"] + P.UPS_SLOT["play"], "void"))
    o.append(box(v, UPS["y0"], UPS["z0"], UPS["y1"], UPS["z0"] + UPS["pcb"], "pcb"))
    o.append(box(v, UPS["y0"] + UPS["cells"][0], UPS["z0"] + UPS["pcb"], UPS["y0"] + UPS["cells"][1], LEVEL["ups_top"], "shelf", 2))
    low, t, face = LEVEL["cell_plate"], UPS_PLATE["t"], UPS["z0"] + UPS["pcb"]
    y = (UPS["y0"] + UPS["y1"] - P.UPS_HOLES[1]) / 2
    o.append(box(v, PLATE[0], P.CELL_SLOT[0] + BLOCK[1], PLATE[1], P.CELL_SLOT[1] + BLOCK[1], "void"))
    o.append(box(v, y - UPS_PLATE["across"] / 2, face, y + UPS_PLATE["across"] / 2, face + UPS_PLATE["post"], "spacer"))
    o.append(box(v, UPS["y0"], low, UPS["y1"], low + t, "part"))
    o.append(box(v, y - P.M3_HEAD / 2, low + t, y + P.M3_HEAD / 2, low + t + UPS_PLATE["head_k"], "spacer"))
    o.append(box(v, AMP["y0"], LEVEL["amp_pcb"], AMP["y1"], LEVEL["amp_pcb"] + AMP["pcb"], "pcb"))
    o.append(box(v, AMP["y0"] + 3, LEVEL["amp_pcb"] + AMP["pcb"], AMP["y1"] - 3, LEVEL["amp_top"], "pcb"))
    for y in (AMP["y0"] + P.AMP_HOLE["inset"], AMP["y1"] - P.AMP_HOLE["inset"]):
        o.append(box(v, y - 3, SHELF1["z1"], y + 3, LEVEL["amp_pcb"], "spacer"))
    o.append(box(v, AMP_HEADER["y0"], LEVEL["amp_pcb"] - AMP_HEADER["down"], AMP_HEADER["y1"], LEVEL["amp_pcb"], "hid"))
    o.append(box(v, BRIDGE["y0"], BRIDGE["z0"], BRIDGE["y1"], LEVEL["bridge_top"], "hid"))
    o.append(box(v, RP2040["y0"], RP2040["z0"], RP2040["y1"], BRIDGE["z0"], "hid"))
    o.append(box(v, LF["y0"], LEVEL["lf_pcb"], LF["y1"], LEVEL["lf_face"], "pcb"))
    o.append(box(v, LF["y1"] - 19.6, LEVEL["lf_face"], LF["y1"] + 1.77, LEVEL["lf_face"] + 13.4, "pcb"))
    o.append(box(v, LF["y0"] + 4, LEVEL["lf_face"], LF["y0"] + 29, LEVEL["lf_face"] + LF["fpc"], "pcb"))
    for y in (LF["y0"] + 3.5, LF["y1"] - 3.5):
        o.append(box(v, y - 2.5, SHELF2["z1"], y + 2.5, LEVEL["lf_pcb"], "spacer"))
    fold = form.at_face(back + ADAPTER["t"], glass0 + ADAPTER["low"] + ADAPTER["h"] - 3)
    o.append(line(v, fold, form.at_face(5, 48), form.at_face(5, 92), (26, 97), (62, 97), (70, 93),
                  (LF["y0"] + P.LF_FPC["y"], LEVEL["lf_face"] + LF["fpc"]), cls="flex"))

    # air: floor, drawer plate, niche
    slot = P.INLET
    o.append(box(v, slot["y0"], FORM["z0"] - .3, slot["y1"], FORM["z0"] + 3.3, "void"))
    o += feet(v, 1, "hid")
    o += plinth_section(v)
    o.append(arrow(v, (-12, -18), (52, -18), (52, 0)))
    o.append(arrow(v, (52, -18), (84, -18), (84, 0)))
    for z in (48, 101.5):
        o.append(arrow(v, (PLATE[0] - 12, z), (152, z)))
    return o


def speaker_section(v):
    x = SPK["x"]
    c = CHAMBER
    room = clip(clip(form.side(x, 3, False), lambda q: c["y1"] - q[0]), lambda q: form.depth(*q) - c["n0"])
    room = clip(clip(room, lambda q: q[1] - c["z0"]), lambda q: c["z1"] - q[1])
    o = shell_section(v, x, room)
    o.append(shape(v, room, "air"))

    o.append(shape(v, tilted(FRONT, FRONT + FACE["t"], FACE_BOTTOM, FACE_TOP), "glass"))
    # opening of the front for the speaker, its ring and its seat
    o.append(shape(v, tilted(FRONT - .4, c["n0"] + .3, SPK_S - SPK["cut"] / 2 - 2, SPK_S + SPK["cut"] / 2 + 2), "void"))
    o.append(shape(v, tilted(RING["n1"], 0, SPK_S - RING["outer"] / 2, SPK_S + RING["outer"] / 2), "void"))
    for e in (-1, 1):
        o.append(shape(v, [form.at_face(-n, SPK_S + e * r) for r, n in ring_section()], "part"))

    n0 = -GASKET
    disc = lambda a, b, dia: tilted(a, b, SPK_S - dia / 2, SPK_S + dia / 2)
    o.append(shape(v, disc(n0 - SPK["flange_t"], n0, SPK["flange"]), "pcb"))
    o.append(shape(v, disc(n0, n0 + 27, SPK["cut"]), "pcb"))
    o.append(shape(v, disc(n0 + SPK["depth"] - SPK["magnet_l"], n0 + SPK["depth"], SPK["magnet"]), "spacer"))
    half = SPK["cut"] / 2
    o.append(shape(v, [form.at_face(n, SPK_S + s) for n, s in (
        (-4.5, -half), (8, -13), (8, 13), (-4.5, half))], "case"))

    # chamber back and radiator
    back = form.crossings(form.section_y(SPLIT - 1, P.BACK_SEAT + P.BACK_GAP), x, 0)
    o.append(box(v, c["y1"], back[0], SPLIT, back[1], "shelf"))
    z = PR["z"]
    y = RADIATOR_Y
    bar = lambda a, b, dia, cls, rx=0: box(v, a, z - dia / 2, b, z + dia / 2, cls, rx)
    o.append(bar(y - PR["frame"], y, PR["cut"], "pcb"))
    o.append(bar(y - PR["frame"] - 11, y - PR["frame"], PR["cone"], "pcb"))
    nut = y + PR["flange_t"] - PR["depth"]
    o.append(bar(nut, y - PR["frame"] - 11, PR["nut"], "spacer"))
    o.append(bar(y, y + PR["flange_t"], PR["flange"], "pcb"))
    o.append(bar(nut - PR["xmax"], nut, PR["nut"], "xz"))
    o.append(bar(y + PR["flange_t"], y + PR["flange_t"] + PR["xmax"] + 1, PR["cut"], "xz"))

    # the field of holes, cut on its middle row
    for i in range(-9, 10):
        r = abs(i) * P.GRILLE["pitch"]
        hole = P.GRILLE["centre"] - P.GRILLE["fall"] * (r / P.GRILLE["r"]) ** P.GRILLE["power"] if r < P.GRILLE["r"] else 0
        if hole and r + hole / 2 <= P.GRILLE["r"]:
            at = z + i * P.GRILLE["pitch"]
            o.append(box(v, CAP_FLOOR - .2, at - hole / 2, FORM["rear"] + .5, at + hole / 2, "void"))
    low, top_z = FORM["z0"] - P.PLINTH["h"], FORM["z0"]
    o += feet(v, 1)
    o.append(box(v, P.PLINTH["y0"], low, P.PLINTH["y1"], top_z, "part"))
    return o


def plate_sections(d, c):
    a = side(150, 62)
    b = side(706, 62)
    o = ['<svg viewBox="0 0 1130 446" role="img" aria-label="Enclosure A, two sections seen from the side, front on the left. Through the electronics: the screen in the tilted front and its clamp, the drawer with the UPS module, the plate that holds its cells down, the amp and the Luckfox on two shelves, the snooze pad and the knob in the top, the rear cap with the niche of the connectors, and the air that comes in under the plinth and goes out at the rear. Through the speaker: the closed chamber with the speaker in front, the passive radiator on its back plate, and the holes of the rear cap.">']
    o.append(text(a.p(67, 0)[0], 20, f"THROUGH THE ELECTRONICS (x = {f(P.PAD['x'])})", "view", "middle"))
    o.append(text(b.p(67, 0)[0], 20, f"THROUGH THE SPEAKER (x = {f(SPK['x'])})", "view", "middle"))
    o += electronics_section(a)
    o += speaker_section(b)

    left = 112
    o.append(tag(a, *form.at_face(-6, 116), left, a.p(0, 121)[1], "black face", "left"))
    o.append(tag(a, *form.at_face(-7.3, 88), left, a.p(0, 90)[1], "4″ screen", "left"))
    o.append(tag(a, *form.at_face(-2.6, 38), left, a.p(0, 48)[1], "its adapter", "left"))
    o.append(tag(a, *form.at_face(.5, 8), left, a.p(0, 16)[1], "clamp", "left"))
    o.append(tag(a, P.PLINTH["y0"] + 4, -11, left, a.p(0, -11)[1], "plinth", "left"))
    o.append(tag(a, 52, 131, a.p(38, 0)[0], 48, "snooze pad", "left"))
    o.append(tag(a, 98, 140, a.p(80, 0)[0], 42, "knob", "left"))
    right = a.p(FORM["rear"], 0)[0] + 12
    o.append(tag(a, 137, 129.5, right, a.p(0, 132)[1], "rear cap"))
    o.append(tag(a, LF["y1"] - 6, LEVEL["lf_face"] + 9, right, a.p(0, 87)[1], "RJ45"))
    o.append(tag(a, 134, P.NICHE["z0"] - .7, right, a.p(0, 13)[1], "niche for the"))
    o.append(text(right + 4, a.p(0, 13)[1] + 19, "connectors"))
    o.append(tag(a, PLATE[0] + 1.5, 32, right, a.p(0, 32)[1], "drawer plate"))
    o.append(text(right + 14, a.p(0, 101.5)[1] + 4, "warm air", "dimt", "start"))
    o.append(text(right + 14, a.p(0, 48)[1] + 4, "warm air", "dimt", "start"))
    o.append(text(left - 4, a.p(0, -20)[1], "air in", "dimt", "end"))
    o.append(text(*a.p(62, 18), "3 × 18650", "lab", "middle"))
    o.append(text(*a.p(74, 43.5), "AMP Pro", "lab", "middle"))
    o.append(tag(a, LF["y0"] + 8, LEVEL["lf_pcb"] + .8, a.p(47, 0)[0], a.p(0, 86)[1], "Luckfox", "left"))
    o.append(tag(a, BRIDGE["y0"] + 1, LEVEL["bridge_top"] - 1, a.p(46, 0)[0], a.p(0, 74)[1], "bridge", "left"))
    o.append(tag(a, 52, 97, a.p(57, 0)[0], a.p(0, 105)[1], "ribbon"))

    left = 672
    o.append(tag(b, *form.at_face(-6, 118), left, b.p(0, 121)[1], "black face", "left"))
    o.append(tag(b, *form.at_face(-8, SPK_S + 49), left, b.p(0, 104)[1], "ring", "left"))
    o.append(tag(b, *form.at_face(1, SPK_S + 20), left, b.p(0, 78)[1], "speaker", "left"))
    o.append(tag(b, P.PLINTH["y0"] + 4, -11, left, b.p(0, -11)[1], "plinth", "left"))
    right = b.p(FORM["rear"], 0)[0] + 12
    o.append(tag(b, 137, 129.5, right, b.p(0, 132)[1], "rear cap"))
    o.append(tag(b, SPLIT - 1.5, 119, right, b.p(0, 118)[1], "chamber back"))
    o.append(tag(b, 130, 96, right, b.p(0, 90)[1], "radiator"))
    o.append(tag(b, 136, 74, right, b.p(0, 74)[1], "its full travel"))
    o.append(tag(b, 142.5, z_hole(), right, b.p(0, 44)[1], "holes"))
    o.append(text(*b.p(66, 105), "closed chamber", "air-t", "middle"))
    o.append(text(*b.p(66, 9), f"{c['Net volume of the chamber (L)']:.1f} L of air", "air-t", "middle"))

    y = 414
    front_y = min(q[0] for q in form.side(form.CX))
    for v in (a, b):
        o.append(dim_h(v.p(front_y, 0)[0], v.p(SPLIT, 0)[0] - 1, y, f"body {f(SPLIT - front_y)} ({f(FORM['rear'] - front_y)} with the cap)"))
        o.append(dim_h(v.p(SPLIT, 0)[0] + 1, v.p(FORM["rear"], 0)[0], y, f(FORM["rear"] - SPLIT)))
    o.append("</svg>")
    return figure(o, SECTIONS_CAPTION)


def z_hole():
    return PR["z"] - 3 * P.GRILLE["pitch"]


SECTIONS_CAPTION = (
    "Same scale as the front view, front on the left. Dashed parts are beside the section: the header of the "
    "AMP Pro, and the bridge board with its RP2040 module. The screen and the speaker are held from the inside, "
    "against the front. The electronics slide out of the back on their drawer once the rear cap is pulled off its "
    "magnets. Cool air comes in under the plinth, between its feet, through the slots of the floor, passes the boards and leaves "
    "through the drawer plate, behind the connectors; none of it crosses the chamber. The clearances between "
    "boards, shelves, speaker and radiator are computed with this drawing; those against a curved or cut-out part "
    "(shell, controls, ribbon) are measured on the 3D model, and a gap under 1 mm fails either check.")
# --- sheet 3: section seen from above, and the rear -------------------------------

CUT_Z = 62
PLATE_X = DIV_X[1] + P.BACK_GAP


def between(points, axis, low, high):
    return clip(clip(points, lambda q: q[axis] - low), lambda q: high - q[axis])


def flat(x0, x1, n0, n1):
    """Section at CUT_Z of a part flat against the front."""
    y0, y1 = form.face_y(CUT_Z, n0), form.face_y(CUT_Z, n1)
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def top_section(v):
    c, n = CHAMBER, P.NICHE
    outer = form.plan(CUT_Z)
    behind = lambda depth: lambda q: form.depth(q[1], CUT_Z) - depth
    room = clip(form.plan(CUT_Z, 3, False), lambda q: SPLIT - q[1])
    electronics = between(clip(room, behind(-1)), 0, DIV_X[1], FORM["x1"])
    chamber = between(between(clip(room, behind(c["n0"])), 0, c["x0"], c["x1"]), 1, 0, c["y1"])
    cap = between(form.plan(CUT_Z, P.CAP_T), 1, SPLIT, CAP_FLOOR)
    o = [shape(v, outer, "wall"), shape(v, electronics, "void"), shape(v, chamber, "air"), shape(v, cap, "void")]
    for e, x in ((-1, n["x0"]), (1, n["x1"])):
        o.append(box(v, x, PLATE[1] + 1, x + e * n["t"], CAP_FLOOR, "wall"))
    o.append(box(v, n["x0"], CAP_FLOOR - .3, n["x1"], FORM["rear"] + .3, "void"))

    # front: black face, screen and its clamp, speaker and its ring
    face = form.crossings(PANE, CUT_Z / COS, 1)
    o.append(shape(v, flat(*face, FRONT, FRONT + FACE["t"]), "glass"))
    glass = SCREEN["x"] - SCREEN["glass"] / 2, SCREEN["x"] + SCREEN["glass"] / 2
    back = FRONT + SCREEN["thick"]
    o.append(shape(v, flat(glass[0] - 1, glass[1] + 1, FRONT, -1), "void"))
    o.append(shape(v, flat(*glass, FRONT, FRONT + SCREEN["rim"]), "glass"))
    module = glass[0] + SCREEN["mod_left"]
    o.append(shape(v, flat(module, module + SCREEN["mod_w"], FRONT + SCREEN["rim"], back), "pcb"))

    clamp = module + P.CLAMP_X[0], module + SCREEN["mod_w"] - P.CLAMP_X[1]
    for x0, x1 in ((clamp[0], clamp[0] + P.CLAMP_SIDES[0]), (clamp[1] - P.CLAMP_SIDES[1], clamp[1])):
        o.append(shape(v, flat(x0, x1, -1, P.CLAMP["t"] - 1), "shelf"))
    for x0, x1 in P.CLAMP_PADS:
        o.append(shape(v, flat(module + x0, module + x1, -1 - P.PAD_H, -1), "shelf"))

    x, half = SPK["x"], SPK["cut"] / 2
    o.append(shape(v, flat(x - half - 2, x + half + 2, FRONT - .4, c["n0"] + .3), "void"))
    o.append(shape(v, flat(x - RING["outer"] / 2, x + RING["outer"] / 2, RING["n1"], 0), "void"))
    for e in (-1, 1):
        o.append(shape(v, [(x + e * r, form.face_y(CUT_Z, -m)) for r, m in ring_section()], "part"))
    n0 = -GASKET
    disc = lambda a, b, dia, cls: shape(v, flat(x - dia / 2, x + dia / 2, a, b), cls)
    o += [disc(n0 - SPK["flange_t"], n0, SPK["flange"], "pcb"), disc(n0, n0 + 27, SPK["cut"], "pcb"),
          disc(n0 + SPK["depth"] - SPK["magnet_l"], n0 + SPK["depth"], SPK["magnet"], "spacer")]
    o.append(shape(v, [(x + s, form.face_y(CUT_Z, m)) for m, s in ((-4.5, -half), (8, -13), (8, 13), (-4.5, half))], "case"))

    # chamber back and radiator
    seat = form.crossings(form.section_y(SPLIT - 1, P.BACK_SEAT + P.BACK_GAP), CUT_Z, 1)
    o.append(box(v, seat[0], c["y1"], DIV_X[1], SPLIT, "shelf"))
    y = RADIATOR_Y
    bar = lambda a, b, dia, cls: box(v, x - dia / 2, a, x + dia / 2, b, cls)
    nut = y + PR["flange_t"] - PR["depth"]
    o += [bar(y - PR["frame"], y, PR["cut"], "pcb"), bar(y - PR["frame"] - 11, y - PR["frame"], PR["cone"], "pcb"),
          bar(nut, y - PR["frame"] - 11, PR["nut"], "spacer"), bar(y, y + PR["flange_t"], PR["flange"], "pcb")]

    # drawer
    plate = form.crossings(form.section_y(PLATE[0], P.CAP_T + 1.6), CUT_Z, 1)
    o.append(box(v, P.DRAWER_LEFT["x0"], SHELF1["y0"], P.DRAWER_RIGHT["x1"], PLATE[0], "shelf"))
    o.append(box(v, UPS["x0"], UPS["y0"], UPS["x1"], UPS["y1"], "hid"))
    o.append(box(v, AMP["x0"], AMP["y0"], AMP["x1"], AMP["y1"], "pcb"))
    o.append(box(v, BRIDGE["x0"], BRIDGE["y0"], BRIDGE["x1"], BRIDGE["y1"], "pcb lowered"))
    o.append(box(v, AMP_HEADER["x0"], AMP_HEADER["y0"], AMP_HEADER["x1"], AMP_HEADER["y1"], "hid"))
    o.append(box(v, RP2040["x0"], RP2040["y0"], RP2040["x1"], RP2040["y1"], "hid"))
    o.append(box(v, P.DRAWER_RIGHT["x0"], SHELF1["y0"], P.DRAWER_RIGHT["x1"], PLATE[0], "wall"))
    o.append(box(v, PLATE_X, PLATE[0], plate[1], PLATE[1], "wall"))
    for i in range(VENTS["count"]):
        at = VENTS["x0"] + i * VENTS["pitch"]
        o.append(box(v, at, PLATE[0] - .3, at + VENTS["w"], PLATE[1] + .3, "void"))

    # above the cut
    o.append(box(v, LF["x0"], LF["y0"], LF["x1"], LF["y1"], "above"))
    b = lambda x0, x1, y0, y1: box(v, LF["x1"] - x0, LF["y1"] - y0, LF["x1"] - x1, LF["y1"] - y1, "above")
    o += [b(22.2, 6.2, 19.6, -1.77), b(30.3, 23.1, 14, -1.65)]
    pad, knob, light = P.PAD, P.KNOB, LIGHT_BOARD
    o.append(box(v, pad["x"] - PAD_X, pad["y"] - pad["half_w"], pad["x"] + PAD_X, pad["y"] + pad["half_w"], "above", pad["half_w"] * v.k))
    o.append(circle(*v.p(knob["x"], knob["y"]), ENC["knob"] / 2 * v.k, "above"))
    o.append(circle(*v.p(P.STANDBY["x"], P.STANDBY["y"]), CAP_R * v.k, "above"))
    o.append(box(v, light["x"] - light["w"] / 2, light["y0"], light["x"] + light["w"] / 2, light["y0"] + light["l"], "above"))
    return o


def holes(v):
    g, x0, z0 = P.GRILLE, PR["x"], PR["z"]
    d = []
    for j in range(-12, 13):
        for i in range(-12, 13):
            x, z = (i + .5 * (j % 2)) * g["pitch"], j * g["pitch"] * 3 ** .5 / 2
            r = math.hypot(x, z)
            if r > g["r"]:
                continue
            hole = (g["centre"] - g["fall"] * (r / g["r"]) ** g["power"]) / 2
            if r + hole <= g["r"]:
                (a, b), q = v.p(x0 + x, z0 + z), f(hole * v.k)
                d.append(f"M{f(a - hole * v.k)},{f(b)}a{q},{q} 0 1 0 {f(2 * hole * v.k)},0a{q},{q} 0 1 0 {f(-2 * hole * v.k)},0")
    return path("".join(d), "dot")


def rear_view(v):
    n, low = P.NICHE, FORM["z0"] - P.PLINTH["h"]
    o = [box(v, P.PLINTH["x1"], FORM["z0"], P.PLINTH["x0"], low, "part"),
         *feet(v, 0),
         shape(v, form.section_y(SPLIT), "case"),
         shape(v, form.section_y(FORM["rear"]), "ring"),
         shape(v, form.rear_face(), "ring"),
         holes(v)]
    o.append(box(v, n["x1"], n["z1"], n["x0"], n["z0"], "void", n["r"] * v.k))
    o.append(box(v, n["x1"], n["z1"], n["x0"], n["z0"], "ring", n["r"] * v.k))
    for w in (VENTS, P.VENTS_HIGH):
        for i in range(w["count"]):
            at = w["x0"] + i * w["pitch"]
            seen = "dot" if at > n["x0"] else "hid"
            o.append(box(v, at + w["w"], w["z1"], at, w["z0"], seen, 1.5 * v.k))
    hole = P.RJ45_HOLE
    o.append(box(v, LF["x0"] + hole["x1"], LEVEL["lf_face"] + hole["z1"], LF["x0"] + hole["x0"], SHELF2["z1"], "dot"))
    for port, look in ((LF_RJ45, "pcb"), (LF_USB_A, "hid")):
        o.append(box(v, LF["x0"] + port["x1"], LEVEL["lf_face"] + port["z1"], LF["x0"] + port["x0"], LEVEL["lf_face"], look))
    for q, look in ((JACK, "pcb"), (SWITCH, "hid")):
        o.append(circle(*v.p(q["x"], q["z"]), q["d"] / 2 * v.k, look))
    # behind the cap
    drawer = clip(form.section_y(PLATE[0], P.CAP_T + 1.6), lambda q: q[0] - PLATE_X)
    back = clip(form.section_y(SPLIT - 1, P.BACK_SEAT + P.BACK_GAP), lambda q: DIV_X[1] - q[0])
    o += [shape(v, drawer, "hid"), shape(v, back, "hid"),
          circle(*v.p(PR["x"], PR["z"]), PR["flange"] / 2 * v.k, "hid")]
    for x, z in P.CAP_PEGS["body"] + P.CAP_PEGS["drawer"]:
        o.append(circle(*v.p(x, z), P.CAP_PEG["d"] / 2 * v.k, "hid"))
    return o


def plate_top(d):
    a, b = top(128, 44, 1.5), rear(800, 44, 1.5)
    o = ['<svg viewBox="0 0 1290 325" role="img" aria-label="Enclosure A, section seen from above at '
         f'{CUT_Z} mm, rear at the top, and rear view with the rear cap in place.">']
    o.append(text(a.p(form.CX, 0)[0], 18, f"SECTION FROM ABOVE (z = {CUT_Z})", "view", "middle"))
    o.append(text(b.p(form.CX, 0)[0], 18, "REAR, SEEN FROM BEHIND", "view", "middle"))
    o += top_section(a)
    o += rear_view(b)

    left, right = 108, 492
    x, low = SPK["x"], form.face_y(CUT_Z, FRONT + 2)
    o.append(tag(a, -9, 134, left, 40, "Rear cap", "left"))
    o.append(tag(a, -5, SPLIT - 1.5, left, 66, "Chamber back", "left"))
    o.append(tag(a, 6, SPLIT - 1.5 - PR["frame"] / 2 - 4, left, 92, "Radiator", "left"))
    o.append(tag(a, 5, 70, left, 150, "Chamber", "left"))
    o.append(text(left - 4, 168, f"{clearances(d)['Net volume of the chamber (L)']:.1f} L net", "lab", "end"))
    o.append(tag(a, x - 40, form.face_y(CUT_Z, 12), left, 194, "Speaker", "left"))
    o.append(tag(a, x - 50, form.face_y(CUT_Z, -7), left, 224, "Ring", "left"))
    o.append(tag(a, -3, low, left, 252, "Black face", "left"))
    o.append(tag(a, 197, 131, right, 48, "Niche of the cap"))
    o.append(tag(a, 209, PLATE[0] + 1.5, right, 74, "Drawer plate"))
    o.append(tag(a, 199, 101, right, 100, "Bridge board, below the amp"))
    o.append(tag(a, 196, 66, right, 126, "RP2040, under the bridge"))
    o.append(tag(a, 174.5, 47, right, 178, "Header of the amp"))
    o.append(tag(a, 204.5, 36, right, 204, "Drawer, amp shelf"))
    o.append(tag(a, 183, UPS["y0"], right, 230, "UPS module, under the shelf"))
    o.append(tag(a, 190, form.face_y(CUT_Z, FRONT + 2), right, 256, "Screen and its clamp"))
    o.append(text(*a.p(147, 48), "AMP Pro", "lab", "middle"))
    o.append(dim_h(a.p(FORM["x0"], 0)[0], a.p(FORM["x1"], 0)[0], 292, f(FORM["x1"] - FORM["x0"])))

    left, right = 790, 1180
    port = LF["x1"] - 27, LEVEL["lf_face"] + 9
    o.append(tag(b, P.VENTS_HIGH["x0"] + 9 * P.VENTS_HIGH["pitch"] + 1.5, 103, left, 74, "Air vents", "left"))
    o.append(tag(b, LF["x1"] - 9, port[1], left, 104, "RJ45", "left"))
    o.append(tag(b, *P.CAP_PEGS["drawer"][1], left, 134, "Peg", "left"))
    o.append(tag(b, SWITCH["x"], SWITCH["z"], left, 168, "Switch, under the cap", "left"))
    o.append(tag(b, P.NICHE["x1"], 45, left, 200, "Niche", "left"))
    o.append(tag(b, JACK["x"], JACK["z"], left, 234, "12.6 V jack", "left"))
    o.append(tag(b, -8, 112, right, 74, "Rear cap"))
    o.append(tag(b, *P.CAP_PEGS["body"][1], right, 104, "Peg, magnet"))
    o.append(tag(b, PR["x"] - 38, PR["z"] + 1, right, 140, "Field of holes"))
    o.append(tag(b, PR["x"] - 48, PR["z"] - 20, right, 176, "Radiator"))
    o.append(tag(b, P.BACK_SEAT - 9, 12, right, 212, "Chamber back"))
    o.append(tag(b, P.PLINTH["x0"] + 4, FORM["z0"] - 2, right, 262, "Plinth"))
    o.append(dim_h(b.p(P.NICHE["x1"], 0)[0], b.p(P.NICHE["x0"], 0)[0], 292, f(P.NICHE["x1"] - P.NICHE["x0"])))
    return figure(o + ["</svg>"], TOP_CAPTION)


TOP_CAPTION = (
    "Scale 3/4 of the front view. On the left, dotted parts are above the cut: the Luckfox and its connectors, the "
    "volume knob, the standby button, the snooze pad and, near the partition, the light sensor board. Dashed parts "
    "are under the amp. The bridge board holds by the header of the amp alone, so that the RP2040 module "
    "stands in the free strip beside it. On the right, dashed parts are behind the rear cap: the radiator, the "
    "chamber back, the drawer plate, the USB-A port that it closes off, the battery switch and the four pegs, "
    "whose magnets hold the cap. The niche leaves the connectors and the air vents open, and its edge gives the "
    "fingers a hold to pull the cap. The lengths of the switch are to be measured on the part."
)


def replace_block(html, name, content):
    pat = re.compile(rf"<!-- plan-a:{name}:start -->.*?<!-- plan-a:{name}:end -->", re.S)
    if not pat.search(html):
        raise SystemExit(f"plan-a:{name} markers not found")
    block = f"<!-- plan-a:{name}:start -->\n    {content}\n    <!-- plan-a:{name}:end -->"
    return pat.sub(lambda m: block, html, count=1)


def main():
    d = derived()
    c = clearances(d)
    for k, val in c.items():
        print(f"{k:58s} {val:6.2f}")
    bad = [k for k, val in c.items() if val < 1 and "(L)" not in k]
    if bad:
        raise SystemExit("clearance too small: " + ", ".join(bad))
    page = PAGE.read_text(encoding="utf-8")
    html = replace_block(page, "overview", plate_overview(d))
    html = replace_block(html, "sections", plate_sections(d, c))
    html = replace_block(html, "top", plate_top(d))
    if "--check" in sys.argv[1:]:
        if html != page:
            raise SystemExit(f"{PAGE} is out of date: run plan.py without --check")
        return
    PAGE.write_text(html, encoding="utf-8")


if __name__ == "__main__":
    main()
