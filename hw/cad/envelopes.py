"""Space taken by the bought parts, at full travel, from the dimensions of dims.py.

Missing here, so not checked: the jack and the panel switch, whose depth is not published; the
light sensor, whose board size is known but not the place of its chip on it; the standby circuit,
whose height is to be measured.
"""

from build123d import FilletPolyline, Part, Plane, Pos, Rectangle, Rot, import_step, sweep

import front
from params import *
from parts import CEIL, snooze_pins
from shapes import (around_speaker, box, cyl_y, cyl_z, face_box, face_cyl, face_square, panel, panel_box,
                    panel_cyl)

BEHIND = d.FRONT + d.SCREEN["thick"]  # back of the screen module
# Thickness reserved for the module before the part was measured. A flex that folds that far back
# takes a deeper loop below the glass: its fold is to be measured, so both paths have to fit.
DEEP_MODULE = 6.0


def speaker():
    s = d.SPK
    # The published basket diameter (84) is larger than the published cutout (77.2). The
    # cutout is what the basket has to go through, so it bounds the body here.
    body = min(s["basket"], s["cut"])
    back = s["depth"] - d.GASKET
    at = s["x"], s["z"], 0, 0
    return (panel_cyl(*at, s["flange"], -s["flange_t"] - d.GASKET, -d.GASKET)
            + panel_cyl(*at, s["cut"], -s["flange_t"] - s["xmax"] - d.GASKET, -s["flange_t"] - d.GASKET)
            + panel_cyl(*at, body, -d.GASKET, back - s["magnet_l"])
            + panel_cyl(*at, s["magnet"], back - s["magnet_l"], back))


def radiator():
    """Swept volume of the passive radiator, cone and nut at full excursion."""
    p, x, z, half = d.PR, d.PR["x"], d.PR["z"], d.PR["flange"] / 2
    seat = d.D + d.GASKET
    inner = seat - p["frame"]
    return (box(x - half, x + half, seat, seat + p["flange_t"], z - half, z + half)
            + cyl_y(x, z, p["cut"], inner, seat)
            + cyl_y(x, z, p["cone"], inner - p["cone_t"] - p["xmax"], inner)
            + cyl_y(x, z, p["nut"], d.derived()["pr_tip"] - p["xmax"], inner))


def screen():
    """The glass, larger than the display module behind it."""
    g, m, seat = front.GLASS, front.MODULE, d.FRONT + d.SCREEN["rim"]
    return (face_square(g["x"], g["s"], d.SCREEN["glass"], d.SCREEN["corner"], d.FRONT, seat)
            + face_box(m["x0"], m["x1"], m["s0"], m["s1"], seat - 0.01, BEHIND))


def adapter_top():
    return -d.SCREEN["glass"] / 2 + d.ADAPTER["low"] + d.ADAPTER["h"]


def screen_tail(thick=d.SCREEN["thick"]):
    """Folded below the glass, then flat behind it up to the adapter."""
    s, t, low = d.SCREEN, d.TAIL, -d.SCREEN["glass"] / 2
    behind, back = d.FRONT + thick, d.FRONT + thick + d.ADAPTER["t"]
    fold = (back - d.FRONT - t["n0"]) / 2
    dx, w = (t["x0"] + t["x1"]) / 2, t["x1"] - t["x0"]
    return (panel_box(s["x"], s["z"], dx, low - fold / 2, w, fold, d.FRONT + t["n0"], back)
            + panel_box(s["x"], s["z"], dx, low + d.ADAPTER["low"] / 2, w, d.ADAPTER["low"], behind, back))


def screen_tail_deep():
    return screen_tail(DEEP_MODULE)


def screen_adapter():
    s, a = d.SCREEN, d.ADAPTER
    return panel_box(s["x"], s["z"], 0, adapter_top() - a["h"] / 2, a["w"], a["h"], BEHIND, BEHIND + a["t"])


def speaker_heads():
    h, seat = d.SPK_HEAD, -d.GASKET - d.SPK["flange_t"]
    return Part() + [face_cyl(*at, h["d"], seat - h["k"], seat) for at in around_speaker(SPK_BOLT, SPK_SCREWS)]


def ring_magnets():
    """Against the floor of their pockets, over the screws of the speaker."""
    m, floor = d.MAGNET, RING_HEAD["n0"]
    return Part() + [face_cyl(*at, m["d"], floor - m["t"], floor) for at in around_speaker(MAGNET_BOLT, SPK_SCREWS)]


def clamp_heads():
    seat = d.FRONT_ROOM + CLAMP["t"]
    return Part() + [face_cyl(*at, CLAMP["head_d"], seat, seat + CLAMP["head_k"]) for at in front.clamp_screws()]


def clamp_foam():
    """Squeezed between the pads of the clamp and the back of the module."""
    return Part() + [face_box(a, b, *front.pad_span(), BEHIND, d.FRONT_ROOM - PAD_H) for a, b in front.clamp_pads()]


def ups_under():
    """Pins and parts under the UPS module, out of the two strips taken as free."""
    u = d.UPS
    s = box(u["x0"], u["x1"], u["y0"], u["y1"], u["z0"] - u["under"], u["z0"])
    for side in (-1, 1):
        x = (u["x0"] + u["x1"] + side * UPS_HOLES[0]) / 2
        s -= box(x - UPS_FREE_W / 2, x + UPS_FREE_W / 2, u["y0"] - 1, u["y1"] + 1, u["z0"] - u["under"] - 1, u["z0"] + 1)
    return s


def ups():
    u = d.UPS
    at = u["x0"], u["x1"], u["y0"], u["y1"]
    return box(*at, u["z0"], d.derived()["ups_top"]) + ups_under()


def amp():
    a, v = d.AMP, d.derived()
    return box(a["x0"], a["x1"], a["y0"], a["y1"], v["amp_pcb"] - a["under"], v["amp_top"])


def luckfox_under():
    """Parts under the Luckfox, out of the zones left free around its four holes."""
    a, v, tails, front = d.LF, d.derived(), LF_TAILS, LF_FREE["front"]
    s = box(a["x0"], a["x1"], a["y0"], a["y1"], v["lf_bottom"], v["lf_pcb"])
    for edge, side in ((a["x0"], 1), (a["x1"], -1)):
        for w, y0, y1, top in ((front, -1, tails["inner"][1], 1),
                               (tails["inner"][0], -1, tails["outer_y"], 1),
                               (front, -1, front, -tails["down"]),
                               (LF_FREE["rear"], LF_REAR_PARTS, a["y1"] - a["y0"] + 1, 1)):
            s -= box(*sorted((edge - side, edge + side * w)), a["y0"] + y0, a["y0"] + y1,
                     v["lf_bottom"] - 1, v["lf_pcb"] + top)
    return s


def luckfox():
    """The parts above the board leave room for the ribbon."""
    a, v, fpc = d.LF, d.derived(), LF_FPC
    low = v["lf_face"] + LF_LOW["top"]
    at = a["x0"], a["x1"], a["y0"], a["y1"]
    x, y, half = a["x0"] + fpc["x"], a["y0"] + fpc["y"], RIBBON["w"] / 2 + GAP
    above = (box(*at, v["lf_pcb"], v["lf_top"])
             - box(a["x0"] - 1, a["x1"] + 1, a["y0"] - 1, a["y0"] + LF_LOW["y"], low, v["lf_top"] + 1)
             - box(x - fpc["w"] / 2, x + fpc["w"] / 2, y - half, y + half, v["lf_face"] + fpc["top"], low + 1))
    return above + luckfox_under()


def ribbon_path():
    """Centre lines of the two legs of the screen ribbon, on each side of its 45 degree fold."""
    r, scr = RIBBON, d.SCREEN
    # Lowest pass over the pin headers of the Luckfox.
    board = d.derived()["lf_face"]
    z = board + LF_LOW["top"] + GAP + r["fold"] / 2
    s, n = adapter_top(), BEHIND + d.ADAPTER["t"] / 2
    face = panel(scr["x"], scr["z"])
    start = (face * Pos(0, -s, n)).position
    up = (face * Pos(0, -1, 0)).position - face.position
    turn = start + up * ((z - start.Z) / up.Z)
    x, y = d.LF["x0"] + LF_FPC["x"], d.LF["y0"] + LF_FPC["y"]
    return ((start, turn, (scr["x"], y, z)),
            ((scr["x"], y, z), (x, y, z), (x, y, board + LF_FPC["top"])))


def screen_ribbon(end=0.0):
    """Shorter by end next to its two connectors, for the clearances of the rest of it."""
    r = RIBBON
    first, second = (FilletPolyline(*leg, radius=r["bend"]) for leg in ribbon_path())
    first, second = first.trim(end / first.length, 1), second.trim(0, 1 - end / second.length)
    x, y, z = ribbon_path()[1][0]
    half = r["w"] / 2
    s = box(x - half, x + half, y - half, y + half, z - r["fold"] / 2, z + r["fold"] / 2)
    for path, across in ((first, (1, 0, 0)), (second, (0, 1, 0))):
        s += sweep(Plane(path @ 0, x_dir=across, z_dir=path % 0) * Rectangle(r["w"], r["t"]), path)
    return s


def encoder():
    e, v = d.ENC, d.derived()
    x, y, top = e["x"], e["y"], v["enc_mount"]
    w, h = ENC_BODY[0] / 2, ENC_BODY[1] / 2
    return (box(x - w, x + w, y - h, y + h, top - e["body"], top)
            + box(x - w, x + w, y - 3, y + 3, v["enc_low"], top - e["body"])
            + cyl_z(x, y, 7.0, top, d.H + e["knob_gap"])
            + cyl_z(x, y, e["knob"], d.H + e["knob_gap"], v["knob_top"]))


def snooze_circuit():
    s = SNOOZE
    y0, y1 = s["pcb_y"]
    z0 = d.SNOOZE["sw_pcb"]
    return box(*s["pcb_x"], y0, y1, z0, z0 + s["pcb_t"])


def snooze_switches():
    """Micro switches, plungers free, at the highest point of the datasheet."""
    s, (w, h, t), (pw, ph) = SNOOZE, D2F["body"], D2F["plunger"]
    z0, y = d.SNOOZE["sw_pcb"] + s["pcb_t"], s["plunger_y"]
    # The bodies are turned towards each other: their long side clears the posts of the circuit.
    shape = None
    for x, dx in zip(s["switches_x"], (D2F["dx"], -D2F["dx"]), strict=True):
        one = box(x + dx - w / 2, x + dx + w / 2, y - h / 2, y + h / 2, z0, z0 + t)
        one += box(x - pw / 2, x + pw / 2, y - ph / 2, y + ph / 2, z0 + t - 1, d.SNOOZE["sw_top"])
        shape = one if shape is None else shape + one
    return shape


def snooze_hinge_pins():
    left, right = snooze_pins(SNOOZE["pin"])
    return left + right


def snooze_screws():
    """M3 x 8 cap screws of the bracket (ISO 4762: head of 5.5 by 3)."""
    s = SNOOZE
    z = CEIL - INSERT["depth"] - s["bracket_t"]
    left, right = (cyl_z(x, s["bracket_screw_y"], 5.5, z - 3, z) + cyl_z(x, s["bracket_screw_y"], 3, z, z + 8)
                   for x in s["bracket_screws"])
    return left + right


ENVELOPES = {
    "speaker": speaker,
    "speaker-heads": speaker_heads,
    "magnets": ring_magnets,
    "screen": screen,
    "screen-adapter": screen_adapter,
    "screen-tail": screen_tail,
    "screen-tail-deep": screen_tail_deep,
    "clamp-heads": clamp_heads,
    "clamp-foam": clamp_foam,
}

# Placed for the drawer and the snooze bar of parts.py, which are not in PARTS: not checked.
INSIDE = {
    "radiator": radiator,
    "screen-ribbon": screen_ribbon,
    "ups": ups,
    "amp": amp,
    "luckfox": luckfox,
    "encoder": encoder,
    "snooze-circuit": snooze_circuit,
    "snooze-switches": snooze_switches,
    "snooze-pins": snooze_hinge_pins,
    "snooze-screws": snooze_screws,
}

# Manufacturer models: path below hw/vendor/, rotation about Z, then position of the file's
# origin: a corner of the board on its top face (luckfox), its centre on the underside (amp).
VENDOR = {
    "luckfox": ("luckfox/luckfox-pico-ultra_w.stp", 180, (d.LF["x1"], d.LF["y1"], d.derived()["lf_face"])),
    "amp": ("hifiberry/amp4/amp4.step", 90, ((d.AMP["x0"] + d.AMP["x1"]) / 2, (d.AMP["y0"] + d.AMP["y1"]) / 2, d.derived()["amp_pcb"])),
}


def vendor_models(folder):
    """Placed manufacturer models, and the names of those that are not downloaded."""
    found, missing = {}, []
    for name, (path, turn, at) in VENDOR.items():
        if (folder / path).is_file():
            found[name] = Pos(*at) * Rot(0, 0, turn) * import_step(str(folder / path))
        else:
            missing.append(path)
    return found, missing
