# Remaining KiCad STEP differences

We retain the failures below under the unchanged comparison limits. We summarize the layer comparison in [our layer measurements](kicad-layer-comparison.md). Distances include hole boundaries; coordinates use millimeters, X right and Y up. These measurements do not waive the remaining differences.

| Board | Layer | Hausdorff mm | Net area difference % | Worst direction | Worst reference/package boundary points |
|---|---|---:|---:|---|---|
| embedded-font | silkscreen top | 0.014991 | 0.045 | module to reference | (117.611161, -108.689147) → (117.610240, -108.704110) |
| k10-all-features | silkscreen bottom | 0.018112 | 0.023 | reference to module | (158.197143, -139.265348) → (158.197143, -139.283460) |
| k10-all-features | silkscreen top | 0.025754 | 0.195 | reference to module | (171.100892, -164.176680) → (171.075139, -164.176581) |
| k10-dnp | silkscreen top | 0.025841 | 0.125 | reference to module | (120.587007, -109.214379) → (120.586908, -109.240220) |
| k10-model-placements | silkscreen bottom | 0.020079 | 0.189 | reference to module | (112.684774, -114.400100) → (112.664696, -114.400007) |
| k10-model-placements | silkscreen top | 0.025754 | 0.379 | reference to module | (139.131130, -115.176680) → (139.105377, -115.176581) |
| k10-one-thru-hole-pads | silkscreen top | 0.013646 | 0.750 | reference to module | (124.342003, -115.640831) → (124.337734, -115.627870) |
| k10-pad-shapes-turned | silkscreen bottom | 0.020079 | 0.093 | reference to module | (138.684774, -119.400100) → (138.664696, -119.400007) |
| k10-padstack | silkscreen bottom | 0.025841 | 0.494 | reference to module | (124.347245, -121.214380) → (124.347146, -121.240220) |
| k10-silkscreen | silkscreen top | 0.018112 | 0.074 | reference to module | (132.697144, -121.265348) → (132.697144, -121.283460) |
| k10-text-vars | copper top | 0.016955 | 0.991 | reference to module | (109.316416, -159.800415) → (109.316416, -159.783460) |
| k10-text-vars | silkscreen bottom | 0.026562 | 0.018 | reference to module | (159.079919, -162.626425) → (159.053357, -162.626425) |
| k10-text-vars | silkscreen top | 0.035031 | 0.095 | reference to module | (164.563360, -125.761353) → (164.528329, -125.761353) |
| k10-zone-thermal | silkscreen top | 0.013646 | 0.751 | reference to module | (114.342003, -115.640831) → (114.337734, -115.627870) |
| model-placements | silkscreen bottom | 0.020003 | 0.287 | reference to module | (112.672614, -114.399832) → (112.652612, -114.399743) |
| model-placements | silkscreen top | 0.020003 | 0.192 | reference to module | (138.672614, -125.609356) → (138.652612, -125.609267) |
| pad-arcs | copper top | 1.100482 | 14.182 | module to reference | (118.928394, -108.980094) → (118.175063, -108.177877) |
| pad-arcs | silkscreen bottom | 0.020003 | 0.134 | reference to module | (144.672614, -121.399832) → (144.652612, -121.399743) |
| pad-shapes-turned | silkscreen bottom | 0.020003 | 0.134 | reference to module | (138.672614, -119.399832) → (138.652612, -119.399743) |
| silkscreen | silkscreen top | 0.018112 | 0.074 | reference to module | (132.697144, -121.265348) → (132.697144, -121.283460) |
| text-justify | silkscreen top | 0.015542 | 0.001 | module to reference | (167.106816, -448.045361) → (167.105293, -448.060828) |
| text-knockout | silkscreen top | 0.012325 | 0.005 | module to reference | (265.791665, -354.545780) → (265.797156, -354.556814) |
| text-plain | silkscreen bottom | 0.021031 | 0.027 | reference to module | (324.061170, -386.678078) → (324.061251, -386.657046) |
| text-plain | silkscreen top | 0.015362 | 0.000 | reference to module | (115.614550, -384.699810) → (115.614453, -384.715172) |
| text-strings | silkscreen top | 0.050189 | 0.296 | reference to module | (112.423871, -136.070955) → (112.474060, -136.070955) |
| text-sweep-knockout | silkscreen top | 0.029675 | 0.011 | module to reference | (176.436666, -387.460089) → (176.436666, -387.430414) |
| text-sweep-plain | silkscreen top | 0.030876 | 0.002 | reference to module | (266.424839, -387.483791) → (266.424920, -387.452915) |
| user-like-edge | silkscreen bottom | 0.020494 | 0.384 | reference to module | (139.507260, -132.931242) → (139.507168, -132.951736) |
| user-like-edge | silkscreen top | 0.020595 | 0.006 | reference to module | (110.463682, -127.361159) → (110.463590, -127.381754) |
| user-like | silkscreen bottom | 0.020494 | 0.384 | reference to module | (139.507260, -132.931242) → (139.507168, -132.951736) |
| user-like | silkscreen top | 0.020595 | 0.006 | reference to module | (110.463682, -127.361159) → (110.463590, -127.381754) |

Silkscreen text now follows KiCad's STEP outline simplification
([its rules](kicad-step-outline.md)): the united stroke ink is reduced by
0.003 mm chords and short runs of concyclic vertices become circles, as KiCad's
writer does. That fixed 27 rows (all fifteen stk boards' bottom silkscreen, the
k10 top silkscreen of pad-shapes, pad-shapes-turned, padstack, oval-drills and
copper-shapes, k10-footprint-zone top, the k10 and plain one-resistor tops,
k10-one-bottom-resistor bottom, one-thru-hole-pads and zone-thermal top, and
text-justify bottom). The bottom silkscreen of k10-copper-shapes,
k10-oval-drills, k10-footprint-zone and k10-mask-shapes held one footprint
Reference at 150 on a flipped footprint; with footprint texts turned upright
as KiCad draws them ([text metrics](kicad-text-metrics.md), "Footprint texts
read upright") and this simplification, those four pass too. That gave
310 PASS / 32 FAIL over 342 rows, from 279 / 63.

Knockout texts now go through the same simplification after their raw stroke
ink is cut out of the box, and the box grows the raw ink's bounds
([knockout texts](kicad-step-outline.md#knockout-texts)). That fixed
text-knockout's bottom silkscreen (Hausdorff 0.010814 to 0.007459 mm, area
0.171 to 0.001 %) and brought the other two knockout rows' areas to 0.005 and
0.011 % (from 0.277 and 0.253 %); 14 fewer per-text cells of the knockout
boards fail their area check. No passing row fails: 311 PASS / 31 FAIL.

The remaining silkscreen text rows have these causes:

- **Broad circles over straight stems** (text-strings, text-sweep-plain,
  k10-all-features, k10-dnp, k10-model-placements, k10-text-vars, k10-padstack
  bottom, k10-silkscreen, silkscreen, model-placements, pad-arcs and
  pad-shapes-turned bottom, k10-pad-shapes-turned bottom, user-like and
  user-like-edge, text-plain). KiCad writes one circle through four kept
  vertices that span a long straight stroke side (a J stem, a D or R side) and
  bulges 0.018 to 0.050 mm past it; the rules that reproduce every other
  circle reject these runs. Each worst point above is on such a bulge. Because
  long stroke sides now sit on KiCad's half-step chord, our edge there is
  0.0006 to 0.0015 mm further from the bulge than before; those rows still fail
  by the bulge alone.
- **Drilled text** (k10-one-thru-hole-pads, k10-zone-thermal: ink 0.75 % low).
  The drill cuts match KiCad's vertex for vertex, but the J's hook circle
  starts at a different kept vertex next to the cut, so a circle KiCad writes
  is missing.
- **Knockout text** (text-knockout top, text-sweep-knockout) now fails only
  where the plain text does, by the circles the rules choose. On
  text-sweep-knockout our rules write one circle (radius 0.866 mm) across the
  bottom of the size-3 g that KiCad writes as three lines, 0.0297 mm below
  them; the same g on text-sweep-plain is a circle in KiCad's export, but the
  knockout walks it the other way round and keeps a different vertex at its
  end. Applied to KiCad's own polygon, the rules reproduce this ring's other
  edges. On text-knockout's top, our circle through the bold g's upper bowl
  stands 0.012 mm off KiCad's two lines there; KiCad's own polygon gives the
  lines, so our raw polygon of that bold g differs from KiCad's near the
  run's end.
- **embedded-font** is not the STEP writer's simplification: KiCad's glyph
  of the regular "l" is 0.7 % shorter than the font's outline (its top at the
  font's ascender, 1556 units, instead of the glyph's 1567), which is the
  whole 0.015 mm worst point ([TrueType glyph
  outlines](kicad-step-outline.md#truetype-glyph-outlines)). It looks like the
  font's hinting, which we do not reproduce.
- **k10 bottom silkscreen at 0.33 to 0.37 mm** (copper-shapes, oval-drills,
  footprint-zone, mask-shapes) is text placement, tracked separately.

The two copper rows, pad-arcs top and k10-text-vars top, come from KiCad's STEP export fitting its own polygons back into circles: on pad-arcs it replaces the top rings' 1.35 mm outer edge with a smaller, off-center circle (its solder mask keeps the whole ring), and on k10-text-vars it joins the straight strokes of a "u" into one 0.433996 mm circle. [The ring probes](kicad-ring-fit-probes.md) isolate the first and record the second; we keep the geometry the file describes.

We still see custom-pad ring fragments, offset fits, and outer pad rims counted
at two package heights. See [the geometry measurements](kicad-padstack-zone.md),
[ink findings](kicad-ink-findings.md), and [copper rims](kicad-copper-rims.md)
for their measured causes.

| Remaining circular-edge rows | Count |
|---|---:|
| copper | 29 |
| mask | 3 |
| silkscreen | 72 |
