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

BED = 256.0
GAP = 1.0  # smallest clearance between two parts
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
M25 = 2.9  # ISO 273, medium fit
M25_HEAD = 5.7  # ISO 10642 countersunk head, 5.6 at most

# --- front shell -----------------------------------------------------------------------------
SPK_BOLT, SPK_SCREWS = 90.0, 6  # Dayton RS100-4 datasheet
SPK_BOSS_N = 8.0  # end of the bosses, from the outside face
WIRE_HOLE = dict(y=60.0, z=56.0, d=5.0)  # both speaker wires, sealed after assembly
# (x, y) of the M3 screws of the top, clear of the bar, the knob and the standby cap.
TOP_SCREWS = [(8.0, 27.0), (104.0, 27.0), (8.0, 108.0), (117.0, 108.0), (202.0, 108.0), (202.0, 52.0)]
TOP_BLOCK_H = 10.0

# The screen sits between ribs; the frame holds it from behind through a foam strip. The thickness of
# the screen is to be measured: the foam takes up the difference, so its own thickness follows it.
SCREEN_FIT = 0.5
SCREEN_RIB = 1.6
FRAME = dict(t=3.0, overlap=3.0, foam=1.0, rim=2.0, boss_s=48.0, boss_n=9.0, top_x=(124.0, 187.0), low_x=(124.0, 195.0))
LIGHT_WINDOW = 5.0  # position of the chip on the GY-302 module: to be measured

# --- screen ribbon ------------------------------------------------------------------------------
# 40 wires, 0.5 mm apart, 150 mm long: docs/hardware/cpu-display.md. Width, thickness, smallest bend
# radius and height of the 45 degree fold are to be measured, these are upper bounds.
RIBBON = dict(w=21.0, t=0.5, length=150.0, bend=3.0, fold=2.0)
RIBBON_END = 2.0  # length of the ribbon next to a connector that may be closer than GAP to it

# --- grille ----------------------------------------------------------------------------------
# Dayton RS100-4 datasheet. The rest position of the cone and surround is to be measured: they are
# taken level with the front of the flange.
SPK_XMAX = 4.0
# The gap is from the front of the flange: excursion plus GAP. The spine ties the bars together,
# which are too supple on their own over the diameter. A peg is narrower than the ring: as wide, it
# would be tangent to both its faces and the mesh would not close.
GRILLE = dict(gap=SPK_XMAX + GAP, face=2.0, ring_in=100.0, ring_out=106.0, slot=4.0, bar=2.4, spine=2.4,
              peg=2.8, peg_len=5.0, peg_fit=0.2, peg_angles=(30, 150, 210, 330))

# --- chamber back and drawer -------------------------------------------------------------------
BACK_GAP = 0.2  # each side of the seam between the two back plates
UPS_POCKET = 1.0  # the pins under the UPS module reach the floor without it
# Hole spacing of the UPS module: Waveshare CAD. Centred on the board, for M3 screws: both to be
# measured.
UPS_HOLES = (46.0, 86.0)
UPS_RAIL_W = 9.0  # a countersunk M3 head fits in its underside
UPS_RAIL_LIFT = 0.2  # above the pocket floor, on which the rails slide
# Amp4 STEP file: 4 holes Ø3.5, 58 x 49 mm apart, along Y and X here. Placeholder: the AMP Pro
# and the RP2040-Zero go on the same tray, their hole positions are to be measured.
AMP4_HOLES = (49.0, 58.0)
AMP_PRO_HOLES = []  # (x, y, diameter), to be measured
BRIDGE_HOLES = []  # (x, y, diameter), to be measured
WIRING_HOLES = []  # (x, y, diameter), to be measured
LF_HOLE_INSET = 2.5  # Luckfox STEP file: 4 holes Ø2.7, 45 mm apart
LF_STANDOFF = 5.2
LF_REAR_PARTS = 44.3  # Luckfox STEP file: rear end of the parts under the board, before the holes
# Luckfox STEP file: tails of the pin headers behind the front holes. From the front edge of the
# board, from its nearest side edge for the inner header, and down from its underside.
LF_TAILS = dict(outer_y=5.69, inner=(5.58, 5.21), down=1.4)
# Luckfox STEP file: up to this distance from the front edge, nothing on the board is higher than the
# pin headers and the JST socket. The RJ45, behind, sets the height of the whole board.
LF_LOW = dict(y=27.0, top=86.6)
# Luckfox STEP file: 40-pin connector of the screen, centre from the left and front edges.
# Its section shows a slot open upwards: entry from the top, to be confirmed on the board.
LF_FPC = dict(x=41.2, y=13.0, w=3.5, top=82.2)
DRAWER_WALL_Z0 = 14.0  # clears the lower screw blocks of the shell
# Side walls of the drawer. The left one stays under the hole of the speaker wires, the right one
# under the upper screw blocks and, at the front, behind the tilted screen.
DRAWER_LEFT = dict(x0=113.0, x1=116.0, z1=50.0)
DRAWER_RIGHT = dict(x0=203.0, x1=206.0, z1=106.0, front_z=50.0)
TRAY_RIB = 6.0
# One opening for the USB-A and the RJ45 of the Luckfox, only 0.88 mm apart: their outline in the
# Luckfox STEP file plus GAP.
PORTS = dict(x0=163.6, x1=189.9, z1=93.3)
VENTS = dict(x0=122.0, pitch=7.0, count=5, w=3.0, z0=42.0, z1=70.0)

# --- top and snooze bar --------------------------------------------------------------------------
ENC_BODY = (12.5, 13.4)  # Bourns PEC11R datasheet
ENC_HOLE = 7.5
STANDBY_HOLE = 9.7
# Height of the B3F-4055 with its B32-1610 cap: to be measured, it sets the washers under the posts.
STANDBY_POSTS = [(183.6, 37.0), (192.0, 50.0)]
STANDBY_POST_H = 8.0

# Omron D2F-01F, https://omronfs.omron.com/en_US/ecb/products/pdf/en-d2f.pdf. op: height of the
# plunger above the board when the contact switches, 5.5 above the mounting holes, themselves
# 1.5 above the terminal face; ot: travel left after that; pt: travel before it; md: travel back
# to the release; dx: plunger to centre of the body.
D2F = dict(body=(12.8, 5.8, 6.5), plunger=(1.2, 2.9), dx=1.95, op=7.0, op_tol=0.3, pt=0.5, ot=0.25, md=0.12,
           force=0.74)

SNOOZE = dict(
    pivot_y=46.0, pivot_z=121.5, knuckle=2.6,
    # At the front edge, 1.26 at the plungers. With 2.0, a switch at the top of its tolerance
    # range would eat the whole travel: 0.2 of play, 0.8 of plunger, the tab bending on top.
    stroke=2.6,
    pcb_y=(31.0, 44.0), pcb_x=(116.5, 177.5), pcb_t=1.6, posts_x=(121.0, 173.0), post_y=37.0,
    switches_x=(133.0, 161.0), plunger_y=37.0,  # axes of the plungers, not of the bodies
    # Steel pins, tight in the bar and free in the ears of the bracket. To be set on the test piece.
    pin=2.0, pin_tight=2.0, pin_hole=2.2, pin_len=14.0,
    ears_x=(124.0, 170.0), ear_t=3.0, ear_play=0.4,
    bracket_y=(45.5, 60.0), bracket_t=3.0, bracket_screws=(140.0, 154.0), bracket_screw_y=55.0,
    skin=2.0, corner=3.0, bevel=1.2, relief=0.6, heel_x=(136.0, 158.0), heel_gap=0.1,
    # Flexible parts, to be confirmed on the test piece.
    tab_t=0.8, tab_w=4.0, tab_z=122.2, tab_stem=3.5, tab_gap=0.2,
    leaf_t=1.0, leaf_w=5.0, leaf_len=19.0, leaf_x=157.0, leaf_y=31.0,
)
