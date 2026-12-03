# tscircuit feature gaps

We added a CC0 feature probe to find geometry that ordinary component boards
leave untested. We correct filled silkscreen rectangles, polygon plated pads
and their offset drills, and the diameter of a via described only in a trace
route. We retain the remaining differences below rather than claiming a full
viewer match.

## Coverage and reference

We reviewed the seven sources in `crates/tscircuit-json/tests/boards` and the
four synthetic sources used by the existing comparison: thick four-layer,
holes/cutouts, silkscreen text, and rotated components on both sides. Those
11 boards cover ordinary component footprints, circular vias, circles,
rectangles, an L outline, and a pill plated hole. They do not establish
coverage of arbitrary shapes or every optional field.

The new [probe sources and known dimensions](../crates/tscircuit-json/tests/boards/feature-sweep/README.txt)
cover rotated rectangular and pill pads, polygon SMT and plated pads, offset
drills, oval/pill holes, rotated cutouts and plated slots, all nine text
anchors, text rotation and bottom text, filled and rounded silk rectangles,
a silk path, top and inner copper pours, routed and explicit vias, fabrication
notes, courtyards, and a separate two-board panel. Both sources have generated
Circuit JSON beside them; Rust tests need no CLI.

We observed exports from @tscircuit/cli 0.1.2491, tscircuit 0.0.3303,
circuit-json 0.0.564 and circuit-json-to-gltf 0.0.169. We consulted the public
MIT @tscircuit/props 0.0.746 type declarations to select source options; we
copied no implementation code. Our evidence is our own generated board and
its STEP/GLB exports. No KiCad implementation or vendor SDK was consulted.

We used the existing body, layer and viewer comparison programs described in
[the earlier comparison](tscircuit.md#earlier-comparison-with-tscircuits-step-export).
The body comparison checks STEP and independently exported GLB. The layer
comparison reconstructs copper from Circuit JSON: tscircuit STEP contains no
copper, mask or ink. Viewer textures provide independent ink/color observations.
We retain the [before-correction measurements](measurements/tscircuit-feature-sweep-before.json),
including individual openings and texture samples. We also retain the
[corrected-package measurements](measurements/tscircuit-feature-sweep-after.json),
using the same coordinate mapping `(x, y, z - 1 mm)`. We do not align individual features.

## Priority and differences

Priority describes expected use in board designs, not measured market share.
The 11-board set is too small to estimate frequency. “Corrected” describes the
reader regressions and the feature-probe package measurements below.

| Priority / feature | Observation and measurement | Disposition |
|---|---|---|
| High: filled silkscreen markings | A 6 × 4 mm rectangle at (15,28) becomes only an outline. Its intended interior is 24 mm². GLB texture pixels at (15,28) and (15,27) are white; (15,25.9) is mask green. | Corrected: `Graphic::Area` carries the filled contour instead of four pen strokes. The corrected package measures 24.000 mm² inside those bounds. Rounded rectangles retain their corner radius. Filled circles supplied directly in Circuit JSON use the same area path. |
| Medium: custom plated pads | The 4 × 4 mm polygon pad at (-40,-12) and its 1 mm drill at (-39.5,-12) were dropped. STEP and GLB both contain that drill. GLB texture at (-41,-13) is pad gold. | Corrected: local polygon coordinates become board coordinates; the offset drill stays separate from the copper contour. Tests derive the four corners, center and diameter from the fixture. Package copper measures 15.215162 mm² on each face, versus exact 16−π/4 = 15.214602 mm²; the offset drill is open on both faces. |
| Medium: oval plated and nonplated holes | A 3 × 1 mm oval drill is an ellipse in GLB (sampled 2.329373 mm²), but a pill here (sampled 2.784402 mm²). The 4 × 2 mm nonplated oval is 6.211658 mm² in GLB versus 7.139526 mm² here. | Still approximated; now explicitly reported as Warning. Exact ellipse areas are 3π/4 and 2π mm². Pill areas are 2+π/4 and 4+π mm². The plated oval's outer copper is also approximated. |
| Medium: inner copper stack | Four layers are preserved; the 19.6 × 9.6 mm inner1 pour is read. Layer depths are evenly spread through 2 mm rather than derived from a manufacturing stack. | Existing Info note identifies the assumption. Neither this Circuit JSON nor STEP provides a measured dielectric stack. |
| Lower: route-only via diameter | Exported route fields are `outer_diameter=1.3` and `hole_diameter=0.7`. Our route reader defaulted the outer diameter to 0.6, a 0.7 mm diameter error. Normal exports also provide a separate explicit via, which already overrides this path. | Corrected field alias; regression isolates the route without the duplicate explicit via. Legacy `via_diameter` remains accepted. |
| Lower: panels | The panel exports two 20 × 20 mm boards at x=-15 and +15, plus a 60 × 30 mm panel record. We retain only the first outline and currently process elements from both boards. | Unsupported and reported. Correct panel support needs board membership and separate substrate bodies; the first-outline result must not be treated as a complete panel. |
| Fabrication-only: courtyards and fabrication notes | Probe emits two courtyards and three fabrication notes, all omitted from the neutral model with Dropped notes. | Deliberate current scope; no matching physical feature was established in the exported 3D board. |
| Fabrication-only: paste | Ten generated paste records are omitted with a Dropped note. | Existing scope; paste is not a physical layer in this 3D comparison. |

## Export and comparison limitations

The filled outline is 8000 mm² in both outputs, with zero bounds difference.
The 100 × 80 × 2 mm substrate has zero center/extent difference. Before the
corrections its volume differs by -0.097618% from STEP and -0.054815% from GLB.
These small total-volume differences do not excuse the missing polygon drill.

STEP reports 11 internal openings, GLB 12 and the old module 14. Both references
include the missing polygon drill. STEP omits the oval nonplated hole, the
circular drill in the rectangular plated pad, and both vias. GLB omits both
vias and the rotated rectangular-pad slot. We preserve those explicit input
drills. We do not make our board less drilled to match an incomplete export.
The corrected package measures 15 openings. The added polygon drill measures
1 × 1 mm at (-39.5,-12), with sampled area 0.784402 mm². Its STEP and GLB
reference centers and bounds agree. Corrected substrate volume is
15805.430536 mm³: -0.107546% against STEP and -0.064747% against GLB. Body
center and extent differences remain zero; the filled outline remains 8000 mm²
with zero bounds or symmetric difference. The raw body color and opening-count
failures remain failures; these exports omit explicit drills listed above.

GLB uses polygonal walls: the round 1 mm drill measures 0.776459 mm², compared
with our sampled STEP area 0.784402 mm² and exact π/4 mm². The 1 × 3 mm pill
measures 2.723692 versus 2.784402 mm². Those sampling differences are distinct
from our incorrect oval-as-pill interpretation. STEP board color is #339933;
our #386f50 follows the existing viewer palette. We retain the raw STEP color
failure in the evidence.

Before correction, the existing copper cross-check reported PASS with 0.023%
bottom and 0.007% top symmetric difference. After correction, that unchanged
helper reports FAIL: bottom 33.958% (44.836/60.046 mm² reference/package), top
7.074% (215.278/230.485 mm²). It explicitly reports that
`hole_with_polygon_pad` was not rebuilt. The added copper is therefore missing
from the helper's reference, rather than misplaced in the package.

We retain those raw failures and a separate targeted cross-check. We add only
the documented 4 × 4 mm polygon, minus its offset 1 mm circular drill, to the
helper's reference on both faces. This yields bottom 60.050196/60.046147 mm²
and 0.017728% symmetric difference; top 230.492750/230.484848 mm² and
0.006308%. Both pass the existing 1% copper tolerance. This check still shares
the helper's pill interpretation of oval holes and does not validate ellipses.

The whole-viewer look comparison still fails with `KeyError('x')` on this
broader fixture; polygon SMT pads have points instead of x/y. Direct GLB texture
samples remain white at (15,28) and (15,27), green at (15,25.9), and gold at
(-41,-13) on both copper faces. We measured the corrected package's filled
rectangle and polygon copper directly above. Full ink, anchor and pad
comparisons remain limited by the comparison helper; we do not claim its suite
passed.

Some requested options cannot be exercised through this installed source API:
cutout `cornerRadius` is not emitted, and `silkscreencircle isFilled` is not
emitted. The latter remains in the probe to record this exporter behavior.
A courtyard pill type exists in the public props but `courtyardpill` is not
registered and its export fails; the executable probe excludes it. Board
outline points expose coordinates and castellations, but no arc field in this
props version. Existing polygon outlines remain covered by `shaped-outline`;
we do not invent an arc field or claim arc coverage.

## Verification remaining

We added offline reader regressions for generated filled ink, polygon pad and
drill placement, route-only via dimensions, explicit oval degradation, malformed
polygon pads, filled shapes without a pen, and panel omission notes. Formatting
and whitespace checks pass. Strict Clippy, Rust tests, package-level comparisons
of the corrections and the frozen Altium identity check remain for CI. We changed
only the tscircuit reader; no shared geometry, package policy or Altium hashes
were changed. We have not rerun the full 11-board set and do not replace its
previous baseline with these probe results.
