# KiCad 10 feature gaps

We made the CC0 `k10-feature-sweep` board to extend the existing fixtures, then
compared its reader package with KiCad 10.0.8 STEP. Its README lists every
coordinate, the features already covered elsewhere, and the geometric derivations.
We used tracks, pads, zones, silkscreen, and soldermask in the reference. No part
models are attached. The full baseline measurements are in
[kicad-feature-gaps-baseline.json](kicad-feature-gaps-baseline.json).

This is a targeted feature inventory, not an exhaustive KiCad compatibility claim.
The ranking below is an engineering estimate of everyday board usage, not a
frequency measurement across third-party boards. We rank physical drawing defects
first; documentation and electrical metadata do not acquire material in STEP.

## Ranked drawing gaps

| Priority | Feature | Baseline difference | Change / remaining work |
|---|---|---|---|
| 1 | Rounded graphic rectangles, often used in component outlines and artwork | Radius 1 was ignored. Each filled 8 x 5 rectangle gained 0.858407346 mm²; the corner boundary error is 0.414213562 mm. The stroked rectangle had square rather than circular corners too. | We retain four exact quarter arcs and their straight edges for board and footprint graphics. Radius is limited to half the shorter side. Reader tests check the saved board's radius and centers. |
| 2 | Bézier artwork on silk or copper | Both curves dropped with a counted note. Combined top copper boundary error 12.138402215 mm; top silk 16.099954440 mm. | We retain open paths and use the measured curvature/tangent steps, then unite the raw stroke polygons before the STEP chord and circle passes. Recovered circles require at least ten degrees of sweep. The eight CC0 curve controls and separate circular wedges document the derivation. Paths are limited to 4096 chords; singular curvature uses bounded control-hull subdivision. An Info note identifies the approximation. |
| 3 | Curved/faceted copper boundaries | Bottom copper already passes: boundary error 0.005007208 mm, net area difference 0.001774383%. Reference has 10 circular edges, package detects 9. | Remaining polygon/circular-edge representation differences; the layer's union-area test passes. |
| 4 | Bold italic mirrored multiline stroke text | Bottom silk already passes: boundary error 0.000493328 mm, area difference 0.002956404%. | Small stroke polygon differences remain. |

These baseline measurements precede the reader changes. With the measured
Bezier strokes, all six feature-sweep layers pass the outline check. Top copper
has a boundary error of 0.004837 mm and net area difference of 0.038%; top
silkscreen has a boundary error of 0.001921 mm and net area difference of 0.145%.
Circular-edge totals remain 27 KiCad / 31 package for top copper and 23 / 31
for top silk. These combined layers include rounded rectangles as well as curves;
the isolated Bezier controls below pass the stronger boundary and edge-count checks.

## Complete probe inventory

| Probe item / option | Reader behavior and note | STEP comparison |
|---|---|---|
| Hatched B.Cu zone, thickness 0.5, gap 1, angle 45° | Saved fill read, including its holes and bridges; no hatch-specific drop | Filled area 155.7860677273865 mm²; bottom copper comparison passes as above |
| Board keepout / rule area, no fill/tracks/vias | Dropped note: `1 keep-out zone(s) (they hold no copper)` | Rule outline has no STEP material; its exclusion is already in the saved fill |
| Net tie group `1,2` | Both touching pad shapes read; group metadata receives a counted Info note | Net-tie pads have the same physical geometry; no connectivity semantics in the neutral model |
| F/B.Fab and F/B.CrtYd footprint rectangles | Four counted Dropped notes, one per layer | Reference has no corresponding material; no physical geometry missing |
| F.Paste-only SMD pad, diameter 3 | Dropped note: `1 pad(s) with no copper layer and no hole` | Paste-only area is 9*pi/4 = 7.068583471 mm²; STEP has no paste material |
| NPTH with 3 mm copper and 1 mm drill | Copper annuli and hole read; no plating added | Annulus 2*pi mm² per side; no missing annulus or mask opening detected |
| Locked rectangles and texts | Geometry retained; lock metadata receives a counted Info note | Lock does not change exported geometry |
| Hidden footprint fields | Suppressed as saved; values used for text resolution without a loss note | No exported field geometry |
| Board text visibility control `HIDDEN` | KiCad saves no hide flag for this board-text setting; the literal text remains visible | Both strings are exported; this is not evidence for hidden board-text support |
| Mirrored multiline bold italic bottom text | Read, including saved 0.2 mm bold stroke | Bottom silk passes as above |
| U1 without a model | Package Dropped note: `1 component(s) have no 3D model and are not in the package: U1` | No reference model exists; generic body inference remains outside this probe |
| Default stack-up | Info: default stack-up assumed; materials/copper weights not read | Substrate top 1.51 mm; all six compared layer Z ranges match |

We count the one net-tie group and four locked objects as Info notes. They do not
explain a STEP shape difference. We leave electrical-rule semantics for a separate
model change. The [reader loss audit](reader-loss-audit.md) lists the record types
and the deliberate exclusion of bookkeeping and hidden display fields.

## Baseline layer totals

| Layer | Reference mm² | Package mm² | Boundary error mm | Verdict |
|---|---:|---:|---:|---|
| Copper top | 59.418066044 | 57.751353784 | 12.138402215 | FAIL |
| Copper bottom | 162.070029910 | 162.067154167 | 0.005007208 | PASS |
| Mask top | 2386.655501513 | 2386.655488112 | 0.000001466 | PASS |
| Mask bottom | 2392.934540908 | 2392.934540213 | 0.000000633 | PASS |
| Silk top | 46.857940985 | 45.093022447 | 16.099954440 | FAIL |
| Silk bottom | 4.967214488 | 4.967361339 | 0.000493328 | PASS |

Top copper also has a baseline volume difference of -2.738837510%; its missing
curve and incorrect corners affect the volume as well as the outline. All
compared Z ranges agree. Mask boundary differences are below 0.000002 mm.

## Bezier STEP measurements

We added `bezier-step` with eight paired copper/silk controls: the sweep curve,
two widths; quarter and double scales, an arch, shallow curvature, and a straight
control. Their README derives the curvature step and midpoint tangent test.
The same rule reproduces all measured centerline vertices to 0.000001 mm.
STEP writes round ends and also circles along the sides; its circles are
recovered from polygon vertices rather than exact cubic edges. Both layers
produce the same edges for these isolated controls.

| Curve | Centerline chords | STEP lines | STEP circles |
|---|---:|---:|---:|
| Sweep / thin | 49 | 67 | 11 |
| Wide | 49 | 65 | 12 |
| Quarter scale | 25 | 36 | 6 |
| Double scale | 71 | 117 | 8 |
| Arch | 55 | 70 | 10 |
| Shallow | 10 | 20 | 2 |
| Straight | 1 | 2 | 2 |

The `bezier-circle-threshold` wedges isolate the ten-degree minimum arc sweep.
Without it the double-scale and arch controls both receive twenty circles.
With it, reconstruction from the measured raw polygons gives every line and
circle count above. Package boundary tests compare the recorded STEP edges
against both copper and silk, with a 0.001 mm limit. This is agreement with
STEP's approximation, not a 0.001 mm bound against the mathematical cubic.

The isolated `bezier-step` package passes all four layer rows and their
circular-edge checks. Copper and silk each retain exactly 62 circular edges,
matching STEP. Each has a measured boundary error of 0.000480 mm and edge P99
of 0.000037 mm; the symmetric area difference is 0.002%. Both mask rows are
unchanged. The recorded-edge unit tests additionally check every individual
curve on both layers within 0.001 mm. Rounded-rectangle and bottom-copper
differences remain separate from these isolated Bezier measurements.
