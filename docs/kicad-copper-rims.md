# KiCad copper and mask circles

This comparison uses KiCad 10's STEP export as a measuring tool on our CC0
fixtures. No KiCad source was consulted. The original comparison counted edges on one
horizontal cap of each reference solid, versus annotations in every package
copper overlay. A pad has a base and a raised cap in the package, so its edges
were counted twice. We now compare projected outer copper rims as described
below, retaining the original raw totals. Equal counts alone do not establish
equal geometry.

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

Remaining geometric differences persist even when projected counts agree:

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

## Projected copper-edge counting

We now distinguish the diagnostic boundary count from the number of edge
annotations across stacked package solids. We choose the comparison-tool fix:
we keep the copper base and raised pad cap in the package. Removing the
base's edges would damage its valid boundary; removing the cap would change
pad height and volume.

We inspected both horizontal faces of every pad solid in the KiCad 10.0.8
`k10-padstack` STEP export. The top pads occupy 1.510..1.550 mm and their
circular-edge counts are 2, 1, 2, 5, 1 on **each** horizontal face, totaling
11 per face. The bottom pads occupy -0.040..0 mm and have 1, 3, 5, 1, 2,
totaling 12 per face. Counting both faces would double either total even
in the reference. The comparison already selects one face per solid.

The package's copper is stored as annotated overlay contours, rather than
as copper solids in `board.step` (which contains substrate). On top, the
base runs from 1.510 to 1.545 mm and the pad cap from 1.545 to 1.550 mm;
both have 11 arc annotations. On bottom, the base runs from 0 to -0.035 mm
and the pad cap from -0.035 to -0.040 mm; both have 12 annotations. Matching
pad contours, including the plated bore radius of 0.375 mm, recur at the
touching planes. The union has one continuous wall at each such boundary,
although the package represents it with two stacked pieces. Thus 11 / 22
and 12 / 24 do not establish extra physical copper rims.

For KiCad outer copper, we now count each projected circular edge once
across heights. An identity retains the center and radius, and for a partial
arc its two endpoints and midpoint, rounded to 0.000001 mm. Full circles
ignore their arbitrary seam. We retain the maximum multiplicity at any one
plane within touching height intervals, preserving repeated edges at the same
height and counting separated intervals independently. We keep top and bottom
separate and leave inner copper, finish, mask, silk, and Altium comparisons
unchanged. `mod_raw_arcs` retains the original annotation count. Different
radii, centers, and complementary arcs remain distinct; no polygon circle
fit is used to supply missing annotations. This is a projected boundary
comparison, not a solid-topology equivalence test. Count equality still does
not establish equal curves, area, distance, height, or volume.

### Why k10-padstack says `(14)`

The parenthesized `mod_polyline_circles` diagnostic counts **whole polygon
rings**, using at least 12 vertices and less than 1% relative radial spread.
It does not count annotated circular edges. On each top overlay it accepts
five 61-vertex bore rings, the 100-vertex round pad outline, and a 95-vertex
nearly round oval outline. Seven rings at two heights give **14**. The oval
is a heuristic false positive. Rounded corners and partial oval ends are
not whole rings, so this diagnostic also omits real circular edges. Bottom
has six accepted rings per height, giving 12. We retain these raw diagnostics
and never use them for `rim_ok`; the corrected top comparison is **11 / 11**,
with **22 raw annotations** and **14 heuristic polyline rings**.

### Copper comparison results

With the rebuilt package writer and corrected comparison, **111 of 116 copper
rim rows pass**, up from 85: **26 additional passing rows**. For outer copper
alone, 91 of 96 pass; all 20 inner copper rows retain their passing counts.
The five remaining count mismatches are:

| Board | Copper face | KiCad edges | Projected package edges | Raw annotations |
|---|---|---:|---:|---:|
| k10-all-features | bottom | 17 | 16 | 21 |
| k10-all-features | top | 50 | 51 | 67 |
| k10-dims-tables | bottom | 120 | 4 | 4 |
| k10-dims-tables | top | 120 | 4 | 4 |
| k10-text-vars | top | 26 | 20 | 20 |

Only the two all-features rows pass the separate outline comparison; the
three text/table rows already fail it. We retain those residuals. The
pad-arcs and thermal boards now have equal projected counts, which does not
resolve the different circle fits documented above. We change no package
geometry or frozen Altium expectation.

The full comparison covers **74 boards and 348 layer rows**. We retain
**337 outline PASS / 11 FAIL**, with no changed row verdict. Reference circle
counts, raw package annotation counts, and non-copper rim verdicts are
unchanged. Reference/package area, volume, and Hausdorff values agree with
the baseline within 0.0000001 in their reported units. We use KiCad 10.0.8
STEP exports on our CC0 boards, with fresh isolated exports for the text
boards. The result changes only how repeated copper heights are counted.

All **321 frozen Altium fixture/mode packages remain byte-identical** under
the existing identity test. We leave its expected hashes unchanged. Sixteen
focused comparison tests pass, including both copper faces, bore duplication,
arc interval identity, disconnected heights, same-plane multiplicity, and
unchanged geometry/volume and unrelated-layer counts.
Strict Clippy passes for all command-package targets with warnings denied,
and the package formatting check passes. The optional full Python discovery
hit its 120-second limit; the targeted checks above were executed separately.

### Preparing copper junction contours

We prepare KiCad copper contours separately from the mask geometry. Straight
strokes use the measured coarse stroke polygons; curved strokes use the
0.005 mm approximation before the bounded chord and circle passes. We cut
drills during those passes and add the independent pad contours afterward.
We fit only connected components that contain a stroke; independent filled
graphics and vias retain their source curves when their drills are cut. This preserves the raised
pad geometry and leaves the other overlay kinds on their existing paths.

Our CC0 all-features board exposes three separate effects. The bottom
0.8 mm via joined to a 0.3 mm track needs two outer circular runs, not one.
The top filled trapezoid's 0.2 mm border retains circles at its two acute
corners, but not at its obtuse corners. The top 5 mm-radius, 0.25 mm-wide
curved track retains one outer band circle of radius 5.125 mm and one
fitted inner band circle of radius 4.879644 mm. Feeding finely sampled
curves into the contour passes splits the outer circle; the measured coarse
preparation retains it as one. The thicker 0.3 mm triangle border on our
copper-shapes board still retains all three corner circles.

These feature probes match both all-features copper counts: 50 on top and
17 on bottom. We replace the earlier source-radius preservation assertion
with the two measured band circles; the reference export, rather than the
unprocessed source radius of 4.875 mm, supplies the inner-circle expectation.
