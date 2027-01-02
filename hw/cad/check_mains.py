"""Checks of the drawer without a battery: clearances, one by one assembly, drivers on the exported meshes.

    python3 check_mains.py     exit 0 when everything passes, 1 otherwise
"""

import sys
import tempfile
from pathlib import Path

import numpy as np
from build123d import Compound, Face, Wire

import check
from check_assembly import BLADE, M3_SUNK, REACH_OUT, blade, sunk, tool, way_out
from check_drawer import near_pieces, ribbon_loop
from fixings import DRAWER_Y, light_relief
from front import hull
from mains import amp_post, drawer_mains
from mains_envelopes import ENVELOPES, LEFT_OUT, amp4_model, computer_plug
from measure import HW, OVERLAP, Report, overlap, spread
from parts import BODIES, MAINS_PARTS, PARTS, PRINTED, kept
from rear import PLATE
from shapes import *  # noqa: F403

OWN = ("drawer-mains", "amp-post")
OTHER_DRAWER = ("drawer", "amp-spacer", "jack-key")
LF_SCREWS = tuple(f"luckfox-screw-{name}" for name in LF_HOLES)
LUCKFOX = ("luckfox", "luckfox-plug", "power-plug", "usb-joints")
FLEXIBLE = ("screen-ribbon", "light-wires", "button-wires", "supply-wires", "speaker-wires", "power-wires",
            "usb-wires", "spare-room")
DRAWER = (*OWN, "amp4", "amp4-screws", "bridge", *LUCKFOX, *LF_SCREWS, "jack", "jack-nut")
# Ordinary L key for the M3 heads, 2.5 mm across its flats: larger than the 18 x 56 of ISO 2936. turn: least free
# arc of its long arm, a flat of the head and a margin; lift: to leave the head.
L_KEY = dict(d=3.0, short=22.0, long=65.0, turn=75, lift=3.0)
STICK = 5.0  # mm, what presses BOOT and RUN, assumed: a pen
CLAMP_BLADE = 4.0  # mm, flat driver of the screw terminals, assumed
NUT_SOCKET = 16.0  # mm, outside of the socket that turns the nut of the jack, assumed
MARGIN = 0.5  # mm, around every driver, on the exported mesh

CONTACTS = {
    ("drawer-mains", "body"): "plate screwed on the body",
    ("drawer-mains", "rear-cap"): "cap on its pegs",
    ("drawer-mains", "chamber-back"): "edges side by side",
    ("drawer-mains", "amp-post"): "loose post on the tray, in its rim",
    ("drawer-mains", "amp4"): "board on its fixed posts",
    ("drawer-mains", "amp4-screws"): "screws through the tray, nuts in their pockets",
    ("amp-post", "amp4"): "board on its post",
    ("amp-post", "amp4-screws"): "screw through the post",
    ("amp4", "amp4-screws"): "heads on the board",
    ("amp4", "bridge"): "socket on the header",
    ("amp4", "supply-wires"): "wires in the terminal",
    ("amp4", "speaker-wires"): "wires in the terminal",
    ("drawer-mains", "supply-wires"): "wires laid on the tray, tied",
    ("jack", "supply-wires"): "wires on the tags",
    ("drawer-mains", "jack"): "flange in its pocket, against the lip",
    ("drawer-mains", "jack-nut"): "washer and nut tightened on the plate",
    ("jack", "jack-nut"): "nut on its thread",
    ("jack", "supply-plug"): "barrel home in the jack",
    ("bridge", "button-wires"): "wires of a plug of the board",
    ("bridge", "power-wires"): "wires of a plug of the board",
    ("bridge", "usb-wires"): "wires of a plug of the board",
    ("drawer-mains", "luckfox"): "board on its standoffs",
    **{("drawer-mains", name): "screw through the tray, nut in its pocket" for name in LF_SCREWS},
    **{("luckfox", name): "head on the board" for name in LF_SCREWS},
    ("luckfox", "luckfox-plug"): "housing on the header",
    ("luckfox", "power-plug"): "housing on the header",
    ("luckfox-plug", "power-plug"): "housings side by side on the header",
    ("power-plug", "power-wires"): "wires of the housing",
    ("luckfox", "usb-joints"): "wires soldered under the USB-A",
    ("usb-joints", "usb-wires"): "the wires and their joints",
    ("drawer-mains", "usb-joints"): "joints in the pocket of the plate",
    ("luckfox-plug", "light-wires"): "wires of the housing",
    ("luckfox-plug", "button-wires"): "wires side by side",
    ("luckfox-plug", "power-wires"): "wires side by side",
    ("power-wires", "button-wires"): "wires side by side",
    ("power-wires", "usb-wires"): "wires side by side",
    ("light-wires", "button-wires"): "wires side by side",
    ("screen-ribbon", "luckfox"): "ribbon in its connector",
    ("body", "speaker-wires"): "wires through the hole of the partition",
}


def of_this_radio(solids):
    """The parts that the other radio does not have, or has elsewhere."""
    return [name for name in solids if name in OWN or name not in PARTS and name not in check.ENVELOPES
            or name in LEFT_OUT]


def check_pairs(report, parts, bought):
    solids = {**parts, **bought}
    mine = of_this_radio(solids)
    for i, a in enumerate(mine):
        for b in (*mine[i + 1:], *(name for name in solids if name not in mine)):
            check.check_pair(report, (a, b), solids[a], solids[b], CONTACTS)


def check_seats(report, parts, bought):
    """What its contacts hide: the drawer away from its plate, and the plate in its opening."""
    drawer, body = parts["drawer-mains"], parts["body"]
    y, skin = DRAWER_Y, check.SKIN
    report.gap("drawer without its plate / body", drawer & check.between(-FAR, y - skin), body)
    report.gap("drawer plate / edge of its opening", drawer & check.between(y + skin, FAR),
               body & check.between(y + skin, FAR), BACK_GAP)
    sockets = sum((cyl_y(x, z, CAP_PEG["d"] + skin, -FAR, PLATE + GAP) for x, z in CAP_PEGS["drawer"]), Part())
    report.gap("rear cap without its pegs / drawer", parts["rear-cap"] - sockets, drawer)
    report.gap("pegs of the cap / drawer", parts["rear-cap"] & sockets, drawer, min(CAP_PEG["play"], CAP_PEG["end"]))
    loop = ribbon_loop()
    for name, shape in {**parts, **bought}.items():
        if name != "screen-ribbon" and spread(loop, shape) < GAP:
            report.gap(f"loop of the ribbon / {name}", loop, shape)


def placed(name, shape, path):
    """Triangles of an exported mesh, back from the bed to the place of its part."""
    turn = Rot(*{**PARTS, **MAINS_PARTS}[name].turn)
    low = np.array(tuple((turn * shape).bounding_box().min))
    axes = np.array([tuple((turn * Pos(*v)).position) for v in np.eye(3)])
    return (check.read_stl(path) + low) @ axes.T


def rod(at, way, dia, length):
    """Lines along a round blade: a wall thinner than a tenth of its turn is not one of these parts."""
    at, way = np.array(at, float), np.array(way, float)
    side = np.cross(way, (1, 0, 0) if abs(way[0]) < 0.9 else (0, 1, 0))
    side /= np.linalg.norm(side)
    other = np.cross(way, side)
    turns = np.radians(np.arange(0, 360, 10))[:, None]
    ring = np.vstack([np.zeros((1, 3)), *(r * dia / 2 * (np.cos(turns) * side + np.sin(turns) * other)
                                          for r in (0.5, 1))])
    return at + ring, np.broadcast_to(way * length, ring.shape)


def crossed(starts, ways, triangles):
    """True when one of the segments crosses one of the triangles."""
    low, high = (f(np.vstack([starts, starts + ways]), axis=0) for f in (np.min, np.max))
    near = (triangles.max(axis=1) >= low).all(axis=1) & (triangles.min(axis=1) <= high).all(axis=1)
    a, b, c = (triangles[near][:, i] for i in range(3))
    for start, way in zip(starts, ways):
        cross = np.cross(way, c - a)
        det = np.einsum("ij,ij->i", b - a, cross)
        ok = np.abs(det) > 1e-9
        inv = np.divide(1, det, where=ok, out=np.zeros_like(det))
        u = np.einsum("ij,ij->i", start - a, cross) * inv
        q = np.cross(start - a, b - a)
        v = q @ way * inv
        t = np.einsum("ij,ij->i", c - a, q) * inv
        if (ok & (u >= 0) & (v >= 0) & (u + v <= 1) & (t >= 0) & (t <= 1)).any():
            return True
    return False


def mesh_gap(shape, meshes, reach=10.0):
    """Distance to the triangles of the exported meshes, at most reach."""
    least, at = reach, shape.bounding_box()
    low, high = np.array(tuple(at.min)) - reach, np.array(tuple(at.max)) + reach
    for mesh in meshes.values():
        near = mesh[(mesh.max(axis=1) >= low).all(axis=1) & (mesh.min(axis=1) <= high).all(axis=1)]
        if len(near):
            faces = Compound([Face(Wire.make_polygon([tuple(map(float, v)) for v in t])) for t in near])
            least = min(least, shape.distance_to(faces))
    return least


def driver(report, label, heads, way, dia, solids, meshes, length=REACH_OUT):
    """A straight driver on each head: against the boards, and against the exported meshes."""
    blades = [blade(at, way, dia, length) for at in heads]
    tool(report, label, blades, solids)
    gaps = [mesh_gap(one, meshes) for one in blades]
    report.add(min(gaps) >= MARGIN, f"{label}, on the exported meshes: blade of {dia:g} mm, "
                                    f"{', '.join(f'{gap:.2f}' for gap in gaps)} mm around (minimum {MARGIN:g})")


def free_arc(at, solids, meshes):
    """Largest run of degrees over which the long arm of the key turns, in the head then lifted out of it."""
    k, step, free = L_KEY, 5, []
    for angle in range(0, 360, step):
        way = (math.cos(math.radians(angle)), math.sin(math.radians(angle)), 0)
        bad = False
        for lift in (0, k["lift"]):
            top = (at[0], at[1], at[2] + k["short"] + lift)
            lines = (rod((at[0], at[1], at[2] + 0.1), (0, 0, 1), k["d"] + 2 * MARGIN, k["short"] + lift),
                     rod(top, way, k["d"] + 2 * MARGIN, k["long"]))
            bad |= any(crossed(*line, mesh) for line in lines for mesh in meshes.values())
            arm = blade(top, way, k["d"], k["long"])
            bad |= any(spread(arm, s) == 0 and overlap(arm, s) > OVERLAP for s in solids.values())
        free.append(not bad)
    best = run = 0
    for one in free + free:
        run = run + step if one else 0
        best = max(best, run)
    return min(best, 360)


def check_bench(report, parts, bought, meshes):
    """Drawer out, on the bench: the boards leave one by one, in the order of the function."""
    dy, dz = d.BLOCK
    v, every = d.derived(), {**parts, **bought}
    there = {name: every[name] for name in DRAWER}

    def without(*names):
        return {name: shape for name, shape in there.items() if name not in names}

    for name in (*DRAWER, *FLEXIBLE):
        if ("drawer-mains", name) not in CONTACTS and name not in OWN and (gap := mesh_gap(every[name], meshes)) < 10:
            report.add(gap >= GAP, f"{name}, on the exported meshes: {gap:.2f} mm")
    a = d.AMP4_WAYS
    driver(report, "screw terminals, every board in place",
           [(a["screw_x"], y + dy, v["amp4_face"] + d.AMP4["terminals"]["top"] + dz + 0.1) for y in a["y"].values()],
           (0, 0, 1), CLAMP_BLADE, there, meshes)
    top = v["lf_face"] + LF_SCREW_MAINS["head_k"] + dz + 0.1
    heads = [(x, y + dy, top) for x, y in LF_HOLES.values()]
    boards = without("luckfox-plug", "power-plug")
    driver(report, "Luckfox, amp and bridge board in place", heads, (0, 0, 1), LF_SCREW_MAINS["head_d"], boards, meshes)
    way_out(report, "bench, screws of the Luckfox", {n: there[n] for n in LF_SCREWS},
            without(*LF_SCREWS, "luckfox", "drawer-mains"), ((0, 0, 40),))
    way_out(report, "bench, Luckfox, amp and bridge board in place", {n: there[n] for n in LUCKFOX},
            without(*LUCKFOX, *LF_SCREWS), ((0, 0, 40),))
    way_out(report, "bench, bridge board, Luckfox in place", {"bridge": there["bridge"]}, without("bridge"),
            ((0, 0, 8), (0, -140, 0)))

    check_room(report, there, meshes)
    check_computer(report, there, meshes)
    head = v["amp4_face"] + AMP4_SCREW["head_k"] + dz + 0.1
    places = {at: (x, y + dy, head) for at, (x, y) in AMP4_HOLES.items()}
    last = places.pop("rear-right")
    bare = without("bridge", "amp4-screws")
    driver(report, "amp, three heads, Luckfox in place", list(places.values()), (0, 0, 1), BLADE, bare, meshes)
    driver(report, "amp, rear right head, Luckfox off", [last], (0, 0, 1), BLADE,
           {n: s for n, s in bare.items() if n not in (*LUCKFOX, *LF_SCREWS)}, meshes)
    arc = free_arc(last, bare, meshes)
    report.add(arc >= L_KEY["turn"], f"amp, rear right head, Luckfox in place: an L key turns by {arc} degrees on "
                                     f"the exported meshes (minimum {L_KEY['turn']})")
    stays = without("bridge", "amp4-screws", "amp4")
    way_out(report, "bench, amp, Luckfox in place", {"amp4": there["amp4"]}, stays, ((0, 0, 9), (0, -140, 0)))
    check_jack(report, there, meshes)


def check_jack(report, there, meshes):
    """Every board in place: the nut leaves backwards, then the jack forwards, as they came."""
    j, plug, lip, (dy, dz) = d.JACK_MAINS, d.SUPPLY, JACK_SEAT_MAINS["lip"], d.BLOCK
    (thread, out), washer, nut = j["thread"], j["washer"][1], j["nut"][1]
    drawer, body = there["drawer-mains"], there["jack"]
    fixed = {n: s for n, s in there.items() if n not in ("jack", "jack-nut")}
    driver(report, "nut of the jack, the cap off", [(j["x"], d.D + dy + washer + 0.1, j["z"] + dz)], (0, 1, 0),
           NUT_SOCKET, fixed, meshes)
    way_out(report, "bench, nut of the jack", {"nut": there["jack-nut"]}, {**fixed, "jack": body}, ((0, 60, 0),))
    way_out(report, "bench, jack, its nut off", {"jack": body}, fixed, ((0, -140, 0),))
    for name, move, part in (("pull", 0.5, body), ("push", -0.5, there["jack-nut"])):
        report.add(overlap(Pos(0, move, 0) * part, drawer) > OVERLAP, f"jack under a {name}: stopped at once")
    spare = out - j["thread_tol"] - lip - washer - nut
    report.add(spare >= 0, f"nut of the jack: {spare:.2f} mm of the shortest thread stand out of it")
    # With the shortest barrel, the grip stops this far behind the face of the jack: nothing else may stand there.
    mouth, room = d.D + dy - lip + out, plug["barrel"] - plug["barrel_tol"] - j["depth"]
    for name, shape in (("jack-nut", there["jack-nut"]), ("drawer-mains", drawer)):
        past = shape.bounding_box().max.Y - mouth
        report.add(past <= room, f"plug of the adapter home in the jack: {name} ends {-past:.2f} mm in front of its "
                                 f"face (at most {room:.2f} behind it)")


def check_room(report, there, meshes):
    """What the bridge board asks for: nothing over the amp under it, nor where its wires leave its plugs."""
    b, face, (dy, dz) = d.BRIDGE_MAINS, d.derived()["amp4_face"], d.BLOCK
    top = d.derived()["mains_bridge"] + b["pcb"]
    for label, y0, y1, z0, z1 in (
            ("over the outline of the bridge board", b["y0"], b["y1"], top - b["pcb"], face + b["free"]),
            ("of the wires of its 5 V", b["y0"] - b["front"], b["power"]["y"], top, top + b["over"]),
            ("in front of its plugs", b["y0"] - b["front"], b["y0"], top, top + b["high"])):
        room = box(b["x0"], b["x1"], y0 + dy, y1 + dy, z0 + dz, z1 + dz)
        for name in ("drawer-mains", *LUCKFOX):
            if spread(room, there[name]) < GAP:
                report.gap(f"room {label} / {name}", room, there[name])
        gap = mesh_gap(room, meshes)
        report.add(gap >= GAP, f"room {label}, on the exported meshes: {gap:.2f} mm")


def check_computer(report, there, meshes):
    """Every board in place: the plug of a computer in the bridge board, a stick on BOOT and on RUN."""
    b, (dy, dz) = d.BRIDGE_MAINS, d.BLOCK
    play, top = b["usb_c"]["play"], d.derived()["mains_bridge"] + b["pcb"] + dz
    grip, label = computer_plug(play), f"USB-C plug of a computer, {play:g} mm either way along the depth"
    for name, still in there.items():
        if spread(grip, still) < 2 * GAP and name != "bridge":
            report.gap(f"{label} / {name}", grip, still)
    gap = mesh_gap(grip, meshes)
    report.add(gap >= GAP, f"{label}, on the exported meshes: {gap:.2f} mm")
    heads = [(b["buttons"]["x"], y + dy, top + b["high"] + STICK / 2) for y in b["buttons"]["y"]]
    for label, way in (("from the right", (1, 0, 1)), ("from the front", (0, -2, 1))):
        way = tuple(v / math.hypot(*way) for v in way)
        driver(report, f"stick on BOOT and RUN, {label}", heads, way, STICK, there, meshes)


def check_closed(report, parts, bought, meshes):
    """From the closed enclosure: plug, rear cap, drawer. The rest of the body is that of the other radio."""
    solids = {name: shape for name, shape in {**parts, **bought}.items() if name not in FLEXIBLE}
    for label, names, path in (("plug of the supply", ("supply-plug",), (0, 40, 0)),
                               ("rear cap", ("rear-cap",), (0, 40, 0)), ("loaded drawer", DRAWER, (0, 112, 0))):
        if names == DRAWER:
            heads = [(x, PLATE, z) for x, z in DRAWER_SCREWS]
            tool(report, "drawer", [sunk(at, (0, 1, 0)) for at in heads], solids)
            gap = min(mesh_gap(blade((x, y + 0.1, z), (0, 1, 0), M3_SUNK, REACH_OUT), meshes) for x, y, z in heads)
            report.add(gap > 0, f"drawer, on the exported meshes: {len(heads)} drivers as wide as the heads, from "
                                f"0.1 mm behind the plate: {'free' if gap > 0 else 'stopped'}")
        moving = {name: solids.pop(name) for name in names}
        way_out(report, label, moving, solids, (path,))


def check_bodies(report, parts, bought):
    """This drawer in each body without an option, against what that body changes: check.py has the rest."""
    for name in BODIES:
        body = PRINTED[name].shape()
        changed = check.difference(PARTS["body"].shape(), body)
        report.info(f"--- {name}, drawer without a battery")
        mine, others = kept(name, {**parts, "body": body}), kept(name, bought)
        solids = {**mine, **others}
        # The closed end of the slot of the light sensor is part of the seat of the plate.
        seat = "light_sensor" in BODIES[name]
        for other in of_this_radio(solids):
            names = ("body" if seat and other == "drawer-mains" else name, other)
            check.check_pair(report, names, changed, solids[other], CONTACTS)
        if seat:
            check_seats(report, mine, others)
        heads = [sunk((x, PLATE, z), (0, 1, 0)) for x, z in DRAWER_SCREWS]
        tool(report, "drawer", heads, {name: changed})
        way_out(report, "loaded drawer", {part: solids[part] for part in DRAWER}, {name: changed}, ((0, 112, 0),))


def check_model(report, parts, bought):
    """The box of the amp against the manufacturer model, when it is downloaded."""
    model = amp4_model(HW / "vendor")
    if model is None:
        report.info("model of the Amp4 missing from hw/vendor/: its envelope is not compared")
        return
    for name in ("drawer-mains", *LUCKFOX[:1], "bridge", "supply-wires", "amp-post"):
        part = {**parts, **bought}[name]
        pairs = list(near_pieces(model, part))
        common = sum(overlap(*pair) for pair in pairs)
        least = min((a.distance_to(b) for a, b in pairs), default=math.inf)
        # The board rests on its posts, and its pins are in the socket of the bridge board.
        report.add(common <= OVERLAP or name in ("bridge", "supply-wires"),
                   f"Amp4 model / {name}: overlap of {common:.1f} mm3, {least:.2f} mm")
    out = [s for s in model.solids() if (rest := s - bought["amp4"]) and sum(r.volume for r in rest.solids()) > 0.5]
    for s in out:
        b = s.bounding_box()
        report.info("Amp4 model out of its envelope: " + ", ".join(
            f"{lo:.2f}..{hi:.2f}" for lo, hi in zip(tuple(b.min), tuple(b.max))))


def check_mains(report, parts, folder):
    """parts: those of the other radio, sanded body; folder: where the meshes are, written when missing."""
    bought = {name: make() for name, make in ENVELOPES.items()}
    own = {"drawer-mains": drawer_mains(), "amp-post": amp_post()}
    parts = {**{name: shape for name, shape in parts.items() if name not in OTHER_DRAWER}, **own}
    meshes = {}
    for name, part in MAINS_PARTS.items():
        path = folder / f"a-{name}.stl"
        if not path.is_file():
            check.write_stl(folder, name, part.flat())
        check.check_mesh(report, name, part.flat(), path)
        meshes[name] = placed(name, part.flat(), path)
    meshes = {"drawer-mains": meshes["drawer-mains"]}
    check_pairs(report, parts, bought)
    check_seats(report, parts, bought)
    check_closed(report, parts, bought, meshes)
    check_bodies(report, parts, bought)
    check_bench(report, parts, bought, meshes)
    check_model(report, parts, bought)


def main():
    parts = {name: part.build() for name, part in PARTS.items() if name not in OTHER_DRAWER}
    parts["body"] -= light_relief(hull())
    report = Report()
    with tempfile.TemporaryDirectory() as folder:
        check_mains(report, parts, Path(folder))
    print(f"{report.failures} failure(s)")
    return report.failures == 0


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
