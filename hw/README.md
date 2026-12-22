# hw/

Everything used to make the object: drawings, enclosure models, acoustic studies. The
documentation (choices, dimensions, sources, bill of materials) is in
[docs/hardware/](../docs/hardware/README.md).

## Organization

| Folder | Content |
|---|---|
| `enclosure-a/` | `dims.py`: the dimensions of enclosure A, shared with the CAD; `plan.py`: dimensioned drawings of enclosure A, to scale, and clearance check |
| `vendor/` | manufacturers' 3D models and datasheets, not versioned: see [vendor/README.md](vendor/README.md) |
| `cad/` | parametric 3D model of enclosure A (acoustic chamber for now): `parts.py` (printed parts), `envelopes.py` (components), `params.py` (dimensions of the printed details), `check.py` (checks), `build.py` (STEP, STL, PNG views in `cad/build/`, not versioned) |
| `acoustics/` | to come: simulation of the speaker and passive radiator in the chamber |

## CAD tool

[build123d](https://github.com/gumyr/build123d) (Python on OpenCASCADE, Apache-2.0), in a
container: `bin/build <worktree> --target cad` exports, `bin/test <worktree> hw_cad` checks.
Preferred to CadQuery, whose 2.8.0 install takes 1.8 GB (VTK, CasADi) against 0.7 GB, for the
same kernel. The PNG views come from a small rasterizer, `cad/render.py`. x86_64 hosts only.

## Coordinate system

In mm. X from left to right seen from the front, Y from front to back, Z upward. Origin at
the bottom edge of the front panel, left side. The same system is used by plan.py, the CAD and
the dimensions of [docs/hardware/enclosure-a.md](../docs/hardware/enclosure-a.md).

## Conventions

- A dimension comes from a datasheet, a manufacturer's 3D model or a measurement. Otherwise it
  is marked "to be measured" in docs/hardware and commented in the code.
- Minimum clearance of 1 mm between two parts; plan.py refuses less.
- Part constants (dimensions, positions) are in `enclosure-a/dims.py`, one part per
  dictionary, named as in the doc. What only the printed parts need is in `cad/params.py`.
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
