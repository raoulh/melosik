# hw/

Everything used to make the object: drawings, enclosure models, acoustic studies. The
documentation (choices, dimensions, sources, bill of materials) is in
[docs/hardware/](../docs/hardware/README.md).

## Organization

| Folder | Content |
|---|---|
| `enclosure-a/` | `plan.py`: dimensioned drawings of enclosure A, to scale, and clearance check |
| `vendor/` | manufacturers' 3D models and datasheets, not versioned: see [vendor/README.md](vendor/README.md) |
| `cad/` | to come: parametric model of the enclosure, STEP and STL exports |
| `acoustics/` | to come: simulation of the speaker and passive radiator in the chamber |

## Coordinate system

In mm. X from left to right seen from the front, Y from front to back, Z upward. Origin at
the bottom edge of the front panel, left side. The same system is used by plan.py, the CAD and
the dimensions of [docs/hardware/enclosure-a.md](../docs/hardware/enclosure-a.md).

## Conventions

- A dimension comes from a datasheet, a manufacturer's 3D model or a measurement. Otherwise it
  is marked "to be measured" in docs/hardware and commented in the code.
- Minimum clearance of 1 mm between two parts; plan.py refuses less.
- Part constants (dimensions, positions) are at the top of the script, one part per
  dictionary, named as in the doc.
- A generated file (SVG drawing sheet, STEP, STL) is regenerated from the script: it is not
  edited by hand.

## plan.py

```
python3 hw/enclosure-a/plan.py           # rewrites the drawing sheets of docs/concept/index.html
python3 hw/enclosure-a/plan.py --check   # writes nothing; fails if a clearance < 1 mm or if the page is not up to date
```

The script prints the clearances between parts and the chamber volumes. It rewrites the blocks
between `<!-- plan-a:NAME:start -->` and `<!-- plan-a:NAME:end -->` of the concept page
(`overview`, `sections`, `top`): do not edit these blocks by hand.

`bin/test` runs `--check`.
