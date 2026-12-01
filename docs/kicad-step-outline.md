# KiCad's STEP silkscreen outline

KiCad does not write a silkscreen layer's polygon into its STEP file as it is.
It unites the raw stroke polygons of the layer, and its STEP writer
simplifies every ring of the result: it leaves out vertices that lie on a
straight run, cuts the drills, and replaces runs of vertices that share a
circle with that circle. Glyph curves made of straight font strokes therefore come
back as circles that bulge past the strokes. The "2" of our CC0 stk-4layer
board is a small case: the four inner corners of its top form an isosceles
trapezoid, so they share one circle (radius 0.317422 mm), and KiCad writes
that circle 0.0176 mm above the straight edge between the middle two corners.
The "J" of our text-strings board is a large one: KiCad writes its left side,
from the bottom curve over the 0.553 mm straight stem to the first facet of
the top cap, as one circle of radius 0.7805 mm that bulges 0.050 mm past the
stem.

We measured this only from KiCad 10.0.8's own output for our CC0 test boards.
For each board we compared the united layer polygon that KiCad's scripting
module returns (used as a tool, `ConvertBrdLayerToPolygonalContours`) with the
edges of KiCad's STEP export of the same board, vertex by vertex. Every STEP
edge end is a vertex of that polygon. Where the boards left a rule open we drew
CC0 probe polygons whose cases differ in one number (a step angle, a radius,
or one vertex moved along its radius by a fraction of a micron), and read what
KiCad wrote for each. No KiCad source was consulted.

## The raw polygon

Each text stroke is a rectangle with polygonal round caps: both tangent points
of each side, and between them cap vertices on the circle at half-step offsets,
with `N = 8 * ceil((2*pi / (2*acos(1 - 0.005/r))) / 8)` steps per circle for
pen radius `r` (8 for 0.05 and 0.0625 mm, 16 for 0.075 to 0.25 mm). The cap
phase follows the stroke direction. The strokes of all texts on the layer are
united. A pad drill (the same half-step polygon of the drill circle) is cut
from the ink in the middle of the STEP writer's work: after its chord pass,
before its circles (rule 3 below).

## The STEP writer's rules

Outlines run clockwise and holes counter-clockwise (Y up). Lengths are in
millimeters.

1. **Start.** The chord pass starts right after the top row of an outline. On
   a hole it starts at the end of the top row, or right after it when the row
   is one vertex. (The top row is the run of topmost vertices; where several
   runs are equally high, it is the one that holds the leftmost of them,
   except that of several one-vertex tops it is the rightmost.) The circle
   pass starts at the first kept vertex that is at most three raw vertices
   before the chord pass's start; on an outline whose top row is a round
   cap, that is two vertices before the end of the row. The chord pass's start
   is where KiCad's own polygon begins on almost every text ring we compared.
2. **Chords.** From the start, each kept vertex reaches as far along the ring
   as it can while every skipped vertex lies less than 0.003 mm from the chord.
3. **Drills.** The drills are cut from the rings of kept vertices, so where a
   drill crosses a stroke side that the chord pass shortened, the cut point
   lies on the chord. On our one-thru-hole-pads board the "J" stands on a
   0.8 mm drill: KiCad's cut points are (124.649579, -115.186209) and
   (124.650470, -114.812248), on the chord from the stem's top tangent point to
   the first vertex of its hook, 0.002 mm and 0.001 mm inside the stem's side.
   Cutting first puts them on the side and moves the hook's circle; that was
   the whole 0.75 % ink difference of the drilled k10 boards. A cut ring keeps
   the circle-pass start of the ring it came from.
4. **Circles.** From the vertex where the circle pass stands, a run of four or
   more vertices becomes one circle when all of these hold:
   - every vertex after the first three lies within 0.001 mm of the circle
     through the first three;
   - every chord is at most five times, and at least a fifth of, the run's
     first chord;
   - the ring turns the same way at every inner vertex, by at most 46 degrees,
     and by 30 degrees or more only where both chords at that vertex are
     shorter than 0.1 mm.

   The run grows by one kept vertex at a time for as long as it still holds,
   and KiCad writes the circle through its first, middle (the earlier of two)
   and last vertices. Raw vertices the chord pass left out are not tested:
   they may stray from the circle by far more (the "J" above, 0.0037 mm).
5. **After a circle.** The edge after a circle is always a straight edge; the
   next circle can start one kept vertex later at the earliest. Of the 5202
   circles in our boards' STEP exports, 15 are followed directly by another.
6. **The seam.** A circle that reaches the end of the ring may run on over the
   straight edges the ring began with, up to the first circle; those edges are
   then not written. A circle that runs into the start and the one that runs
   out of it are written as one circle when the two together still qualify.
7. **Crossing.** A ring that its circles would make cross itself is written
   with straight edges only. On our silk-clip-drill board the drill leaves a
   0.004 mm sliver of the J's stem; KiCad writes that J without any circle,
   caps included, while the 1 beside it keeps its circles.

## The probes

Our CC0 boards silk-arc-along, silk-arc-chords and silk-arc-turns (written by
`fixtures/kicad/silk_arc_probe.py`; their README files list every case and
KiCad's answer) hold filled silkscreen polygons whose bottom is a chain of
vertices on a circle, closed by two corners well above it. Rule 4 decides every
case:

| Probe | KiCad writes one circle | KiCad writes straight edges |
|---|---|---|
| 12 degree steps, radius 0.5, third vertex moved out | by 0.000338 mm (the fourth vertex then lies 0.0009996 mm off the circle through the first three) | by 0.00034 mm (0.0010055 mm off) |
| same, last step 6 degrees | by 0.0005 mm (0.00093 mm off) | by 0.0007 mm (0.00131 mm off) |
| steps 4, s, 4 degrees, radius 0.8 | s = 20 (middle chord 4.98 times the first) | s = 20.4 (5.08 times) |
| steps 9.282, 41.504, 2.151 degrees, radius 0.7805 (the "J") | in this order (stem 4.4 times the first chord) | reversed (19 times) |
| equal 40 degree steps | radius 0.146 (chords 0.0999 mm) | radius 0.147 (0.1006 mm) |
| equal steps, radius 0.5 | 29.8 degrees | 30 degrees |
| equal steps, radius 0.08 | 46 degrees | 47 degrees |
| steps 4, 24, 20, 20 degrees, radius 0.8 | from the second vertex on | from the first (24 is 6 times 4) |

The tolerance in the first rows is not a distance of the moved vertex from the
written circle: KiCad accepted 0.0005 mm there when the step after it was short
and refused 0.0002 mm when it was long, which is what the fourth vertex's
distance from the circle through the first three predicts. Five-vertex probes
confirm the order: moving the second vertex 0.00025 mm stops the circle after
four vertices, moving the fourth 0.0003 mm does not.

## How well the rules reproduce KiCad

Starting from KiCad's own united polygon, the rules reproduce every STEP edge
(same vertices, same lines and circles) of 1421 of the 1457 text rings on the
43 board sides we compared, including every ring of text-sweep-plain and
text-justify, 199 of 200 on text-plain's top, 86 of 90 on text-strings and 339
of 354 on k10-text-vars' top; all 8 drilled rings of our one-thru-hole-pads and
zone-thermal boards and their k10 versions, cut as rule 3 says; and 506 of the
507 probe rings. The rules of our first version (circles through four vertices
that each lie within 0.003 mm, chords within four times each other, every
three-vertex circle within 0.006 mm of the run's) reproduced 894 of the 1457.

## What the rules do not reproduce

- **Where the circle pass starts.** The 36 rings we miss write the same
  circles as KiCad except the one that runs over the start of the ring, which
  starts one or two kept vertices away from KiCad's. Starting the circle pass
  three *kept* vertices before the chord pass (instead of at most three raw
  vertices) reproduces 1433 rings, but not the same ones: on the "0" of our
  pad-arcs board KiCad's seam circle starts one kept vertex before the chord
  pass's start, on the round tops of the k10 boards two or three, and on the
  round caps of every board exactly three raw (and kept) vertices before it. We
  found no rule that picks the right start on all of them. Where it is wrong
  the seam circle lies 0.020 to 0.035 mm off KiCad's (the residual
  rows of k10-padstack, k10-text-vars and user-like).
- **Ties at the top.** Where a ring has several equally high top rows, the
  start rule (rule 1) matches KiCad on all 355 such rings we found (322 with
  two-vertex rows, 33 with one-vertex tops), but we have no explanation for
  the difference between the two kinds.

## Result in the layer comparison

With these rules in the package, the layer comparison of our KiCad test boards
(342 rows, limits unchanged) goes from 310 PASS / 32 FAIL to 327 PASS /
15 FAIL, and no passing row fails. The rows fixed are the silkscreen of
k10-all-features (both sides), k10-dnp, k10-model-placements (both sides),
k10-one-thru-hole-pads, k10-pad-shapes-turned bottom, k10-silkscreen,
k10-zone-thermal, model-placements (both sides), pad-arcs bottom,
pad-shapes-turned bottom, silkscreen, text-plain (both sides) and
text-sweep-plain. The text-strings row drops from 0.050 to 0.012 mm (its "J"
now has KiCad's broad circle). Together with knockout texts going through the
same writer (below), text-knockout top and text-sweep-knockout pass too: 330
PASS / 12 FAIL. The remaining rows are listed in
[the residuals](kicad-layer-residuals.md).

## Knockout texts

A knockout text goes through the same writer after its ink is cut out of its
box. Our CC0 boards silk-plain-O and silk-knockout-O differ only in the
knockout flag of one default-font O (size 2 mm, pen 0.15 mm). In KiCad 10.0.8's
STEP export of the knockout board:

- The box runs from (124.036111, -111.214660) to (125.963888, -108.620216):
  the bounds of the raw ink polygon grown by the knockout margin (a ninth of
  the text height here; see [text metrics](kicad-text-metrics.md)). On
  our knockout text boards the box we grew from round pen ends stood 0.0038
  to 0.005 mm too far out where a stroke end bounds the text, because the raw
  polygon's half-step cap vertices stop short of the round end.
- The ink hole is written like the plain board's ink outline: the same
  circles of radius 0.721513 mm at the top and bottom, the same lines on the
  sides. Its kept vertices are the mirror image of the plain outline's (from
  (124.571763, -108.954924) to (125.420789, -108.949557) instead of from
  (124.579209, -108.949557) to (125.428233, -108.954922)), because a hole runs
  the other way round. The filled island in the O's counter has exactly the
  edges of the plain board's counter (two circles of radius 2.069610 mm). So
  the simplification runs after the subtraction, on the rings of the knockout
  shape.
- The start rule (rule 1) follows what a ring bounds, not whether it is an
  outline or a hole: a ring around ink (the knockout's ink holes) starts as an
  outline does, and a ring around a gap in the ink (the box, the counter
  islands) starts as a hole does. The ring's direction still follows whether
  it is an outline or a hole.

Applied to KiCad's own polygon of our knockout text boards, the first version
of the rules reproduced every STEP edge of 257 of the 288 rings of text-sweep-knockout, 270
of 292 on text-knockout's top and 16 of 18 on its bottom. The rings they miss
are the cases listed under "What the rules do not reproduce", as for plain
text.

## TrueType glyph outlines

KiCad's STEP writer simplifies the outline of an embedded TrueType font's
glyphs too (our CC0 embedded-font board: 42 circles among 719 edges on the
top silkscreen), but the glyph polygon it starts from is not the font's
outline. Its curves are flattened into far fewer vertices than ours (22
against 44 for the "l" of DejaVu Sans Mono), and the regular "l" is 0.7 %
shorter than its outline in the font: its top is at 1556 font units (the
font's ascender, where the "d" ends) instead of the glyph's 1567, and every
other height of that glyph shrinks by the same ratio (the serif at 1413
instead of 1423). The bold "l", whose outline ends at 1556, is not changed.
That is the whole 0.015 mm worst point of the embedded-font row. It looks
like the font's hinting, which we do not reproduce; the package keeps the
font's own outline.

## Scope in the package

The package applies these rules to KiCad stroke-font text on the silkscreen
layers, plain and knockout. Silkscreen lines, arcs, circles and filled shapes,
and TrueType glyph outlines, keep their earlier measured models; the shapes
already matched KiCad within the comparison limits.
