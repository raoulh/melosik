"""Space taken by the bought parts, at full travel, from the dimensions of dims.py.

The jack, the panel switch and the light sensor are missing: their depth is not published.
"""

from build123d import Pos, Rot, import_step

from params import *
from params import d
from parts import box, cyl_y, cyl_z, lf_standoffs, panel_box, panel_cyl, ups_rails


def speaker():
    s = d.SPK
    # The published basket diameter (84) is larger than the published cutout (77.2). The
    # cutout is what the basket has to go through, so it bounds the body here.
    body = min(s["basket"], s["cut"])
    at = s["x"], s["z"], 0, 0
    return (panel_cyl(*at, s["flange"], -s["flange_t"], 0)
            + panel_cyl(*at, s["cut"], -s["flange_t"] - SPK_XMAX, -s["flange_t"])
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


def screen_adapter():
    s, a = d.SCREEN, d.ADAPTER
    up = -s["glass"] / 2 + 8 + a["h"] / 2
    n = d.E + s["thick"]
    return panel_box(s["x"], s["z"], 0, up, a["w"], a["h"], n, n + a["t"])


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
    """The parts under the board leave room for its standoffs."""
    a, v = d.LF, d.derived()
    at = a["x0"], a["x1"], a["y0"], a["y1"]
    return (box(*at, v["lf_pcb"], v["lf_top"])
            + (box(*at, v["lf_bottom"], v["lf_pcb"]) - lf_standoffs()))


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
    """Micro switches up to the top of their plungers, the highest point of the datasheet."""
    s = SNOOZE
    z0 = d.SNOOZE["sw_pcb"] + s["pcb_t"]
    w, h = s["switch"][0] / 2, s["switch"][1] / 2
    left, right = (box(x - w, x + w, s["plunger_y"] - h, s["plunger_y"] + h, z0, d.SNOOZE["sw_top"])
                   for x in s["switches_x"])
    return left + right


ENVELOPES = {
    "speaker": speaker,
    "radiator": radiator,
    "screen": screen,
    "screen-adapter": screen_adapter,
    "ups": ups,
    "amp": amp,
    "luckfox": luckfox,
    "encoder": encoder,
    "snooze-circuit": snooze_circuit,
    "snooze-switches": snooze_switches,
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
