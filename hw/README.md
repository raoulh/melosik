# hw/

Everything used to make the object: drawings, enclosure models, acoustic studies. The
documentation (choices, dimensions, sources, bill of materials) is in
[docs/hardware/](../docs/hardware/README.md).

## Organization

| Folder | Content |
|---|---|
| `enclosure-a/` | `dims.py`: the dimensions of enclosure A, shared with the CAD; `form.py`: the outer form in plain numbers, for the drawings; `plan.py`: dimensioned drawings of enclosure A, to scale, and clearance check |
| `vendor/` | manufacturers' 3D models and datasheets, not versioned: see [vendor/README.md](vendor/README.md) |
| `cad/` | parametric 3D model of enclosure A. Parts: `parts.py` (list of the printed parts, and of the [bodies without an option](../docs/hardware/enclosure-a.md#bodies-without-an-option)), `front.py` (body, face, speaker ring, screen clamp), `rear.py` (chamber back, drawer, amp spacer, jack key, rear cap, plinth), `mains.py` (drawer and posts of the radio without a battery), `controls.py` (openings of the top, encoder and standby seats), `snooze.py` (snooze pad and its stop), `fixings.py` (seats, bosses and inserts of the body), `envelopes.py` and `mains_envelopes.py` (bought parts), `shapes.py` (solids in the frame of the box or of its tilted front), `params.py` (dimensions of the printed details). Checks: `check.py`, which runs `check_drawer.py`, `check_controls.py`, `check_assembly.py` (assembly order, screwdrivers), `check_ring.py` (walls of the speaker ring), `check_mains.py` (drawer without a battery, on its mesh) and `check_form.py` (`form.py` against the solids), reported by `measure.py`. `build.py`: STEP, STL, PNG views in `cad/build/`, not versioned |
| `acoustics/` | `speaker_box.py`: simulation of the speaker and passive radiator in the chamber |
| `pcb/` | KiCad projects of the boards to order, one folder each with what to send in `fab/`: [bridge](pcb/bridge/README.md), [standby](pcb/standby/README.md), [snooze](pcb/snooze/README.md); `buttons.pretty`, `buttons.3dshapes`: footprints and models of the switches, footprint of the soldered wires; `logo.pretty`: the logo for the silkscreen, one footprint per width |
| `bridge-board/` | KiCad schematic of the RP2040 board that plugs onto the AMP Pro: [README](bridge-board/README.md) |

## CAD tool

[build123d](https://github.com/gumyr/build123d) (Python on OpenCASCADE, Apache-2.0), in a
container: `bin/build <worktree> --target cad` exports, `bin/test <worktree> hw_cad` checks.
Preferred to CadQuery, whose 2.8.0 install takes 1.8 GB (VTK, CasADi), for the same kernel; the
image here holds 0.8 GB of unpacked files. The PNG views come from a small rasterizer,
`cad/render.py`. x86_64 hosts only.

Licenses, read from the metadata of the packages installed in the image. It is a build tool: the
project distributes neither the image nor its packages, and what they export is its own.

| Packages | License | With GPL-3.0-or-later |
|---|---|---|
| build123d, bd_materials, ocpsvg, ocp_gordon, anytree, threejs-materials, requests, asttokens | Apache-2.0 | compatible |
| nanocct: binding | Apache-2.0 | compatible |
| nanocct: bundled Open CASCADE | LGPL-2.1-only with the OCCT exception | compatible |
| nanocct: bundled FreeImage | FreeImage Public License in the package | doubtful under that license alone; its authors also offer the GPL. To be settled before redistributing the wheel |
| nanocct: other bundled libraries (FreeType, libpng, libtiff, libjpeg, zlib…) | FTL, libpng, libtiff, IJG, Zlib, BSD, MIT | compatible |
| certifi | MPL-2.0 | compatible |
| typing_extensions | PSF-2.0 | compatible |
| numpy, scipy, lib3mf, ezdxf, svgpathtools, pillow, ipython and all others | MIT, BSD, ISC, or Apache-2.0 at choice | compatible |

## Coordinate system

In mm. X from left to right seen from the front, Y from front to back, Z upward. The origin
is on the plane the speaker gasket sits on, tilted by 9°; the visible front is 8 mm in front of
it. The same system is used by plan.py, the CAD and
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

The script prints the clearances between parts and the net volume of the chamber. A clearance
against a curved or cut-out printed part is only known on the solids: `cad/check.py` measures it. It rewrites the blocks
between `<!-- plan-a:NAME:start -->` and `<!-- plan-a:NAME:end -->` of the concept page
(`overview`, `sections`, `top`): do not edit these blocks by hand.

`bin/test` runs `--check`.

## speaker_box.py

```
python3 hw/acoustics/speaker_box.py                            # prints the tables of docs/hardware/audio.md, "Tuning"
python3 hw/acoustics/speaker_box.py --check                    # compares the model with the analytical cases; fails on a gap
python3 hw/acoustics/speaker_box.py --set box.volume=1.05e-3   # same tables with another parameter, in SI units
python3 hw/acoustics/speaker_box.py --plot DIR                 # writes the curves as PNG; needs matplotlib
```

Lumped-parameter model (Thiele-Small) of the RS100-4 and the DMA105-PR in the 1.12 L chamber.
The parameters and their sources are at the top of the script. Everything but `--plot` uses the
Python standard library only. The curves of `docs/hardware/img/` are drawn in a container, from
the root of the repository:

```
mkdir -p scratch/cache/acoustics scratch/plots
docker run --rm --name melosik-acoustics-$$ --label melosik.task=acoustics \
  -u $(id -u):$(id -g) -e HOME=/cache \
  -v $PWD/scratch/cache/acoustics:/cache -v $PWD:/src:ro -v $PWD/scratch/plots:/out -w /src \
  python:3.12-slim@sha256:a6e34c598f2467ed0e9a8d349809fcd8b5c603269512df273a0bb1784edc11b1 \
  sh -c 'pip install -q --user --disable-pip-version-check matplotlib==3.11.2 &&
         python3 -B hw/acoustics/speaker_box.py --plot /out'
```

`bin/test` does not run this `--check`: run it by hand after a change.
