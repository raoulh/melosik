---
name: enclosure-cad
description: Use to design, modify or review the printed enclosure of Melosik and its drawings (hw/, plan.py, parametric CAD, STEP/STL exports), to integrate a new part or enter a measurement, and to check clearances and printability.
---

# Printed enclosure: rules and pitfalls

Principle: the agent has neither the part nor the printer. Every dimension comes from a cited
source. Anything the script or the CAD cannot prove goes to the human as "to be measured" or
"to be printed as a test piece".

## Coordinate system and files

- Coordinates in mm: X from left to right seen from the front, Y from front to back, Z up. The
  origin is on the plane the speaker gasket sits on, which leans back 9°: `Y = tan(9°) · Z`. The
  visible front is 8 mm in front of that plane. Do not change it from one file to another.
- `hw/enclosure-a/dims.py`: dimensions of the enclosure and of the bought parts, the only copy,
  read by `plan.py` and by the CAD. `hw/cad/params.py`: dimensions of the printed details.
  Never two copies of one dimension.
- `hw/enclosure-a/plan.py`: clearances and SVG drawing sheets of `docs/concept/index.html`. The
  blocks between `<!-- plan-a:NAME:start -->` and `<!-- plan-a:NAME:end -->` are generated:
  change the script, never the page. `form.py` is the outer form in plain numbers, for them.
- `hw/cad/`: build123d model; the list of printed parts is in `parts.py`, the files in
  `hw/README.md`.
- `docs/hardware/*.md`: dimensions, references and sources. When a dimension changes, script
  and doc change in the same commit.
- `hw/vendor/`: manufacturers' STEP files and datasheets, not versioned; their URLs are in
  `hw/vendor/README.md`.

## Where a dimension comes from

1. Manufacturer datasheet (cite the document).
2. Manufacturer STEP model (measure the bounding box or the useful face, cite the file).
3. Human measurement on a received part (cite the date).

Nothing else. A shop photo, a listing or a "typical value" is not a source: the dimension is
then taken on the safe side, commented "to be measured" in the code and listed in the section
"To be measured on receipt" of `docs/hardware/enclosure-a.md`.

## The form

- Front: `a-face` is printed apart and set in `a-body`, the glass flush with it, held by its own
  tape and backed by `a-screen-clamp`. The speaker is bare behind `a-speaker-ring`, held by
  magnets.
- Top: `a-snooze-pad`, hollowed for the finger, on flexed leaves over `a-snooze-stop`; volume
  knob in a dish; standby button; hole of the light sensor.
- Back: `a-drawer` slides out from the back, `a-rear-cap` covers it, `a-chamber-back` closes
  the chamber and carries the passive radiator.

## Clearances

- 1 mm minimum between two parts; `plan.py` and `hw/cad/check.py` fail below that. A clearance
  computed at or just above 1 mm is valid on paper, not in print: flag it.
- Take the part at full travel: passive radiator at Xmax, speaker cone out, snooze pad down.
- Cables take room: screen ribbon (bend radius), wires between body and drawer, plugs and
  lugs. Count them as parts.
- After any change: `python3 hw/enclosure-a/plan.py` (redraws the sheets), then
  `bin/test <worktree> hw_plan hw_cad`, and read the clearance output.

## Printability

- Printer: Bambu Lab H2D, bed 325 × 320 mm with one nozzle, 300 mm wide with two, 325 mm high.
- Material: matt PLA for the first prototype; PETG or ASA for the final one, not decided. PLA
  softens from 52 °C.
- Overhang of 45° at most without support; short bridges. No support on a visible face where
  the form allows it; the exceptions are listed in "Printed parts" of
  `docs/hardware/enclosure-a.md`.
- Heat-set M3 inserts: hole diameter and depth per `INSERT` in `params.py`, a wall of at least
  2 mm around.
- Holes come out smaller in print: `HOLE_ALLOWANCE`, to be set on a test piece.
- Sealed acoustic chamber: EVA gasket or sealant, no gap between parts; only the speaker wires
  go through it, by a hole that is then sealed.
- Flexed parts (leaves and tabs of the snooze pad) and thin walls: to be validated on a test
  piece cut from the real part ("Test pieces" of the same document).

## CAD

- build123d 0.15.0 in its container (x86_64 only). `bin/build <worktree> --target cad` writes
  one `a-<part>.stl` per printed part, already turned for the bed, the STEP files and the PNG
  views in `hw/cad/build/`, not versioned. Install nothing on the host.
- `bin/test <worktree> hw_cad` checks the model: chamber, clearances, assembly order and
  screwdriver access, printable meshes.

## What the agent delivers

In the task scratch and in the PR description:

- screenshots of the drawing sheets or CAD views touched (headless render);
- the clearance output, before and after;
- the list of unverified dimensions used, with the value taken;
- what the human must measure or print as a test piece, and what depends on it.
