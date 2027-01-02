"""Dimensions of enclosure A, in mm: the only copy, read by plan.py and by hw/cad.

Sources: docs/hardware/. Frame: X left to right seen from the front, Y front to back, Z up.
The origin is on the plane the speaker gasket sits on, tilted by 9°.
"""
import math

D = 125.0  # back of the drawer plate, before BLOCK moves it
E = 3.0
GAP = 1.0  # smallest clearance between two parts
TILT = math.radians(9)
SIN, COS, TAN = math.sin(TILT), math.cos(TILT), math.tan(TILT)
INWARD = (COS, -SIN)  # front panel normal, pointing inward

DIV_X = (109.0, 112.0)

# Xmax: Dayton RS100-4 datasheet.
SPK = dict(x=56.0, z=62.0, flange=98.0, flange_t=3.0, cut=77.2, basket=84.0,
           depth=50.0, magnet=70.0, magnet_l=23.0, xmax=4.0)
# EVA gasket under the flange of the speaker and of the radiator, 3 mm before compression. Its
# thickness once screwed is assumed: to be measured, it sets the ring and both sets of screws.
GASKET = 1.5
GASKET_FREE = 3.0
# Passive radiator depth measured from the front face of its flange, nut included.
PR = dict(x=56.0, z=60.0, flange=104.0, flange_t=3.0, cut=98.0, cone=83.0,
          depth=51.9, frame=20.0, nut=20.0, xmax=9.0, bolt=128.7, cone_t=2.0)
CHAMBER_DISPLACEMENT_L = 0.20  # RS100-4 envelope in its STEP file, upper bound

# thick and rim were measured by hand on the part: the whole screen, and the glass with its adhesive
# tape. The corners of the glass are square, seen on the part. mod_* is the module behind the glass.
# To be measured: glass, its side, from the vendor drawing alone, and mod_*, the size of the module and
# its offsets from the left and bottom edges of the glass, read on photos.
SCREEN = dict(x=159.5, z=62.0, glass=84.0, window=74.0, thick=3.34, rim=1.35,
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
# n1: back, on the flange of the speaker. inner: 1 mm around a surround of 79, see "Clearances read by plan.py" of
# docs/hardware/enclosure-a.md. flat: inner edge of the magnet holes, MAGNET_BOLT - MAGNET_HOLE["d"] of
# hw/cad/params.py, which imports this file; the magnets show through a thinner cover.
RING = dict(outer=104.0, inner=81.0, flat=86.8, proud=2.5, n1=-4.5)
MAGNET = dict(d=6.0, t=2.0)


def ring_section():
    """Profile of the ring: (radius, height in front of the seat of the speaker)."""
    outer, inner, back, front = RING["outer"] / 2, RING["inner"] / 2, -RING["n1"], RING["proud"] - FRONT
    bevel = RING["proud"] - 0.6
    return ((inner, back), (outer, back), (outer, front - bevel), (outer - bevel, front),
            (RING["flat"] / 2, front), (inner, front - 2.4))

# 3S module in hand, not the one of the Waveshare STEP file: board of 107.5 x 60 mm, 24 mm high with its
# cells and the parts under it, nothing on its last 7.3 mm, which go to the rear: measured on the part,
# 2026-12-27. cells: both ends of the cell holder from the front edge, the first one read on a photo of
# the part, 0.5 mm either way. plug: mated XH connector above the board, JST XH datasheet. pcb: assumed, to
# be measured.
UPS = dict(x0=125.0, x1=185.0, y0=19.2, y1=126.7, z0=7.0, pcb=1.6, holder=20.4, under=2.0,
           cells=(22.0, 100.2), plug=9.8)
# Acrylic plate supplied with the module, as wide and as long as its board on a photo, over the cells
# on nylon standoffs. t: its thickness; post, across: length and width across the flats of a standoff;
# head_k: height of the countersunk head of its screws, above the plate: its holes are plain. Measured
# by the human, 2026-12-29.
UPS_PLATE = dict(t=1.8, post=20.0, across=5.34, head_k=1.7)
SHELF1 = dict(z0=36.0, z1=39.0, y0=34.0, x0=112.0)
# AMP Pro: board, height of the capacitors and length of the header measured on the part
# (docs/hardware/audio.md). under: parts under it, the header apart; tall_x1: right end of the
# capacitors, 44 mm from the left edge. Both measured on the part, 2026-12-27.
AMP = dict(x0=123.0, x1=178.0, y0=53.0, y1=118.0, spacer=12.0, pcb=1.6, top=13.7, under=2.8,
           tall_x1=167.0)
# Its body stops 1.5 mm from the right edge, measured on the part, 2026-12-27; the pins may lean by
# 1.5 mm on each side. Along Y it is taken as centred: to be measured.
AMP_HEADER = dict(x0=170.0, x1=178.0, y0=59.0, y1=113.0, down=14.0)
SHELF2 = dict(z0=70.0, z1=73.0, y0=66.0, x0=140.0)
LF = dict(x0=145.0, x1=195.0, y0=70.0, y1=120.0, spacer=3.5, pcb=1.6, top=14.15, under=2.46,
          hole=2.5, fpc=4.1)
# Rear connectors in the Luckfox STEP file: X from the left edge of the board, Z above its upper face,
# out past its rear edge. They are only 0.88 mm apart.
LF_USB_A = dict(x0=19.7, x1=26.9, z1=14.15, out=1.65)
LF_RJ45 = dict(x0=27.78, x1=43.82, z1=13.4, out=1.77)
# Bourns PEC11R: the M7 bushing is only 5 mm long, hence the floor of its dish, 2 mm thick (hw/cad/params.py).
ENC = dict(knob=35.0, knob_h=16.3, knob_gap=1.0, body=6.5, body_w=13.4, pins=3.7)
# Board between the amp and the Luckfox, and the RP2040-Zero soldered under it: hw/bridge-board/README.md.
# Length 70, 22 mm past the right edge of the amp and 3 mm past each of its ends, measured on the part,
# 2026-12-27; the 3 mm add up to 71: the rear ones are kept, the front ones are 2 here. z0: to be measured.
# top: parts above the board, a capacitor lies there, its height is read on a photo; low_top: under the
# screws of the Luckfox; edge: strip along the left edge with nothing but joints, under edge_top.
BRIDGE = dict(x0=170.0, x1=200.0, y0=51.0, y1=121.0, z0=61.1, pcb=1.6, top=6.0, low_top=3.8, edge=3.0,
              edge_top=3.5)
BRIDGE_SOCKET = dict(x0=171.5, x1=176.5, y0=60.5, y1=111.5)
# Its USB-C faces the front. Place along Y read on a photo of the part, 2.5 mm either way.
RP2040 = dict(x0=179.0, x1=197.0, y0=90.7, y1=114.2, z0=57.47)
# Largest plug of the USB Type-C specification; the plug in hand is not larger, measured 2026-12-27.
USB_C = dict(w=9.0, z0=54.22, z=55.84)
USB_PLUG = dict(w=12.8, h=7.0, length=30.0)
# Header of the buttons on that board, pins up, and the housing of the wires on it: hw/bridge-board/README.md.
# x, y: its first pin, on the side of the USB cable, deduced from a photo of the board. joint: longest lead
# left under it, the USB plug passes there. Place and housing: to be measured.
BUTTON_HEADER = dict(x=183.73, y=56.79, pins=6, pitch=2.54, base=2.54, pin=6.1, joint=0.7)
BUTTON_PLUG = dict(w=15.24, t=5.0, h=14.2)
# BH1750 board, long side along Y, pins to the front, docs/hardware/controls.md. w, l, t (back of
# the board to the top of its tallest part), hole and gap (between the edges of the two holes):
# caliper, 2026-12-28. (u, v) and the ranges: from the pin edge and from the long edge next to VCC,
# read on photos, right within photo. chip: BH1750FVI datasheet, leads included, height last. The
# tallest part is taken to be the regulator; pcb and the height of cap (capacitor of the edge,
# outside the sanded strip of the slot) are assumed: to be measured.
LIGHT_BOARD = dict(x=117.0, y0=90.7, w=13.85, l=18.25, t=2.62, pcb=1.6, hole=2.9, gap=5.9,
                   holes_u=15.6, pins=5, pitch=2.54, pin=(1.2, 1.5), pin_d=1.0, pad=1.7,
                   chip_u=11.5, chip=(3.0, 1.6, 0.75), regulator=(3.5, 6.7, 2.8, 5.5),
                   cap=(3.6, 6.7, 0.15, 1.2, 0.9), photo=0.3)
# d: hole of the plate, measured on both parts, 2026-12-27; body: largest diameter behind the plate, over
# the length back, wires included; flange: largest diameter of what stands out behind the plate, over the
# length front. The nut of the switch, 14 across its flats, is taken across its corners. Its back and
# front are assumed: to be measured.
# Jack: flange and its thickness, what its metal ring stands out of it, length of the thread, flats: size of
# the thread between its two opposite flats, diameter and length of the smooth part behind, measured by the
# human, 2026-12-29. ring_d, the diameter of the metal, and back, from the flange to the end of the bend of
# the wires, are assumed: to be measured. d is taken for the thread too.
JACK = dict(x=193.0, z=24.0, d=8.0, flats=6.6, flange=10.25, flange_t=3.2, ring=1.11, ring_d=8.0,
            thread=7.86, smooth=(6.93, 2.0), back=28.0)
# Plug of the charger: diameter of its grip and length of its barrel, measured by the human, 2026-12-29.
# grip_l is assumed: to be measured.
CHARGER = dict(grip=9.18, barrel=10.25, grip_l=30.0)
SWITCH = dict(x=216.5, z=56.3, d=11.7, body=11.7, back=30.0, flange=16.2, front=5.0)
# In-line holder of the fuse of the amp, ESKA datasheet: two tubes of diameter d and, from collar[0] to
# collar[1], an oval collar taken round at its largest width.
FUSE_HOLDER = dict(d=9.0, length=57.0, collar_d=14.0, collar=(19.0, 38.0))
# Adhesive base of its cable tie, HellermannTyton datasheet: side and largest height; tie: the largest
# that goes through it.
TIE_BASE = dict(side=13.1, h=4.4, tie_w=2.7, tie_t=1.0)
# Wires of the amp: largest insulation the XH contact takes, JST datasheet; length: of the leads, as
# the shop gives it. Both to be measured.
AMP_WIRE = dict(d=1.9, length=300.0)
# Sleeve on the plus wire ahead of the fuse, datasheet: wall once shrunk.
AMP_SLEEVE = dict(wall=0.4)
# Stick-on foot, hw/vendor/README.md. The page of the shop gives 5 and 6 mm of height: the lower one
# is taken, the air that comes in under the plinth depends on it. To be measured on the part.
FOOT = dict(d=20.6, h=5.0)
# Slots of the rear plate, from the first one.
VENTS = dict(x0=129.0, pitch=7.0, count=5, w=3.0, z0=42.0, z1=70.0)

# --- drawer without a battery -------------------------------------------------------------------
# HiFiBerry Amp4, from its STEP file (hw/vendor/README.md), header at the same side as that of the AMP Pro.
# Coordinates of the boards; heights from the upper face of the board, under: below its lower face. Nothing is
# under the board but the tails and the socket, seen on the board on 2027-01-02.
# Not in the model, measured on the board on 2027-01-02: top of the two output coils, and parts, the highest part
# beside the header. Places of the coils scaled on the photo of the manufacturer (hw/vendor/README.md), to about 1 mm.
AMP4 = dict(x0=126.9, x1=182.9, y0=53.5, y1=118.5, pcb=1.4, post=11.0, hole=3.5, inset=3.5, out=1.71,
            terminals=dict(x0=128.01, x1=137.81, y0=60.81, y1=92.03, top=13.85),
            jack=dict(x0=125.19, x1=139.59, y0=91.65, y1=101.05, top=11.05),
            capacitor=dict(x0=141.1, x1=149.1, y0=97.47, y1=105.47, top=8.05),
            coil_front=dict(x0=141.0, x1=151.0, y0=64.0, y1=75.0, top=10.0),
            coil_rear=dict(x0=141.0, x1=151.0, y0=81.0, y1=92.0, top=10.0),
            parts=3.33,
            header=dict(x0=171.44, x1=176.52, y0=60.61, y1=111.41, top=8.59),
            pads=dict(x0=163.14, x1=168.22, y0=54.71, y1=59.79, top=8.59),
            socket=dict(x0=176.84, x1=181.94, y0=60.6, y1=111.42, down=7.26),
            tails=2.05)
# Its screw terminals along Y, from the front: x where the wire enters, y of each way, z of the wire above the
# board. Order of the ways and z read on the board on 2027-01-02.
AMP4_WAYS = dict(x=128.01, z=3.5, screw_x=133.0,
                 y={"R +": 63.72, "R -": 68.8, "L -": 73.88, "L +": 78.96, "minus": 84.04, "plus": 89.12})
# Lower tray, over the floor of the body: nothing of the battery module under it.
SHELF_MAINS = dict(z0=11.0, z1=14.0, y0=44.0, x0=123.0)
# Bridge board with its RP2040, parts upwards, plugged on the header of the Amp4 by the socket under it: z, its
# lower face above the upper face of the amp. Drawing of the board: hw/pcb/bridge. high: of every part
# over its upper face; plugs: x of each, mouth at plug_y; power: plug of its 5 V, in the second row; usb_c: edge,
# middle and axis over the board of the socket for a computer; buttons: BOOT and RUN. free: room to keep over the
# face of the amp; over: room of the wires of power above the front row, over the board; front: that of the others.
BRIDGE_MAINS = dict(x0=169.5, x1=200.0, y0=51.0, y1=113.0, z=11.04, pcb=1.6, high=3.2,
                    socket=dict(x0=171.5, x1=176.5, y0=60.35, y1=111.65), pin=dict(x=174.0, y=86.0),
                    plugs=dict(encoder=174.25, snooze=182.25, standby=188.75, usb=195.75), plug_y=53.0,
                    power=dict(x=184.0, y=66.0), usb_c=dict(x=200.0, y=72.0, z=1.58, play=3.0),
                    buttons=dict(x=195.8, y=(80.25, 86.0)), free=17.0, over=8.0, front=8.0)
# Same Sky PJ-005A, 5.5 x 2.1, datasheet (hw/vendor/README.md), at the same place as JACK. Diameter and length of
# the thread, in front of the flange, of the flange, of its washer and of its nut, this one across its corners.
# back: from the front of the flange to the longest end of the tags, all of it behind the flange; tag: from the axis
# to that of the pin, the other one in use is on the axis; depth: what it takes of the barrel of a plug.
JACK_MAINS = dict(x=JACK["x"], z=JACK["z"], thread=(7.94, 5.7), thread_tol=0.2, flange=(10.8, 2.5), washer=(10.9, 0.5),
                  nut=(10.8, 2.0), back=16.0, tag=3.8, depth=10.1)
# Mean Well GST36E12-P1J: length of its barrel. Its grip is not published: taken as that of CHARGER, to be measured.
SUPPLY = dict(CHARGER, barrel=11.0, barrel_tol=0.5)


def face_y(z):
    return TAN * z


def derived():
    d = {}
    d["ups_top"] = UPS["z0"] + UPS["pcb"] + UPS["holder"]
    # Underside of the plate over the cells: on its standoffs, or on the holder where this one is higher.
    d["cell_plate"] = max(d["ups_top"], UPS["z0"] + UPS["pcb"] + UPS_PLATE["post"])
    d["amp_pcb"] = SHELF1["z1"] + AMP["spacer"]
    d["amp_top"] = d["amp_pcb"] + AMP["pcb"] + AMP["top"]
    d["amp4_pcb"] = SHELF_MAINS["z1"] + AMP4["post"]
    d["amp4_face"] = d["amp4_pcb"] + AMP4["pcb"]
    d["mains_bridge"] = d["amp4_face"] + BRIDGE_MAINS["z"]
    d["lf_pcb"] = SHELF2["z1"] + LF["spacer"]
    d["lf_face"] = d["lf_pcb"] + LF["pcb"]
    d["lf_top"] = d["lf_pcb"] + LF["pcb"] + LF["top"]
    d["lf_bottom"] = d["lf_pcb"] - LF["under"]
    d["pr_tip"] = D + GASKET + PR["flange_t"] - PR["depth"]
    return d
