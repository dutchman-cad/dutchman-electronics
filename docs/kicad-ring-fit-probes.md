# KiCad custom-pad ring probes

The two copper rows that fail our layer comparison (pad-arcs top and
k10-text-vars top) come from how KiCad's STEP export turns its own
polygons back into curves, not from a pad or primitive we read wrongly.
We isolated the pad-arcs case with two original CC0 boards that differ by
one number, and we measured them with KiCad 10's STEP export (tracks, pads,
zones, silkscreen, and solder mask). We consulted no KiCad source or web
material.

## The probe pair

`ring-fit-30` and `ring-fit-20` hold one surface-mount custom pad on F.Cu at
(125, -115): a circle anchor of diameter 0.5 mm and an unfilled circle
primitive of radius 1.2 mm. The width is 0.3 mm on the first board (a ring
from 1.05 to 1.35 mm) and 0.2 mm on the second (1.1 to 1.3 mm); nothing else
changes. The 50 by 30 mm boards set `pad_to_mask_clearance 0`, as pad-arcs
does. `fixtures/kicad/ring_fit_probe.py` writes them; their READMEs record
the inputs. The reader test checks that both read as the anchor plus the
whole ring, centered on the pad, with the documented radii and area.

## What KiCad's STEP export contains

Coordinates are relative to the pad center, X right, and Y up, in mm.

| Board | Ring edge | KiCad STEP | The file |
|---|---|---|---|
| ring-fit-30 | outer | one circle, center (-0.25269, 0.10467), radius 1.09315, closed by a 0.0025 mm line at x = -1.34584 | radius 1.35 about (0, 0) |
| ring-fit-30 | inner | circle about (0, 0), radius 1.05508 | radius 1.05 |
| ring-fit-20 | outer | circle about (0, 0), radius 1.3, with a 0.015 mm notch of lines at x = -1.29599 | radius 1.3 |
| ring-fit-20 | inner | circle about (0, 0), radius 1.10340 | radius 1.1 |

On ring-fit-30 the outer circle shares one point and its tangent with the
true 1.35 mm edge but is far smaller, so it crosses the hole. The copper
face that results has an area of 0.25692 mm2, against 2.26195 mm2 for the
ring in the file. On ring-fit-20 the same construction lands on the true
circle. KiCad's solder-mask opening for the same pad is not affected: our
full ring matches it on both boards (Hausdorff 0.005579 and 0.003884 mm,
area 0.002 %).

The broken outer edge does not depend on where the circle starts: ending
the primitive at (1.2, 0), (-1.2, 0) or (0, -1.2) gives the same STEP
circle. Moving the pad, shrinking the anchor to 0.1 mm or putting the
footprint on the bottom layer unflipped does not change it either. A
footprint turned 30 degrees gives a different wrong circle (center
(-0.23050, -0.01208), radius 1.14018). Other combinations break the same
way: radius 1.0 with width 0.3 (fitted radius 0.93649), radius 1.2 with
width 0.4 (1.14422). Radius 2.0 with width 0.3 keeps its 2.15 mm circle.
On pad-arcs, the flipped bottom footprint U3 keeps its ring (area 2.22680
mm2), while both top rings break.

## Layer comparison of the pair

| Board | Copper top area KiCad / ours mm2 | Area difference % | Hausdorff mm | Mask top |
|---|---:|---:|---:|---|
| ring-fit-30 | 0.916 / 2.457 | 168.318 | 1.100482 | PASS |
| ring-fit-20 | 1.679 / 1.703 | 1.428 | 0.004007 | PASS |

The 1.100482 mm distance is the same one pad-arcs top reports, from the
point (0.928394, -0.980094) on our outer edge to the anchor at
(0.175063, -0.177877). On ring-fit-20 the outline is within 0.004 mm, and
the area difference comes from KiCad's inner radius: it passes its circle
through the corners of its polygon, which lie outside the true 1.1 mm edge.
The same inflation gives inner radii 1.05508 and 1.004549 mm on pad-arcs
(the ring and the stroked arc), and is why pad-arcs bottom copper differs
by 0.479 % while it passes.

## Why we keep the whole ring

The broken circle is not in the file and not in KiCad's own mask layer or
Gerber output (see the pad-arcs README). Reproducing it would mean
inventing KiCad's internal curve fit from its output, and it would remove
copper the board really has. We keep the ring the file describes. Matching
the inner-edge inflation would need KiCad's segment count for each radius;
we have five measured radii and no rule we can state, so we do not change
the inner edges either.

## Copper text

k10-text-vars top copper is the same kind of difference. Its worst point is
on the bottom of the "u" in its copper text. There KiCad's STEP replaces
several straight stroke pieces and their round joins with one circle,
center (109.31028, -159.36646), radius 0.433996 mm, that bulges 0.017 mm
past our stroke outline. Our outline keeps the font's strokes and their
0.1 mm round ends. [The glyph probes](kicad-rim-glyph-probes.md) show these
fitted curves on silkscreen as well, and why we do not reconstruct them.

## Chord and circle writer follow-up

We tested the later silkscreen writer rules against KiCad 10.0.8's raw
copper polygons. The [copper measurements](kicad-copper-outline.md) show
that the text circle agrees, but the pad ring retains a seam endpoint
that the silkscreen chord pass removes. Every eligible circle after that
pass stays near the original 1.35 mm radius. We have not established the
complete alternative pad rule, so production geometry remains unchanged.

## Thin-ring inner edges

We can explain the small inner-edge increase directly from the retained
10.0.8 copper-rule evidence, independently of the invalid outer fits. For a
regular polygon tangent to a hole of radius `r`, with `n` sides, the corner
radius is `r / cos(pi / n)`. The retained raw inner polygons have sides tangent
to the intended hole within 0.000002 mm. Their corners and exported supporting
circles agree with that formula within 0.000002 mm:

| Primitive width mm | Intended inner radius mm | Raw inner sides | Predicted corner radius mm | Exported inner radius mm | Increase mm |
|---|---:|---:|---:|---:|---:|
| 0.2 | 1.100000 | 40 | 1.103401418 | 1.103401 | 0.003401 |
| 0.3 | 1.050000 | 32 | 1.055080501 | 1.055080 | 0.005080 |
| 0.4 | 1.000000 | 32 | 1.004838572 | 1.004839 | 0.004839 |

We obtain identical exported radii with no drill and with a centered 0.3 mm
drill. For width 0.2 the outer supporting circle remains at radius
1.299997979 mm, centered only 0.000002507 mm away from the intended center;
the seam still contains short straight edges. Thus the measurable circular
radius difference is on the hole side: the reference removes more copper.
It is neither a fixed 0.004 mm offset nor a thickness effect. The 0.004007 mm
boundary distance also includes tessellated boundaries; we must not treat it
as an exact supporting-circle radius difference.

For the 0.2 mm ring, the predicted hole-area increase alone is
`pi * ((1.1 / cos(pi / 40))^2 - 1.1^2)` = 0.023545263 mm².
The reported comparison-area difference is 0.023989 mm²; the remaining
0.000443737 mm² includes the outer seam and sampled-boundary differences.
This calculation does not claim an exact area match. Both ring-fit-20 and
its copper-rule controls specify the same ring radii. The previously measured
passing bottom ring on pad-arcs also has an inflated inner circle, so this is
not evidence for a rule that changes only failing thin rings.

We retain the exact source rings. The polygon identity explains the measured
inner circles **given** their measured side counts; we have not established
an independent rule that selects those counts from arbitrary pad dimensions.
It also does not explain the invalid outer fits on the wider controls.
Choosing counts or a width cutoff from these three samples would change
valid copper without a supported general rule. We keep comparison limits,
reference validity checks, and production geometry unchanged.

We added regression checks of all six retained width/drill controls, including
inner chord tangency, corner radii, and drill independence. Selected comparison
runs can now retain individual reference copper wires and package circular
annotations, including holes and both faces, instead of relying on a single
aggregate boundary distance. A fresh KiCad 10.0.8 export confirms the
reference circles: inner 1.103401 mm and outer 1.299998 mm on
copper-rule-ring-w0.2-d0, copper-rule-ring-w0.2-d0.3 and ring-fit-20, where
the board and our package both have 1.1 and 1.3 mm.
