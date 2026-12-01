# KiCad's STEP silkscreen outline

KiCad does not write a silkscreen layer's polygon into its STEP file as it is.
It unites the raw stroke polygons of the layer, cuts the drills, and then its
STEP writer simplifies every ring of the result: it leaves out vertices that
lie on a straight run, and it replaces short runs of vertices that share a
circle with that circle. Glyph curves made of straight font strokes therefore
come back as circles that bulge past the strokes. The "2" of our CC0
stk-4layer board is the clearest case: the four inner corners of its top
form an isosceles trapezoid, so they share one circle (radius 0.317422 mm),
and KiCad writes that circle 0.0176 mm above the straight edge between the
middle two corners. That was the row's whole 0.017143 mm difference.

We measured this only from KiCad 10.0.8's own output for our CC0 test boards.
For each board we compared the united layer polygon that KiCad's scripting
module returns (used as a tool, `ConvertBrdLayerToPolygonalContours`) with the
edges of KiCad's STEP export of the same board, vertex by vertex. Every STEP
edge end is a vertex of that polygon. No KiCad source was consulted.

## The raw polygon

Each text stroke is a rectangle with polygonal round caps: both tangent points
of each side, and between them cap vertices on the circle at half-step offsets,
with `N = 8 * ceil((2*pi / (2*acos(1 - 0.005/r))) / 8)` steps per circle for
pen radius `r` (8 for 0.05 and 0.0625 mm, 16 for 0.075 to 0.25 mm). The cap
phase follows the stroke direction. The strokes of all texts on the layer are
united; a pad drill (the same half-step polygon of the drill circle) is cut
from the united ink before the STEP writer simplifies it.

## The STEP writer's rules

Outlines run clockwise and holes counter-clockwise (Y up). Lengths are in
millimeters.

1. **Start.** An outline is processed from two vertices before the end of its
   top row; a hole from the end of its top row. (The top row is the run of
   topmost vertices that holds the leftmost of them.)
2. **Chords.** From the start, each kept vertex reaches as far along the ring
   as it can while every skipped vertex lies less than 0.003 mm from the chord.
3. **Circles.** From each kept vertex, four kept vertices in a row become one
   circle when all of these hold:
   - the circle goes through the first, third and fourth of them;
   - every raw vertex between the first and the fourth lies less than
     0.003 mm from it;
   - the ring turns the same way at both inner vertices, by at most 46 degrees;
   - the longest of the three chords is at most four times the shortest;
   - the circle through each three consecutive vertices agrees with it to
     less than 0.006 mm in center and radius.

   On the bottom side, when the raw vertices of such a run stray more than
   0.002 mm from its circle and the run starting one kept vertex later fits
   closer, KiCad takes the later run (the skipped runs we saw strayed 0.00206
   to 0.00216 mm, the taken ones 0.00112 to 0.00196 mm). On the top side it
   kept the earlier run in every such case we found (the R of
   k10-one-resistor, the turned g of text-plain twice), including a mirror
   image of a bottom-side case on one-bottom-resistor. We record this as an
   observation of three cases on each side, not as an explanation.

   The circle then takes in further kept vertices only while they lie less
   than 0.0001 mm from it (the cap circles), and is written through its first,
   middle and last vertices. A circle that runs into the start and the one
   that runs out of it are written as one circle.
4. **Crossing.** A ring that its circles would make cross itself is written
   with straight edges only. On our silk-clip-drill board the drill leaves a
   0.004 mm sliver of the J's stem; KiCad writes that J without any circle,
   caps included, while the 1 beside it keeps its circles.

## How well the rules reproduce KiCad

Starting from KiCad's own united polygon, the rules reproduce every STEP edge
of a ring (same vertices, same lines and circles) for 178 of the 200 rings on
the text-plain board's top, 10 of 12 on its bottom, and all rings of the
smallest glyph probes. On boards with a wider mix of glyphs they reproduce
fewer rings exactly (24 of 90 on text-strings, 37 of 92 on k10-all-features
top), but the differences are mostly one vertex at the end of a run, which
moves the outline by less than 0.003 mm. Measured against KiCad's STEP faces,
the emulated outline of KiCad's own polygon gives:

| Board, layer | Raw polygon: area / Hausdorff | Rules applied: area / Hausdorff |
|---|---|---|
| text-plain, bottom | +0.487 % / 0.018974 mm | -0.022 % / 0.011685 mm |
| text-plain, top | +0.723 % / 0.013342 mm | +0.015 % / 0.021072 mm |
| stk-4layer, bottom | +0.508 % / 0.017162 mm | +0.285 % / 0.006589 mm |
| k10-pad-shapes, top | +0.730 % / 0.006445 mm | +0.023 % / 0.002718 mm |
| k10-one-resistor, top | +0.504 % / 0.012140 mm | +0.120 % / 0.008861 mm |

## What the rules do not reproduce

- **The start vertex.** KiCad's own polygon begins right after one top row,
  and on the text-plain board the STEP writer starts two vertices before that
  row's end. On text-strings and the k10 boards it more often starts right
  after it (66 of 92 rings). We found no geometric rule that picks between
  them; a different start moves at most one vertex near it.
- **Broad circles over long straight edges.** On text-strings, KiCad writes
  the left side of each J as one circle from (134.315146, -135.746484) to
  (134.358043, -136.440741), center (135.033962, -136.050523), radius
  0.780472 mm, through four kept vertices, although its middle chord is the
  0.553 mm straight stem (19 times its shortest chord) and a raw vertex is
  0.005 mm off the circle. The circle bulges 0.0502 mm past the stem; our
  rules keep the stem straight. The broad g circle of the text-plain board
  (radius 1.342 mm at size 3) is the same effect. Loosening the tolerances
  to accept these breaks the stroke ends and caps of every other board.
- **Which of two overlapping runs.** Where two four-vertex runs one kept
  vertex apart both pass, the run KiCad writes depends on where its pass
  starts. On one-bottom-resistor and on the R of k10-one-resistor the same two
  runs (mirror images) are resolved differently, and each ring is reproduced
  exactly only when the pass starts at KiCad's circle. The bottom-side rule
  above covers the cases we found; it is an observation, not a derivation.

## Result in the layer comparison

With these rules in the package, the layer comparison of our 60 KiCad test
boards (342 rows, limits unchanged) goes from 279 PASS / 63 FAIL to 306 PASS /
36 FAIL, and no passing row fails. All fifteen stk boards' bottom silkscreen
rows pass (Hausdorff 0.017143 to 0.006574 mm, area 0.894 to 0.241 %), as do
the k10 text rows whose ink was 0.7 to 1.2 % small. Silkscreen circular-edge
failures drop from 80 to 72. The remaining rows are listed in
[the residuals](kicad-layer-residuals.md).

## Scope in the package

The package applies these rules to KiCad stroke-font text on the silkscreen
layers (not to knockout texts, whose boxes keep their own model). Silkscreen
lines, arcs, circles and filled shapes keep their earlier measured models;
they already matched KiCad within the comparison limits.
