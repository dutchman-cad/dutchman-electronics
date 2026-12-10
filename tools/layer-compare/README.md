# Package, body, and layer comparison

We compare only our own CC0 test boards. We use STEP exports as observations;
we do not use exporter source code. Altium 26.12.2 exports board and component bodies without layers. We use body
mode for those exports; the older Altium layer classifier remains provisional.

## Install

We use Python 3.10 or later, **OCP** (not pythonocc-core), Shapely 2 and NumPy.
OCP supplies OpenCascade's STEP reader, topology, and curve sampling. Shapely
supplies planar unions and distances; NumPy batches boundary samples.
The recorded checks used cadquery-ocp 8.0.1.1.0, Shapely 2.2.0, and
NumPy 2.4.6 with Python 3.11. In an activated Python environment:

```sh
python3 -m pip install cadquery-ocp==8.0.1.1.0 'shapely>=2,<3' numpy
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
`_silkscreen`, and `_soldermask` assembly naming convention. It excludes barrels
from the layer comparison. It assumes the export and package share XY coordinates.

The name-free Altium classifier matches each solid's complete Z interval against
package overlay `z`, `thickness`, and `side` (bottom extrudes downward). It also
supports standalone flat faces matching flat package overlays. `BAND_MAPPING`
in `layers.py` is the small kind/side selection table. Split conformal coats
are grouped together; surface finish and laminate are outside this comparison.
We match at 0.00001 mm, to distinguish adjoining thin coats. Ambiguous and
unmatched shapes produce ERROR notes, including substrate, plating, or components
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

On the recorded CC0 checks, `empty-outline`, `one-track`, and `one-resistor`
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

## Altium body measurements in CI

We run `altium-bodies` in CI with Python 3.12 and pin OCP to
`cadquery-ocp==8.0.1.1.0`. We install Shapely 2 and NumPy alongside it.
To run the same measurement with a release module:

```sh
python3 tools/layer-compare/altium_bodies.py target/release/dutchman-electronics --output altium-body-results
```

We include every CC0 `.PcbDoc` with a same-name `.step` in `altium-step`.
We use file bodies, disable downloads and system font lookup, and compare raw
coordinates before applying the guarded Altium top-origin translation. We save
`results.json`, `results.md`, per-board raw measurements, and reader replies,
and the module SHA-256. The table also prints to stdout. Missing counts include
both missing reference bodies and extra package bodies. Zero components is a
valid empty comparison; a reader error leaves components explicitly unmeasured.
Exit 0 means the measurement completed, even when boards differ or cannot be
measured. Exit 2 means the tool failed (for example, missing dependencies,
no matching boards, an inaccessible binary, or an unexpected geometry error).
CI appends the table to its job summary and uploads the reports as an artifact.

## Board and component bodies

```sh
python3 tools/layer-compare/layers.py one-resistor.PcbDoc --mode body --package output/one-resistor --ref-step reference.step --markdown bodies.md --json bodies.json
python3 tools/layer-compare/body_reference.py output/one-resistor self-body.step
python3 tools/layer-compare/layers.py --dump-tree --ref-step self-body.step
```

We read the package's Board model and every placed body except Plating. We
compare top and bottom horizontal cap boundaries (outer outlines and every
opening, including slots and square holes) by two-sided Hausdorff <= 0.01 mm.
Thickness, each opening's area-centroid position and axis-aligned XY size must
agree within 0.01 mm; opening counts must agree exactly. Cutouts and drills are
both openings: geometry alone does not distinguish manufacturing purpose.

Component names match exactly, including additional bodies such as `R1 leads`.
We follow referred assembly definitions and retain the nearest meaningful parent
name through numeric instance/product wrappers and Extruded/Sphere/Cylinder leaves.
For multiple leaves under one designator we use `D1`, `D1 body 2`, and so on,
in export order; that order is an observation, not proof of body identity.
Only unnamed reference bodies fall back to one-to-one nearest bounding-box
center. Named missing/extra bodies fail; ambiguous nearest matches are errors.
We find the reference board by Board/PCB name (including a `_PCB` suffix), or
nearest six-coordinate bounding box when unnamed. We never realign the board.
We retain nested STEP instance locations, composing parent transforms, and compare
translation within 0.01 mm, full 3D relative rotation within 0.1 degree, and all
six placed bounding-box coordinates within 0.01 mm. Tables include both boxes;
JSON includes measured deltas. Multipart bodies are compared individually.

Placement measurements require matching local model frames: an exporter that
bakes placement into vertices or changes model origins may have equivalent world
geometry but different instance transforms. Such an export can fail the pose
checks; inspect the tree and local frames before interpreting a failure. We do
not infer an unambiguous rotation from a symmetric body's bounding box. The
stand-in writer preserves our model frames and names; it is a plumbing check,
not Altium validation. Generic named products are treated as named bodies; use
an export with designators rather than guessing names from product strings.

Altium exports should use our file bodies, not standard replacements. See
[CONTRIBUTING.md](../../CONTRIBUTING.md#compare-an-altium-step-export) for the
26.12.2 export limitation and what to record from its dialog.

## Two packages of the same board

```sh
python3 tools/layer-compare/layers.py board.PcbDoc --mode packages --package output/new --ref-package output/reference --markdown packages.md --json packages.json
```

We compare board/component bodies as above, and all overlay unions by kind and
side, using the inner copper layer's name as a third key. Surface finish is kept
separate from base copper, as in the original tool. Split conformal coats are
combined. PASS requires Hausdorff <= 0.01 mm and net area difference <= 0.5%
of the reference union area. Missing/extra keys fail, including renamed inner
layers; two empty unions agree, while empty/nonempty fails. Both packages must
use the same coordinate frame and drawing options. No source-board conversion
runs in this mode; the positional board argument supplies the report label.

Both modes retain exit codes 0 (all PASS), 1 (differences), 2 (input/geometry
errors). Body mode also supports the existing batch paths. Package mode accepts
one pair at a time. Optional `test_geometry.py` checks a synthetic substrate with
a drill, slot, and square hole, plus package identity, moved-part failure, and
inner-name mismatches when OCP is installed; other tests need only Python.

On the CC0 `one-resistor` package self-check, the named STEP stand-in's tree is:

```text
ASSEMBLY
  Board       z 0.0000..1.6000  xy 0.000,0.000..50.000,30.000
  R1          z 1.6000..2.0500  xy 24.500,14.600..25.500,15.400
  R1 leads    z 1.6000..2.0500  xy 24.200,14.600..25.800,15.400
```

Body and package self-comparisons pass with zero displayed distance, rotation and
area differences. Moving only R1's transform by 0.1 mm in X fails R1's position
and bounding-box checks; Board and R1 leads still pass. These are self-checks,
not measurements of an Altium export. The synthetic opening regression also
moves the square hole 0.1 mm and checks that cap boundaries and hole centers fail.

For the recorded Altium 26.12.2 exports we use `--altium-top-origin` with body
mode. We observed Board at -T..0 and top components starting at 0 in both initial
trees. This explicit option translates the entire reference upward by the package
Board's top Z; it does not fit XY, rotate anything, or change reference thickness.
We require the reference Board top at Z=0 within 0.00001 mm before applying
this option. The JSON records `reference_z_shift_mm`. Without the option we retain raw coordinates.
See [our Altium body measurements](../../docs/altium-step-comparison.md).

For the Altium CI comparison we also build the `altium-via-drills` Rust example
and pass `--via-metadata target/release/examples/altium-via-drills` to
`altium_bodies.py`. It reads via identities from the neutral model; we never
classify a pad hole as a via by diameter alone. Only absent reference via
openings are omitted, with a note and coordinates. Raw measurements retain
all holes. The same example with `--square-pads` supplies square pad drill
centers, sides, and absolute rotations. We omit a matching square only when no
reference opening intersects it, with a separate “square pad holes not in
Altium's export” note. Round pads, slots, and cutouts remain measured. The normalized Altium comparison also checks Boolean differences
of placed solids when local model frames differ; original pose deltas remain
in JSON. See the comparison document for the tolerances and first-run analysis.

## Copper circular rims

For KiCad outer copper only, `mod_arcs` counts each projected circular edge
once across the base and raised pad overlays. We compare center, radius,
endpoints, and arc midpoint on a 0.000001 mm grid; full circles ignore their
seam. Complementary arcs and repeated edges on the same plane stay distinct.
We take the largest multiplicity at any one plane for each edge identity
within touching height intervals; separated intervals remain distinct.
We group sides separately and never combine inner copper layers, surface
finish, mask, or silkscreen. Altium comparisons retain their original counts.
This is a boundary diagnostic; it does not assert identical solid topology.

`mod_raw_arcs` retains the annotation total before projecting repeated heights.
`mod_polyline_circles` is the unchanged heuristic count of complete rings with
at least 12 vertices and less than 1% radial spread. It counts both heights,
can accept a nearly round oval, and misses partial arcs and rounded corners.
It is neither an additional edge count nor part of `rim_ok`. We never promote
such rings to circular edges. Area, boundary distance, height, and volume rules
are unchanged. See [the measured copper audit](../../docs/kicad-copper-rims.md).

## STEP validity

We audit every `.step` and `.stp` in a package, including unreferenced files,
plus missing STEP files declared by its manifest:

```sh
python3 tools/layer-compare/validity.py output/one-track --json validity.json
python3 tools/layer-compare/validity_campaign.py target/release/dutchman-electronics --output output/step-validity
```

The audit needs only OCP. It checks BRepCheck validity, shell closure, free, and
nonmanifold edges, BOPAlgo_ArgumentAnalyzer self-intersections, tiny edges, and
faces, positive signed solid volume, and the STEP reader's declared length
units. We require every length context to declare millimeters, independently
of the manifest's `units`. We analyze transferred geometry without additional
repair or sewing; OpenCascade's STEP transfer itself can normalize geometry.
This checks the geometry a consumer receives, not strict Part 21 syntax or
all possible numerical pathologies.

The campaign packages every CC0 fixture in all four body and mask modes. It
exits nonzero when any defect remains. `EXPECTED` in `validity_campaign.py`
lists defects a board's own geometry makes unavoidable, with the reason; the
report keeps them under `expected` and they do not fail the run. Currently one
is listed: `k10-holes-point-touch`, whose two slots touch at a single point by
design, so its board face boundary meets itself there (self-intersection).

On 1,004 packages from 251 fixtures (1,916 STEP files), that is the only defect
the audit finds.

Default tiny thresholds are 0.000001 mm for edge length and 0.000000000001 mm²
for face area; `--tiny-edge-mm` and `--tiny-face-mm2` can change them. The JSON
reports each solid, remaining shell, and standalone face separately. Cylindrical
seams count twice, and degenerate pole edges are excluded from free/tiny edge
counts. Free sheet boundaries are valid only when explicitly selected with
`--sheet relative/path.step`; this still requires valid, non-self-intersecting
faces. A closed shell without a solid wrapper fails the default solid policy.
Edges without faces and standalone vertices are also reported.

Imported model source tags become notes, never silent exclusions or automatic
repairs. A source tag alone does not establish vendor provenance. We investigate
reported input-model defects before changing the writer or accepting a model.
All defects still affect the exit code: 0 means no defects, 1 means defects
(including per-file read/analysis errors), and 2 means a tool/dependency error.
Counts are occurrences per shape or file, rather than a count of bad edges;
per-shape fields retain the actual edge/face counts.

The campaign discovers all documented CC0 boards in the three readers' test
board folders, rejects missing declarations, and builds standard/file bodies
with conformal/flat mask. It uses saved Circuit JSON instead of compiling TSX,
disables downloads, installed model libraries, and system fonts, and retains
conversion errors with reader logs. Results include a module hash, expected,
and completed package counts, per-file diagnostics, and defect totals by kind.
The OCP comparison CI job runs the campaign and publishes `validity.json`;
`test_validity.py` exercises independent boxes, cylinders, open shells, crossed
wires, reversed orientation, tiny geometry, and STEP unit declarations.

## Every KiCad fixture

```sh
python3 tools/layer-compare/kicad_layers.py target/release/dutchman-electronics --output kicad-results
```

To measure just the small QR fixture, append `--board k10-qr-small`.

We discover `.kicad_pcb` files recursively in `crates/kicad-pcb/tests/boards`,
not from a maintained board list. `kicad-exclusions.json` is the explicit
exclusion list, keyed by relative fixture path with a nonempty explanation.
It is currently empty: even known failures are measured. Stale exclusions,
duplicate stems, and an empty fixture folder fail validation. We compare our
CC0 fixtures only; open-hardware boards have a separate import check.

We require KiCad CLI **10.0.8** and check its version before exporting. CI uses
the existing `kicad/kicad:10.0` image family and rejects it if its CLI version
changes; a newer exporter needs a separately reviewed measurement baseline.
The reference options are `pcb export step --subst-models --no-dnp
--include-tracks --include-pads --include-zones --include-silkscreen
--include-soldermask`, plus `--include-inner-copper` for boards with inner
layers. These are the same options as the single-board comparison. We keep
companion project files in place for both writers, disable installed model
and font lookup and downloads for our package, and request all copper and
laminate. Old standalone text-variable measurements are not directly comparable.

No KiCad reference STEP files are committed. We retain that practice: every
reference is generated afresh, with its export command and logs saved alongside
the package. `results.json` retains every board's rows/errors, version, counts
and exclusions; `results.md` contains the complete table. Each board continues
after conversion/export/measurement errors. Differences are measurements (exit
0); errors return 2. CI uploads both reports and per-board inputs and prints the
table in its summary. We do not update a historical results table without a run.

`scripts/check-board-step.sh` already discovers boards using folder globs.
Its independent expected KiCad body sizes now come from
`scripts/kicad-step-sizes.json`, using each fixture README's outline dimensions
and the dielectric/inner-copper thickness described in
[stack-up measurements](../../docs/kicad-stackup.md). Unknown names fail instead
of silently assuming 50 x 30 mm. The coverage test requires exactly one size
entry per discovered fixture, including fixtures excluded from layer comparison.

### Copper within the board outline

KiCad's STEP keeps a castellated pad whole past the board edge, while our copper
stops at the edge as the real board does. For every KiCad board we take the
exterior rings of the top cap of KiCad's own board solid as the board outline and
clip both the reference and the package copper to it. A row whose copper area
changes by more than 1e-6 mm² carries a note in JSON and the Markdown table, and
keeps `raw_ref_area`, `raw_mod_area`, `raw_ref_vol`, and `raw_mod_vol` in JSON.
Volume is recomputed from each clipped cap and its own thickness, including
separate raised pad caps. Circular rim counts remain diagnostics of the unclipped
geometry. On `k10-castellated` the clipped copper keeps half of each annulus and
its plated half-hole lining.

The KiCad comparison also checks each copper sheet solid with OpenCascade's
`BRepCheck_Analyzer` before measuring repaired planar projections. Each row's
`ref_invalid_solids` contains the bounding boxes of invalid reference sheets;
its cause names the defect. Such a row remains FAIL even if the repaired
projection meets the outline limits. Numerical areas and distances remain
available for diagnosis. This distinguishes the invalid top rings U1.3/U2.3
on `pad-arcs` from source copper errors; see the measured circles and
containment failures in [the copper measurements](../../docs/kicad-copper-outline.md).

For a focused export and comparison, repeat `--board` with fixture stems:

```sh
python3 tools/layer-compare/kicad_layers.py target/release/dutchman-electronics --output kicad-results --board pad-arcs --board k10-pad-shapes
```

### Invalid reference faces

We also check each original horizontal reference face contributing to a layer,
including standalone mask and silkscreen faces and copper solid caps. We record
`ref_invalid_faces` and `ref_invalid_face_area` in every row, including missing
layers. The area is the sum of absolute STEP surface areas of invalid faces in
mm², before projection repair; overlapping faces are counted separately. We show
“KiCad reference has N invalid face(s) covering X mm2” in the details column.
We retain FAIL for invalid references, with unchanged outline tolerances and
numerical measurements.

Our recorded inspection of the CC0 `k10-qr-small` STEP from KiCad 10.0.8 found:

| Layer | Z mm | Faces | Invalid faces | Invalid face area mm² | Total face area mm² | Result |
|---|---|---|---|---|---|---|
| Silkscreen bottom | -0.075 | 93 | 0 | 0 | — | PASS |
| Mask top | 1.570 | 6 | 1 | 1057.47 | 1061.55 | FAIL |
| Silkscreen top | 1.595 | 54 | 1 | 29.71 | 50.87 | FAIL |

We observed about 0.35 mm Hausdorff error on the two failing layers despite
matching source polygons. These are prior measurements, not a new run of the
face diagnostics. We retain the prior full comparison baseline of 730/760 PASS;
a fresh complete FAIL split by reference validity remains unmeasured. We do not
infer that other failing rows have valid references until we check their faces.

### Thin copper rings

For a selected ring comparison, we accept repeated `--board` fixture stems:

```sh
python3 tools/layer-compare/kicad_layers.py /path/to/dutchman-electronics --output /path/to/results --board ring-fit-20 --board ring-fit-30
python3 tools/layer-compare/thin_rings.py /path/to/results
```

We retain exact reference copper wires and annotated package circles in
`radii.json`, with centers, radii, and sheet positions. Reference wires keep
straight seam edges too. We retain all copper sheet faces and plating wires;
we identify each by its component, face, and coordinates rather than merging
coincident circles across heights. Package entries retain the side, height,
area index, and outer/hole role. These measurements do not repair invalid
reference solids or change comparison verdicts. We explain the retained
thin-ring measurements in [the ring probes](../../docs/kicad-ring-fit-probes.md#thin-ring-inner-edges).

## Difference polygons

We can export a measured layer's missing and extra material as separate GeoJSON
polygons, including interior rings, ordered by area. Coordinates stay in the
shared export frame, in millimeters with Y up. The summary retains the largest
ten pieces' areas and bounds and the worst Hausdorff point and its nearest
point on the opposite boundary. We use the same boundary measurement and
copper outline clipping as the layer comparison; tolerances stay unchanged.

```sh
python3 tools/layer-compare/difference_polygons.py output/board/package output/board/reference.step --stem board --layer 'mask top' --output output/board/differences
```

We map those coordinates to fixture items using their README measurements and
independent program polygon probes. A nearby item alone does not establish a
geometry rule. These exports describe tessellated boundaries with the same
0.0005 mm curve chord error as the comparison.

## Gerber crosscheck

We export Gerber X2 with its job file, Excellon drills, and a layer-bearing STEP
from the same CC0 fixture using KiCad 10.0.8. We compare the Gerber package
against that STEP and against our KiCad-reader package:

```sh
python3 tools/layer-compare/gerber_crosscheck.py path/to/dutchman-electronics --output gerber-results
```

We select 20 varied fixtures by default, including `bezier-step`. Repeat
`--board <stem>` to select other fixtures, and use `--kicad-cli <executable>`
for an alternate executable or wrapper. We require exactly version 10.0.8.
We keep the companion project file and the original XY origin. Both package
reads request all copper and laminate, with system fonts, model downloads,
and external KiCad lookup disabled.

We write `results.json` and `results.md` after each board. Each board's folder
retains export commands, exit statuses, reader replies, Gerber files, STEP,
both packages, and signed difference polygons for failed outer layers.
Substrate cap rows include the outline, cutouts, and drills. The JSON also
retains the package comparison's thickness and opening checks and component
losses; we expect component losses because fabrication outputs carry no 3D
models. Reader notes and explicit Gerber draw/move/flash/region command counts
are retained separately. Command counts are not tessellated point counts.

Layer PASS uses the existing 0.5% net area and 0.01 mm boundary tolerances.
Exit 0 means measurements completed, including measured differences; exit 2
means at least one board could not be measured or had classification errors.
A missing export is an ERROR, never a passing empty board. We preserve a
successful package comparison even when the STEP comparison fails. We use a
fresh output directory for each measurement to avoid mixing older exports.
See [the crosscheck status](../../docs/gerber-crosscheck.md).

## Additional Gerber reference for invalid STEP layers

We retain the STEP result and add **Gerber reference: PASS/FAIL (area %, Hausdorff
mm)** in a separate column and the `gerber_reference` JSON field. We use the
same net union-area tolerance (0.5%) and two-sided boundary tolerance (0.01 mm).
An invalid STEP reference remains FAIL even when the Gerber reference passes.
Export/import errors produce ERROR, never an inferred PASS.

```sh
python3 tools/layer-compare/gerber_reference.py target/release/dutchman-electronics --output gerber-results --kicad-cli kicad-cli
```

The full fixture run can add the same verdict to every row whose STEP reference
has invalid faces or solids:

```sh
python3 tools/layer-compare/kicad_layers.py target/release/dutchman-electronics --output kicad-results --gerber-reference
```

The STEP verdicts and PASS/FAIL counts stay unchanged. We add the Gerber column,
count the FAIL rows that pass against the Gerber (`fail_rows_passing_gerber` in
`results.json`), and exit 2 if a Gerber measurement ends in ERROR.

We require KiCad 10.0.8. We export Gerber X2 with `pcb export gerbers --layers
F.Cu,B.Cu,F.Mask,B.Mask,F.SilkS,B.SilkS,Edge.Cuts`, retaining attributes and the
absolute origin. We read planar polygons directly in `gerber_planar.py`, without
rasterization or the module's display tessellation and drawing budget. This
restricted measurement reader accepts the observed 4.6 mm absolute coordinates,
circular strokes/flashes, rectangular/obround flashes, rotated dark outline
macros, linear regions with even/odd contours, and ordered dark/clear polarity.
Unsupported commands produce ERROR. A region contour may touch itself: exports
join a fill's holes to its outline with zero-width cut-in lines, and QR fills run
one contour through shared module corners. We repair such a contour with a
zero-distance buffer, which keeps the enclosed area; an even/odd linework repair
loses 5.95 mm² of QR modules on `k10-qr-mask-probes`.
Circular apertures use 256 segments per circle. Macro polygons remain exactly
as exported, including their coarse arc tessellation.

Mask dark shapes describe openings. We subtract those from the original
package Board's drilled cap to form the coat, and intersect copper and
silkscreen with that cap. Ink is clipped at the board edge and cut at every
drill, even under tented mask, while mask openings leave it whole, as in KiCad's
STEP export and our package. A side with no mask export has no mask row. The
cap comes from our package, so this deliberately does not validate drill
correctness.
We retain missing/extra material polygons in `gerber-differences/*.geojson`.
Empty/nonempty failures state which layer is empty and both areas.

We plot a temporary copy with source objects typed `dimension` removed, preserving
all other objects, including tables, grouped shapes, and barcode captions.
This matches the STEP/package exclusion of dimensions. An X2-only dimension rule
is unavailable in these exports: copper dimensions share `NonConductor` with
retained graphics; mask dimensions carry no distinguishing aperture/object
attribute. We therefore use the source object type instead of excluding all
`NonConductor` material. The plotting copy is retained with the measurements.

The previous module-based reference reached the unchanged 200000-point drawing
budget on `bezier-step`, dropping 1475 areas. It also introduced coarse flash
polygons and an extra silkscreen clipping path. The direct reference avoids
that display path; no production reader or budget changes are part of this check.
We do not fit or shift coordinates, and both tolerances stay unchanged.

We select invalid faces/solids on the ten named problem boards, requiring exactly
17 invalid STEP rows. We also measure all layers on `bezier-step`,
`k10-holes-overlap`, and `zone-thermal`, requiring their original STEP verdicts
to be valid PASS controls. A changed invalid-row count or failing STEP control
is a coverage error. An output directory must be fresh to prevent stale files
from becoming reference material. Exit 0 means every additional check passes,
1 means a Gerber difference, and 2 means an export/import/coverage error. Original
STEP failures remain visible and do not determine this command's exit status.

### Measured results

Of the 17 invalid STEP rows, the Gerber reference passes the five QR rows
(`k10-qr-mask-probes` copper top and both masks; `k10-qr-small` mask top and
silkscreen top) with differences of 0.000001 mm or less. The ring rows
(`copper-rule-ring-*`, `copper-rule-custom-offset-drill`, `pad-arcs`,
`ring-fit-30`) fail on area alone, 0.69-1.64% with boundaries within 0.0056 mm
(0.0334 mm for the offset drill): KiCad's Gerber draws those rings as polygon
macros with enlarged inner radii (0.038574 mm² short on the 0.3 mm ring,
0.039076 mm² on the 0.4 mm ring), so the Gerber is no better a reference there.

Of the 14 control rows, 12 pass. `bezier-step` passes on all four rows
(0.2554%, 0.00694 mm), so the direct reader is not limited by the drawing budget.
Two silkscreen controls fail on the boundary alone: `zone-thermal` top (0.19%,
0.0117 mm) and `k10-holes-overlap` top (1.12%, 0.0154 mm). Their largest gaps
sit on letter edges, where KiCad's STEP export simplifies text outlines
and our package follows it, while the Gerber draws the exact strokes.
`k10-dims-tables` copper top (0.30%, 0.0187 mm) and mask top (0.0002%,
0.0187 mm) fail for the same reason: with dimensions left out, what remains is
the table borders, 0.002 mm wider in the Gerber, and text tops up to 0.0187 mm apart.

<!-- gerber-results-start -->

Invalid STEP rows: 17 (expected 17); control rows: 14.

| board | layer | reference mm² | package mm² | area diff % | Hausdorff mm | result | Gerber reference | details |
|---|---|---|---|---|---|---|---|---|
| bezier-step | copper top | 30.910057 | 30.910205 | 0.000476 | 0.000480 | PASS | PASS (0.255401 %, 0.006940 mm) |  |
| bezier-step | mask bottom | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS | PASS (0.000000 %, 0.000000 mm) |  |
| bezier-step | mask top | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS | PASS (0.000000 %, 0.000000 mm) |  |
| bezier-step | silkscreen top | 30.910057 | 30.910205 | 0.000476 | 0.000480 | PASS | PASS (0.255401 %, 0.006940 mm) |  |
| copper-rule-custom-offset-drill | copper bottom | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | FAIL (1.635172 %, 0.033369 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.21 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-custom-offset-drill | copper top | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | FAIL (1.635172 %, 0.033369 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.21 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-custom-offset-drill | mask bottom | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS | - |  |
| copper-rule-custom-offset-drill | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS | - |  |
| copper-rule-ring-w0.3-d0.3 | copper bottom | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | FAIL (1.642717 %, 0.005577 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-ring-w0.3-d0.3 | copper top | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | FAIL (1.642717 %, 0.005577 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-ring-w0.3-d0.3 | mask bottom | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS | - |  |
| copper-rule-ring-w0.3-d0.3 | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS | - |  |
| copper-rule-ring-w0.3-d0 | copper top | 0.915768 | 2.457170 | 168.317907 | 1.100482 | FAIL | FAIL (1.594904 %, 0.005577 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 168.318 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0366 vs module 0.0983 mm3) |
| copper-rule-ring-w0.3-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS | - |  |
| copper-rule-ring-w0.3-d0 | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS | - |  |
| copper-rule-ring-w0.4-d0.3 | copper bottom | 1.279656 | 3.162081 | 147.104030 | 1.150475 | FAIL | FAIL (1.259915 %, 0.005324 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.94 mm2; outline differs (area 147.104 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0512 vs module 0.1265 mm3) |
| copper-rule-ring-w0.4-d0.3 | copper top | 1.279656 | 3.162081 | 147.104030 | 1.150475 | FAIL | FAIL (1.259915 %, 0.005324 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.94 mm2; outline differs (area 147.104 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0512 vs module 0.1265 mm3) |
| copper-rule-ring-w0.4-d0.3 | mask bottom | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS | - |  |
| copper-rule-ring-w0.4-d0.3 | mask top | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS | - |  |
| copper-rule-ring-w0.4-d0 | copper top | 1.328494 | 3.210920 | 141.696149 | 1.150475 | FAIL | FAIL (1.231953 %, 0.005324 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.94 mm2; outline differs (area 141.696 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0531 vs module 0.1284 mm3) |
| copper-rule-ring-w0.4-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS | - |  |
| copper-rule-ring-w0.4-d0 | mask top | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS | - |  |
| k10-dims-tables | copper bottom | 62.420237 | 62.421208 | 0.001556 | 0.000481 | PASS | - |  |
| k10-dims-tables | copper top | 62.420259 | 62.421207 | 0.001519 | 0.000481 | FAIL | FAIL (0.303738 %, 0.018719 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only |
| k10-dims-tables | mask bottom | 17937.582558 | 17937.416116 | 0.000928 | 0.001921 | PASS | - |  |
| k10-dims-tables | mask top | 17936.421422 | 17937.416130 | 0.005546 | 0.761905 | FAIL | FAIL (0.000153 %, 0.018660 mm) | KiCad reference has 1 invalid face(s) covering 17717.56 mm2; outline differs (area 0.006 %; Hausdorff 0.7619050000000129 mm) |
| k10-dims-tables | silkscreen bottom | 62.420237 | 62.421208 | 0.001555 | 0.000481 | PASS | - |  |
| k10-dims-tables | silkscreen top | 62.420259 | 62.421207 | 0.001520 | 0.000481 | PASS | - |  |
| k10-holes-overlap | copper bottom | 5.581657 | 5.581655 | 0.000020 | 0.000001 | PASS | PASS (0.032686 %, 0.000493 mm) | volume: KiCad solids overlap (not fused), double count 42.4 % |
| k10-holes-overlap | copper top | 5.581657 | 5.581655 | 0.000020 | 0.000001 | PASS | PASS (0.032686 %, 0.000493 mm) | volume: KiCad solids overlap (not fused), double count 42.4 % |
| k10-holes-overlap | mask bottom | 1490.860473 | 1490.860474 | 0.000000 | 0.000001 | PASS | PASS (0.000117 %, 0.000493 mm) |  |
| k10-holes-overlap | mask top | 1490.860473 | 1490.860474 | 0.000000 | 0.000001 | PASS | PASS (0.000117 %, 0.000493 mm) |  |
| k10-holes-overlap | silkscreen top | 0.680828 | 0.680865 | 0.005538 | 0.003239 | PASS | FAIL (1.119829 %, 0.015405 mm) |  |
| k10-qr-mask-probes | copper top | 522.804756 | 526.035993 | 0.618058 | 0.827587 | FAIL | PASS (0.000010 %, 0.000001 mm) | reference contains 9 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 2 invalid face(s) covering 70.71 mm2; outline differs (area 0.618 %; Hausdorff 0.8275870000000013 mm); thickness/volume differs (ref 18.2982 vs module 18.4113 mm3) |
| k10-qr-mask-probes | mask bottom | 35502.932405 | 35507.342698 | 0.012422 | 0.809524 | FAIL | PASS (0.000000 %, 0.000001 mm) | KiCad reference has 2 invalid face(s) covering 35372.78 mm2; outline differs (area 0.012 %; Hausdorff 0.8095236366958716 mm) |
| k10-qr-mask-probes | mask top | 35495.013086 | 35507.342698 | 0.034736 | 1.523810 | FAIL | PASS (0.000000 %, 0.000001 mm) | KiCad reference has 2 invalid face(s) covering 35354.40 mm2; outline differs (area 0.035 %; Hausdorff 1.5238099999999972 mm) |
| k10-qr-mask-probes | silkscreen top | 33.378686 | 33.378686 | 0.000000 | 0.000000 | PASS | - |  |
| k10-qr-small | mask top | 1061.632656 | 1061.714289 | 0.007689 | 0.357143 | FAIL | PASS (0.000000 %, 0.000000 mm) | KiCad reference has 1 invalid face(s) covering 1057.47 mm2; outline differs (area 0.008 %; Hausdorff 0.3571428269739908 mm) |
| k10-qr-small | silkscreen bottom | 18.181817 | 18.181817 | 0.000000 | 0.000000 | PASS | - |  |
| k10-qr-small | silkscreen top | 51.796056 | 52.408594 | 1.182596 | 0.344827 | FAIL | PASS (0.000000 %, 0.000000 mm) | KiCad reference has 1 invalid face(s) covering 29.71 mm2; outline differs (area 1.183 %; Hausdorff 0.344827473834993 mm) |
| pad-arcs | copper bottom | 15.333051 | 15.408063 | 0.489214 | 0.005578 | PASS | - | copper past the board edge: both sides clipped to the board outline (reference 15.724920 -> 15.333051 mm2, ours 15.800256 -> 15.408063 mm2); rim counts are unclipped |
| pad-arcs | copper top | 21.230676 | 24.241554 | 14.181734 | 1.100482 | FAIL | FAIL (0.694275 %, 0.005577 mm) | reference contains 2 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 2 invalid face(s) covering 0.84 mm2; outline differs (area 14.182 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.8492 vs module 0.9697 mm3) |
| pad-arcs | mask bottom | 1484.666368 | 1484.588392 | 0.005252 | 0.005579 | PASS | - |  |
| pad-arcs | mask top | 1475.866942 | 1475.754913 | 0.007591 | 0.005579 | PASS | - |  |
| pad-arcs | silkscreen bottom | 1.813883 | 1.814078 | 0.010721 | 0.000481 | PASS | - |  |
| pad-arcs | silkscreen top | 1.769780 | 1.769953 | 0.009805 | 0.000481 | PASS | - |  |
| ring-fit-30 | copper top | 0.915768 | 2.457170 | 168.317907 | 1.100482 | FAIL | FAIL (1.594904 %, 0.005577 mm) | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 168.318 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0366 vs module 0.0983 mm3) |
| ring-fit-30 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | - |  |
| ring-fit-30 | mask top | 1497.576463 | 1497.542829 | 0.002246 | 0.005579 | PASS | - |  |
| zone-thermal | copper bottom | 1.959995 | 1.960001 | 0.000264 | 0.000373 | PASS | PASS (0.119320 %, 0.000498 mm) |  |
| zone-thermal | copper top | 795.056708 | 795.082100 | 0.003194 | 0.005007 | PASS | PASS (0.000176 %, 0.000498 mm) |  |
| zone-thermal | mask bottom | 1497.991055 | 1497.991050 | 0.000000 | 0.000001 | PASS | PASS (0.000098 %, 0.000498 mm) |  |
| zone-thermal | mask top | 1497.991055 | 1497.991050 | 0.000000 | 0.000001 | PASS | PASS (0.000098 %, 0.000498 mm) |  |
| zone-thermal | silkscreen top | 0.604411 | 0.604482 | 0.011815 | 0.000478 | PASS | FAIL (0.191758 %, 0.011732 mm) |  |

<!-- gerber-results-end -->

## Altium packages against Altium's Gerber X2

Altium's STEP export carries no layers, so for Altium boards the layer reference
is Altium's own Gerber X2. With a release module and a fresh output folder:

```sh
python3 tools/layer-compare/altium_gerber.py target/release/dutchman-electronics --output altium-gerber-results
```

We read `all-features` and the single-layer boards ourselves (`--copper all
--accept-overlay laminate`) and compare every copper, solder mask, and silkscreen
overlay. Layers are classified by the X2 `FileFunction`; the two plain Gerber
plane files carry none, so their layer is the one their README states. Paste is
not compared: packages have no paste overlay.

For the full export set the board cap comes from the Gerber files alone: the
profile's outline less the non-plated drill image and the holes of the plated
drill file. Both sides are clipped to it. As in our Altium overlays, pad holes cut
every layer, a via hole cuts inner copper, and it cuts an outer face only where
the Gerber mask opens over it. Ink is also cut at the mask openings; what the
Gerber draws there is reported as a stated difference. The `board` rows compare
that cap, with every hole, against our board solid. Single-layer references have
no drill files, so both sides are clipped to our board solid's cap.

PASS requires net area difference <= 0.5 % and boundary Hausdorff <= 0.01 mm.
STATED means those limits hold but the Gerber draws ink we leave out. Every FAIL
gets signed difference polygons and its Hausdorff witness under `differences/`.
Exit codes: 0 = no FAIL, 1 = some layer fails, 2 = a measurement error. Results
are in [our measured comparison](../../docs/altium-gerber-layers.md).

The JSON report also includes `cutout_pullback`: measurements of the round
cutout region and its 1.016 mm edge pen in both original X2 planes. We check the
recorded coordinates against the fixture's nominal 1.5 mm radius and reject a
changed layout. These diagnostics do not alter the reference image, comparison
limits, or PASS/FAIL results. The measured circumscribed polygon and the status
of the package witness investigation are recorded in the comparison document.

Gerber signed differences under each board's `gerber-differences/` directory
include individual missing/extra polygons with areas and bounds, the certified
Hausdorff witness (`worst.source`, `worst.target`, direction, and distance),
and P99. Coordinates use millimeters, Y up, at the shared export origin.
Empty comparisons have no finite witness. These diagnostics do not change
any verdict or reconstruct exact arcs from exported polygon macros.

## Eagle CAM preparation

The initial `eagle_crosscheck.py` helper compares copper and mask coating unions
from two packages made by our readers. See [the current status](../../docs/eagle/crosscheck.md)
and [reference inventory rules](../../fixtures/eagle/GERBERS.md). It performs no
fetches. Individual feature attribution, outline, and hole reporting are unfinished;
its output must not be cited as a completed public-board cross-check.

For the single pinned Eagle panel cross-check, run
`tools/layer-compare/run_eagle_crosscheck.sh` on the build host with
`DUTCHMAN_EAGLE_BOARDS` and `DUTCHMAN_EAGLE_GERBERS` set. It prints tables and
retains packages, neutral reader geometry, and all notes under
`.lane/eagle-crosscheck`. See [the measurement status](../../docs/eagle/crosscheck.md)
for exclusions, pending feature attribution, and the rejected drill syntax.
