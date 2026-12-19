---
name: enclosure-cad
description: Use to design, modify or review the printed enclosure of Melosik and its drawings (hw/, plan.py, parametric CAD, STEP/STL exports), to integrate a new part or enter a measurement, and to check clearances and printability.
---

# Printed enclosure: rules and pitfalls

Principle: the agent has neither the part nor the printer. Every dimension comes from a cited
source. Anything the script or the CAD cannot prove goes to the human as "to be measured" or
"to be printed as a test piece".

## Coordinate system and files

- Coordinates in mm: X from left to right seen from the front, Y from front to back, Z up,
  origin at the bottom edge of the front panel, left side. Front panel tilted by 9°: the front
  face is at Y = tan(9°) · Z. Do not change the coordinate system from one file to another.
- `hw/enclosure-a/plan.py`: part constants at the top (one dictionary per part), clearances,
  SVG drawing sheets of `docs/concept/index.html`. The blocks between `<!-- plan-a:NAME:start -->`
  and `<!-- plan-a:NAME:end -->` are generated: change the script, never the page.
- `docs/hardware/*.md`: dimensions, references and sources. When a dimension changes, script
  and doc change in the same commit.
- `hw/vendor/`: manufacturers' STEP files and datasheets, not versioned; their URLs are in
  `hw/vendor/README.md`.

## Where a dimension comes from

1. Manufacturer datasheet (cite the document).
2. Manufacturer STEP model (measure the bounding box or the useful face, cite the file).
3. Human measurement on a received part (cite the date).

Nothing else. A shop photo, a listing or a "typical value" is not a source: the dimension is
then taken on the safe side, commented `# to be measured` in the script and listed in the
section "To be measured on receipt" of `docs/hardware/enclosure-a.md`.
The dimensions still open are already there: screen thickness, length of its ribbon cable,
underside of the UPS module, jack and switch, real depth of the passive radiator, AMP Pro,
knob bore.

## Clearances

- 1 mm minimum between two parts; plan.py fails below that. A clearance computed at 1.04 mm
  (underside of the Luckfox) is valid on paper, not in print: flag it.
- Take the part at full travel: passive radiator at Xmax, snooze bar pressed.
- Cables take room: screen ribbon cable (bend radius), I2S wires along the partition,
  connectors and lugs. Count them as parts.
- After any change: `python3 hw/enclosure-a/plan.py` then
  `python3 hw/enclosure-a/plan.py --check` (or `bin/test`), and read the clearance output.

## Printability

- Material PETG or ASA, 3 mm walls (choice of the concept page).
- Each part fits on a 256 × 256 mm bed; a larger part is split with a screwed or tenon joint.
- Overhang of 45° at most without support; short bridges. Orient the part so the visible face
  (front panel, top) carries no supports.
- Heat-set M3 inserts: hole diameter and depth per the insert datasheet, a wall of at least
  2 mm around.
- Holes come out smaller in print: add 0.2 to 0.4 mm and say so. Exact value to be set on a
  test piece printed by the human.
- Sealed acoustic chamber: EVA gasket or glue, no gap between parts; only the speaker wires
  go through it, by a hole that is then sealed.
- Printed flexible parts (snooze bar tabs, leaf spring): thickness and length to be validated
  on a test piece; provide one parameter per part.

## Parametric CAD

Recommended tool: CadQuery or build123d (Python, STEP and STL export), in a container
`-u $(id -u):$(id -g)`. **Nothing is installed at this time**: the first CAD task creates the
image and the matching `bin/` entry, or raises `[outillage]`. Install nothing on the host.

- Part constants come from a single place (those of plan.py, or a shared module that both
  import): never two copies of one dimension.
- Exports generated in `hw/cao/build/`, not versioned except at release; one STL per printed
  part, named `a-<piece>.stl` (`a-coque-avant`, `a-tiroir`, `a-fond-chambre`…).
- Assembly: the manufacturers' STEP models placed in the coordinate system, for an
  interference check.

## What the agent delivers

In the task scratch and in the PR description:

- screenshots of the drawing sheets or CAD views touched (headless render);
- the clearance output, before and after;
- the list of unverified dimensions used, with the value taken;
- what the human must measure or print as a test piece, and what depends on it.
