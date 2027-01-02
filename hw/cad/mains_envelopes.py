"""Space taken by what the drawer without a battery carries, and the parts it shares with the other radio."""

from functools import partial

from build123d import Circle, FilletPolyline, Part, Plane, Pos, Rot, import_step, sweep

import envelopes as e
from params import *
from mains import hex_pocket, jack_face
from shapes import FAR, box, cyl_y, cyl_z, in_block

# Parts that leave with the battery, or that this drawer draws in another way.
LEFT_OUT = ("ups", "cell-plate", "ups-posts", "plate-screws", "amp", "amp-screw-rear", "amp-screw-front", "amp-fuse",
            "amp-wires", "bridge", "button-plug", "button-wires", "rp2040", "usb-plug", "usb-joints", "usb-cable",
            "luckfox", "luckfox-plug", *(f"luckfox-screw-{name}" for name in LF_HOLES), "jack", "charger-plug",
            "switch")


def block(part, z0, z1):
    return box(part["x0"], part["x1"], part["y0"], part["y1"], z0, z1)


def wire(points, diameter, bend=MAINS_WIRES["bend"]):
    path = FilletPolyline(*points, radius=bend)
    return sweep(Plane(path @ 0, z_dir=path % 0) * Circle(diameter / 2), path)


def amp4():
    """A layer over the board as high as the part measured beside the header: its place is not known. None in front of
    the terminals, where the wires enter, nor at the ends of the header, under the socket: the photo shows no part."""
    a, pcb, face = d.AMP4, d.derived()["amp4_pcb"], d.derived()["amp4_face"]
    s = block(a, pcb, face + a["parts"])
    s -= box(a["x0"], a["terminals"]["x0"], a["y0"], a["y1"], face, FAR) + block(d.BRIDGE_MAINS["socket"], face, FAR)
    for x, y in AMP4_HOLES.values():
        s -= cyl_z(x, y, AMP4_SCREW["head_d"] + 2 * GAP, face, FAR) + cyl_z(x, y, a["hole"], pcb - 1, face + 1)
    for name in ("terminals", "jack", "capacitor", "coil_front", "coil_rear", "header", "pads"):
        s += block(a[name], face, face + a[name]["top"])
    for name in ("terminals", "jack", "capacitor", "header", "pads"):
        s += block(a[name], pcb - a["tails"], pcb)
    return in_block(s + block(a["socket"], pcb - a["socket"]["down"], pcb))


def amp4_screws():
    """Heads on the board, ends in the nuts sunk under the tray."""
    n, face, tray = AMP4_SCREW, d.derived()["amp4_face"], d.SHELF_MAINS["z0"]
    s = Part()
    for x, y in AMP4_HOLES.values():
        s += cyl_z(x, y, n["head_d"], face, face + n["head_k"]) + cyl_z(x, y, n["d"], face - n["length"], face)
        s += hex_pocket(x, y, n["nut"], tray + n["seat"] - n["nut_h"], tray + n["seat"])
    return in_block(s)


def luckfox_screw(at):
    n, face, tray = LF_SCREW_MAINS, d.derived()["lf_face"], d.SHELF2["z0"]
    return in_block(cyl_z(*at, n["head_d"], face, face + n["head_k"]) + cyl_z(*at, n["d"], face - n["length"], face)
                    + hex_pocket(*at, n["nut"], tray + n["seat"] - n["nut_h"], tray + n["seat"]))


def bridge():
    """A layer as high as the highest of its parts, and the socket under it, over the header of the amp."""
    b, z, s = d.BRIDGE_MAINS, d.derived()["mains_bridge"], d.BRIDGE_MAINS["socket"]
    h, face = d.AMP4["header"], d.derived()["amp4_face"]
    shape = block(b, z, z + b["pcb"] + b["high"]) + block(s, face + 2.5, z)
    return in_block(shape - box(h["x0"], h["x1"], h["y0"], h["y1"], face, face + h["top"]))


def computer_plug(play=0.0):
    """USB-C plug of a computer in the bridge board: only with the drawer out. play: room on both sides."""
    b, plug = d.BRIDGE_MAINS, d.USB_PLUG
    port, half = b["usb_c"], plug["w"] / 2 + play
    z = d.derived()["mains_bridge"] + b["pcb"] + port["z"]
    return in_block(box(port["x"] + 0.1, port["x"] + plug["length"], port["y"] - half, port["y"] + half,
                        z - plug["h"] / 2, z + plug["h"] / 2))


def luckfox_housing(z0=0.0, z1=None):
    """Of the 5 V wires, on the header of the Luckfox, coordinates of the boards."""
    c, half = LF_POWER, LF_POWER["pitch"] / 2
    z = d.derived()["lf_face"] + c["base"]
    return box(c["x"] - half, c["x"] + half, c["y"] - half, c["y"] + (c["pins"] - 1) * c["pitch"] + half,
               z + z0, z + (c["h"] if z1 is None else z1))


def luckfox():
    return e.luckfox() - in_block(luckfox_housing())


def luckfox_plug():
    """Housing of the sensor: its wires bend back over it, then go left behind those of the 5 V."""
    c, behind = LF_I2C, LF_POWER["y"] + (LF_POWER["pins"] - 0.5) * LF_POWER["pitch"]
    room = e.luckfox_housing(c["h"], c["h"] + c["bend"], c["x0"])
    at = room.bounding_box()
    left = box(at.min.X, at.max.X, behind, at.max.Y, at.min.Z, at.max.Z)
    return in_block(e.luckfox_housing() + e.luckfox_housing(c["h"], c["h"] + c["bend"]) + left)


def power_plug():
    return in_block(luckfox_housing() + luckfox_housing(LF_POWER["h"], LF_POWER["h"] + LF_POWER["bend"]))


def power_wires():
    """From the plug of the second row: a ribbon over the front row, then a bundle up and back over the Luckfox."""
    w, b, c = MAINS_WIRES, d.BRIDGE_MAINS, LF_POWER
    r, x, y, z, size = w["ribbon"], b["power"]["x"], w["rise"], w["above"], w["thin"][6]
    top = d.derived()["mains_bridge"] + b["pcb"] + b["high"]
    flat = box(x - r["w"] / 2, x + r["w"] / 2, y - size / 2, b["power"]["y"], top, z + size / 2)
    up = wire(((x - r["w"] / 2, y, z), (w["power"], y, z), (w["power"], y, w["over"]),
               (c["x"], c["y"] - c["pitch"] / 2, w["over"])), size)
    return in_block(flat + up - luckfox_housing(0, c["h"] + c["bend"])) - luckfox_plug()


def button_path():
    """From the plug of the encoder; the two wires of the standby button join it on the way."""
    w, x = MAINS_WIRES, d.BRIDGE_MAINS["plugs"]["encoder"]
    z = plug_z()
    top = (BUTTON_WIRES["z0"] + BUTTON_WIRES["z1"]) / 2 - d.BLOCK[1]
    return ((x, d.BRIDGE_MAINS["y0"], z), (x, w["y"], z), (w["buttons"], w["y"], z), (w["buttons"], w["y"], top),
            (w["buttons"], BUTTON_WIRES["y0"] - d.BLOCK[0] + 2, top))


def plug_z():
    """Height of the wires of the plugs of the first row."""
    return d.derived()["mains_bridge"] + d.BRIDGE_MAINS["pcb"] + d.BRIDGE_MAINS["high"] / 2


def button_wires():
    """With their room over the Luckfox, cut around the wires of its header: their gap to those is given."""
    w = BUTTON_WIRES
    room = box(*(w[k] for k in ("x0", "x1", "y0", "y1", "z0", "z1")))
    for part in (luckfox_plug(), power_plug(), power_wires()):
        b = part.bounding_box()
        room -= box(max(b.min.X, LF_I2C["x0"]) - GAP, b.max.X + GAP, b.min.Y - GAP, b.max.Y + GAP, 0, b.max.Z + GAP)
    return in_block(wire(button_path(), MAINS_WIRES["thin"][7])) + room


def usb_wires():
    """From their plug up in front of the trays, back under the upper one, then up into its slot."""
    w, c, j, b = MAINS_WIRES, USB_CABLE, USB_JOINTS, d.BRIDGE_MAINS
    u, x = w["usb"], b["plugs"]["usb"]
    return in_block(wire(((x, b["y0"], plug_z()), (x, w["y"], plug_z()), (x, w["y"], u["z"]), (x, u["y"], u["z"]),
                          (c["x"], u["y"], u["z"]), (c["x"], 84.0, u["z"]), (c["x"], 92.0, c["z"]),
                          (c["x"], j["y0"], c["z"])), w["thin"][4]))


def jack():
    """Thread out of the plate, flange, then a circle round its housing and its tags."""
    j, y = d.JACK_MAINS, jack_face()
    (thread, out), (flange, _) = j["thread"], j["flange"]
    return in_block(cyl_y(j["x"], j["z"], thread, y, y + out) + cyl_y(j["x"], j["z"], flange, y - j["back"], y))


def jack_nut():
    """With its washer, on the outer face of the plate; round, for any turn of the nut."""
    j = d.JACK_MAINS
    (washer, t), (nut, h) = j["washer"], j["nut"]
    s = cyl_y(j["x"], j["z"], washer, d.D, d.D + t) + cyl_y(j["x"], j["z"], nut, d.D + t, d.D + t + h)
    return in_block(s - cyl_y(j["x"], j["z"], j["thread"][0], d.D - 1, d.D + t + h + 1))


def supply_plug():
    """Grip of the plug of the adapter, its barrel the shortest one and home in the jack."""
    j, c = d.JACK_MAINS, d.SUPPLY
    y = jack_face() + j["thread"][1] + c["barrel"] - c["barrel_tol"] - j["depth"]
    return in_block(cyl_y(j["x"], j["z"], c["grip"], y, y + c["grip_l"]))


def supply_paths():
    """From the tags of the jack to the two ways of the terminal of the amp, under it then over the rib. The pin
    is plus, its tag towards the amp: the wires do not cross."""
    w, j, a = MAINS_WIRES["supply"], d.JACK_MAINS, d.AMP4
    size, face = d.AMP_WIRE["d"], d.derived()["amp4_face"]
    back, tray, high = jack_face() - j["back"], d.SHELF_MAINS["z1"] + size / 2, face + d.AMP4_WAYS["z"]
    for x, y in zip((j["x"], j["x"] - j["tag"]), w["y"]):
        yield (x, back, j["z"]), (x, y, j["z"]), (x, y, tray), (133.0, y, tray), (126.0, y, w["z"]), \
            (w["x"], y, w["z"]), (w["x"], y, high), (a["terminals"]["x0"], y, high)


def supply_wires():
    w = MAINS_WIRES["supply"]
    return in_block(Part() + [wire(path, d.AMP_WIRE["d"], w["bend"]) for path in supply_paths()])


def speaker_wires():
    """From the hole of the partition to the two ways of the left channel, drawer home, without their slack."""
    hole, a, face = WIRE_HOLE, d.AMP4_WAYS, d.derived()["amp4_face"]
    dy, dz = d.BLOCK
    s = Part()
    for side, way in ((-1, "L -"), (1, "L +")):
        x = 117.5 - side
        end = (d.AMP4["terminals"]["x0"], a["y"][way] + dy, face + a["z"] + dz)
        s += wire(((d.DIV_X[1] + 0.2, hole["y"] + side, hole["z"]), (x, hole["y"] + side, hole["z"]),
                   (x, end[1], hole["z"] - 8), (x, end[1], end[2]), end), d.AMP_WIRE["d"])
    return s


def spare_room():
    s = SPARE_ROOM
    return in_block(block(s, s["z0"], s["z1"]))


ENVELOPES = {
    **{name: make for name, make in e.ENVELOPES.items() if name not in LEFT_OUT},
    "amp4": amp4,
    "amp4-screws": amp4_screws,
    "bridge": bridge,
    "luckfox": luckfox,
    "luckfox-plug": luckfox_plug,
    "power-plug": power_plug,
    "power-wires": power_wires,
    "button-wires": button_wires,
    "usb-joints": e.usb_joints,
    "usb-wires": usb_wires,
    "supply-wires": supply_wires,
    "speaker-wires": speaker_wires,
    **{f"luckfox-screw-{name}": partial(luckfox_screw, at) for name, at in LF_HOLES.items()},
    "jack": jack,
    "jack-nut": jack_nut,
    "supply-plug": supply_plug,
    "spare-room": spare_room,
}

# Origin of the file under the board, between its holes.
AMP4_MODEL = ("hifiberry-amp4/amp4.step", -90, (154.9, 86.0, d.derived()["amp4_pcb"]))


def amp4_model(folder):
    """The manufacturer model in its place, None when it is not downloaded."""
    path, turn, at = AMP4_MODEL
    if not (folder / path).is_file():
        return None
    return Pos(0, *d.BLOCK) * Pos(*at) * Rot(0, 0, turn) * import_step(str(folder / path))
