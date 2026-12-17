# Altium packages against Altium's Gerber X2

Altium Designer 26.12.2 exports STEP without board layers, so we use its Gerber
X2 as the layer reference for Altium boards. We compare our own CC0 boards only.

## Status

Not measured now: the comparison of our packages with Altium's Gerber X2 layers (copper, solder mask, and silkscreen) was removed, because the tool that ran it depended on OpenCascade and Shapely, which this project no longer uses. We withdrew its results table, its Hausdorff distances, and its before and after numbers. Independent checks will return later using SolidCraft's own tools.

## What we changed in the overlays

These changes are in the reader and the overlays, and each has its own regression test:

- **Plane clearance of a slot or square pad hole.** Altium grows the slot by the clearance, and draws a square of side hole + twice the clearance with sharp corners (pads OCT, RND, and SQH). We now clear each in its hole's shape and turn instead of drawing both round.
- **Rounded board corners.** We retain the tangent points through rim annotation so straight edges stay on the board edge.
- **Large circles.** We refine Altium chords to a 0.004975 mm tolerance through the existing drawing budget. KiCad and tscircuit keep their existing geometry.
- **Octagon pads' mask openings.** We draw an octagon of the grown size, replacing an outline offset.
- **Split ink.** We retain usable pieces under 0.001 mm², so the split pieces at stroke ends stay.
- **Slot-end intersection.** We sample Altium plane regions at 0.0005 mm before Boolean subtraction; see [Slot-end intersection](#slot-end-intersection).

Known differences that remain:

1. Altium's stroke fonts (Default, Sans Serif, Serif) are drawn with Hershey letter shapes. The embedded TrueType text agrees.
2. Thermal reliefs of slot and square pads on their own net are still round.
3. Altium draws a round board cutout in a plane as a 32-sided polygon stroked with a 1.016 mm round pen. We draw the exact offset circle; see below.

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
The package approximates that circle with chords.

Our cutout is the exact offset of the nominal circle. Matching Altium's polygon would
mean drawing it with round corners instead, which we don't do.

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
(34.080031844, 5.653114771). On inner 1 (GND), the
same via instead gets D48, `THD48`: thermal primitive 7, outer diameter
1.824 mm, inner diameter 1.316 mm, gap/spoke width 0.254 mm, turn 45 degrees.
Thus the neighboring clearance is four ring sectors, rather than a disk.
This is a net/relief difference, not a split-plane edge or a special RND rule.
Each package plane has one region, and its outer boundary is remote from this
pad; the plane reader selects the same isolation for RND on both planes.

We sample Altium plane regions at 0.0005 mm before Boolean subtraction, so chord sag no longer moves the corner where the slot end meets the via. The regression checks this corner against the analytic intersection within 0.003 mm. Other overlay kinds retain their drawing budget.

Only the inner-layer packages of the three plane boards change
(`all-features`, `four-layer-planes`, `plane-polygon-connect`, both inner-layer
modes): their plane rings and arcs. No STEP file changes, and the largest
manifest grows by 0.8 %.
