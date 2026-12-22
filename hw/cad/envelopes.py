"""Space taken by the bought parts, at full travel, from the dimensions of dims.py.

The jack, the panel switch and the light sensor are missing: their depth is not published.
"""

from build123d import FilletPolyline, Plane, Pos, Rectangle, Rot, import_step, sweep

from params import *
from params import d
from parts import CEIL, box, cyl_y, cyl_z, lf_standoffs, panel, panel_box, panel_cyl, snooze_pins, ups_rails


def speaker():
    s = d.SPK
    # The published basket diameter (84) is larger than the published cutout (77.2). The
    # cutout is what the basket has to go through, so it bounds the body here.
    body = min(s["basket"], s["cut"])
    at = s["x"], s["z"], 0, 0
    return (panel_cyl(*at, s["flange"], -s["flange_t"], 0)
            + panel_cyl(*at, s["cut"], -s["flange_t"] - s["xmax"], -s["flange_t"])
            + panel_cyl(*at, body, 0, s["depth"] - s["magnet_l"])
            + panel_cyl(*at, s["magnet"], s["depth"] - s["magnet_l"], s["depth"]))


def radiator():
    """Swept volume of the passive radiator, cone and nut at full excursion."""
    p, x, z, half = d.PR, d.PR["x"], d.PR["z"], d.PR["flange"] / 2
    inner = d.D - p["frame"]
    return (box(x - half, x + half, d.D, d.D + p["flange_t"], z - half, z + half)
            + cyl_y(x, z, p["cut"], inner, d.D)
            + cyl_y(x, z, p["cone"], inner - 2 - p["xmax"], inner)
            + cyl_y(x, z, p["nut"], d.derived()["pr_tip"] - p["xmax"], inner))


def screen():
    s = d.SCREEN
    return panel_box(s["x"], s["z"], 0, 0, s["glass"], s["glass"], d.E, d.E + s["thick"])


def adapter_top():
    return -d.SCREEN["glass"] / 2 + 8 + d.ADAPTER["h"]


def screen_adapter():
    s, a = d.SCREEN, d.ADAPTER
    n = d.E + s["thick"]
    return panel_box(s["x"], s["z"], 0, adapter_top() - a["h"] / 2, a["w"], a["h"], n, n + a["t"])


def ups():
    """The pins and parts under the board leave room for the rails that carry it."""
    u = d.UPS
    at = u["x0"], u["x1"], u["y0"], u["y1"]
    return (box(*at, u["z0"], d.derived()["ups_top"])
            + (box(*at, u["z0"] - u["under"], u["z0"]) - ups_rails()))


def amp():
    a, v = d.AMP, d.derived()
    return box(a["x0"], a["x1"], a["y0"], a["y1"], v["amp_pcb"] - a["under"], v["amp_top"])


def luckfox():
    """The parts under the board leave room for its standoffs, those above it for the ribbon."""
    a, v, fpc = d.LF, d.derived(), LF_FPC
    at = a["x0"], a["x1"], a["y0"], a["y1"]
    x, y, half = a["x0"] + fpc["x"], a["y0"] + fpc["y"], RIBBON["w"] / 2 + GAP
    above = (box(*at, v["lf_pcb"], v["lf_top"])
             - box(a["x0"] - 1, a["x1"] + 1, a["y0"] - 1, a["y0"] + LF_LOW["y"], LF_LOW["top"], v["lf_top"] + 1)
             - box(x - fpc["w"] / 2, x + fpc["w"] / 2, y - half, y + half, fpc["top"], LF_LOW["top"] + 1))
    return above + (box(*at, v["lf_bottom"], v["lf_pcb"]) - lf_standoffs())


def ribbon_path():
    """Centre lines of the two legs of the screen ribbon, on each side of its 45 degree fold."""
    r, scr = RIBBON, d.SCREEN
    # Lowest pass over the pin headers of the Luckfox.
    z = LF_LOW["top"] + GAP + r["fold"] / 2
    s, n = adapter_top(), d.E + scr["thick"] + d.ADAPTER["t"] / 2
    face = panel(scr["x"], scr["z"])
    start = (face * Pos(0, -s, n)).position
    up = (face * Pos(0, -1, 0)).position - face.position
    turn = start + up * ((z - start.Z) / up.Z)
    x, y = d.LF["x0"] + LF_FPC["x"], d.LF["y0"] + LF_FPC["y"]
    return ((start, turn, (scr["x"], y, z)),
            ((scr["x"], y, z), (x, y, z), (x, y, LF_FPC["top"])))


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
    "radiator": radiator,
    "screen": screen,
    "screen-adapter": screen_adapter,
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
    "luckfox": ("luckfox/luckfox-pico-ultra_w.stp", 180, (d.LF["x1"], d.LF["y1"], 78.1)),
    "amp": ("hifiberry/amp4/amp4.step", 90, (152, 86.5, 51)),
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
