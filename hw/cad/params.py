"""Dimensions that only the printed parts need: fasteners, printing allowances, bosses, flexible
parts. The dimensions of the enclosure and of the bought parts are in hw/enclosure-a/dims.py.

"to be measured": no published value, taken on the safe side, listed in
docs/hardware/enclosure-a.md.
"""

import sys
from pathlib import Path

# python3 -I leaves the script's folder out of the path.
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "enclosure-a"))
import dims as d  # noqa: E402

# Bambu Lab H2D, 325 x 320 x 325 with one nozzle, 300 wide with two:
# https://bambulab.com/es/h2d/tech-specs, read on 2026-12-23.
BED = (300.0, 320.0, 325.0)
GAP = d.GAP
VOLUME_L, VOLUME_TOL = 1.12, 0.05  # docs/hardware/enclosure-a.md

# Printed holes come out smaller. To be confirmed on the test piece.
HOLE_ALLOWANCE = 0.2

# M3 x 5.7 heat-set insert: hole 4.0 mm and 1.6 mm of material around it on the RS PRO 204-0616
# page, blind depth of insert + 1 mm. The hole is not enlarged: the insert melts its way in.
# Sources: hw/vendor/README.md. To be confirmed on the test piece.
INSERT = dict(d=4.0, depth=6.7, wall=2.0)
BOSS = INSERT["d"] + 2 * INSERT["wall"] + 0.6

M3 = 3.4  # ISO 273, medium fit
M3_HEAD = 6.8  # ISO 10642 countersunk head, 6.72 at most
# Thread pitch 0.5: five threads. A choice of the project, no source gives a minimum.
MIN_THREAD = 2.5
M25 = 2.9  # ISO 273, medium fit
M25_HEAD = 5.2  # DIN 965 countersunk head, 4.7 at most

# --- rear cap -----------------------------------------------------------------------------------
CAP_T = 2.5
# Holes behind the radiator: 283 of them, 16 cm2 in all.
GRILLE = dict(r=47.0, pitch=5.2, centre=3.8, fall=2.2, power=1.6)
# Recess of the connectors, open to the rear so that they are reached with the cap on.
NICHE = dict(x0=126.0, x1=201.0, z0=14.0 + d.BLOCK[1], z1=108.0 + d.BLOCK[1], r=10.0, t=1.5)
MAGNET_SEAT = dict(d=d.MAGNET["d"] + 0.2, depth=d.MAGNET["t"] + 0.1)
# Four pegs under the cap, a magnet at the end of each and one facing it: they centre it and hold it.
# end: left between peg and seat, so that the cap rests on its edge.
CAP_PEG = dict(d=9.0, play=0.3, end=0.3, rim=2.0, socket=2.5, wall=1.0)
CAP_PEGS = dict(body=((-4.4, 24.0), (-4.4, 96.0)), drawer=((214.0, 38.0), (214.0, 78.0)))  # (x, z)

# --- plinth and air inlet -----------------------------------------------------------------------
PLINTH = dict(x0=40.0, x1=176.0, y0=14.0, y1=124.0, h=4.0, r=25.0)
PLINTH_SCREWS = ((64.0, 30.0), (64.0, 104.0), (166.0, 30.0), (166.0, 104.0))  # (x, y)
INLET = dict(x0=121.0, pitch=7.0, count=5, w=3.0, y0=40.0, y1=96.0)  # slots of the floor
PLINTH_AIR = dict(x0=117.0, x1=157.0, y0=38.0, y1=98.0)
# Beside the screws, so that the plinth comes off with its feet on. The left ones are under the speaker,
# the heaviest part.
FEET = ((52.0, 39.0), (52.0, 95.0), (152.0, 25.4), (152.0, 112.6))  # (x, y)

# --- light sensor -------------------------------------------------------------------------------
# Grooves holding the two long edges of the board. w, h: width and height of the slot; y0: its front
# stop. The slot is lower than the board of dims.py: bodies are already printed with it.
LIGHT_SEAT = dict(w=14.1, h=2.6, y0=90.7, y1=109.5, play=0.3, lip=1.5, lip_t=1.5, wall=2.0)
# Sanded by hand in the printed body, over the path of the regulator of the board, from y0 to the
# rear: it is never in the exported part. room: least height left over the board after it.
LIGHT_RELIEF = dict(x0=117.7, x1=121.7, y0=93.7, depth=0.2, room=0.1)
# Clear tape over the chip, tesafilm 57315: docs/hardware/bom.md.
LIGHT_TAPE = 0.055

# --- body --------------------------------------------------------------------------------------
SPK_BOLT, SPK_SCREWS = 90.0, 6  # Dayton RS100-4 datasheet
SPK_BOSS_N = 8.0  # end of the bosses inside the chamber
# ISO lengths. Whatever the compression of the gasket within its range, the screws hold in the insert
# and do not reach the bottom of its hole.
SPK_SCREW, PR_SCREW = 10.0, 10.0
SCREW_LENGTH_TOL = 0.29  # either way, on 10 mm: pages in hw/vendor/README.md
# Parts between the flange of the speaker and the heads of its screws, from the flange outwards, as
# dict(d, t). None: the pockets of the ring have no room for a washer.
UNDER_HEAD = ()
UNDER_HEAD_T = sum(p["t"] for p in UNDER_HEAD)
# Pressed further, the flange sinks below the wall around it: the ring then rests on that wall, off the
# flange, and the screws come near the bottom of their holes.
SPK_GASKET_RANGE = (-(d.FRONT + d.FACE["t"]) - d.SPK["flange_t"], d.GASKET_FREE)
PR_GASKET_RANGE = (0.0, d.GASKET_FREE)
SPK_CUT, SPK_FLANGE = d.SPK["cut"] + 1.0, d.SPK["flange"] + 2.0  # openings of the body
WIRE_HOLE = dict(y=60.0, z=56.0, d=5.0)  # both speaker wires, sealed after assembly
BACK_SEAT = 1.5  # depth, in the outer wall, of the seat of the chamber back
BACK_SEAT_X = 110.5  # it ends in the middle of the partition

# --- face, screen and clamp --------------------------------------------------------------------
# The glass lies in the pocket on its own adhesive tape, never proud of the face: seven layers of
# 0.2, 0.05 more than the glass and the tape. glass_gap to be set on the test piece.
POCKET = 1.4
GLASS_GAP = 0.3
LIP_T = 1.0  # face in front of the module and of the fold of the flexes
MODULE_GAP = dict(face=0.6, body=1.5)
# Room for the fold of the flexes under the glass. How far they stand out is to be measured: this
# holds a half circle for an adapter 6 mm behind the glass, more than TAIL["fold"].
FOLD_ROOM = 5.5
# Holes to push the glass out from behind, through the wall of the body and the face.
PUSH = dict(s=30.0, body=3.2, face=2.2)
# Window of the body behind the module: below the glass for the flexes, above the module.
WINDOW_LOW, WINDOW_TOP = 6.0, 1.6
# The clamp presses the module forwards through a strip of foam and its screws hold the face.
# ISO 4762 M3 x 8 through the clamp and the wall, tapping in the face: 2 mm of thread.
CLAMP = dict(t=3.0, screw_x=30.0, screw_low=10.8, screw_top=6.6, head_d=5.5, head_k=3.0, tap=2.5, bite=2.5)
# Frame of the clamp: edges inside those of the module, sides, bars below and above the glass.
CLAMP_X = (0.8, 0.6)
CLAMP_SIDES = (12.0, 5.7)
CLAMP_LOW, CLAMP_TOP = (15.8, 5.8), (1.6, 11.6)
# Free strips of the back of the module, from its left edge, read on photos: to be measured.
CLAMP_PADS = ((1.2, 12.4), (70.5, 75.4))
CLAMP_PAD_END = (2.0, 1.0)
FOAM_T = 1.0
PAD_H = 2.8  # pads of the clamp in front of its plate, to be set on the test piece
# Crush of the foam: none, and the module is not held; 0.2, and the tape alone resists the push on
# the glass.
SQUEEZE = d.FRONT + d.SCREEN["thick"] + FOAM_T - (d.FRONT_ROOM - PAD_H)
if not 0.0 < SQUEEZE < 0.2:
    raise ValueError(f"foam behind the screen crushed by {SQUEEZE:.2f} mm, out of 0 to 0.2")

# --- ring --------------------------------------------------------------------------------------
RING_GAP = 0.4  # around it, in the face: it comes off by hand
RING_HEAD = dict(d=7.0, bolt=90.8, n0=-6.45)  # pockets for the heads of the speaker screws
# Least room around the heads: the ring must rest on the flange, not on them. Not GAP: the largest
# head leaves 0.25 mm on the side of its pocket and 0.30 mm above. The pocket has no print
# allowance, so the printed one can be tighter.
HEAD_PLAY = 0.2
MAGNET_BOLT = 93.0  # as far out as the ring allows, still over the heads
MAGNET_HOLE = dict(d=d.MAGNET["d"] + 0.2, n0=-8.5)

# --- openings on top ---------------------------------------------------------------------------
# (x, y) of their axes; the surface is curved there, so their heights follow from the hull.
TOP_ROOF = 3.0  # thickness of the material around them, under the lowest point of the surface
PAD = dict(x=148.0, y=52.0, half_l=23.0, half_w=12.0, rim=4.0)
KNOB = dict(x=148.0, y=102.0, dish=6.0, gap=2.0, flare=0.5, land=46.0, panel=2.0)
DISH_PROBE = 2.5  # the dish is measured from the surface this far outside its floor
STANDBY = dict(x=179.0, y=102.0, land=19.0, hole=12.0)
LIGHT = dict(x=117.0, y=102.0, d=3.5)

# --- screen ribbon ------------------------------------------------------------------------------
# 40 wires, 0.5 mm apart, 200 mm long: docs/hardware/cpu-display.md. Width, thickness, smallest bend
# radius, height of the 45 degree fold and length inside each connector (plug) are to be measured,
# these are upper bounds.
RIBBON = dict(w=21.0, t=0.5, length=200.0, bend=3.0, fold=2.0, plug=4.0)
# Drawer pulled by this much to plug the ribbon: most of its connector is then behind the body.
RIBBON_OUT = 56.0
# With the drawer home, what is left of the ribbon hangs in a loop between the screen and the amp.
RIBBON_LOOP = dict(y0=20.0, y1=38.0)
RIBBON_END = 2.0  # length of the ribbon next to a connector that may be closer than GAP to it

# --- chamber back and drawer -------------------------------------------------------------------
BACK_GAP = 0.2  # play around the chamber back and the drawer plate
FLANK = 1.1  # an inset of the hull is taken along X and Z: its slanted flanks are up to 8 % closer
# Centres (x, z) of the screws of the chamber back, in the thick margins of the body. None along the
# divider: the bead of sealant holds it there.
BACK_SCREWS = ((-4.5, 44.0), (-4.5, 78.0), (30.0, 122.5), (98.0, 122.5), (30.0, -2.5), (98.0, -2.5))
PR_HOLE = 7.5  # depth of the holes of the radiator inserts, for the longest reach of the screw
DRAWER_SCREWS = ((118.0, 5.0), (118.0, 104.0), (213.0, 20.0), (213.0, 102.0))  # (x, z)
# Holes Ø2.9 of the UPS module: 52 mm between centres across, 102 mm between their outer edges along the
# board, measured on the part, 2026-12-27. Taken as centred on the board: to be measured.
UPS_HOLES = (52.0, 99.1)
# Two screws from below hold its front, in the nylon standoffs of its plate. Behind, the rear plate goes
# too far down for a driver: the board and the plate of the cells go through one slit each. left, right:
# width of the rails, from the edges of the board, between its parts; the right one starts behind the pins
# of the 2 x 4 connector.
# pad, pad_out, pad_top: front seats, from the edges of the board inwards, outwards, and their depth, their
# rear face at 45 degrees for the print. slot: half length of the holes, for 98 to 100 mm between those of
# the module. open: opening of the floor from the edges.
UPS_RAILS = dict(left=4.0, right=6.0, right_y=18.5, pad=10.0, pad_out=1.0, pad_top=9.0, slot=0.6, open=12.0)
UPS_SLOT = dict(play=0.4)
# Floor under the rails. lead: how far it and the seats go in front of the board, round the screws: more
# would touch the heads of the screen clamp.
UPS_TRAY = dict(z0=-1.0, x0=124.0, rim=12.0, lead=0.6)
# Parts under and above the board: x0, x1, y0, y1 from its front left corner, then the height above the
# board. Read on photos of the part, 0.5 mm either way.
UPS_UNDER = ((13.0, 48.0, 4.0, 9.0), (5.0, 53.0, 12.5, 98.5), (50.0, 58.1, 13.5, 17.5))
UPS_ABOVE = ((10.0, 52.0, 3.0, 9.0, d.UPS["plug"]), (0.0, 60.0, 10.0, 22.0, d.UPS["plug"]),
             (50.0, 59.0, 13.0, 18.0, 17.0))
# Thickness left under the board by the bore of the head: thin, so that a screw of 8 to 10 mm goes far enough
# into its standoff. The supplied nylon ones, cut to 10 mm, are 2.8 mm over the thread. A bought M3 may be
# 2.98 mm: it may not go through the holes of the board.
UPS_SCREW = dict(seat=2.0)
# The plate rests on the standoffs or on the holder of the cells, whichever is higher: the second would be
# by 0.4 mm. Its slit takes both. play: on each side. cap: around its rear edge, in the notch of the rear
# cap; wider than GAP, for the plate, the drawer and the cap each bring their own error there.
CELL_PLATE = dict(low=d.UPS["z0"] + d.UPS["pcb"] + d.UPS_PLATE["post"], high=d.derived()["cell_plate"],
                  play=0.2, cap=1.5)
CELL_SLOT = (CELL_PLATE["low"] - CELL_PLATE["play"], CELL_PLATE["high"] + d.UPS_PLATE["t"] + CELL_PLATE["play"])
# Fuse of the amp, in the bay on the right of the UPS module, along Y: x of its axis, y0 its front
# end, tie_y its cable tie, on the rear tube: the front half pulls out through the open front of the bay.
AMP_FUSE = dict(x=193.05, y0=26.0, tie_y=77.0)
# Two slots of the floor for a second tie, round the same tube, in front of the glued base. x0, x1: on
# each side of the axis; w: along Y; groove: depth of the way of the tie under the floor, which slides on
# the body.
FUSE_SLOTS = dict(y=67.3, x0=4.3, x1=6.4, w=3.2, groove=2.0)
# Wires of the amp. bat: x of the BAT connector, read on photos of the module; plus, minus: x of each
# along the left wall; end: rear end of the terminal of the amp, measured on the part, 2026-12-27.
AMP_WIRES = dict(bat=150.5, behind=29.4, under=22.0, over=33.2, plus=117.2, minus=119.8, end=94.0,
                 bend=3.0, strip=10.0)
# Four holes Ø2.75, 3.4 mm from the two edges of each corner, measured on the part, 2026-12-27.
AMP_HOLE = dict(d=2.75, inset=3.4)
# The front right hole is over the opening of the header: the board rests on the three others. rear, by
# its screw on a support of the drawer; front, on a loose spacer that slides in with it; seat, under a
# lip of the drawer: no driver reaches this one.
AMP_PRO_HOLES = dict(rear=(d.AMP["x0"] + AMP_HOLE["inset"], d.AMP["y1"] - AMP_HOLE["inset"]),
                     front=(d.AMP["x0"] + AMP_HOLE["inset"], d.AMP["y0"] + AMP_HOLE["inset"]),
                     seat=(d.AMP["x1"] - AMP_HOLE["inset"], d.AMP["y1"] - AMP_HOLE["inset"]))
# neck: what touches the board, over the height neck_h; free: square round a hole taken as clear of
# parts on both faces of the board, to be measured. foot: diameter of the loose spacer below its neck.
AMP_REST = dict(neck=5.0, neck_h=4.0, free=7.0, foot=8.0, post=7.6)
AMP_LIP = dict(play=0.4, t=3.0, bite=3.0, chamfer=1.0)
# M2.5 × 20: ISO 4762 head, ISO 4032 nut across flats. slot, groove: where the nut cannot turn, behind
# the support and under the tray.
AMP_SCREW = dict(d=2.5, length=20.0, head_d=4.5, head_k=2.5, nut=5.0, nut_h=2.0)
AMP_NUT = dict(w=5.2, slot_z=43.0, slot_h=2.2, groove=1.8)
WIRING_HOLES = []  # (x, y, diameter), to be measured
VENTS_HIGH = dict(x0=131.0, pitch=7.0, count=10, w=3.0, z0=97.0, z1=106.0)  # above the Luckfox
LF_HOLE_INSET = d.LF["hole"]  # Luckfox STEP file: 4 holes Ø2.7, 45 mm apart
LF_STANDOFF = 5.2
LF_HOLE_D = 2.7  # Luckfox STEP file
# M2.5 × 14, same head and nut as those of the amp. Fitted from below before the amp, head under the
# upper tray, nut on the board. The fourth hole stays empty: a head there would stop the capacitor of
# the bridge board, which slides under it with the amp.
LF_SCREW = dict(AMP_SCREW, length=14.0)
LF_HOLES = {
    "rear-left": (d.LF["x0"] + LF_HOLE_INSET, d.LF["y1"] - LF_HOLE_INSET),
    "rear-right": (d.LF["x1"] - LF_HOLE_INSET, d.LF["y1"] - LF_HOLE_INSET),
    "front-left": (d.LF["x0"] + LF_HOLE_INSET, d.LF["y0"] + LF_HOLE_INSET),
}
LF_EMPTY_HOLE = (d.LF["x1"] - LF_HOLE_INSET, d.LF["y0"] + LF_HOLE_INSET)
# Luckfox STEP file: from the axis of each hole to the nearest part above the board. Front left, a nut
# may not turn: to be tried on the board, else a screw from above in a nut glued under the tray.
LF_NUT_ROOM = {"rear-left": 3.37, "rear-right": 3.45, "front-left": 2.63}
LF_NUT_TIGHT = "front-left"
LF_REAR_PARTS = 44.3  # Luckfox STEP file: rear end of the parts under the board, before the holes
# Luckfox STEP file: tails of the pin headers behind the front holes. From the front edge of the
# board, from its nearest side edge for the inner header, and down from its underside.
LF_TAILS = dict(outer_y=5.69, inner=(5.58, 5.21), down=1.4)
# Luckfox STEP file: free width from the side edges, around the front holes under the header tails
# and around the rear holes behind LF_REAR_PARTS.
LF_FREE = dict(front=9.2, rear=6.2)
# Luckfox STEP file: up to this distance from the front edge, nothing on the board is higher than the
# pin headers and the JST socket. The RJ45, behind, sets the height of the whole board. Heights of
# the board parts are above its upper face.
LF_LOW = dict(y=27.0, top=8.5)
# Luckfox STEP file: 40-pin connector of the screen, centre from the left and front edges.
# Its section shows a slot open upwards: entry from the top, to be confirmed on the board.
LF_FPC = dict(x=41.2, y=13.0, w=3.5, top=d.LF["fpc"])
DRAWER_WALL_Z0 = 14.0
# The flange of the jack sits in a pocket of the plate, behind a lip that takes the pull of the plug on its
# hole. pocket: play round the flange; axial: along it. A push takes the plays of the jack and of its key: the
# metal ring then ends below the rear face and the grip of the plug bears on the plastic. loss: what the plug
# may lose of its 10.25 mm by it, assumed, not yet checked on the parts.
JACK_SEAT = dict(lip=1.0, hole=8.4, pocket=0.4, axial=0.2, loss=0.5)
# Key across the back of the flange, in a groove open to the UPS module: it takes the push, and its two
# prongs lie along the flats of the thread. x0, x1: its ends; t: along Y; wide, narrow: half heights behind
# and in front, a 45 degree slope between them; flat: play on each flat, and round the thread at the end of
# the slot; nick: for the tip of a driver, to pull it out. lip, z0: thickness of the lips of the housing at
# their edge and its underside.
JACK_KEY = dict(x0=186.0, x1=200.0, t=3.4, wide=8.0, narrow=6.0, flat=0.15, play=0.2, nick=1.2, lip=0.8,
                z0=13.4)
# Opening of the right wall for the cable of the switch: its connector, to be measured, goes through.
SWITCH_CABLE = dict(y0=70.0, y1=86.0, z0=16.0, z1=30.0)
# Side walls of the drawer. The left one stays under the hole of the speaker wires, the right one
# is lower at the front, behind the tilted screen.
DRAWER_LEFT = dict(x0=113.0, x1=116.0, z1=50.0)
DRAWER_RIGHT = dict(x0=203.0, x1=206.0, z1=106.0, front_z=50.0)
TRAY_RIB = 6.0
# Only the RJ45 of the Luckfox opens at the rear. Its USB-A, soldered from below to the bridge board,
# stays behind the plate, thinned by a pocket: the connector ends too close to it.
RJ45_HOLE = dict(x0=d.LF_RJ45["x0"] - d.GAP, x1=d.LF_RJ45["x1"] + d.GAP, z1=d.LF_RJ45["z1"] + d.GAP)
USB_A_POCKET = dict(x0=d.LF_USB_A["x0"] - d.GAP, x1=d.LF_USB_A["x1"] + d.GAP, z1=d.LF_USB_A["z1"] + d.GAP,
                    depth=0.8)
# Luckfox STEP file: the four signal tails of the USB-A under the board. X from its left edge, Y from
# its front edge.
LF_USB_TAILS = dict(x=23.3, y0=33.35, y1=39.77)
# USB cable cut at one end, coordinates of the boards. x, z: its centre in the slot of the upper tray.
# Diameter and tightest bend (at the centre) assumed, to be measured on the cable.
USB_CABLE = dict(d=4.5, bend=5.0, x=167.5, z=70.5)
# Open at the front: the cable, already soldered, comes down with the Luckfox.
USB_SLOT = dict(x0=164.0, x1=171.0, y1=112.5)
USB_JOINTS = dict(y0=100.0, y1=111.0)
# Eyelet at the end of the upper tray, beside the slot. w, t: largest cable tie, whose loop takes the
# cable and the strip between the hole and the slot.
USB_TIE = dict(x0=155.5, y0=58.0, hole=(158.5, 161.0, 61.0, 65.0), w=2.5, t=1.3)

# Wires of the buttons, coordinates of the enclosure. d: insulation, assumed, to be measured. x0 to z1: room
# kept for them and their slack over the Luckfox, drawer home, under the screws of the snooze board. length:
# of the longest wire as cut; out: drawer pulled by this much to plug them.
BUTTON_WIRES = dict(d=1.5, bend=8.0, x0=184.0, x1=200.0, y0=60.0, y1=108.0, z0=96.0, z1=108.5,
                    length=250.0, out=112.0)

# Wires of the light sensor, coordinates of the enclosure. x0 to z1: room of their slack and of
# their plug, in two halves on the line, drawer home. d: insulation, assumed. drop: height at which
# they turn to the right. length: of the lead of the sensor; free: left loose once home; out: drawer
# pulled by this much to plug them.
LIGHT_WIRES = dict(d=1.5, bend=6.0, x0=122.0, x1=183.0, y0=76.0, y1=94.0, z0=97.0, z1=112.0,
                   drop=104.5, length=150.0, free=60.0, out=56.0)
# Wire soldered between the pads of ADDR and GND on the chip side of the light sensor board, behind the
# joints of SCL and SDA. d: largest height over the bare board, wire and joints. u: its axis from the pin
# edge; `on`: ranks of the pins it joins, VCC being 0.
LIGHT_ADDR = dict(d=0.8, u=2.65, on=(1, 4))
# Its two halves along X, in this room. w: across the four contacts; the housings are those of
# BUTTON_PLUG.
LIGHT_PLUG = dict(x=166.0, y=85.0, z=99.5, w=10.16, t=2.54)
# Housing of five contacts on the Luckfox header, coordinates of the boards: 3V3, SCL, SDA, an empty
# place, GND. x, y: its first pin, from the Luckfox STEP file (hw/vendor/README.md); order of the
# pins from the pinout of the Luckfox wiki. base and h: those of BUTTON_HEADER and BUTTON_PLUG, to
# be measured. bend: room of its wires, assumed, to be measured; they leave to the left up to x0.
LF_I2C = dict(x=193.5, y=77.0, pins=5, pitch=2.54, base=2.54, h=14.2, bend=3.6, x0=183.0)

# --- drawer without a battery -------------------------------------------------------------------
# Coordinates of the boards. Four screws from above hold the amp, each in a nut sunk under the lower tray.
# M3: the heads would fall into its holes Ø3.5 with less.
AMP4_HOLES = {f"{row}-{side}": (x, y)
              for row, y in (("front", d.AMP4["y0"] + d.AMP4["inset"]), ("rear", d.AMP4["y1"] - d.AMP4["inset"]))
              for side, x in (("left", d.AMP4["x0"] + d.AMP4["inset"]), ("right", d.AMP4["x1"] - d.AMP4["inset"]))}
# ISO 4762 M3 x 16, ISO 4032 nut. seat: depth of the pocket under the tray; play: across its flats. A drop of
# glue keeps the nut there. access: hole of the upper tray over the rear right head.
AMP4_SCREW = dict(d=3.0, length=16.0, head_d=5.5, head_k=3.0, nut=5.5, nut_h=2.4, seat=2.2, play=0.2, access=8.0)
# What the board rests on. half: along X; out, inner: from the axis of the hole to the edge of the board and to the
# parts behind it. The front right one is loose: printed with the drawer, it would hang over nothing. rim: what
# keeps it in place on the tray.
AMP4_POST = dict(half=3.0, out=3.0, inner=2.55, rim=dict(t=1.2, h=1.0, play=0.2))
# Slots of the lower tray, for the cable ties of the supply wires.
MAINS_SLOTS = dict(x0=138.0, pitch=9.0, count=3, w=6.0, y0=62.0, y1=108.0)
# Ribs under the lower tray, from the plate forwards. x: their left faces.
MAINS_KEELS = dict(x=(134.5, 165.0), t=3.0, z0=3.0, y0=62.0)
# Right wall: y and z of its outline, in front of the plate, and its window: a USB-C plug goes into the bridge
# board through its front part, a finger to BOOT and RUN above its rear part. flat: z of its front side, a
# short bridge in the print.
MAINS_WALL = ((44.0, 11.0), (44.0, 50.0), (66.0, 72.0), (66.0, 106.0))
MAINS_WINDOW = dict(y0=61.0, y1=100.0, z0=35.0, z1=62.0, flat=(36.5, 45.5))
# Screws of the Luckfox from above, nuts sunk under the upper tray: the amp may stay in place.
LF_SCREW_MAINS = dict(LF_SCREW, length=10.0, seat=2.1, play=0.2)
# Seat of JACK_MAINS, in the plate. lip: what its nut holds, thinner than the plate for the shortest thread to
# take the whole nut; hole: for the thread; pocket: for the widest flange, 0.3 over the nominal one.
JACK_SEAT_MAINS = dict(lip=2.4, hole=8.2, pocket=11.3)
# Housing of three contacts on the other column of the Luckfox header: 5 V, 5 V, GND. Same base, height and
# room of its wires as LF_I2C; they leave to the left above those of the sensor.
LF_POWER = dict(LF_I2C, x=d.LF["x0"] + 45.96, pins=3)
# Room kept free for a 5 V converter, or for a PoE module, under the upper tray.
SPARE_ROOM = dict(x0=141.0, x1=201.0, y0=80.0, y1=105.0, z0=49.0, z1=65.0)
# Wires of the boards, coordinates of the boards. thin: bundles of 2, 4 and 5 to 7 wires AWG 28, insulation of 1 mm
# assumed, to be measured. They leave the plugs of the bridge board forwards, go to the right and up at y, each at
# its x; those of the 5 V come forwards as a ribbon of 6 over the plugs of the front row, and go up at rise.
# over: height at which they go back over the Luckfox; usb: height of those of the USB under the upper tray, and y
# at which they turn.
# supply: y of the two 12 V wires on the lower tray, x and height of their way over its rib.
MAINS_WIRES = dict(thin={2: 2.0, 4: 2.4, 5: 2.7, 6: 3.0, 7: 3.0}, bend=2.0, y=48.5, buttons=188.95, power=192.1,
                   ribbon=dict(w=6.0, t=1.2), rise=58.0, above=45.2, over=96.45, usb=dict(x=195.75, z=67.2, y=74.0),
                   supply=dict(y=(84.04, 89.12), x=119.5, z=22.2, bend=3.0))

# --- under the top -------------------------------------------------------------------------------
ENC_BODY = (12.5, d.ENC["body_w"])  # Bourns PEC11R datasheet
ENC_FIT = 0.5
ENC_HOLE = 7.5
ENC_FRAME = dict(h=1.0, wall=2.0)  # on three sides of its body: it cannot turn with the knob
STRIP_T = 1.6  # board of both circuits, ordered or cut from strip board
# Under them: terminals of both switches, 3.5 +0.4 in the Omron datasheets, through a board at the thin end
# of its tolerance, 1.6 -10 %. Wires and pins soldered by hand are cut to 2.
PIN_TAIL = 2.5
# Wires soldered on both circuits, holes of hw/pcb/buttons.pretty/Wires_2x_Relief: each comes from below through a
# relief hole, loops over the board and goes down into its pad, soldered below. d: insulation, AWG 26 in UL1007, the
# largest that passes in relief, https://www.remingtonindustries.com/content/UL1007%20Hook%20Up%20Wire%20Data%20Sheet.pdf;
# pad, tail: joint under the board. loop, above the board, and drop, kept free under it, are taken, to be measured.
CIRCUIT_WIRES = dict(d=1.3, relief=1.5, pad=2.4, tail=2.0, loop=3.0, drop=8.0)

# Omron D2F-01F, https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf. op: height of the
# plunger above the board when the contact switches, 5.5 above the mounting holes, themselves
# 1.5 above the terminal face; ot: travel left after that; pt: travel before it; md: travel back
# to the release; dx: plunger to centre of the body.
D2F = dict(body=(12.8, 5.8, 6.5), plunger=(1.2, 2.9), dx=1.95, op=7.0, op_tol=0.3, pt=0.5, ot=0.25, md=0.12,
           force=0.74)

# Snooze pad. Its base is flat, all of it lies on the bed: block, leaves, tabs. Heights above the
# board of the switches: rest, then stop. The leaves and tabs are to be confirmed on a test piece.
TOUCH = dict(
    play=0.5, hollow=1.0,  # around the visible part, and depth of its hollow: form of the study
    half_x=25.5, half_y=14.5, corner=2.0, relief=0.7,  # block under the roof
    anchor=(30.5, 17.5),  # from the centre of the pad to its four screws
    stop=6.4, post=8.2,  # above the board: where the pad lands, and underside of its anchors
    leaf_t=0.8, leaf_w=4.0, lug=8.0,
    tab_t=0.8, tab_w=4.0, tab_len=22.0, tab_side=1.9, tab_room=1.0,
    plungers=(-12.0, 12.0),  # from the centre of the pad, along X
)
TOUCH_FRAME = dict(x0=113.0, x1=183.0, y0=29.0, y1=75.0, corner=3.0, window=(26.0, 9.0))  # the board too
# Its wires, from the centre of the board, as placed in hw/pcb/snooze: relief hole, then pad. In the window of the
# stop, which covers the rest of the upper face.
SNOOZE_WIRES = (((18.3, 1.75), (22.3, 1.75)), ((18.3, -1.75), (22.3, -1.75)))
TOUCH_SCREW = 16.0  # M3 ISO 4762, from under the board to the inserts of the roof

# Standby button. Omron B3F-4055, https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf.
# Above the board: case_h, the case with its shoulder, and top, the plunger at rest. plunger: side of
# its square head; pins: over the terminals. pretravel: the largest one.
B3F = dict(side=12.0, pins=13.8, case_h=4.3, plunger=3.8, top=7.3, pretravel=0.5)
# Printed cap, flush with the lowest edge of its hole and kept in by a flange under the roof.
STANDBY_CAP = dict(
    play=0.5,  # around it, wherever it stands in its hole
    lift=0.5,  # flange to roof at rest: the 0.2 of the switch and that of the print never load it
    flange=1.2, lap=1.5,  # thickness, and what stands past the edge of the hole
    hollow=0.5, chamfer=0.4,
    travel=1.0,  # total travel of the switch, not published: taken past the pretravel, to be measured
)
STANDBY_BOARD = dict(x0=165.0, x1=199.0, y0=85.0, y1=109.0, screws=((170.4, 89.9), (192.4, 104.0)))
# Its wires, from the front left corner of the board, as placed in hw/pcb/standby: relief hole, then pad.
STANDBY_WIRES = (((25.0, 7.1), (21.0, 7.1)), ((25.0, 3.6), (21.0, 3.6)))
STANDBY_SCREW = 6.0
M3_CAP = dict(d=5.5, h=3.0)  # head of ISO 4762 M3
