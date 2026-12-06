# Altium packages against Altium's Gerber X2

Altium Designer 26.12.2 exports STEP without board layers, so we use its Gerber
X2 as the layer reference for Altium boards. We compare our own CC0 boards only.

## Method

[`tools/layer-compare/altium_gerber.py`](../tools/layer-compare/README.md#altium-packages-against-altiums-gerber-x2)
reads each board with `--copper all --accept-overlay laminate` and compares every
copper, solder mask and silkscreen overlay with the Gerber layer of the same X2
`FileFunction`.

- **Cap.** For the full `all-features` set it is built from the Gerber files: the
  profile outline less the non-plated drill image and the holes of the plated X2
  drill file (17 pad holes, 45 via holes; 43 vias are open on each face). Both
  sides are clipped to it. The single-layer references have no drill files, so
  both sides are clipped to our board solid's cap.
- **Vias.** As in our overlays, a via hole cuts inner copper, and cuts an outer
  face only where the Gerber mask opens over it. Pad holes cut every layer.
- **Ink.** Our overlays cut silkscreen at mask openings and open drills, so we cut
  the Gerber ink the same way and report what that removes as a stated
  difference. This export draws no ink over its mask openings (0 mm² removed), so
  no row is STATED.
- **Not compared.** Paste (packages have no paste overlay), laminate and finish.
- **Limits.** PASS: net area difference <= 0.5 % and boundary Hausdorff <= 0.01 mm,
  as in the KiCad comparison.
- **Reader.** The measurement reader now also takes 4.4 and 4.5 coordinates,
  circular interpolation, and the center line, circle, outline and thermal macro
  primitives Altium writes.

## Results

We reran the comparison with a fresh output directory and release binary SHA-256
`33b3ae639b25199f266d194073c86a61496323648776fa4b69d26ebaa7c9ca04`.

18 rows: 7 PASS, 11 FAIL. Both board rows, outer copper, mask and the
`plane-polygon-connect` plane pass. Every net area difference of copper and
mask on the X2 set is under 0.037 %.

| board | reference | layer | Gerber mm² | package mm² | net area diff % | Hausdorff mm | result |
|---|---|---|---:|---:|---:|---:|---|
| all-features | X2 set | board top | 1455.946 | 1455.997 | 0.004 | 0.007732 | PASS |
| all-features | X2 set | board bottom | 1455.946 | 1455.997 | 0.004 | 0.007732 | PASS |
| all-features | X2 set | copper bottom | 1231.942 | 1231.610 | 0.027 | 0.005004 | PASS |
| all-features | X2 set | copper inner 1 | 1278.473 | 1278.736 | 0.021 | 0.011660 | FAIL |
| all-features | X2 set | copper inner 2 | 1270.637 | 1270.982 | 0.027 | 0.011344 | FAIL |
| all-features | X2 set | copper top | 1098.060 | 1097.658 | 0.037 | 0.006813 | PASS |
| all-features | X2 set | mask bottom | 1362.726 | 1363.070 | 0.025 | 0.004933 | PASS |
| all-features | X2 set | mask top | 1270.323 | 1270.693 | 0.029 | 0.004933 | PASS |
| all-features | X2 set | silkscreen bottom | 7.863 | 7.301 | 7.140 | 0.190474 | FAIL |
| all-features | X2 set | silkscreen top | 43.984 | 42.890 | 2.487 | 0.319506 | FAIL |
| all-features | all-features.GP1 | copper inner 1 | 1285.610 | 1278.744 | 0.534 | 0.718420 | FAIL |
| all-features | all-features.GP1 | copper inner 1 outside later pads | 1254.409 | 1254.628 | 0.017 | 0.011668 | FAIL |
| all-features | all-features.GP2 | copper inner 2 | 1278.237 | 1270.985 | 0.567 | 0.718420 | FAIL |
| all-features | all-features.GP2 | copper inner 2 outside later pads | 1248.097 | 1248.386 | 0.023 | 0.011335 | FAIL |
| plane-polygon-connect | plane-polygon-connect.GP1 | copper inner 1 | 1411.372 | 1411.026 | 0.025 | 0.004402 | PASS |
| text-frames | text-frames_Legend_Top.gbr | silkscreen top | 25.826 | 25.720 | 0.410 | 0.266263 | FAIL |
| text-frames-2 | text-frames-2_Legend_Top.gbr | silkscreen top | 44.571 | 44.347 | 0.503 | 0.430225 | FAIL |
| text-frames-3 | text-frames-3_Legend_Top.gbr | silkscreen top | 47.106 | 46.246 | 1.827 | 0.389944 | FAIL |

## Causes

We traced the failing points with the difference polygons and witnesses.
The corrected rows below retain their original measurements for comparison.

| cause | layers | Hausdorff mm | kind |
|---|---|---:|---|
| Plane clearance of a slot or square pad hole: Altium grows the slot by the clearance, and draws a square of side hole + twice the clearance with sharp corners (pads OCT, RND and SQH). We drew both round. We now clear each in its hole's shape and turn; the inner planes' maximum falls from 0.395404 to 0.011922 and 0.016054 mm, now set by the round cutout's pull-back on both planes, see [Round-cutout measurement](#round-cutout-measurement) and [Slot-end intersection](#slot-end-intersection). | copper inner 1, 2 | 0.011660 | fixed |
| Rounded board corners: we retain the tangent points through rim annotation so straight edges stay on the board edge. Mask boundary maximum falls from 0.014446 to 0.004933 mm (now set by opening chords). | mask top, bottom | 0.004933 | fixed |
| Large circles: we refine Altium chords from 0.02 to 0.004975 mm. The 5 mm pad sag was 0.012040 mm, the 5.2 mm mask opening 0.0125 mm and the plane clearance 0.0102 mm; the new drawing bound is 0.005 mm. Outer copper bottom maximum falls from 0.012040 to 0.005004 mm against the polygonized reference. | copper, mask | 0.005004 | fixed overlay chord tolerance |
| Octagon pads' mask openings: we draw an octagon of the grown size, replacing an outline offset (0.0122 mm difference). Both mask rows now pass at 0.004933 mm overall. | mask top, bottom | 0.004933 | fixed |
| Round board cutout in a plane: Altium draws the pull-back as a 32-sided polygon stroked with a 1.016 mm round pen, whose corners reach 0.0073 mm past the true circle; our chords sit up to 0.0047 mm inside it. | copper inner 1 | 0.011922 | reference polygon plus our chords |
| Altium's stroke fonts (Default, Sans Serif, Serif) are drawn with Hershey letter shapes. The embedded TrueType text agrees. | silkscreen | up to 0.43 | known substitution |
| Split ink: we retain usable pieces under 0.001 mm². This restores the split pieces at stroke ends previously flattened by 0.010 to 0.015 mm, including (12.75, 17.95); the local difference falls from 0.015000 to 0.003230 mm. The regression checks that the round tip remains covered; stroke-font differences still set the layer maxima. | silkscreen top | 0.010 to 0.015 before | fixed sliver rule |
| `all-features.GP1` and `.GP2` were exported before pads OCT, RND and SQH were added. With 2 mm windows round those pads removed, the remaining maximum is at the round-cutout pull-back. | GP1, GP2 | 0.718420 | stale reference |

One comparison bug was found and fixed: stroking a circle no wider than its pen
left a pinhole in the reference, which no plot has.

## Before and after

We also compare local windows of the same top-side Gerber and old/new package
layers, using the comparison's 0.0001 mm partition-seam closing. Coordinates
below are `(xmin, ymin, xmax, ymax)` in mm. Local windows isolate the corrections
from the font differences elsewhere on the board.

| correction | layer/window | before Hausdorff mm | after Hausdorff mm |
|---|---|---:|---:|
| Corner tangents | mask top, (10, 0, 20, 1) | 0.014446 | 0.000000 |
| Large circles | copper bottom, full X2 row | 0.012040 | 0.005004 |
| Grown octagon | mask top, (27, 7.4, 29.6, 10) | 0.012250 | 0.000044 |
| Retained split ink | silk top, (12.6, 17.8, 12.9, 18.1) | 0.015000 | 0.003230 |

The remaining stroke-tip difference is below the limit. Missing ink in that
window falls from 0.001133 to 0.000590 mm². The circle drawing bound is 0.005 mm;
the Gerber comparison also includes the reference's own polygonization.

## Follow-ups

We fixed follow-ups 1, 3, 4 and 6 in the overlays, with regression tests.
Altium circles use a 0.004975 mm chord tolerance through the existing drawing
budget; KiCad and tscircuit keep their existing geometry. Tangent points survive
rim annotation, octagon openings use the grown dimensions, and usable split ink
pieces stay even below 0.001 mm². The remaining work is:

1. Altium stroke font letter shapes (up to 0.43 mm).
2. Thermal reliefs of slot and square pads on their own net: still round, and
   no measured board has one.
3. Resolved: the grown slot end meets the GND via at (34, 5), with chord
   error amplified at their shallow intersection; see the correction below.
4. Export fresh single-layer planes of the current `all-features` board, or drop
   `.GP1`/`.GP2` from this comparison in favor of the X2 set.

## Round-cutout measurement

We measured the first region and the following edge strokes directly in both
CC0 X2 plane files. Both contain the same geometry: a circumscribed regular
32-sided polygon about (46.5, 5.5) mm, with two additional collinear points at
the left and right quadrant centers (34 distinct recorded vertices). There are
no circular interpolation commands in the region. Edge distances from the
center range from 1.499992686 to 1.500002920 mm; the small variation follows the
0.00001 mm coordinate grid. The ideal apothem is 1.5 mm and the ideal corner
radius is `1.5 / cos(pi / 32)` = 1.507257859 mm. The largest recorded corner
radius is 1.507263620 mm.

The edge pen is circular, diameter 1.016 mm, so the pull-back is 0.508 mm.
The polygon's straight sides move to an apothem of 2.008 mm; its corners become
round joins reaching 2.015263620 mm. Thus the clearance is neither a larger
regular polygon nor an exact circle. Its maximum radial excess over the exact
radius `1.5 + 0.508 = 2.008` mm is 0.007263620 mm. For example the recorded
corner (46.93753, 6.94235) mm has radius approximately 1.50726 mm; its stroked
outer join extends radially another 0.508 mm. Equivalent corners repeat every
11.25 degrees, with the corner angles offset by 5.625 degrees from the axes.

Our reader's `grown` function retains the round cutout as an exact circle of
radius 2.008 mm. This is the correct geometric offset of the nominal circle.
The package approximates that circle with chords. The reference's outward
excess and the package's inward chord sag can add in the boundary comparison.
We reran the comparison from a release build into a fresh output folder: the
verdicts and maxima match the Results table above. The worst points place the
two planes' maxima at different features (Y up, board coordinates):

- **Copper inner 1 (0.011922 mm): the cutout.** The reference point
  (45.221540, 3.942179) is 2.0153 mm from the cutout's center, one of the
  pull-back's round corners. Our nearest boundary point (45.229063, 3.951427) is
  2.0033 mm from it, a chord of our 2.008 mm circle. The reference's corner
  excess (0.0073 mm) and our chord sag (0.0047 mm) add up to the maximum. The
  GP1/GP2 rows outside later pads (0.011906 mm) have the same cause at the
  mirrored corner (45.221528, 7.057789).
- **Copper inner 2 (0.016054 mm before refinement): the slot/via intersection.**
  The package point is inside both clearance circles, not on the ideal slot
  circle. See [Slot-end intersection](#slot-end-intersection) for the corrected
  measurement, the neighboring via's connection, and the sampling fix.

Our cutout is the exact offset of the nominal circle. Matching inner 1 would
mean drawing Altium's polygon with round corners instead, which we don't do.
We keep the raw comparison and its 0.01 mm limit.

The slot-end correction below changes plane sampling and package identities.

## Slot-end intersection

We traced RND's lower end to the GND stitching via at (34, 5) mm. RND
has no net. Its 0.6 × 1.4 mm hole is turned 45 degrees (pad turn 30 plus
hole turn 15); both planes grow it by 0.508 mm. The lower end center is
(33.817157288, 6.417157288), radius 0.808 mm. The opposite end center is
(34.382842712, 6.982842712). The tangent points of the grown straight sides
are (34.388499567, 5.845815008), (34.954184992, 6.411500433),
(33.245815008, 6.988499567), and (33.811500433, 7.554184992).

In both X2 files, D41 flashes `OVALD41` at (34.1, 6.7): a center rectangle
0.8 × 1.616 mm turned 45 degrees, plus circles of diameter 1.616 mm at
local offsets (−0.28284, −0.28284) and (0.28284, 0.28284). The rounded
five-decimal offsets differ from the ideal offsets by 0.000003835 mm radially.
The file polarity is Negative and the drawing polarity stays dark throughout:
these flashes remove copper. There is no local region or polarity switch.
The only Gerber region fills the distant round board cutout; D39 strokes its
edge and the board perimeter with a 1.016 mm pen. Neither reaches RND.
D41 also flashes OCT at (28.3, 8.7); D40 flashes SQH at (39.6, 4.9), a
1.716 mm square. Those clearances do not meet RND.

On inner 2 (+3V3), the GND via at (34, 5) is isolated: D47 is a 1.316 mm
circle, radius 0.658 mm. Its intersection with the slot end is the corner in
question. Ideal circles intersect at (33.756817762, 5.611413444) and
(34.080031844, 5.653114771). The measured reference's right intersection is
(34.079873, 5.653126), including its polygonization. On inner 1 (GND), the
same via instead gets D48, `THD48`: thermal primitive 7, outer diameter
1.824 mm, inner diameter 1.316 mm, gap/spoke width 0.254 mm, turn 45 degrees.
Thus the neighboring clearance is four ring sectors, rather than a disk.
This is a net/relief difference, not a split-plane edge or a special RND rule.
Each package plane has one region, and its outer boundary is remote from this
pad; the plane reader selects the same isolation for RND on both planes.

The previous witness description was incorrect: our old corner
(34.063882, 5.651708) is **inside** both ideal circles. Its distances are
0.804229877 mm from the slot end and 0.654831449 mm from the via. Chord
sags of 0.003770123 and 0.003168551 mm combine at a shallow intersection to
move the corner by 0.016 mm. The reference effect alone does not explain
that displacement. We now sample Altium plane regions at 0.0005 mm before
Boolean subtraction. The regression checks this corner against the analytic
intersection within 0.003 mm. Other overlay kinds retain their drawing budget.
The comparison still uses its original 0.01 mm boundary limit.

After this correction we reran the comparison from a release build into a
fresh output folder (the Results table above): 7 PASS / 11 FAIL, as before.
Copper inner 2 falls from 0.016054 to 0.011344 mm and copper inner 1 from
0.011922 to 0.011660 mm. Both maxima are now at the round cutout, at
(47.788002, 7.049782) and (47.449988, 3.722703), where the reference's stroked
polygon corners reach 0.0073 mm past the true circle, as described in
[Round-cutout measurement](#round-cutout-measurement).

Only the inner-layer packages of the three plane boards change
(`all-features`, `four-layer-planes`, `plane-polygon-connect`, both inner-layer
modes): their plane rings and arcs. No STEP file changes, and the largest
manifest grows by 0.8 %.
