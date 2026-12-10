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

The CC0 `bezier-circle-threshold` wedges also isolate a ten-degree minimum
for a written circular edge. A candidate spanning nominally 9.992 degrees stays
straight, while 10.008 degrees becomes a circle; their README records the saved
coordinates and measured sweeps. Without this minimum the large and arch
Bezier probes incorrectly gain twelve and ten circular edges, respectively.

## The STEP writer's rules

Outlines run clockwise and holes counter-clockwise (Y up). Lengths are in
millimeters.

1. **Start.** The chord pass starts right after the top row of an outline. On
   a hole it starts at the end of the top row, or right after it when the row
   is one vertex. (The top row is the run of topmost vertices; where several
   runs are equally high, it is the one that holds the leftmost of them,
   except that of several one-vertex tops it is the rightmost.) The chord
   pass's start is where KiCad's own polygon begins on almost every text ring
   we compared. The circle pass starts on the ring of kept vertices, two kept
   vertices before the end of that ring's own top row (picked the same way,
   for outlines and holes alike), unless no circle can run through one of the
   two vertices after it: then it starts at the last such vertex. No circle
   runs through a vertex where the ring turns by more than 46 degrees, by 30
   degrees or more next to a chord of 0.1 mm or more, or where one of its two
   chords is more than five times the other (rule 4).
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
   straight edges the ring began with, up to the first circle and no further
   than the chord pass's start; those edges are then not written. A circle
   that runs into the start and the one that runs out of it are written as one
   circle when the two together still qualify.
7. **Crossing.** A ring that its circles would make cross itself is written
   with straight edges only. On our silk-clip-drill board the drill leaves a
   0.004 mm sliver of the J's stem; KiCad writes that J without any circle,
   caps included, while the 1 beside it keeps its circles.

## The probes

Our CC0 boards silk-arc-along, silk-arc-chords, and silk-arc-turns (written by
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

Our CC0 boards silk-start-upright, silk-start-turned, and silk-start-mirrored
(written by `fixtures/kicad/silk_start_probe.py`) show where the circle pass
starts. Each holds the 62 letters and digits of KiCad's default stroke font,
one glyph per text, 1 mm high with a 0.15 mm pen; they differ only in whether
the glyphs stand upright, are turned a quarter turn, or are mirrored on the
bottom silkscreen.

- The upright "n" has two equally high kept top rows: the top pair of its left
  stem's round cap and the two ends of the arch's flat top. The cap is the
  leftmost, and KiCad's circle over it starts one vertex before the pair, two
  kept vertices before the row's end and six before the chord pass's start.
  The rule we used before (the first kept vertex at most three raw vertices
  before the chord pass's start) put that circle on other vertices.
- The upright "8" has one top row, the two ends of its flat top, the second
  of which is the chord pass's start. KiCad's circle over the top starts two
  kept vertices before it, at the end of the left curve.
- On the turned a, h, m, and n and the mirrored P and R the top row ends at the
  chord pass's start, where a straight side of 0.41 to 0.55 mm meets a cap
  chord of 0.029 mm: no circle runs through that vertex, and KiCad starts the
  circle pass there. The round end after it becomes one circle and the two
  edges before it stay lines. Started two vertices earlier, a circle would run
  through the corner; we find that circle on other rings with the same three
  chords, where it does not cross a circle-pass start.
- On the upright "N" (as on rings of text-strings and k10-text-vars) the
  circle that reaches the end of the ring stops at the chord pass's start,
  although the two edges after it are lines (rule 6).

## How well the rules reproduce KiCad

Starting from KiCad's own united polygon, the rules reproduce every STEP edge
(same vertices, same lines, and circles) of 1454 of the 1457 rings on the 43
board sides we compared, including every text ring of text-plain,
text-sweep-plain, text-justify, text-strings, and k10-text-vars; 254 of the 255
rings of the three silk-start boards; all 8 drilled rings of our
one-thru-hole-pads and zone-thermal boards and their k10 versions, cut as rule 3
says; and 506 of the 507 probe rings, as before. The three rings left are not
text: they are silkscreen arcs whose round ends have twelve steps per circle.
The ring left on the silk-start boards is the counter of the turned "a", where
KiCad's STEP export has a vertex that its polygon does not. With our previous
circle-pass start (the first kept vertex at most three raw vertices before the
chord pass's start, and no limit at the seam) the rules reproduced 1421 of the
1457 and 219 of the 255. The rules of our first version (circles through four
vertices that each lie within 0.003 mm, chords within four times each other,
every three-vertex circle within 0.006 mm of the run's) reproduced 894 of the
1457.

## What the rules do not reproduce

- **The circle's middle vertex.** KiCad writes most circles through the run's
  first, middle (the earlier of two) and last vertices, as we do, but about 90
  of the 6000 circles in our boards' STEP exports go through the later of two
  middle vertices instead, most of them where that vertex is the chord pass's
  start. The two circles have the same ends and differ by about 0.0001 mm in
  between; we found no rule for the choice.
- **Ties at the top.** Where a ring has several equally high top rows, the
  start rule (rule 1) matches KiCad on all 355 such rings we found (322 with
  two-vertex rows, 33 with one-vertex tops), and the circle-pass start picks
  among the kept ring's top rows the same way, but we have no explanation for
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
PASS / 12 FAIL. Starting the circle pass as rule 1 now says, and stopping the
circle over the seam at the chord pass's start (rule 6), fixed the silkscreen of
k10-padstack bottom and of user-like and user-like-edge (both sides): 335 PASS /
7 FAIL. The worst points of k10-text-vars dropped from 0.035 and 0.025 mm to
0.011 and 0.012 mm; what is left there is a small glyph outline (see
[the residuals](kicad-layer-residuals.md)). With text placed in KiCad's own text box
([text metrics](kicad-text-metrics.md)), text-justify top passes too: 336 PASS /
6 FAIL.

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

KiCad renders an embedded font at a fixed nominal size before the requested
board text size is applied. Our [105-glyph sweep](kicad-embedded-font-probes.md)
identifies a 358-pixel em, normal smooth TrueType hinting, and adaptive
quadratic flattening at a nominal 0.5-pixel tolerance. Pixel coordinates are
scaled by `height * 1.4 / 358.25`. This explains why regular DejaVu Sans Mono
l reaches the hinted 272-pixel top rather than its raw 1567-font-unit outline,
and why the same 22 boundary vertices appear from 0.5 through 10 mm text sizes.

The package now applies these hints and adaptive sampling to KiCad text.
Altium keeps its existing unhinted font outlines. The 70 regular/bold effective
boundaries agree within 0.0000571 mm across
all seven sizes. The embedded-font row now passes and the full comparison is
337 PASS / 5 FAIL, with no passing row lost. At this stage, 20 regular/bold STEP probes still exceeded 0.001 mm.
The later synthetic-oblique, closed-curve, and counter bridge corrections
resolve all 105 effective and STEP boundaries within 0.001 mm, with a maximum
difference of 0.000611437 mm; see the [final font measurements](kicad-embedded-font-probes.md#counter-bridge-seam-follow-up).

## Scope in the package

The package applies these rules to KiCad stroke-font text on the silkscreen
layers, plain and knockout. Silkscreen lines, arcs, circles, and filled shapes
keep their earlier measured models. TrueType uses the fixed nominal outline
sampling above and the exclusive seam stops measured below for its later
STEP chord/circle fitting.

## Nanometer union follow-up

After the embedded-font follow-up, the result is
**337 PASS / 5 FAIL over 342 rows**. The three stroke-text rows remain unresolved. Our [nanometer measurements](kicad-union-nm.md)
record stroke ends, cap rounding differences, and crossing vertices confirmed
in the reference STEP. Final coordinate rounding alone does not establish
KiCad's placement or union behavior.

## Embedded-font STEP follow-up

We send KiCad TrueType silkscreen through the same measured chord/circle
writer as stroke text, including knockout ink after subtraction from its box.
Other formats keep their previous TrueType path. The [font probe evidence](kicad-embedded-font-probes.md#synthetic-oblique-follow-up)
distinguishes synthetic 12 degree oblique from an installed oblique face,
records the fixed-point rounding, and retains all 105 STEP reference rings.
The first follow-up harness run retains 337 PASS / 5 FAIL over 342 rows.

### Closed TrueType curves at the seam

The remaining embedded-font `o` probes distinguish the seam stops from the
stroke-text rules: for TrueType we stop **before** the first circle's start
and **before** the chord-pass start, preserving a straight edge there.
Circles may still cross the circle-pass start over earlier straight edges.
Thresholds, run growth, and the two-kept-vertex start rule remain unchanged.
We keep the stroke path's inclusive stops. The
[closed-curve measurements](kicad-embedded-font-probes.md#closed-curve-circle-stops)
derive both stops from the bold counters at 1 and 1.333333 mm and separate
the measured-polygon replay from package validation. All 105 font regression
cases now use the original 0.001 mm boundary limit without exceptions.

## Mask text boundaries

We measure table text on both mask faces of our CC0 `k10-dims-tables`
board. Its raw text union is simplified as ink before subtraction from the
coat; circle fitting follows the resulting hole boundary in the opposite
direction. Reversing the simplification too produces a different curve.
We retain the chord-pass seam when reversing the boundary for circle fitting.
The board README records two independent STEP witnesses that distinguish
these orders. Both mask faces now match all 118 reference circular edges.
Bottom-mask boundary distance falls from 0.016853 mm to 0.001921 mm.
Top mask outside the QR symbol also measures 0.001921 mm; its documented
QR export loss remains 0.761905 mm. Copper and silkscreen retain their
existing drawing paths and measured results.

## Decimal-dot crossings

We measured the six decimal dots in the `0.1uF` strings of our CC0
`text-strings` board with KiCad 10.0.8. The regression data in
`crates/dutchman-electronics/tests/data/kicad-dot-outlines.json` records
stroke endpoints, pen widths, united raw rings, and STEP edge endpoints,
centers, and radii. Coordinates are in millimeters, Y up.

The worst reference point, (110.789513860, -184.727332779), belongs to the
centered size-1.5 dot. Its lower-right STEP arc has center
(110.632255712, -184.566559132) and radius 0.224896178 mm. Replacing that
arc with a 0.1 mm cap leaves a 0.011343521 mm boundary error. This is a
choice of surviving vertices and circles, rather than a text-position error.
The raw ring includes distinct crossings only a few nanometers apart.

The two extra circles belong to the left sides of the size-2.5 dots,
centered near (109.678572, -233.021900) and
(128.302633, -233.021900). KiCad writes each side as three lines, through
Y = -232.938565, -232.986188, -233.051164 and -233.105236 mm, rather than
as a radius-0.15 mm cap. Each reference dot has three circles, not four.

The worst points on `k10-text-vars` silkscreen belong to the decimal dots
in the filename on top and the layer name on the bottom. Copper's worst
point belongs to the lower curve of the `u` in `F.Cu`; its measured broad
circle is recorded separately in [the copper evidence](kicad-copper-outline.md).

The existing outline rules reproduce the circles of all six measured raw
dot rings. Constructing those rings from the five individually measured
capsules is still unresolved: preserving nanometer and collinear union
vertices alone does not reproduce them. We retain no union change.
The three silkscreen comparison failures and their limits are unchanged.

Ordinary copper text now uses raw strokes and the same outline writer,
independently of pad shapes. For `k10-text-vars`, this corrects the broad
`u` curve and restores its 26 circular edges. The area difference falls
from 0.991% to approximately 0.075%, and the volume difference from 0.97%
to approximately 0.09%. The worst remaining copper point is on its decimal
dot, about 0.011344 mm from the reference, so that row still fails the
unchanged 0.01 mm boundary limit.

### Remaining text-offset baseline

A fresh KiCad 10.0.8 comparison gives these rows. The boundary limit remains
0.01 mm.

| Board | Layer | Net area difference % | Worst boundary distance mm |
|---|---|---:|---:|
| k10-text-vars | copper top | 0.075 | 0.011344 |
| k10-text-vars | silkscreen bottom | 0.011 | 0.011488 |
| k10-text-vars | silkscreen top | 0.016 | 0.011580 |
| text-strings | silkscreen top | 0.005 | 0.011344 |

We distinguish the raw stroke union from the later fitted outline. Our
recorded `text-strings` dots at text sizes 1, 1.5, and 2.5 mm have 33, 36,
and 31 raw vertices respectively, for both center and right justification.
Each of the six recorded STEP outlines has three circular edges. The
size-1.5 dots have fitted radii 0.230883, 0.230886, and 0.224896 mm,
although their pen radius is 0.1 mm. Their broad edges are therefore not
explained by moving a 0.1 mm round stroke end.

We already test the six measured raw rings against their measured STEP
circles in `measured_decimal_dot_rings_keep_the_step_circles`. That test
isolates outline fitting; it does not test reconstruction of the raw rings
from stroke capsules. The separate exact-cap regression pins the measured
capsule coordinates. Neither test establishes the missing union rule.

The [exact-intersection and order measurements](kicad-union-nm.md#systematic-rounding-cleanup-and-order-search)
found no exact ring match in their finite search. The best 36-vertex
candidate shares only 31 of the 36 observed positions. Matching only the
vertex count, translating text, or increasing a cap radius would not be a
supported correction. We retain the renderer and comparison tolerances.

The difference polygons of all four rows put the worst point on a decimal
dot, and the largest difference pieces are dots too (about 0.001 mm² each).
The worst reference point lies 0.1094 mm from the nearest stroke centerline,
while the pen radius is 0.1 mm: KiCad's broad fitted arcs bulge about
0.009 mm outside the round stroke ends, and our outline stays on them. The
residual is therefore the fitted dot edge, not text placement, and it stays
until the dot union itself can be reproduced.

### Reconstruction acceptance inputs

We distinguish the requested 2.0 mm control from the six recorded dots:
our recorded large dots have text height **2.5 mm**, not 2.0 mm. We retain
both justifications as separate observations, since nanometer crossings
can depend on placement.

| Text anchor X, Y (file mm) | Text height mm | Pen width mm | Recorded raw vertices | Recorded STEP circles |
|---|---:|---:|---:|---:|
| 112, 136 | 1.0 | 0.15 | 33 | 3 |
| 136, 136 | 1.0 | 0.15 | 33 | 3 |
| 112, 184 | 1.5 | 0.20 | 36 | 3 |
| 136, 184 | 1.5 | 0.20 | 36 | 3 |
| 112, 232 | 2.5 | 0.30 | 31 | 3 |
| 136, 232 | 2.5 | 0.30 | 31 | 3 |

We require a candidate to reconstruct all six rings within 0.001 mm and
then reproduce their fitted outlines. Coordinate sets and cyclic vertex
order must also be compared: a small raw boundary distance alone cannot
establish that the nanometer crossings driving the broad circles survive.
Our current capsule sampler emits 20 vertices per stroke at each of these
three pen widths. The program measurements below confirm these capsule
counts, but do not establish a rule for all united text rings. We retain
the existing geometry and tolerances.

### Vertex-level follow-up (KiCad 10.0.8)

We now have fresh program observations for all six recorded dots and four
isolated `.` controls at (100, 100) mm, sizes 1.0/1.5/2.0/2.5 mm and pens
0.15/0.20/0.30/0.30 mm. The six live raw rings and stroke endpoints match
the frozen fixture exactly. Recorded indices 0–5 follow the acceptance
table above. All coordinates below use integer nanometers, **Y down**.

[The compact probe data](kicad-dot-probe.json) preserves every ordered raw
ring, all five ordered reconstructed capsules, and the ordered program
batch union for each case, plus the four error-setting search summaries.
These are observations from our CC0 `text-strings` board and original
isolated controls operated in KiCad 10.0.8; we accessed no KiCad source,
SDK, or third-party board. The controls contain only the stated text,
anchor, size, layer F.SilkS, and pen. The JSON is measurement evidence,
not replacement expectations or a new passing renderer regression.

**Caps.** At 5000 nm polygon error all 50 capsules match our current
canonical sampler vertex for vertex, including cyclic order (1,000/1,000
vertices). Endpoint order is lexicographic X then Y in the file frame.
The circle count is the next multiple of eight at or above
`2*pi / (2*acos(1-error/radius))`: 16 for all three pens at this error.
Each cap has eight half-step samples and two tangent vertices: 10
vertices per cap, 20 per capsule. In canonical order the first cap runs
from +78.75 to -78.75 degrees relative to the stroke heading in -22.5
degree steps, followed by the -90 degree tangent and the other endpoint's
tangent. The second cap runs from -101.25 to -258.75 degrees, followed
by its +90 degree tangent and the other endpoint's tangent. Offsets are
rounded before rotation, then rotated coordinates are rounded before
translation. Maximum sampled-radius residuals at the original endpoints
are 0.610076, 0.850761, and 0.998360 nm for pens 0.15, 0.20, and 0.30 mm.
These measurements cover these strokes and widths only.

At error settings 1000/2500/5000/10000 nm, the capsule vertex counts are
28/20/20/12 for pens 0.15 and 0.20 mm, and 36/28/20/20 for pen 0.30 mm.
Changing error therefore cannot explain the small-dot joins while
retaining the measured cap vertices.

**Joins and order.** We append the five matching capsules in measured
stroke order 0,1,2,3,4 and call the program's polygon simplification once.
This batch union exactly reproduces all four controls and both 2.5 mm
dots. The four smaller recorded dots fail even when we try all 120
stroke permutations, both batch and sequential simplification, at each
of the four errors: 9,600 union trials across ten cases. This is a finite
search, not proof that no other union construction exists. In particular,
we have not measured every binary union tree or intermediate operation
inside whole-layer conversion. The batch union here is KiCad's program
union of our matching capsule inputs, **not a fresh run of our Rust
polygon solver**; the earlier Rust-union measurements remain separate.

| Case | Raw / batch vertices | Shared | Exact orders (batch + sequential) | Vertex-set distance mm | Vertex-to-edge distance nm |
|---|---:|---:|---:|---:|---:|
| control-1000000 | 33 / 33 | 33 | 134/240 | 0.000000000 | 0.000000 |
| control-1500000 | 36 / 36 | 36 | 134/240 | 0.000000000 | 0.000000 |
| control-2000000 | 33 / 33 | 33 | 60/240 | 0.000000000 | 0.000000 |
| control-2500000 | 31 / 31 | 31 | 120/240 | 0.000000000 | 0.000000 |
| recorded-0 | 33 / 33 | 28 | 0/240 | 0.013161952 | 0.453157 |
| recorded-1 | 33 / 33 | 28 | 0/240 | 0.013161952 | 0.453157 |
| recorded-2 | 36 / 36 | 33 | 0/240 | 0.016162266 | 0.843347 |
| recorded-3 | 36 / 36 | 33 | 0/240 | 0.016162266 | 0.843347 |
| recorded-4 | 31 / 31 | 31 | 120/240 | 0.000000000 | 0.000000 |
| recorded-5 | 31 / 31 | 31 | 120/240 | 0.000000000 | 0.000000 |

The exact-order column counts matching cyclic orders, allowing reversed
winding, at 5000 nm error. The batch listed in the table is exact whenever
any tested order is exact. Vertex-set distance is a symmetric nearest
**vertex** distance; the last column is the symmetric maximum distance
from vertices to opposite polygon **edges**, not a fitted STEP distance
or a continuous Hausdorff bound. Sub-nanometer edge agreement does not
validate the split vertices that select broad STEP arcs.

Here are all missing and extra coordinates for the 5000 nm batch union.
Each column is independently sorted; entries on a row are not necessarily
corresponding joins. Ring order is retained in the linked JSON.

| Case | Missing raw coordinate (nm) | Extra batch coordinate (nm) |
|---|---|---|
| recorded-0 | (110997870, 136421832) | (110997870, 136421831) |
| recorded-0 | (111002907, 136433991) | (111005474, 136374211) |
| recorded-0 | (111095677, 136289641) | (111093218, 136290659) |
| recorded-0 | (111142419, 136289641) | (111144878, 136290659) |
| recorded-0 | (111240180, 136392459) | (111232622, 136374211) |
| recorded-1 | (132827757, 136421832) | (132827757, 136421831) |
| recorded-1 | (132832794, 136433991) | (132835361, 136374211) |
| recorded-1 | (132925564, 136289641) | (132923105, 136290659) |
| recorded-1 | (132972306, 136289641) | (132974765, 136290659) |
| recorded-1 | (133070067, 136392459) | (133062509, 136374211) |
| recorded-2 | (110511347, 184637120) | (110517811, 184652726) |
| recorded-2 | (110632016, 184770404) | (110637945, 184772859) |
| recorded-2 | (110845796, 184637120) | (110839331, 184652726) |
| recorded-3 | (131272626, 184637120) | (131279090, 184652726) |
| recorded-3 | (131393295, 184770404) | (131399224, 184772859) |
| recorded-3 | (131607075, 184637120) | (131600610, 184652726) |

The size-1.0 raw rings retain 29 original capsule coordinates and introduce
four split positions; the size-1.5 rings retain 25 and introduce eleven;
the size-2.5 rings retain 26 and introduce five. Counts refer to unique
positions on the final ring, allowing a coordinate shared by capsules.
For the controls these counts are 29+4, 25+11, 27+6, and 26+5.

For example, recorded-0 begins at (111142419,136289641), a split on
capsule 3 edge 4 and capsule 0 edge 10 (edges follow the JSON capsule
order), within 0.077195 nm of both. The batch instead splits nearby at
(111144878,136290659). Its raw vertex 22 is
(110997870,136421832), capsule 3 vertex 12; the batch retains
(110997870,136421831), capsule 2 vertex 11. Those two input coordinates
are distinct, not a changed radius. Recorded-2 raw vertex 10 is
(110845796,184637120), within 0.212057 nm of capsule 0 edge 4 and
capsule 1 edge 0. The batch instead retains (110839331,184652726).

All ten raw rings retain a 1 nm adjacent pair. Recorded-2 also retains
(110734128,184457523) followed by (110734133,184457528), 7.071068 nm
apart, and raw vertices 16–17 differ by 1 nm. A delete-only cleanup
cannot supply missing positions, and a merge threshold of at least 1 nm
would erase observed vertices. We have not established a universal
simplification threshold, split rounding, or intermediate-union rule.

No tested construction passes the ordered-ring gate for all six dots and
four controls. We therefore change no renderer code, dependency, fixture
expectation, or tolerance. We claim no new STEP fit or board PASS result;
the existing measured-ring fitting regression remains separate from
capsule reconstruction. A full board comparison is required only after a
candidate clears this gate; no candidate from this probe does.

## Filled artwork and the board edge

We apply the same chord and circle passes to filled silkscreen artwork as to
stroke polygons. The controlled `silk-arc-along`, `silk-arc-chords`, and
`silk-arc-turns` boards exercise those passes with filled chains rather than text.
Keeping their input chords as the final outline loses the measured circular edges.

We clip silkscreen at the board outline. On `silk-rule-radius-10`, the 0.2 mm
stroke of the quarter circle centered at (110, 110) reaches page Y = 99.9 mm,
while the board starts at Y = 100 mm. The reference retains a straight boundary
at Y = 100 mm. The 0.100 mm discrepancy comes from the overhanging stroke,
not a special rule for 10 mm circles. The radius-5 control stays inside the board.

These probes have no mask layers. We measure a core top of 1.53 mm and a flat
silkscreen face at Z = 1.605 mm. The default stack calculation must subtract
only the mask sheets present in the file. Subtracting two absent 0.01 mm masks
instead places the ink at 1.585 mm. Both sheets have zero thickness, but their
absolute heights differ by 0.020 mm; the height comparison correctly reports it.
