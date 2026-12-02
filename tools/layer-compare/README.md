# Layer comparison

We compare only our own CC0 test boards. We use STEP exports as observations;
we do not use exporter source code. No Altium STEP export is available yet.
The Altium classifier is provisional and must be checked against the first export.

## Install

We use Python 3.10 or later, **OCP** (not pythonocc-core), Shapely 2 and NumPy.
OCP supplies OpenCascade's STEP reader, topology and curve sampling. Shapely
supplies planar unions and distances; NumPy batches boundary samples.
The recorded worker checks used cadquery-ocp 8.0.1.1.0, Shapely 2.2.0, and
NumPy 2.4.6 with Python 3.11. In an activated Python environment:

```sh
python3 -m pip install cadquery-ocp 'shapely>=2,<3' numpy
```

Some OCP releases use `OCP.TDF.TDF_LabelSequence` and
`OCP.TopTools.TopTools_IndexedMapOfShape` instead of the `OCP.collections`
spellings; we support both. We install these tools separately from the Rust build.

## One board

First create a package with our module (use the same drawing options for both runs):

```sh
dutchman-electronics read crates/altium-pcbdoc/tests/boards/one-track.PcbDoc --out output/one-track --json --copper all --accept-overlay laminate
python3 tools/layer-compare/layers.py crates/altium-pcbdoc/tests/boards/one-track.PcbDoc --ref-step crates/altium-pcbdoc/tests/boards/altium-step/one-track.step --package output/one-track
```

`--classifier altium` is the default for `.PcbDoc`; `--classifier kicad` is the
default for `.kicad_pcb`. For KiCad we can omit `--ref-step` to run `kicad-cli`
from PATH (`--kicad-cli` chooses another executable). We export tracks, pads,
zones, silkscreen, mask, and inner copper when present. We never invoke Altium.
`--dump-tree --ref-step reference.step` needs no board or package and prints
assembly names, Z/XY bounds and face counts.

## A folder of boards

```sh
python3 tools/layer-compare/layers.py --batch crates/altium-pcbdoc/tests/boards --references crates/altium-pcbdoc/tests/boards/altium-step --packages output --markdown comparison.md --json comparison.json
```

We expect `<packages>/<board stem>/manifest.json` and
`<references>/<board stem>.step`. Board stems must be unique. Missing exports
are ERROR rows; the batch continues. We do not silently omit missing boards.
Exit codes: 0 = no failing outlines, 1 = differing/missing layers, 2 = input,
dependency, or classification error. EMPTY means neither side has layers.
An empty reference cannot pass a nonempty package.

## Classification and measurements

The KiCad classifier retains the harness's `<stem>_PCB`, `_copper`, `_pad`,
`_silkscreen` and `_soldermask` assembly naming convention. It excludes barrels
from the layer comparison. It assumes the export and package share XY coordinates.

The name-free Altium classifier matches each solid's complete Z interval against
package overlay `z`, `thickness` and `side` (bottom extrudes downward). It also
supports standalone flat faces matching flat package overlays. `BAND_MAPPING`
in `layers.py` is the small kind/side selection table. Split conformal coats
are grouped together; surface finish and laminate are outside this comparison.
We match at 0.00001 mm, to distinguish adjoining thin coats. Ambiguous and
unmatched shapes produce ERROR notes, including substrate, plating or components
in a full assembly. We deliberately require inspection of these before accepting
an Altium mapping. Export height conventions may differ: inspect `--dump-tree`
and update this table/classifier with measured evidence, rather than guessing.
The geometry must already be in the package coordinate frame; we do not align it
to hide offsets. Matching Z alone cannot identify a component occupying a coat's
exact band, so a real export still requires inspection.

PASS means two-sided boundary Hausdorff <= 0.01 mm and absolute net union-area
difference <= 0.5% of reference area. Missing layers fail. The JSON also retains
height, volume, overlap, symmetric difference, P99, and circular-edge diagnostics
from the harness; these do not change the outline verdict. Reference curves have
0.0005 mm chord error. Adaptive boundary refinement bounds the maximum distance
to within 0.0000001 mm on those tessellated outlines, including holes.

## Checks

```sh
python3 -m unittest discover -s tools/layer-compare -p 'test_*.py'
python3 tools/layer-compare/self_reference.py output/one-track self.step
python3 tools/layer-compare/layers.py crates/altium-pcbdoc/tests/boards/one-track.PcbDoc --package output/one-track --ref-step self.step
```

The unit tests need no geometry dependencies. The self-reference writer extrudes
package overlays to STEP, because `board.step` contains only substrate. This tests
the comparison plumbing, not agreement with Altium. STEP decimal rounding may
leave sub-nanometer numerical noise; we expect zero at displayed precision.

On the recorded CC0 checks, `empty-outline`, `one-track` and `one-resistor`
Altium packages round-trip through the helper with nine passing layer rows:
zero displayed area/distance differences, maximum numerical distance below
4 × 10⁻¹⁵ mm. This is a self-reference check only.

With KiCad 10.0.8, the standalone `k10-text-vars` board (without its optional
project file, matching the recorded harness setup) reproduces the documented
top ink: reference 156.116832 mm², package 155.354278 mm², net area difference
0.488451%, symmetric difference 1.494015%, Hausdorff 0.034268 mm: FAIL.
Keeping the project file changes variable text and therefore these areas.
`one-resistor` reproduces 0.971% ink symmetric difference and a 0.012820 mm
Hausdorff failure. Both boards' nine layer rows also match the original harness
numerically on identical inputs. These checks used the recorded package writer
build `12c37c1`; they establish tool parity rather than a new reader baseline.
