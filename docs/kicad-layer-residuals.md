# Remaining KiCad STEP differences

We retain the failures below under the unchanged comparison limits. We summarize the layer comparison in [our layer measurements](kicad-layer-comparison.md). Distances include hole boundaries; coordinates use millimeters, X right and Y up. These measurements do not waive the remaining differences.

| Board | Layer | Hausdorff mm | Net area difference % | Worst direction | Worst reference/package boundary points |
|---|---|---:|---:|---|---|
| k10-text-vars | copper top | 0.016886 | 0.991 | reference to module | (109.316416, -159.800415) → (109.316416, -159.783529) |
| k10-text-vars | silkscreen bottom | 0.012039 | 0.012 | reference to module | (140.978810, -174.370948) → (140.970297, -174.362435) |
| k10-text-vars | silkscreen top | 0.011426 | 0.016 | reference to module | (111.161678, -152.142202) → (111.169758, -152.150281) |
| pad-arcs | copper top | 1.100482 | 14.182 | module to reference | (118.928394, -108.980094) → (118.175063, -108.177877) |
| text-strings | silkscreen top | 0.011895 | 0.004 | reference to module | (131.550793, -184.727333) → (131.542382, -184.718922) |

Silkscreen text follows KiCad's STEP outline simplification
([its rules](kicad-step-outline.md)): the united stroke ink loses the vertices
that lie within 0.003 mm of a chord, the drills are cut from what is left, and
runs of vertices that keep within 0.001 mm of the circle through their first
three become circles, as KiCad's writer does. The first version of these rules
fixed 27 rows (all fifteen stk boards' bottom silkscreen and twelve k10 and
plain boards' text rows). Remeasuring the circle rule on CC0 probe polygons,
and cutting the drills after the chord pass, fixed 17 more: the silkscreen of
k10-all-features (both sides), k10-dnp, k10-model-placements (both sides),
k10-one-thru-hole-pads, k10-pad-shapes-turned bottom, k10-silkscreen,
k10-zone-thermal, model-placements (both sides), pad-arcs bottom,
pad-shapes-turned bottom, silkscreen, text-plain (both sides) and
text-sweep-plain. The bottom silkscreen of k10-copper-shapes, k10-oval-drills,
k10-footprint-zone and k10-mask-shapes held one footprint Reference at 150 on
a flipped footprint; with footprint texts turned upright as KiCad draws them
([text metrics](kicad-text-metrics.md), "Footprint texts read upright") they
pass too. Knockout texts go through the same writer after their raw stroke ink
is cut out of a box grown from the raw ink's bounds
([knockout texts](kicad-step-outline.md#knockout-texts)); with the remeasured
rules all three knockout rows pass. Starting the circle pass two kept vertices
before the end of the kept ring's top row, or at a corner after that vertex,
and stopping the circle over the seam at the chord pass's start (measured on
our CC0 silk-start boards), fixed the silkscreen of k10-padstack bottom and of
user-like and user-like-edge (both sides). Placing top- and bottom-justified texts in
KiCad's own text box ([text metrics](kicad-text-metrics.md), "Vertical
justification") fixed text-justify top. Before the embedded-font follow-up, this reached 336 PASS /
6 FAIL over 342 rows, from 310 / 32, without losing a passing row.

The remaining silkscreen text rows have these causes:

- **KiCad's union vertices** (text-strings top, k10-text-vars top and
  bottom). Started from KiCad's own polygon, the rules reproduce every STEP
  edge of the rings at these worst points, so the difference is in our united
  stroke outline. Each worst point is on the same small closed glyph, 0.34 mm
  across: the "." of "0.1uF" on text-strings, which KiCad draws as five strokes
  whose round caps meet at the corners of a small diamond. KiCad writes its
  outline as four broad circles (radius 0.22 to 0.23 mm), ours as straight
  sides with round corners, 0.011 to 0.012 mm apart. Our united outline of the
  dot has KiCad's shape (within 0.0001 mm) but 28 vertices where KiCad's has
  36: KiCad's union adds vertices partway along straight edges, and pairs a few
  nanometers apart, where the coinciding cap edges of different strokes cross.
  Those vertices change which vertices the chord pass keeps, and so where the
  circles over the dot start and end. Where KiCad adds them depends on how its
  stroke ends round to whole nanometers: uniting five plain graphic segments of
  the same diamond in KiCad gives 32 vertices, and moving one stroke end by
  1 nm gives 24. Our placement is not exact to the nanometer, so we do not
  reproduce these vertices.

The embedded-font row now passes with fixed nominal TrueType hinting and
adaptive quadratic sampling. Its worst boundary difference falls from
0.014991 to 0.004014 mm, and its symmetric ink difference from 1.366702%
to 0.117895%. The full comparison is 337 PASS / 5 FAIL over 342 rows, without losing a
passing row. We record the derivation and the unresolved stricter probe target in the [font sweep](kicad-embedded-font-probes.md).

The two copper rows, pad-arcs top and k10-text-vars top, come from KiCad's STEP export fitting its own polygons back into circles: on pad-arcs it replaces the top rings' 1.35 mm outer edge with a smaller, off-center circle (its solder mask keeps the whole ring), and on k10-text-vars it joins the straight strokes of a "u" into one 0.433996 mm circle. [The ring probes](kicad-ring-fit-probes.md) isolate the first and record the second; we keep the geometry the file describes.

We still see custom-pad ring fragments, offset fits, and outer pad rims counted
at two package heights. See [the geometry measurements](kicad-padstack-zone.md),
[ink findings](kicad-ink-findings.md), and [copper rims](kicad-copper-rims.md)
for their measured causes.

| Remaining circular-edge rows | Count |
|---|---:|
| copper | 29 |
| mask | 3 |
| silkscreen | 46 |

## Nanometer union follow-up

After the embedded-font follow-up, the full comparison is
**337 PASS / 5 FAIL over 342 rows**, with no passing row lost. The
three stroke-text rows remain unresolved. Our [nanometer measurements](kicad-union-nm.md)
record stroke ends, cap rounding differences and crossing vertices confirmed
in the reference STEP. Final coordinate rounding alone does not establish
KiCad's placement or union behavior.
