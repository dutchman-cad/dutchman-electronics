# KiCad copper and mask circles

This comparison uses KiCad 10's STEP export as a measuring tool on our CC0
fixtures. No KiCad source was consulted. The comparison counts edges on one
horizontal cap of each reference solid, versus annotations in every package
copper overlay. A pad has a base and a raised cap in the package, so its edges
are counted twice. Equal counts alone do not establish equal geometry.

Two geometry problems are corrected:

- Saved zone fills contain line vertices, including micrometer bridge remnants.
  We recover circular runs only from copper region input contours, using at
  least four vertices, consistent turning, and a 0.00001 mm radial tolerance.
  We first remove deviations below 0.000002 mm. Trials visit at most 256
  vertices; capture uses the existing source-circle budget. This is an
  approximation of a saved fill, not an assertion that its file contains arcs.
  Silk and mask never use these recovered candidates. The small/large cached
  fill probes change only the corner radius (0.5/0.75 mm).
- Plated pad drills were offset as polygons. Circle recovery then selected a
  nearby mask-coat candidate: a 0.4 mm drill radius acquired a 0.39 mm annotation
  instead of 0.375 mm. Constructing the drill inset directly preserves round
  bores and slot ends at the measured 0.025 mm plating inset.

Remaining differences must not be hidden by changing the rim-count test:

- Repeated pad rims at the two package heights explain doubled counts on
  through-hole, oval, rounded-rectangle and rotated-pad fixtures. Their unique
  outer circles agree; the bore correction fixes their displaced inner circles.
- Thermal fills have short fitted circles near pad drills. For example KiCad
  fits radius 0.396708 mm with centers displaced about 0.007 mm from the pad,
  as well as the actual 0.375 mm bore. These are distinct from the recovered
  clearance arcs at radius about 1.30402 mm. Short fits remain unresolved.
- Custom-pad arcs and their expanded mask contours differ from KiCad's fits
  of polygon offsets. On pad-arcs, KiCad has inner radii 1.004549 and 1.05508 mm,
  versus our original 1.0 and 1.05 mm circles. At expanded semicircle ends it
  splits fits, including radius 1.483923 mm and a shifted center. Our annotations
  retain the original primitive circles. Exact STEP fit parity remains unresolved.
- The all-features board combines these cases, rounded board-edge fits, and
  copper unions that merge reference solids. KiCad keeps a via's two circles
  at (125, -150) even where our union absorbs it into surrounding copper.
  A copper arc there also uses radius 4.879644 mm versus our 4.875 mm.
- The old via-tenting-spans file uses bare-word tenting overrides. KiCad 10's
  STEP export has no openings. Via overrides now honor nested front/back
  yes/no flags only, with an absent side covered. Legacy bare words, including
  `(tenting none)`, leave both sides covered and produce an Info note.
  Board setup defaults retain their existing interpretation. The controlled
  nested yes/no pair still supplies the open-via case.
- k10-text-vars copper text has fitted curves in KiCad's exported glyphs
  (including radii 0.224896, 0.230883, and 0.463067 mm). Our stroke outlines
  retain their primitive circles, including radius 0.1 mm ends. This is a copper
  text-outline mismatch, not a missing pad or zone circle. Silk ink is unchanged.

We audited all 32 original copper/mask failures row by row, with measured
circle centers and radii, so count artifacts can be told apart from geometric
mismatches. Copper/mask geometry is still
not identical to KiCad STEP; the remaining differences above are explicit.

The controlled [glyph rim probes](kicad-rim-glyph-probes.md) distinguish true
stroke caps from fitted glyph curves, including negative width-pair cases.
Their rejected reconstruction does not change the exporter or these residuals.
The [ring probes](kicad-ring-fit-probes.md) do the same for the custom-pad
ring on pad-arcs: KiCad's STEP replaces its outer edge with a smaller,
off-center circle, while its solder mask keeps the whole ring.

## Rim-count audit after ink capture

We grouped all 78 baseline rim failures in the
[row inventory](kicad-rim-count-audit.md). Returning the bottom ink worker's
circle candidates to the exporter fixes 31 silkscreen rows, leaving 47 rim
failures (29 copper, three mask, 15 silkscreen). The full comparison remains
336 PASS / 6 FAIL with no lost passing row, and Altium packages remain
byte-identical. Copper and mask annotations are unchanged. The repeated
pad-height counts and polygon refits above remain explicit residuals.

The subsequent zero-sweep contour-label correction (`rims2-zero-1504`)
fixes two more silkscreen rim rows, leaving 45 (29 copper, three mask,
13 silkscreen). Copper and mask counts stay unchanged. All 342
area/distance rows keep their status, 336 PASS / 6 FAIL; see the
[row audit](kicad-rim-count-audit.md#zero-sweep-contour-labels).
