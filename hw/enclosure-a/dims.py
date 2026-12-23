"""Dimensions of enclosure A, in mm: the only copy, read by plan.py and by hw/cad.

Sources: docs/hardware/. Frame: X left to right seen from the front, Y front to back, Z up,
origin at the bottom edge of the front panel, on the left side.
"""
import math

W, H, D = 210.0, 120.0, 125.0
E = 3.0
GAP = 1.0  # smallest clearance between two parts
TILT = math.radians(9)
SIN, COS, TAN = math.sin(TILT), math.cos(TILT), math.tan(TILT)
ALONG = (SIN, COS)  # along the front panel, upwards, as (Y, Z)
INWARD = (COS, -SIN)  # front panel normal, pointing inward

DIV_X = (109.0, 112.0)

# Xmax: Dayton RS100-4 datasheet.
SPK = dict(x=56.0, z=62.0, flange=98.0, flange_t=3.0, cut=77.2, basket=84.0,
           depth=50.0, magnet=70.0, magnet_l=23.0, xmax=4.0)
# EVA gasket under the flange of the speaker and of the radiator, 3 mm before compression. Its
# thickness once screwed is assumed: to be measured, it sets the grille and both screws.
GASKET = 1.5
GASKET_FREE = 3.0
# From the front of the flange, taken without its gasket, to the grille. The rest position of the
# cone and surround is to be measured: they are taken level with the front of the flange.
GRILLE_GAP = SPK["xmax"] + GAP + GASKET
# Passive radiator depth measured from the front face of its flange, nut included.
PR = dict(x=56.0, z=60.0, flange=104.0, flange_t=3.0, cut=98.0, cone=83.0,
          depth=51.9, frame=20.0, nut=20.0, xmax=9.0, bolt=128.7, cone_t=2.0)
CHAMBER_DISPLACEMENT_L = 0.20  # RS100-4 envelope in its STEP file, upper bound

# thick and rim were measured by hand on the part: the whole screen, and the glass with its adhesive
# tape. mod_* is the module behind the glass. To be measured: corner, the corner radius of the glass,
# and mod_*, its size and its offsets from the left and bottom edges of the glass, read on photos.
SCREEN = dict(x=159.5, z=62.0, glass=84.0, window=74.0, thick=3.34, rim=1.35, corner=1.0,
              mod_w=76.4, mod_h=78.5, mod_left=4.2, mod_low=0.5)
# low: bottom edge of the adapter above the one of the glass, to be measured.
ADAPTER = dict(w=35.0, h=21.0, t=4.0, low=8.0)
# Flexes of the display and of the touch panel, seen from the front, from the axis of the glass:
# x0 measured by hand on the part (-22), 1 mm wider; x1 from the Luckfox drawing (29.8), 0.5 mm wider.
# The two sources place the flexes about 3 mm apart, so the reserve covers both. To be measured: n0,
# their distance behind the front face of the glass. fold, below the glass, is a reserve for a half
# circle up to the back of the adapter; a flex pressed flat takes less than 1 mm.
TAIL = dict(x0=-23.0, x1=30.3, n0=1.0)
TAIL["fold"] = (SCREEN["thick"] + ADAPTER["t"] - TAIL["n0"]) / 2

# Outer form: a pill parallel to the tilted front, centred on the speaker and on the screen, that
# becomes a squarer upright rectangle at the back. n is the distance behind the seat of the speaker
# gasket, along the front normal; the visible front is at n = FRONT.
FRONT = -8.0
FORM = dict(z=62.0, r_face=70.5, r_rear=42.0, rear=143.5, edge_front=5.0, edge_rear=14.0,
            split=125.0)  # split: the body in front of it, the rear cap behind
FORM.update(x0=SPK["x"] - FORM["r_face"], x1=SCREEN["x"] + FORM["r_face"],
            z0=FORM["z"] - FORM["r_face"] - 0.5, z1=FORM["z"] + FORM["r_face"] + 0.5)
# The face is let into the front of the body, inset from its outline.
FACE = dict(t=4.0, inset=7.0, gap=0.3)
FRONT_ROOM = FRONT + FACE["t"] + E  # n where the room behind the face starts, on the screen side
# The boards and their drawer keep the places given below, moved together along the front normal by
# as much as the back of the screen: (dy, dz).
BLOCK = ((FRONT - E) * COS, -(FRONT - E) * SIN)
CHAMBER = dict(x0=E, x1=DIV_X[0], y1=122.0, z0=E, z1=117.0, n0=E)

# Steel button head screws, ISO 7380-1 M3: largest head. They hold the ring by its magnets, so they
# must be magnetic: not stainless A2.
SPK_HEAD = dict(d=5.7, k=1.65)
RING = dict(outer=104.0, inner=83.0, proud=2.5, n1=-4.5)  # n1: back, on the flange of the speaker
MAGNET = dict(d=6.0, t=2.0)

UPS = dict(x0=125.0, x1=185.0, y0=27.0, y1=120.0, z0=7.0, pcb=1.6, holder=21.5, under=4.0)
SHELF1 = dict(z0=36.0, z1=39.0, y0=34.0, x0=112.0)
# AMP Pro: board, height of the capacitors and length of the header measured on the part
# (docs/tasks/SQ-110.md). The place of the header and the parts under the board are to be measured.
AMP = dict(x0=123.0, x1=178.0, y0=54.0, y1=119.0, spacer=12.0, pcb=1.6, top=13.7, under=7.0,
           tall_x1=170.5)  # the capacitors stop before the bridge board: to be measured
AMP_HEADER = dict(x0=170.5, x1=178.5, y0=59.5, y1=113.5, down=14.0)
SHELF2 = dict(z0=70.0, z1=73.0, y0=66.0, x0=140.0)
LF = dict(x0=145.0, x1=195.0, y0=70.0, y1=120.0, spacer=3.5, pcb=1.6, top=14.15, under=2.46,
          hole=2.5, fpc=4.1)
# USB-A and RJ45 together in the Luckfox STEP file, only 0.88 mm apart: X from the left edge of
# the board, Z above its upper face.
LF_PORTS = dict(x0=19.6, x1=43.9, z1=14.2)
# Bourns PEC11R: the M7 bushing is only 5 mm long, hence the top thinned to 2 mm around the hole.
ENC = dict(x=175.0, y=92.0, knob=35.0, knob_h=16.3, knob_gap=1.0, panel_local=2.0, body=6.5, body_w=13.4, pins=3.7)
# Omron D2F-01F: plunger at most 7.5 mm above the circuit.
SNOOZE = dict(x0=118.0, x1=176.0, y0=28.0, y1=46.0, h=6.0, sw_pcb=107.0, pcb_t=1.6)
SNOOZE["sw_top"] = SNOOZE["sw_pcb"] + SNOOZE["pcb_t"] + 7.5
STANDBY = dict(x=192.0, y=37.0, d=9.5, h=3.0)
# Board between the amp and the Luckfox, and the RP2040-Zero soldered under it: values of
# hw/bridge-board/README.md. x0 of the board, z0 and the place of its socket (J1) depend on the header
# of the amp: to be measured. top: parts above the board, low_top: under the screws of the Luckfox.
BRIDGE = dict(x0=171.5, x1=200.0, y0=60.0, y1=121.0, z0=61.1, pcb=1.6, top=6.0, low_top=3.8)
BRIDGE_SOCKET = dict(x0=172.0, x1=177.0, y0=61.0, y1=112.0)
RP2040 = dict(x0=181.5, x1=199.5, y0=61.2, y1=84.7, z0=57.47)
# Its USB-C faces the front. Largest right-angle plug of the USB Type-C specification; the plug in
# hand is to be measured.
USB_C = dict(w=9.0, z0=54.22, z=55.84)
USB_PLUG = dict(w=12.8, h=7.0, length=30.0)
# BH1750 board, docs/hardware/controls.md. The place of the sensor on it is to be measured.
# Long side along Y, between the material above the chamber and the knob; y0 keeps it off the drawer.
LIGHT_BOARD = dict(x=117.0, y=102.0, w=13.5, l=18.5, t=2.3, y0=91.0)
JACK = dict(x=192.0, z=24.0, d=10.9)
SWITCH = dict(x=168.0, z=24.0, d=16.0)
# Slots of the rear plate, from the first one.
VENTS = dict(x0=122.0, pitch=7.0, count=5, w=3.0, z0=42.0, z1=70.0)
PLATE_SCREWS = ((118, 8), (204, 8), (118, 112), (204, 112))  # (x, z)


def face_y(z, inner=False):
    return TAN * z + (E / COS if inner else 0.0)


def derived():
    d = {}
    d["ups_top"] = UPS["z0"] + UPS["pcb"] + UPS["holder"]
    d["amp_pcb"] = SHELF1["z1"] + AMP["spacer"]
    d["amp_top"] = d["amp_pcb"] + AMP["pcb"] + AMP["top"]
    d["lf_pcb"] = SHELF2["z1"] + LF["spacer"]
    d["lf_face"] = d["lf_pcb"] + LF["pcb"]
    d["lf_top"] = d["lf_pcb"] + LF["pcb"] + LF["top"]
    d["lf_bottom"] = d["lf_pcb"] - LF["under"]
    d["enc_mount"] = H - ENC["panel_local"]
    d["enc_low"] = d["enc_mount"] - ENC["body"] - ENC["pins"]
    d["knob_top"] = H + ENC["knob_gap"] + ENC["knob_h"]
    c = (face_y(SPK["z"]), SPK["z"])
    d["spk_face"] = c
    d["spk_rear"] = (c[0] + (SPK["depth"] - GASKET) * INWARD[0], c[1] + (SPK["depth"] - GASKET) * INWARD[1])
    d["pr_tip"] = D + GASKET + PR["flange_t"] - PR["depth"]
    return d
