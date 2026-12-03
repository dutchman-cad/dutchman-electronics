# KiCad STEP layer comparison, November 30, 2026

The latest expanded comparison records **337 outline PASS / 11 FAIL over
348 layer rows on 74 boards**. The earlier 342-row suite records **337 PASS /
5 FAIL** after the embedded-font correction. These are different inventories;
the expanded comparison includes six dimensions-and-tables failures. Projected
copper rim counting passes **111 of 116** rows. See the
[copper results](kicad-copper-rims.md#copper-comparison-results) and
[remaining outline differences](kicad-layer-residuals.md). The measurements below
record earlier stages and do not describe a new full comparison.

We measured these layers with our layer comparison script, using KiCad only as a
command-line tool. Inputs are the existing CC0 test boards and our
synthetic comparison fixtures. No KiCad source was consulted. The comparison
uses union area, symmetric difference below 0.5%, height within 0.01 mm, and
volume within 0.5%; circular-edge counts belong to a separate workstream.

## Heights and pad solids

The reference is current. On `empty-outline`, both the earlier f76b637 run
and 08c77d7 put KiCad's top mask at 1.560 mm and bottom mask at -0.050 mm.
The earlier module top mask was 1.605..1.615; after #204 it was
1.515..1.525. The bottom stayed -0.015..-0.005. Thus #204 corrected the body
plane but did not introduce the coating mismatch. On `one-resistor`, KiCad's
ink is at 1.585; the earlier module occupied 1.615..1.660 and main occupied
1.525..1.570. KiCad's coatings are planar STEP faces, not conformal solids.

The KiCad overlay path now emits planar mask at copper thickness + 0.015 mm
and ink at copper thickness + 0.040 mm from the substrate face, mirrored on
the bottom. Altium keeps its existing conformal/flat choices. KiCad pads
extend another 0.005 mm above the ordinary copper. An additional pad-only
copper overlay preserves that step without raising tracks, zones, or vias.
For `one-resistor`, pad area 1.710 mm2 times 0.040 mm gives the measured
0.068400 mm3, replacing 0.059850 mm3 at 0.035 mm.

## Outlines

KiCad geometry uses a 0.0005 mm chord limit and 0.0001 mm thinning limit
instead of the shared 0.020/0.005 mm limits. Most copper outline failures
were polygon approximation, not missing copper. We extend that fine chord limit to contour-based custom pads.

Text centers on its advance width. Centering the visible ink instead moved
`R1` by 0.030238 mm at 1.27 mm height: its measured left edge is
123.987618, while main emitted 123.957381. Symmetric H-only samples did not
expose this error. Left/right justification retains its measured rules.

The following numbers describe the #208 baseline; the silkscreen measurements
below supersede its TrueType and custom-pad values. Failures are not waived:

- Ordinary stroke ink still differs from KiCad's faceted ink. For example,
  `one-resistor` falls from 26.924% symmetric difference to 0.942%, and
  `stk-asym-cu` top from 25.272% to 0.593%. The text metrics document records
  reference bar narrowing and the reference's own front/back g discrepancy.
  Finer polygons cannot reproduce a different glyph polygonization exactly.
- `embedded-font` uses our generic TrueType layout, whose ascender/descender
  sizing and ink-edge anchor do not match KiCad. Its regular line's reference
  bounds are (110.195394, -111.431814)..(128.317114, -108.704110), versus
  (110.000000, -110.963926)..(121.129195, -109.280201). This is an unresolved
  font layout error, not a stale reference or a missing font.
- `pad-arcs` retains copper outline failures on both faces; top is 15.097%
  and its volume is 0.9645 versus 0.8212 mm3. Custom primitive/contour
  rendering still needs a separate measured correction. These are not rims.
- `k10-text-vars` copper text retains 1.490% outline difference and a volume
  failure (0.1229 versus 0.1217 mm3). Keeping more of the round stroke geometry
  exposed a volume difference that the previous thinning partly canceled.

All text-board layer rows previously failed because their empty mask faces
were at the wrong heights and their ink also had outline/height differences.
The height correction now lets the masks pass. It does not imply every
text cell or every ink outline passes. Identical STEP appearance remains
unfinished, especially TrueType and the residual glyph/custom-pad geometry.

## STEP reader check

`scripts/check-board-step.sh` completed all 155 board cases and the generated
sphere, but returned 1 for two Franzininho linked model files. Both models
are byte-identical (SHA-256
`79deea96d81cb1e938ee80b9d546043f1678e6c4ce86a997adb27a3ea46f5108`),
and contain one `BREP_WITH_VOIDS` and three `CLOSED_SHELL` entities, with no
`MANIFOLD_SOLID_BREP`. The script counts only the latter for component
models, so expects zero bodies. Cadmpeg accepts them; SolidCraft imports and
reopens one closed 34-face body of 92.9768 mm3 from each. This is a script
counting limitation for a solid with voids, outside the overlay change.

## Silkscreen: controlled STEP observations

The final 60-board rerun remains **219 PASS / 69 FAIL** over 288 layer rows
(rims excluded). No formerly failing row crosses the 0.5% threshold. The
embedded-font row improves from 111.896% to 1.367% symmetric difference,
with module area 20.836693 mm2 against the reference 20.827262 mm2.


The `silk-step-{line,text,arc,join}-{15,20}` CC0 boards are generated by
`fixtures/kicad/silk_step_probe.py`. Each pair changes only ink width, from
0.15 to 0.20 mm. They were exported with KiCad 10.0.8. These
measurements are independent of the comparison fixtures and do not change
its pass criteria. No web, KiCad source, or customer boards were used.

| primitive | width mm | STEP ink area mm2 | STEP Y extent mm |
|---|---:|---:|---|
| 5 mm line | 0.15 | 0.760318063 | -110.075000 .. -109.925000 |
| 5 mm line | 0.20 | 1.011929765 | -110.098079 .. -109.901921 |
| two 5 mm lines joined at 90 degrees | 0.15 | 1.505525199 | -115.074992 .. -109.925000 |
| two 5 mm lines joined at 90 degrees | 0.20 | 2.000320503 | -115.100000 .. -109.901921 |
| radius 5 mm quarter arc | 0.15 | 1.160149479 | -110.074969 .. -104.925000 |
| radius 5 mm quarter arc | 0.20 | 1.567041529 | -110.099720 .. -104.900000 |
| default-font vertical bar, size 2 mm | 0.15 | 0.441944563 | -111.659096 .. -108.652091 |
| default-font vertical bar, size 2 mm | 0.20 | 0.591516145 | -111.681504 .. -108.624361 |

The 0.20 mm line has straight sides only 0.196158 mm apart, although its
STEP end arcs have radius 0.100000457 mm. Their endpoints are displaced
0.019509 mm along the line. The 0.15 mm line instead retains one tangent
endpoint per cap; the other is displaced 0.014632 mm along the line and
0.001441 mm inward, leaving a slightly slanted straight side. These are
features of the exported faces, not errors caused by our fine chords.
Changing STEP `--min-distance` from its default to 0.000001 mm did not
remove the effects in the separate five-width line/bar probe.

The tool-only driver `fixtures/kicad/silk_polygon_probe.py BOARD` asks
KiCad to polygonize these shapes, without inspecting KiCad code. At
0.005 mm error its 0.15 mm capsule has eight half-step samples per cap
(11.25, 33.75, ... 168.75 degrees), plus tangent endpoints; at 0.0005 mm
it has sixteen (5.625, 16.875, ... 174.375). The STEP export fits circular
arcs back through some of these points and retains some straight chords.
A uniformly finer capsule does not reproduce that refitting. No change to
stroke ends or joins is claimed here: all remaining stroke rows
remain failures. Reproducing the refitting consistently for rotated,
intersecting glyph strokes remains necessary.

### Embedded TrueType text

The input summary reversed the area columns: the baseline reference is
**20.827262209 mm2**, and the earlier module is **7.834298461 mm2**.
The module was too small. The measured regular R bearing is 0.195394 mm
and its baseline is -110.830000 mm. KiCad text now uses an observed em
of 1.399 text heights, preserves the font's pen bearing for a left anchor,
and places centered text's baseline 0.415 heights below its anchor. The
existing Altium font sizing and ink-edge anchor retain their old behavior.
Curves use the fine KiCad chord limit. Regression tests check the measured
R bearing and baseline to 0.001 mm.

This fixes gross scale and anchor, not every glyph: the reference regular
lowercase l reaches -108.704110 mm, whereas our unhinted outline reaches
-108.689147 mm (0.014963 mm difference). The regular e reaches
-109.259030 versus -109.262956 mm (0.003926 mm). The remaining font
outline mismatch requires matching the export's glyph shaping, beyond
scaling the OpenType outlines.

### Custom pads and copper ink

Custom pad contours now use the fine 0.0005 mm chord limit, including
bottom overrides, instead of the generic 0.020 mm contour approximation.
The radius 1.5 mm chord regression checks the maximum inward deviation.
This reduces bottom `pad-arcs` symmetric difference to 0.559%, but it is
still over the 0.5% limit. The top discrepancy is concentrated in the
ring primitives: each mathematical ring has area
pi * (1.35^2 - 1.05^2) = 2.261947 mm2, and our fine polygon has 2.261337
mm2. The reference ring clipped to the unturned ring's bounding box plus
0.05 mm has only 0.915768 mm2 (including any anchor inside that box).
The reference arc-stroke box includes 2.724850 mm2 versus our separate
band's 2.386620 mm2 plus its 0.360000 mm2 anchor. Thus decreasing chord
error alone cannot reproduce the exported custom shapes. Top volume
remains 0.8212 versus 0.9696 mm3; these are shape differences at the same
0.040 mm pad thickness, not another height correction.

`k10-text-vars` copper still measures 3.477 versus 3.511 mm2, symmetric
difference 1.490%, and volume 0.1217 versus 0.1229 mm3. Its 0.035 mm
thickness is already correct. The residual shares the stroke export
problem described above; changing its thickness would hide an ink-area
error. No tolerance has been relaxed and no residual has been waived.

The fixture tests check their dimensions and pen widths; the STEP probe
areas above are observations, not assertions of equality with our output.
The Altium fixture packages remained byte-identical.

## Sampled caps, ordered cleanup, and inner radii

This change **does not meet the identical-STEP target**. The final 60-board run
still has **219 PASS / 69 FAIL** across 288 layer rows, including all 66 silk
outline failures and the three copper outline failures. Copper retains its
two volume/thickness-related failure causes. The per-text cells change from
363 PASS / 49 FAIL to **361 PASS / 51 FAIL**. Some outlines improve and some
regress; no threshold changed.

The new original CC0 `silk-rule-*` boards and their README files are generated
by `fixtures/kicad/silk_rule_probe.py`. Eleven horizontal widths span
0.10 through 0.50 mm; separate series change only line angle (0, 15, 30, 45,
90 degrees), quarter-arc radius (0.5, 1, 2, 5, 10 mm), or circle radius
(1, 5 mm). We use KiCad 10.0.8 solely as a measuring tool.
`fixtures/kicad/silk_cleanup_probe.py` prints the tool's polygon vertices at
a 0.005 mm input chord error and several cleanup distances. No web, KiCad
source, customer boards, or restricted sources were used.

The width measurements fit this cap sampling rule, with r = width / 2:

```
N = 8 * ceil((2*pi / (2*acos(1 - 0.005/r))) / 8)
```

For the measured radii this gives 8 samples per circle at width 0.10 and
0.125 mm, and 16 at widths 0.15 through 0.50 mm. Each cap's samples are
half a step from its tangent endpoints; the raw polygon additionally has
the tangent endpoints. Thus the polygon count is not fixed at sixteen.
This formula describes the observed cap samples, not every export operation.

A separate **ordered 0.003 mm vertex cleanup** accounts for the width-dependent
straight sides. In traversal order, a vertex close enough to the segment
between its neighbors is removed; the first vertex stays. At 0.15 mm,
removing a near-tangent cap vertex leaves alternating tangent endpoints.
At 0.20 mm the tangent vertices themselves disappear, leaving straight sides
0.196158 mm apart and endpoint shifts of 0.019509 mm. At 0.35, 0.40, and
0.50 mm the horizontal sides retain their full nominal separation.
STEP then recovers true cap circles through surviving points. Treating all
those surviving edges as polygon chords also gives the wrong area.

Quarter arcs expose another rule: their inner boundaries use circumscribed
samples. With `h = pi/N` for the inner radius, the samples lie on
`inner / cos(h)`, while the arc's tangent endpoints retain the inner radius.
For a 1 mm centerline radius and 0.20 mm width, STEP's inner arc radius is
0.904352678 mm; the full-circle probe gives 0.904355 mm. For the 5 mm circle
it gives 4.904668 mm. STEP retains a chord next to the outside of each open
arc's cap. The retained implementation models these measurements only on
KiCad silk lines, stroke text, and arcs/circles. Filled polygon geometry and
the copper and mask drawing paths are unchanged.

The radius-5 quarter-arc area tests match the earlier measured 0.15/0.20 mm
areas within 0.001 mm2, and line tests check the measured sides and cap areas.
These limited regressions are **not** equality assertions for arbitrary
rotations, joined polygons, or glyphs. Text strokes still merge through the
existing polygon union; cleaning and recovering each stroke separately does
not reproduce STEP's subsequent recovery of larger arcs through glyph joins.
For example, the size-1 R in `stk-asym-cu` contains reference arcs of radius
0.336369588 and 0.200962174 mm, much larger than its 0.0625 mm pen radius.
Experiments with general post-union circle fitting distorted other glyphs
and were discarded. That remaining operation also explains why recovering
only the original round pen caps cannot satisfy the full rim target.

`silkscreen` and `k10-silkscreen` improve from 1.623% to 0.633% symmetric
difference. Plain text top improves from 1.083% to 0.840%, bottom from 1.001%
to 0.818%; the plain sweep improves from 0.839% to 0.733%. `one-resistor`
regresses from 0.942% to 0.971%. No previously failing layer crosses 0.5%.

### Circular-edge target and PR #207

The 68 remaining silk rim rows in the earlier circular-edge comparison are included in the target,
not waived. Before the serializer proposed in PR #207 (`origin/overlay-arcs`, be2486c),
we measure 70 failing silk rim rows. Its separate baseline has 68.
The new geometry samples recovered cap and band circles through
`Geometry::arc_points`, the entry point where #207 records exact source
circles. This preserves a compatible integration point, but does not prove
that the eventual combined implementation passes any of those 68 rows.
The retained work does not annotate newly recovered glyph-join circles,
and does not claim either outline equality or circular-edge equality.

All 218 copper/mask rows are numerically identical to the controlled STEP observations above, including their
existing failures. Additional tool checks of the new probes give 0.003% ink
symmetric difference for the horizontal 0.20 mm line, 0.484% at 15 degrees,
and below 0.001% for the radius-1 quarter arc and radius-5 circle. These
minimal boards have separate mask-presence and Z-plane mismatches, so those
ink measurements do not count as passing layer rows in the main table.

The Altium fixture packages remained byte-identical.

## Boundary distance, drill clipping, and STEP text variables

We now accept a silk/copper/mask outline only when its
two-sided boundary Hausdorff distance is at most 0.01 mm **and** its absolute
net area difference is at most 0.5% of KiCad area. The old symmetric-difference
percentage stays visible: a 0.001 mm edge shift can produce about 1% on thin
ink without indicating a visible shape error. Height, volume, missing-layer,
rim and per-text checks retain their previous rules. P99 is the larger of
the two directional 99th percentiles, using equal arc-length samples at
0.001 mm spacing or finer. Hausdorff includes outer and hole boundaries and
uses adaptive distance bounds accurate to 0.0000001 mm on the tessellated
outlines; the reference STEP arcs retain their 0.0005 mm chord error.
Our synthetic comparison tests cover identity, a known translation, hole boundaries,
missing geometry and the two-sided comparison.

The paired original CC0 silk-clip probes add only a plated pad to centered
J1 text (1.27 mm height, 0.15 mm pen). KiCad 10.0.8 STEP ink changes from
0.634673 to 0.492290 mm2. Subtracting the full pad or mask opening removes
far too much; the drill removes the observed ink. The measured drill polygon
uses the coarse half-step sampling before ink clipping. This corrects the
large excess ink on through-hole and thermal-zone boards, but does not
resolve the separate circular-arc recovery at glyph joins.

The paired silk-property probes add only the board property
BOARD_NOTE = "board property". Their KiCad STEP silkscreens are exactly
identical (6.129524 mm2 each, zero symmetric difference): STEP leaves the
variable literal. The normal reader still follows the editor and resolves
the property. The new read_for_step path gives package texts the STEP display
behavior. On k10-text-vars top this reduces symmetric difference from 9.538%
to 1.494%, net area difference from 1.978% to 0.488%, and Hausdorff from
0.994004 to 0.034268 mm. It still fails the distance rule.

The new distance check also exposed curved mask edges at about 0.013 mm.
KiCad mask outlines now use the existing 0.0005 mm KiCad chord budget.
k10-outline-shapes mask edges measure 0.003076 mm after the change;
k10-all-features mask edges are at most 0.006372 mm. Both sides pass.
A new unit test bounds a curved mask edge to 0.001 mm. The default drawing
policy remains covered by the Altium byte-identity test.

A general post-union glyph-arc recovery experiment regressed the controlled
through-hole case and was discarded. The retained previous stroke-rule work
and the narrower fixes do **not** establish identical STEP silkscreen.
No web, KiCad source, customer boards or restricted sources were used.

At the boundary-distance/drill-clipping stage, original-suite counts were: **231 PASS / 57 FAIL over 288 layer rows on 60
boards**, with no comparison errors, versus the previous 219 / 69 under the old outline
rule. Silk failures decrease from 66 to **51**. Text cells remain **361 PASS /
51 FAIL**, and all **70 silk rim failures remain** (194 rim failures across
all layer kinds). These totals include both the requested rule change and
the geometry fixes; they do not isolate either one's contribution.

The six remaining non-silk row failures are copper top on pad-arcs and
k10-text-vars (including their existing volume failures), both masks on
via-tenting-spans (a missing hole boundary is 15 mm from the nearest retained
edge), and both masks on pad-arcs (0.010137 mm Hausdorff). Those real
differences are **unresolved**, along with the remaining silk glyph joins.
The full requested identical-STEP goal is not achieved.

## Nanometer union follow-up

Before the embedded-font correction, the result was **336 PASS / 6 FAIL over 342 rows**. The
three stroke-text rows remain unresolved. Our [nanometer measurements](kicad-union-nm.md)
record stroke ends, cap rounding differences and crossing vertices confirmed
in the reference STEP. Final coordinate rounding alone does not establish
KiCad's placement or union behavior.

## Silkscreen over tented vias (#241)

We exported the original CC0 `silk-via-{control,tented,open}` probes with
KiCad 10.0.8. Each face has a 4 x 1 mm filled ink rectangle (4 mm2).
The paired via is 0.8 mm across with a 0.4 mm drill; only its two tenting
flags change. Both open and tented exports have 3.874744209 mm2 of ink:
the sampled drill removes 0.125255791 mm2 (approximately pi * 0.2^2).
At the comparison chord tolerance, this is the 45-sided inscribed circle:
45 / 2 * 0.2^2 * sin(2 * pi / 45).
We keep this KiCad behavior on both faces and with either mask option.
Altium instead keeps silk whole over a via tented on that face; only mask
openings and open drills cut its ink. This changes drawing policy, with
no new file-layout knowledge.

At the tented-via stage, the comparison remained **336 PASS / 6 FAIL over
342 layer rows**, matching that stage's baseline. The three new probes separately pass all 16 layer
rows, including six silk rows; their drill-boundary Hausdorff distances
are below 0.000001 mm. The full run reports 78 rim failures separately.

## Castellated pads: an expected copper difference

KiCad's STEP export keeps the whole pad of a castellated hole, including
the half that lies beyond the board edge. On our CC0 `k10-castellated`
board its four pads measure 5.207 mm² per side (analytically; the
comparison samples 5.204), against 2.602 mm² for ours. We clip pad copper
to the board outline, as a fabricated board has no copper past its edge,
so the copper rows of this board fail by design. Clipping KiCad's
reference to the board rectangle leaves 2.602193 mm² against our
2.602220 mm², with a 0.0005 mm boundary distance. The circular-edge
column also differs by representation: we write each edge arc in both the
0.035 mm copper overlay and the 0.005 mm pad cap (16), while KiCad has one
full circle per pad cap (8).
