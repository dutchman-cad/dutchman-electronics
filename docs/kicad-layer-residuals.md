# Remaining KiCad STEP differences

We retain the failures below under the unchanged comparison limits. We summarize the layer comparison in [our layer measurements](kicad-layer-comparison.md). Distances include hole boundaries; coordinates use millimeters, X right and Y up. These measurements do not waive the remaining differences.

| Board | Layer | Hausdorff mm | Net area difference % | Worst direction | Worst reference/package boundary points |
|---|---|---:|---:|---|---|
| embedded-font | silkscreen top | 0.014991 | 0.045 | module to reference | (117.611161, -108.689147) → (117.610240, -108.704110) |
| k10-padstack | silkscreen bottom | 0.025272 | 0.511 | reference to module | (124.347245, -121.214380) → (124.347245, -121.239652) |
| k10-text-vars | copper top | 0.016955 | 0.991 | reference to module | (109.316416, -159.800415) → (109.316416, -159.783460) |
| k10-text-vars | silkscreen bottom | 0.025272 | 0.056 | reference to module | (169.528673, -149.214380) → (169.528673, -149.239652) |
| k10-text-vars | silkscreen top | 0.035031 | 0.023 | reference to module | (164.563360, -125.761353) → (164.528329, -125.761353) |
| pad-arcs | copper top | 1.100482 | 14.182 | module to reference | (118.928394, -108.980094) → (118.175063, -108.177877) |
| text-justify | silkscreen top | 0.015542 | 0.001 | module to reference | (167.106816, -448.045361) → (167.105293, -448.060828) |
| text-knockout | silkscreen bottom | 0.010814 | 0.171 | reference to module | (324.208409, -385.955815) → (324.203634, -385.946112) |
| text-knockout | silkscreen top | 0.019795 | 0.277 | reference to module | (328.428362, -264.958311) → (328.418547, -264.941122) |
| text-strings | silkscreen top | 0.011943 | 0.004 | reference to module | (131.550793, -184.727333) → (131.542348, -184.718887) |
| text-sweep-knockout | silkscreen top | 0.071643 | 0.253 | reference to module | (175.664071, -385.390568) → (175.735714, -385.390568) |
| user-like-edge | silkscreen bottom | 0.019969 | 0.310 | reference to module | (139.507260, -132.931242) → (139.507260, -132.951211) |
| user-like-edge | silkscreen top | 0.020052 | 0.012 | reference to module | (110.463682, -127.361159) → (110.463682, -127.381211) |
| user-like | silkscreen bottom | 0.019969 | 0.310 | reference to module | (139.507260, -132.931242) → (139.507260, -132.951211) |
| user-like | silkscreen top | 0.020052 | 0.012 | reference to module | (110.463682, -127.361159) → (110.463682, -127.381211) |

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
pass too. No passing row fails now: 327 PASS / 15 FAIL over 342 rows, from
310 / 32.

The remaining silkscreen text rows have these causes:

- **The start of the circle over a ring's top** (k10-padstack bottom,
  k10-text-vars top and bottom, user-like and user-like-edge). Each worst point
  is on the circle KiCad writes across the start of a round glyph's ring (at
  the glyph's top, or at its side where the text is turned). Our circle there starts one or two kept
  vertices from KiCad's, so it ends elsewhere and lies 0.020 to 0.035 mm off.
  KiCad starts it at different distances before the ring's start on different
  glyphs, and no rule we tried picks all of them (see
  [the outline rules](kicad-step-outline.md), "What the rules do not
  reproduce").
- **Glyph outlines** (text-justify top, text-strings top). Started from KiCad's own
  polygon, the rules reproduce every STEP edge of the rings at these worst
  points, so the difference is in our united stroke outline: on text-justify
  the top of one stroke end lies 0.015 mm above KiCad's, on text-strings one
  small round glyph differs by 0.012 mm.
- **Knockout text** keeps its per-stroke model (text-knockout rows,
  text-sweep-knockout).
- **embedded-font** is TrueType outline shaping, not stroke text.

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
