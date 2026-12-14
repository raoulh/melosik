#!/usr/bin/env python3
"""Plans cotés du boîtier A, dessinés à l'échelle depuis les cotes des pièces.

Usage : python3 hw/boitier-a/plan.py [--check]
Réécrit les blocs entre <!-- plan-a:NOM:debut --> et <!-- plan-a:NOM:fin --> de
docs/concept/index.html et affiche les jeux entre pièces.
--check n'écrit rien : il échoue si un jeu est sous 1 mm ou si la page n'est plus à jour.

Repère en mm : X de gauche à droite vu de face, Y de l'avant vers l'arrière, Z vers le haut.
L'origine est l'arête basse de la façade, côté gauche.
"""
import math
import pathlib
import re
import sys

PAGE = pathlib.Path(__file__).resolve().parents[2] / "docs" / "concept" / "index.html"

S = 2.0  # px par mm, la même échelle que les autres planches de la page
W, H, D = 210.0, 120.0, 125.0
E = 3.0
TILT = math.radians(9)
SIN, COS, TAN = math.sin(TILT), math.cos(TILT), math.tan(TILT)
ALONG = (SIN, COS)  # le long de la façade, vers le haut, en (Y, Z)
INWARD = (COS, -SIN)  # normale de la façade, vers l'intérieur

DIV_X = (109.0, 112.0)

SPK = dict(x=56.0, z=62.0, flange=98.0, flange_t=3.0, cut=77.2, basket=84.0,
           depth=50.0, magnet=70.0, magnet_l=23.0)
# Profondeur du radiateur passif mesurée depuis la face avant de sa bride, écrou compris.
PR = dict(x=56.0, z=60.0, flange=104.0, flange_t=3.0, cut=98.0, cone=83.0,
          depth=51.9, frame=20.0, nut=20.0, xmax=9.0, bolt=128.7)
CHAMBER_DISPLACEMENT_L = 0.20  # enveloppe du RS100-4 dans son STEP, borne haute

SCREEN = dict(x=159.5, z=62.0, glass=84.0, window=74.0, thick=6.0)
ADAPTER = dict(w=35.0, h=21.0, t=4.0)
UPS = dict(x0=125.0, x1=185.0, y0=27.0, y1=120.0, z0=7.0, pcb=1.6, holder=21.5, under=4.0)
SHELF1 = dict(z0=36.0, z1=39.0, y0=34.0, x0=112.0)
AMP = dict(x0=124.0, x1=180.0, y0=54.0, y1=119.0, spacer=12.0, pcb=1.4, top=13.85, under=7.0)
SHELF2 = dict(z0=70.0, z1=73.0, y0=66.0, x0=140.0)
LF = dict(x0=145.0, x1=195.0, y0=70.0, y1=120.0, spacer=3.5, pcb=1.6, top=14.15, under=2.46)
# Bourns PEC11R : canon M7 de 5 mm seulement, d'où le dessus aminci à 2 mm autour du trou.
ENC = dict(x=175.0, y=92.0, knob=35.0, knob_h=16.3, knob_gap=1.0, panel_local=2.0, body=6.5, body_w=13.4, pins=3.7)
# Omron D2F-01F : poussoir à 7,5 mm au plus au-dessus du circuit.
SNOOZE = dict(x0=118.0, x1=176.0, y0=28.0, y1=46.0, h=6.0, sw_top=107.0 + 1.6 + 7.5, sw_pcb=107.0)
STANDBY = dict(x=192.0, y=37.0, d=9.5, h=3.0)
JACK = dict(x=192.0, z=24.0, d=10.9)
SWITCH = dict(x=168.0, z=24.0, d=16.0)
SENSOR = dict(x=200.0, z=110.0)


def face_y(z, inner=False):
    return TAN * z + (E / COS if inner else 0.0)


def derived():
    d = {}
    d["ups_top"] = UPS["z0"] + UPS["pcb"] + UPS["holder"]
    d["amp_pcb"] = SHELF1["z1"] + AMP["spacer"]
    d["amp_top"] = d["amp_pcb"] + AMP["pcb"] + AMP["top"]
    d["lf_pcb"] = SHELF2["z1"] + LF["spacer"]
    d["lf_top"] = d["lf_pcb"] + LF["pcb"] + LF["top"]
    d["lf_bottom"] = d["lf_pcb"] - LF["under"]
    d["enc_mount"] = H - ENC["panel_local"]
    d["enc_low"] = d["enc_mount"] - ENC["body"] - ENC["pins"]
    d["knob_top"] = H + ENC["knob_gap"] + ENC["knob_h"]
    c = (face_y(SPK["z"]), SPK["z"])
    d["spk_face"] = c
    d["spk_rear"] = (c[0] + SPK["depth"] * INWARD[0], c[1] + SPK["depth"] * INWARD[1])
    d["pr_tip"] = D + PR["flange_t"] - PR["depth"]
    return d


def clearances(d):
    nut_top = PR["z"] + PR["nut"] / 2
    s = (nut_top - d["spk_rear"][1]) / ALONG[1]
    magnet_y = d["spk_rear"][0] + s * ALONG[0]
    screen_back = lambda z: face_y(z, True) + SCREEN["thick"] + ADAPTER["t"]
    inner_depth = lambda z: (D - E) - face_y(z, True)
    area = (H - 2 * E) * ((D - E) - face_y(H / 2, True))
    vol = area * (DIV_X[0] - E) / 1e6
    return {
        "module UPS / plateau de l'ampli": SHELF1["z0"] - d["ups_top"],
        "ampli / plateau du Luckfox": SHELF2["z0"] - d["amp_top"],
        "dessous du Luckfox / son plateau": d["lf_bottom"] - SHELF2["z1"],
        "Luckfox / encodeur": d["enc_low"] - d["lf_top"],
        "dos de l'écran / module UPS": UPS["y0"] - screen_back(d["ups_top"]),
        "dos de l'écran / plateau de l'ampli (passage de la nappe)": SHELF1["y0"] - screen_back(SHELF1["z1"]),
        "aimant / écrou du radiateur en fin de course": d["pr_tip"] - PR["xmax"] - magnet_y,
        "bride du haut-parleur / dessus": H - (SPK["z"] + SPK["flange"] / 2 * COS),
        "bride du haut-parleur / dessous": SPK["z"] - SPK["flange"] / 2 * COS,
        "chambre brute (L)": vol,
        "chambre nette (L)": vol - CHAMBER_DISPLACEMENT_L,
        "profondeur intérieure au centre du HP": inner_depth(SPK["z"]),
    }


# --- primitives SVG -----------------------------------------------------------

def f(v):
    return f"{v:.1f}".rstrip("0").rstrip(".")


def fr(v):
    return f(v).replace(".", ",")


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
    a = f' text-anchor="{anchor}"' if anchor else ""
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
    """Projection d'un plan du boîtier sur la planche."""

    def __init__(self, ox, oy, u, v, k=S):
        self.ox, self.oy, self.u, self.v, self.k = ox, oy, u, v, k

    def p(self, a, b):
        return (self.ox + self.k * self.u(a), self.oy + self.k * self.v(b))


def side(ox, oy):
    return View(ox, oy, lambda y: y, lambda z: H - z)


def front(ox, oy):
    return View(ox, oy, lambda x: x, lambda z: H - z)


def rear(ox, oy, k=S):
    return View(ox, oy, lambda x: W - x, lambda z: H - z, k)


def top(ox, oy, k=S):
    return View(ox, oy, lambda x: x, lambda y: D - y, k)


def side_shell(v):
    outer = [v.p(0, 0), v.p(D, 0), v.p(D, H), v.p(face_y(H), H)]
    inner = [v.p(face_y(E, True), E), v.p(D - E, E), v.p(D - E, H - E), v.p(face_y(H - E, True), H - E)]
    return poly(outer, "wall") + poly(inner, "void")


def along(c, s, n=0.0):
    return (c[0] + s * ALONG[0] + n * INWARD[0], c[1] + s * ALONG[1] + n * INWARD[1])


# --- planche 1 : vue d'ensemble -----------------------------------------------

def plate_vue(d):
    fv = front(40, 70)
    sv = side(570, 70)
    o = []
    o.append('<svg viewBox="0 0 880 372" role="img" aria-label="Boîtier A : vue de face avec le haut-parleur de 10 cm à gauche, l\'écran carré à droite et les commandes groupées sur le dessus côté écran ; vue de profil de 125 mm de profondeur avec le radiateur passif à l\'arrière et le tiroir électronique.">')
    o.append('<defs><pattern id="dots" width="6" height="6" patternUnits="userSpaceOnUse"><circle cx="3" cy="3" r="1.15" class="dot"/></pattern>'
             '<pattern id="fabric" width="5" height="5" patternUnits="userSpaceOnUse"><path d="M0,5 L5,0" class="fab"/></pattern>'
             '<linearGradient id="art" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2d5d8a"/><stop offset="0.55" stop-color="#7a4a7e"/><stop offset="1" stop-color="#ffb24a"/></linearGradient></defs>')
    o.append(text(40, 28, "FACE", "view"))
    o.append(text(570, 28, "PROFIL", "view"))

    # commandes du dessus, vues de face : la molette est derrière la barre
    kx0, kz0 = fv.p(ENC["x"] - ENC["knob"] / 2, d["knob_top"])
    kx1, kz1 = fv.p(ENC["x"] + ENC["knob"] / 2, H)
    o.append(rect(kx0, kz0, kx1, kz1 + 4, "part", 4))
    bx0, bz0 = fv.p(SNOOZE["x0"], H + SNOOZE["h"])
    bx1, bz1 = fv.p(SNOOZE["x1"], H)
    o.append(rect(bx0, bz0, bx1, bz1 + 4, "part", 3))
    sx0, sz0 = fv.p(STANDBY["x"] - STANDBY["d"] / 2, H + STANDBY["h"])
    sx1, sz1 = fv.p(STANDBY["x"] + STANDBY["d"] / 2, H)
    o.append(rect(sx0, sz0, sx1, sz1 + 4, "part", 2))
    for x in (20, 190):
        a = fv.p(x - 10, 0)
        b = fv.p(x + 10, -3.5)
        o.append(rect(a[0], a[1] - 2, b[0], b[1], "part", 2))
    o.append(rect(*fv.p(0, H), *fv.p(W, 0), "case", 30))
    cx, cy = fv.p(SPK["x"], SPK["z"])
    o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(S*50)}" fill="url(#dots)"/>')
    o.append(circle(cx, cy, S * 51, "ring"))
    w = SCREEN["window"] / 2
    gx0, gy0 = fv.p(SCREEN["x"] - w, SCREEN["z"] + w)
    gx1, gy1 = fv.p(SCREEN["x"] + w, SCREEN["z"] - w)
    o.append(rect(gx0, gy0, gx1, gy1, "glass", 8))
    mx = (gx0 + gx1) / 2
    o.append(text(mx, gy0 + 34, "LUN 30 NOV", "sdim", "middle").replace('class="sdim"', 'class="sdim" font-size="9"'))
    o.append(text(mx, gy0 + 92, "22:41", "glow clock", "middle").replace('class="glow clock"', 'class="glow clock" font-size="46"'))
    o.append(text(mx, gy0 + 120, "Réveil 06:45 · FIP", "sfg", "middle").replace('class="sfg"', 'class="sfg" font-size="9"'))
    o.append(rect(mx - 30, gy1 - 18, mx + 30, gy1 - 15, "sbar", 1.5))
    o.append(circle(*fv.p(SENSOR["x"], SENSOR["z"]), 2.2, "glass"))

    o.append(dim_h(*[fv.p(0, 0)[0], fv.p(W, 0)[0]], 342, f"{f(W)} mm"))
    o.append(dim_v(20, fv.p(0, H)[1], fv.p(0, 0)[1], f(H)))

    o.append(key((bx0 + bx1) / 2 - 20, bz0 - 14, 1))
    o.append(key(sx1 + 12, sz0 - 6, 2))
    o.append(key((kx0 + kx1) / 2, kz0 - 13, 3))
    o.append(key(gx1 - 8, gy1 + 16, 4))
    o.append(key(cx - S * 44, cy - S * 44, 5))

    # profil
    sh = [sv.p(0, 0), sv.p(D, 0), sv.p(D, H), sv.p(face_y(H), H)]
    o.append(rect(*sv.p(SNOOZE["y0"], H + SNOOZE["h"]), *sv.p(SNOOZE["y1"], H - 2), "part", 3))
    o.append(rect(*sv.p(ENC["y"] - ENC["knob"] / 2, d["knob_top"]), *sv.p(ENC["y"] + ENC["knob"] / 2, H - 2), "part", 4))
    for y in (12, 108):
        a = sv.p(y - 8, 0)
        b = sv.p(y + 8, -3.5)
        o.append(rect(a[0], a[1] - 2, b[0], b[1], "part", 2))
    o.append(poly(sh, "case"))
    g0 = (face_y(SCREEN["z"] - SCREEN["glass"] / 2 * COS) + 1.2, SCREEN["z"] - SCREEN["glass"] / 2 * COS)
    g1 = (face_y(SCREEN["z"] + SCREEN["glass"] / 2 * COS) + 1.2, SCREEN["z"] + SCREEN["glass"] / 2 * COS)
    o.append(path(f"M{f(sv.p(*g0)[0])},{f(sv.p(*g0)[1])} L{f(sv.p(*g1)[0])},{f(sv.p(*g1)[1])}", "glassline"))
    o.append(rect(*sv.p(UPS["y0"], UPS["z0"] - UPS["under"]), *sv.p(UPS["y1"], d["ups_top"]), "hid", 3))
    o.append(rect(*sv.p(SHELF1["y0"], SHELF1["z0"]), *sv.p(D - E, d["lf_top"]), "hid", 3))
    o.append(rect(*sv.p(D, PR["z"] - PR["flange"] / 2), *sv.p(D + PR["flange_t"], PR["z"] + PR["flange"] / 2), "part", 1))
    o.append(rect(*sv.p(D - PR["frame"], PR["z"] - PR["cut"] / 2), *sv.p(D, PR["z"] + PR["cut"] / 2), "hid"))
    o.append(rect(*sv.p(D, 77), *sv.p(D + 1.5, 94), "part"))
    o.append(rect(*sv.p(D, SWITCH["z"] - 8), *sv.p(D + 4, SWITCH["z"] + 8), "part", 1))
    o.append(dim_h(sv.p(0, 0)[0], sv.p(D, 0)[0], 342, f"{f(D)} mm"))
    o.append(text(sv.p(0, 60)[0] - 8, sv.p(0, 60)[1], "9°", "dimt"))
    o.append(key(sv.p(D, 0)[0] + 20, sv.p(D, 100)[1], 6))
    o.append(key(sv.p(70, 18)[0], sv.p(70, 18)[1], 7))
    o.append(key(sv.p(D, 0)[0] + 20, sv.p(D, 30)[1], 8))
    o.append(key(sv.p(78, 64)[0], sv.p(78, 64)[1], 9))
    o.append("</svg>")
    return '<div class="plate scroll">\n      ' + "\n      ".join(o) + "\n    </div>"


# --- planche 2 : coupes ---------------------------------------------------------

def plate_coupes(d, c):
    o = []
    o.append('<svg viewBox="0 0 1000 372" role="img" aria-label="Deux coupes de profil du boîtier A. Côté électronique : écran contre la façade, module UPS au plancher, ampli puis Luckfox sur deux plateaux du tiroir, commandes sous le dessus. Côté chambre : haut-parleur en façade, radiateur passif à l\'arrière, avec environ 5 mm entre l\'aimant et l\'écrou du radiateur en fin de course.">')
    v = side(135, 50)
    o.append(text(135, 22, "COUPE PAR L'ÉLECTRONIQUE (X = 160)", "view"))
    o.append(side_shell(v))
    # fenêtre de façade devant l'écran
    sc = (face_y(SCREEN["z"]), SCREEN["z"])
    win = [along(sc, -SCREEN["window"] / 2, -0.5), along(sc, SCREEN["window"] / 2, -0.5),
           along(sc, SCREEN["window"] / 2, E + 0.5), along(sc, -SCREEN["window"] / 2, E + 0.5)]
    o.append(poly([v.p(*q) for q in win], "void"))
    g = SCREEN["glass"] / 2
    glass = [along(sc, -g, E), along(sc, g, E), along(sc, g, E + SCREEN["thick"]), along(sc, -g, E + SCREEN["thick"])]
    o.append(poly([v.p(*q) for q in glass], "glass"))
    ad = [along(sc, -g + 8, E + SCREEN["thick"]), along(sc, -g + 8 + ADAPTER["h"], E + SCREEN["thick"]),
          along(sc, -g + 8 + ADAPTER["h"], E + SCREEN["thick"] + ADAPTER["t"]), along(sc, -g + 8, E + SCREEN["thick"] + ADAPTER["t"])]
    o.append(poly([v.p(*q) for q in ad], "pcb"))
    fb = along(sc, -g, E + 3)
    fl = along(sc, -g - 6, E + 5)
    fa = along(sc, -g + 8, E + SCREEN["thick"] + 1)
    p0, p1, p2 = v.p(*fb), v.p(*fl), v.p(*fa)
    o.append(path(f"M{f(p0[0])},{f(p0[1])} Q{f(p1[0])},{f(p1[1]+6)} {f(p2[0])},{f(p2[1])}", "flex"))
    ffc = [along(sc, -g + 8 + ADAPTER["h"], E + SCREEN["thick"] + ADAPTER["t"] + 1)]
    ffc_pts = [v.p(*ffc[0]), v.p(face_y(84, True) + 15, 84), v.p(60, 84), v.p(88, d["lf_pcb"] + 4)]
    o.append(path("M" + " L".join(f"{f(x)},{f(y)}" for x, y in ffc_pts), "flex dash"))
    # module UPS
    o.append(rect(*v.p(UPS["y0"] + 3, E), *v.p(UPS["y0"] + 6, UPS["z0"]), "pcb"))
    o.append(rect(*v.p(UPS["y1"] - 6, E), *v.p(UPS["y1"] - 3, UPS["z0"]), "pcb"))
    o.append(rect(*v.p(UPS["y0"], UPS["z0"]), *v.p(UPS["y1"], UPS["z0"] + UPS["pcb"]), "pcb"))
    hz = UPS["z0"] + UPS["pcb"]
    o.append(rect(*v.p(UPS["y0"] + 7, hz), *v.p(UPS["y0"] + 7 + 77.8, d["ups_top"]), "part"))
    o.append(rect(*v.p(UPS["y0"] + 12, hz + 1.5), *v.p(UPS["y0"] + 12 + 67, hz + 1.5 + 18.5), "cell", 4))
    o.append(rect(*v.p(UPS["y1"] - 7, hz), *v.p(UPS["y1"] - 1, hz + 6.5), "pcb"))
    # plateaux et cartes
    o.append(rect(*v.p(SHELF1["y0"], SHELF1["z0"]), *v.p(D - E, SHELF1["z1"]), "shelf"))
    o.append(rect(*v.p(SHELF2["y0"], SHELF2["z0"]), *v.p(D - E, SHELF2["z1"]), "shelf"))
    o.append(rect(*v.p(D - E - 3, E), *v.p(D - E, SHELF2["z1"]), "shelf"))
    for y in (AMP["y0"] + 3.5, AMP["y1"] - 3.5):
        o.append(rect(*v.p(y - 1.5, SHELF1["z1"]), *v.p(y + 1.5, d["amp_pcb"]), "spacer"))
    o.append(rect(*v.p(AMP["y0"], d["amp_pcb"]), *v.p(AMP["y1"], d["amp_pcb"] + AMP["pcb"]), "pcb"))
    o.append(rect(*v.p(AMP["y0"] + 4, d["amp_pcb"] - AMP["under"]), *v.p(AMP["y1"] - 4, d["amp_pcb"]), "part"))
    o.append(rect(*v.p(AMP["y0"] + 26.5, d["amp_pcb"] + AMP["pcb"]), *v.p(AMP["y0"] + 57.7, d["amp_top"]), "part"))
    o.append(rect(*v.p(AMP["y0"] + 17.5, d["amp_pcb"] + AMP["pcb"]), *v.p(AMP["y0"] + 26.5, d["amp_pcb"] + AMP["pcb"] + 11), "part"))
    for y in (LF["y0"] + 2.5, LF["y1"] - 2.5):
        o.append(rect(*v.p(y - 1.5, SHELF2["z1"]), *v.p(y + 1.5, d["lf_pcb"]), "spacer"))
    o.append(rect(*v.p(LF["y0"], d["lf_pcb"]), *v.p(LF["y1"], d["lf_pcb"] + LF["pcb"]), "pcb"))
    o.append(rect(*v.p(LF["y1"] - 19.6, d["lf_pcb"] + LF["pcb"]), *v.p(LF["y1"] + 1.77, d["lf_pcb"] + LF["pcb"] + 13.4), "part"))
    o.append(rect(*v.p(LF["y0"] + 4, d["lf_pcb"] + LF["pcb"]), *v.p(LF["y0"] + 29, d["lf_pcb"] + LF["pcb"] + 4.1), "part"))
    o.append(rect(*v.p(D - E - 0.5, 77), *v.p(D + 0.5, 94), "void"))
    # commandes
    o.append(rect(*v.p(SNOOZE["y0"], H), *v.p(SNOOZE["y1"], H + SNOOZE["h"]), "part", 2))
    o.append(rect(*v.p(SNOOZE["y0"] + 2, SNOOZE["sw_pcb"]), *v.p(SNOOZE["y1"] - 2, SNOOZE["sw_pcb"] + 1.6), "pcb"))
    o.append(rect(*v.p(SNOOZE["y0"] + 5, SNOOZE["sw_pcb"] + 1.6), *v.p(SNOOZE["y1"] - 5, SNOOZE["sw_top"]), "part"))
    bw = ENC["body_w"] / 2
    o.append(rect(*v.p(ENC["y"] - bw, d["enc_mount"] - ENC["body"]), *v.p(ENC["y"] + bw, d["enc_mount"]), "hid"))
    o.append(rect(*v.p(ENC["y"] - 3, d["enc_low"]), *v.p(ENC["y"] + 3, d["enc_mount"] - ENC["body"]), "hid"))
    o.append(rect(*v.p(ENC["y"] - ENC["knob"] / 2, H + ENC["knob_gap"]), *v.p(ENC["y"] + ENC["knob"] / 2, d["knob_top"]), "part", 3))
    o.append(circle(*v.p(SNOOZE["y1"], H + 1.5), 2.6, "ring"))
    # cotes
    o.append(dim_h(v.p(0, 0)[0], v.p(D, 0)[0], v.p(0, 0)[1] + 22, f"{f(D)}"))
    o.append(dim_v(v.p(0, 0)[0] - 26, v.p(0, H)[1], v.p(0, 0)[1], f(H)))
    for z, lab in ((SHELF1["z1"], "39"), (SHELF2["z1"], "73")):
        x, y = v.p(D, z)
        o.append(text(x + 6, y + 4, lab, "dimt", "start"))
    # étiquettes à gauche (avant) et à droite (arrière)
    L = 118
    o.append(leader(*v.p(*along(sc, 30, E + 3)), L, 120, "Écran 84 × 84", "left"))
    o.append(leader(*v.p(*along(sc, -g + 18, E + SCREEN["thick"] + 2)), L, 228, "Adaptateur", "left"))
    o.append(leader(*v.p(*along(sc, -g - 4, E + 4)), L, 262, "Nappe repliée", "left"))
    o.append(leader(*v.p(face_y(84, True) + 15, 90), L, 92, "Nappe 40 br.", "left"))
    o.append(leader(*v.p(SNOOZE["y0"] + 8, H + 3), L, 36, "Barre snooze", "left"))
    R = v.p(D, 0)[0] + 32
    o.append(leader(*v.p(ENC["y"] + 10, H + 8), R, 34, "Bouton Ø35"))
    o.append(leader(*v.p(ENC["y"] + 3, d["enc_mount"] - 3), R, 58, "Encodeur PEC11R"))
    o.append(leader(*v.p(LF["y1"] - 8, d["lf_pcb"] + 12), R, 92, "RJ45 à l'arrière"))
    o.append(leader(*v.p(LF["y0"] + 20, d["lf_pcb"] + 1), R, 116, "Luckfox Pico Ultra W"))
    o.append(leader(*v.p(AMP["y0"] + 40, d["amp_top"] - 2), R, 160, "Amp4, entretoises 12"))
    o.append(leader(*v.p(110, SHELF1["z1"] - 1), R, 186, "Plateaux du tiroir"))
    o.append(leader(*v.p(UPS["y0"] + 45, hz + 10), R, 236, "UPS 3S, 3 × 18650"))

    # coupe par la chambre
    v2 = side(615, 50)
    o.append(text(615, 22, "COUPE PAR LA CHAMBRE (X = 56)", "view"))
    o.append(side_shell(v2))
    inner = [v2.p(face_y(E, True), E), v2.p(D - E, E), v2.p(D - E, H - E), v2.p(face_y(H - E, True), H - E)]
    o.append(poly(inner, "air"))
    c0 = d["spk_face"]
    cut = [along(c0, -SPK["cut"] / 2, -0.5), along(c0, SPK["cut"] / 2, -0.5),
           along(c0, SPK["cut"] / 2, E + 0.5), along(c0, -SPK["cut"] / 2, E + 0.5)]
    o.append(poly([v2.p(*q) for q in cut], "void"))
    fl = [along(c0, -SPK["flange"] / 2, -SPK["flange_t"]), along(c0, SPK["flange"] / 2, -SPK["flange_t"]),
          along(c0, SPK["flange"] / 2, 0), along(c0, -SPK["flange"] / 2, 0)]
    o.append(poly([v2.p(*q) for q in fl], "part"))
    bk = [along(c0, -SPK["basket"] / 2, 0), along(c0, SPK["basket"] / 2, 0),
          along(c0, 23, SPK["depth"] - SPK["magnet_l"]),
          along(c0, -23, SPK["depth"] - SPK["magnet_l"])]
    o.append(poly([v2.p(*q) for q in bk], "part"))
    mg = [along(c0, -SPK["magnet"] / 2, SPK["depth"] - SPK["magnet_l"]), along(c0, SPK["magnet"] / 2, SPK["depth"] - SPK["magnet_l"]),
          along(c0, SPK["magnet"] / 2, SPK["depth"]), along(c0, -SPK["magnet"] / 2, SPK["depth"])]
    o.append(poly([v2.p(*q) for q in mg], "pcb"))
    gr = [along(c0, -49, -SPK["flange_t"] - 4), along(c0, 49, -SPK["flange_t"] - 4)]
    a, b = v2.p(*gr[0]), v2.p(*gr[1])
    o.append(path(f"M{f(a[0])},{f(a[1])} L{f(b[0])},{f(b[1])}", "grille"))
    pz = PR["z"]
    o.append(rect(*v2.p(D - E - 0.5, pz - PR["cut"] / 2), *v2.p(D + 0.5, pz + PR["cut"] / 2), "void"))
    o.append(rect(*v2.p(D, pz - PR["flange"] / 2), *v2.p(D + PR["flange_t"], pz + PR["flange"] / 2), "part"))
    o.append(rect(*v2.p(D - PR["frame"], pz - PR["cut"] / 2), *v2.p(D, pz + PR["cut"] / 2), "part"))
    o.append(rect(*v2.p(D - PR["frame"] - 2, pz - PR["cone"] / 2), *v2.p(D - PR["frame"], pz + PR["cone"] / 2), "pcb"))
    o.append(rect(*v2.p(d["pr_tip"], pz - PR["nut"] / 2), *v2.p(D - PR["frame"] - 2, pz + PR["nut"] / 2), "pcb"))
    o.append(rect(*v2.p(d["pr_tip"] - PR["xmax"], pz - PR["nut"] / 2), *v2.p(d["pr_tip"], pz + PR["nut"] / 2), "xz"))
    o.append(rect(*v2.p(D - PR["frame"] - 2 - PR["xmax"], pz - PR["cone"] / 2), *v2.p(D - PR["frame"] - 2, pz + PR["cone"] / 2), "xz"))
    o.append(dim_h(v2.p(0, 0)[0], v2.p(D, 0)[0], v2.p(0, 0)[1] + 22, f"{f(D)}"))
    gap = c["aimant / écrou du radiateur en fin de course"]
    gy = pz + PR["nut"] / 2 + 6
    x0, yy = v2.p(d["pr_tip"] - PR["xmax"] - gap, gy)
    x1, _ = v2.p(d["pr_tip"] - PR["xmax"], gy)
    o.append(path(f"M{f(x0)},{f(yy)} H{f(x1)} M{f(x0)},{f(yy-4)} V{f(yy+4)} M{f(x1)},{f(yy-4)} V{f(yy+4)}", "dim"))
    o.append(text((x0 + x1) / 2, yy - 6, f"≈ {round(gap)}", "dimt"))
    ax, ay = v2.p(80, 22)
    o.append(text(ax, ay, f"≈ {str(round(c['chambre nette (L)'], 1)).replace('.', ',')} L net", "lab air-t", "middle"))
    o.append(leader(*v2.p(*along(c0, -40, -SPK["flange_t"] - 4)), 600, 300, "Grille", "left"))
    o.append(leader(*v2.p(*along(c0, 30, 10)), 600, 40, "RS100-4", "left"))
    R2 = v2.p(D, 0)[0] + 24
    o.append(leader(*v2.p(D + PR["flange_t"], pz + 40), R2, 58, "DMA105-PR"))
    o.append(leader(*v2.p(d["pr_tip"] - 4, pz - 6), R2, 196, "Course ± 9"))
    o.append(leader(*v2.p(*d["spk_rear"]), R2, 236, "Aimant Ø70"))
    o.append("</svg>")
    min_floor = min(c["ampli / plateau du Luckfox"], c["module UPS / plateau de l'ampli"])
    titles = [x for x in o[1:-1] if 'class="view"' in x]
    body = [x for x in o[1:-1] if 'class="view"' not in x]
    o = [o[0].replace('viewBox="0 0 1000 372"', 'viewBox="0 0 1000 386"')] + titles + ['<g transform="translate(0,14)">'] + body + ["</g>", "</svg>"]
    return ('<figure class="flow plan">\n      <div class="plate scroll">\n        ' + "\n        ".join(o)
            + "\n      </div>\n      <figcaption>Coupes de profil à l'échelle, avant à gauche. Côté électronique, tout tient sous les commandes avec au moins "
            + f"{fr(min_floor)} mm entre deux étages. "
            + f"Côté chambre, c'est la profondeur de 125 mm qui laisse environ {round(gap)} mm entre l'aimant et l'écrou du radiateur passif à fond de course.</figcaption>\n    </figure>")


# --- planche 3 : dessus et arrière --------------------------------------------

def plate_dessus(d):
    K = 1.6
    o = []
    o.append('<svg viewBox="0 0 1120 290" role="img" aria-label="Vue de dessus en coupe et vue arrière du boîtier A : chambre à gauche avec haut-parleur et radiateur passif, compartiment électronique à droite avec le module UPS, l\'ampli et le Luckfox empilés ; à l\'arrière, le radiateur passif, le RJ45, l\'USB-A, le jack 12,6 V et l\'interrupteur.">')
    v = top(655, 40, K)
    o.append(text(655, 24, "DESSUS, EN COUPE SOUS LES COMMANDES", "view"))
    o.append(rect(*v.p(0, D), *v.p(W, 0), "wall"))
    zc = 100.0
    o.append(poly([v.p(E, face_y(zc, True)), v.p(DIV_X[0], face_y(zc, True)), v.p(DIV_X[0], D - E), v.p(E, D - E)], "air"))
    o.append(poly([v.p(DIV_X[1], face_y(zc, True)), v.p(W - E, face_y(zc, True)), v.p(W - E, D - E), v.p(DIV_X[1], D - E)], "void"))
    o.append(path(f"M{f(v.p(0, face_y(H))[0])},{f(v.p(0, face_y(H))[1])} H{f(v.p(W, 0)[0])}", "hid"))
    # chambre
    o.append(rect(*v.p(SPK["x"] - SPK["flange"] / 2, face_y(SPK["z"] - 48)), *v.p(SPK["x"] + SPK["flange"] / 2, face_y(SPK["z"] + 48) + 1), "part"))
    ry = d["spk_rear"][0]
    o.append(poly([v.p(SPK["x"] - SPK["basket"] / 2, face_y(SPK["z"], True)), v.p(SPK["x"] + SPK["basket"] / 2, face_y(SPK["z"], True)),
                   v.p(SPK["x"] + SPK["magnet"] / 2, ry - SPK["magnet_l"]), v.p(SPK["x"] - SPK["magnet"] / 2, ry - SPK["magnet_l"])], "part"))
    o.append(rect(*v.p(SPK["x"] - SPK["magnet"] / 2, ry - SPK["magnet_l"]), *v.p(SPK["x"] + SPK["magnet"] / 2, ry), "pcb"))
    o.append(rect(*v.p(PR["x"] - PR["flange"] / 2, D), *v.p(PR["x"] + PR["flange"] / 2, D + PR["flange_t"]), "part"))
    o.append(rect(*v.p(PR["x"] - PR["cut"] / 2, D - PR["frame"]), *v.p(PR["x"] + PR["cut"] / 2, D), "part"))
    o.append(rect(*v.p(PR["x"] - PR["nut"] / 2, d["pr_tip"]), *v.p(PR["x"] + PR["nut"] / 2, D - PR["frame"]), "pcb"))
    o.append(rect(*v.p(PR["x"] - PR["nut"] / 2, d["pr_tip"] - PR["xmax"]), *v.p(PR["x"] + PR["nut"] / 2, d["pr_tip"]), "xz"))
    o.append(rect(*v.p(*[DIV_X[0], face_y(zc, True)]), *v.p(DIV_X[1], D - E), "wall"))
    o.append(circle(*v.p(DIV_X[0] + 1.5, 60), 3, "tip"))
    # électronique
    o.append(rect(*v.p(SCREEN["x"] - SCREEN["glass"] / 2, face_y(20.5, True)), *v.p(SCREEN["x"] + SCREEN["glass"] / 2, face_y(103.5, True) + SCREEN["thick"]), "glass"))
    o.append(rect(*v.p(UPS["x0"], UPS["y0"]), *v.p(UPS["x1"], UPS["y1"]), "hid", 4))
    o.append(rect(*v.p(AMP["x0"], AMP["y0"]), *v.p(AMP["x1"], AMP["y1"]), "pcb lowered", 3))
    o.append(rect(*v.p(AMP["x1"] - 7, AMP["y0"] + 17.5), *v.p(AMP["x1"], AMP["y0"] + 57.7), "part"))
    o.append(rect(*v.p(AMP["x0"] + 1, AMP["y0"] + 7), *v.p(AMP["x0"] + 6, AMP["y1"] - 7), "part"))
    o.append(rect(*v.p(LF["x0"], LF["y0"]), *v.p(LF["x1"], LF["y1"]), "pcb", 2))
    bx = lambda b: LF["x1"] - b
    by = lambda b: LF["y1"] - b
    o.append(rect(*v.p(bx(22.2), by(19.6)), *v.p(bx(6.2), by(-1.77)), "part"))
    o.append(rect(*v.p(bx(30.3), by(14)), *v.p(bx(23.1), by(-1.65)), "part"))
    o.append(rect(*v.p(bx(10.6), by(49.5)), *v.p(bx(7.1), by(24.5)), "part"))
    o.append(rect(*v.p(bx(4.02) - 1.27, by(43.44) - 1.27), *v.p(bx(1.48) + 1.27, by(12.96) + 1.27), "part"))
    o.append(rect(*v.p(bx(48.52) - 1.27, by(43.44) - 1.27), *v.p(bx(45.98) + 1.27, by(12.96) + 1.27), "part"))
    # commandes au-dessus du plan de coupe
    o.append(rect(*v.p(SNOOZE["x0"], SNOOZE["y0"]), *v.p(SNOOZE["x1"], SNOOZE["y1"]), "above", 3))
    o.append(circle(*v.p(STANDBY["x"], STANDBY["y"]), K * STANDBY["d"] / 2, "above"))
    o.append(circle(*v.p(ENC["x"], ENC["y"]), K * ENC["knob"] / 2, "above"))
    o.append(dim_h(v.p(0, 0)[0], v.p(W, 0)[0], v.p(0, 0)[1] + 20, f"{f(W)}"))
    o.append(dim_v(v.p(0, 0)[0] - 18, v.p(0, D)[1], v.p(0, 0)[1], f(D)))
    R = v.p(W, 0)[0] + 12
    o.append(leader(*v.p(LF["x1"] - 3, LF["y1"] - 30), R, 66, "Luckfox (haut)"))
    o.append(leader(*v.p(AMP["x1"] - 3, AMP["y0"] + 4), R, 110, "Amp4 (milieu)"))
    o.append(leader(*v.p(UPS["x1"] - 1, UPS["y0"] + 14), R, 150, "UPS (plancher)"))
    o.append(leader(*v.p(STANDBY["x"] + 6, STANDBY["y"]), R, 190, "Commandes"))
    o.append(leader(*v.p(SCREEN["x"] + 30, face_y(60, True) + 2), R, 230, "Écran"))

    # vue arrière
    r = rear(140, 40, K)
    o.append(text(140, 24, "ARRIÈRE, VUE DE DOS", "view"))
    o.append(rect(*r.p(W, H), *r.p(0, 0), "case", 24))
    sx = r.p(DIV_X[1], H)[0]
    o.append(path(f"M{f(sx)},{f(r.p(0, H)[1] + 2)} V{f(r.p(0, 0)[1] - 2)}", "hid"))
    half = PR["flange"] / 2
    o.append(rect(*r.p(PR["x"] + half, PR["z"] + half), *r.p(PR["x"] - half, PR["z"] - half), "part", 4))
    o.append(circle(*r.p(PR["x"], PR["z"]), K * PR["cone"] / 2, "ring"))
    o.append(circle(*r.p(PR["x"], PR["z"]), K * 9, "part"))
    k = PR["bolt"] / 2 / math.sqrt(2)
    for dx in (-k, k):
        for dz in (-k, k):
            o.append(circle(*r.p(PR["x"] + dx, PR["z"] + dz), 3.5, "void"))
    o.append(rect(*r.p(bx(6.2) + 0.5, 94), *r.p(bx(22.2) - 0.5, 77), "glass", 1))
    o.append(rect(*r.p(bx(23.1), 93), *r.p(bx(30.3), 79), "glass", 1))
    o.append(circle(*r.p(JACK["x"], JACK["z"]), K * JACK["d"] / 2, "part"))
    o.append(circle(*r.p(JACK["x"], JACK["z"]), 3, "glass"))
    o.append(circle(*r.p(SWITCH["x"], SWITCH["z"]), K * SWITCH["d"] / 2, "part"))
    o.append(circle(*r.p(SWITCH["x"], SWITCH["z"]), K * 5, "ring"))
    for i in range(5):
        x = 122 + i * 7
        o.append(rect(*r.p(x + 3, 70), *r.p(x, 42), "glass", 1.5))
    for x, z in ((118, 8), (204, 8), (118, 112), (204, 112)):
        o.append(circle(*r.p(x, z), 3, "ring"))
    o.append(dim_h(r.p(W, 0)[0], r.p(0, 0)[0], r.p(0, 0)[1] + 20, f"{f(W)}"))
    L = r.p(W, 0)[0] - 14
    R = r.p(0, 0)[0] + 16
    o.append(leader(*r.p(bx(14), 92), L, 80, "RJ45", "left"))
    o.append(leader(*r.p(bx(27), 79), L, 104, "USB-A", "left"))
    o.append(leader(*r.p(130, 56), L, 140, "Aérations", "left"))
    o.append(leader(*r.p(SWITCH["x"] - 6, SWITCH["z"] + 6), L, 196, "Interrupteur", "left"))
    o.append(leader(*r.p(JACK["x"] - 4, JACK["z"] - 4), L, 222, "Jack 12,6 V", "left"))
    o.append(leader(*r.p(PR["x"] - 40, PR["z"] + 40), R, 80, "Radiateur passif"))
    o.append(leader(*r.p(DIV_X[1] + 14, 100), L, 48, "Plaque du tiroir", "left"))
    o.append(leader(*r.p(DIV_X[1] - 3, 104), R, 48, "Fond de la chambre"))
    o.append("</svg>")
    return ('<figure class="flow plan">\n      <div class="plate scroll">\n        ' + "\n        ".join(o)
            + "\n      </div>\n      <figcaption>Dessus en coupe (en pointillé, le module UPS au plancher ; en trait fin, les commandes au-dessus) et face arrière, vue de dos : la chambre passe à droite. La plaque arrière du tiroir porte le jack, l'interrupteur et l'ouverture du RJ45.</figcaption>\n    </figure>")


def replace_block(html, name, content):
    pat = re.compile(rf"<!-- plan-a:{name}:debut -->.*?<!-- plan-a:{name}:fin -->", re.S)
    if not pat.search(html):
        raise SystemExit(f"marqueurs plan-a:{name} introuvables")
    block = f"<!-- plan-a:{name}:debut -->\n    {content}\n    <!-- plan-a:{name}:fin -->"
    return pat.sub(lambda m: block, html, count=1)


def main():
    d = derived()
    c = clearances(d)
    for k, val in c.items():
        print(f"{k:58s} {val:6.2f}")
    bad = [k for k, val in c.items() if val < 1 and "(L)" not in k]
    if bad:
        raise SystemExit("jeu insuffisant : " + ", ".join(bad))
    page = PAGE.read_text(encoding="utf-8")
    html = replace_block(page, "vue", plate_vue(d))
    html = replace_block(html, "coupes", plate_coupes(d, c))
    html = replace_block(html, "dessus", plate_dessus(d))
    if "--check" in sys.argv[1:]:
        if html != page:
            raise SystemExit(f"{PAGE} n'est plus à jour : relancer plan.py sans --check")
        return
    PAGE.write_text(html, encoding="utf-8")


if __name__ == "__main__":
    main()
