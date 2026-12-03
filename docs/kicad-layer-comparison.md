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

## Automatic fixture coverage (December 3, 2026)

We now discover all **137** CC0 KiCad boards present in this revision, rather
than repeating the earlier 60-board campaign. No fixture is excluded. The
`kicad_layers.py` runner retains a row or an explicit error for every board;
its JSON records the exporter version and its Markdown contains the full
layer table. See [the runner instructions](../tools/layer-compare/README.md#every-kicad-fixture).

| Scope | Boards | Measurement status |
|---|---:|---|
| Previously documented original suite | 60 | Historical counts above; different snapshots and rules must not be combined |
| Current discovered CC0 fixtures | 137 | 378 PASS / 126 FAIL across 504 layer rows; zero errors |
| Explicit exclusions | 0 | None |
| Committed KiCad STEP references | 0 | All 137 references are generated during comparison, not committed |

Coverage includes `k10-feature-sweep`, `k10-castellated`, and all four
`k10-holes-*` boards, plus the copper-rule, silk-rule and other probe families.
`k10-text-box`, `k10-dims-tables`, `bezier-step`, `kicad-dot-strokes`, and QR
boards are absent from this revision; adding their fixture files includes them
automatically. The count difference of 77 is a scope increase relative to the
historical 60-board report, not a reconstructed list of that report's inputs.

We measured all 137 boards with KiCad 10.0.8 and unchanged comparison rules.
The full table below lists every fixture and layer, including failures. It is
an expanded-scope measurement, not evidence that 126 rows regressed: the old
60-board report does not enumerate its full input set, and its standalone
text-variable setup differs from the companion-project setup used here.
No reader geometry or Altium package-writing code changed.

### Failure inventory

There are 126 failed rows on 66 boards: 98 extra module mask layers absent
from the references, 3 other mask differences, 17 copper failures, and 8
silkscreen failures. We retain all of them without exclusions or fixes.
The newly covered probe failures are listed individually below; the full
historical input list is unavailable, so we do not label these regressions.

| Board | Failing layers |
|---|---|
| copper-rule-circle-offset-drill | mask bottom, mask top |
| copper-rule-custom-offset-drill | copper bottom, copper top |
| copper-rule-ring-w0.2-d0.3 | copper bottom, copper top |
| copper-rule-ring-w0.2-d0 | copper top |
| copper-rule-ring-w0.3-d0.3 | copper bottom, copper top |
| copper-rule-ring-w0.3-d0 | copper top |
| copper-rule-ring-w0.4-d0.3 | copper bottom, copper top |
| copper-rule-ring-w0.4-d0 | copper top |
| k10-castellated | copper bottom, copper top |
| k10-holes-edge-touch | silkscreen top |
| k10-text-vars | copper top, silkscreen bottom, silkscreen top |
| pad-arcs | copper top |
| rim-glyph-1-10 | mask bottom, mask top |
| rim-glyph-1-20 | mask bottom, mask top |
| rim-glyph-R-10 | mask bottom, mask top |
| rim-glyph-R-20 | mask bottom, mask top |
| rim-glyph-g-10 | mask bottom, mask top |
| rim-glyph-g-20 | mask bottom, mask top |
| ring-fit-20 | copper top |
| ring-fit-30 | copper top |
| silk-arc-along | mask bottom, mask top, silkscreen top |
| silk-arc-chords | mask bottom, mask top, silkscreen top |
| silk-arc-turns | mask bottom, mask top, silkscreen top |
| silk-clip-drill | mask bottom, mask top |
| silk-clip-plain | mask bottom |
| silk-knockout-O | mask bottom, mask top |
| silk-plain-O | mask bottom, mask top |
| silk-property-absent | mask bottom |
| silk-property-present | mask bottom |
| silk-rule-angle-0 | mask bottom, mask top |
| silk-rule-angle-15 | mask bottom, mask top |
| silk-rule-angle-30 | mask bottom, mask top |
| silk-rule-angle-45 | mask bottom, mask top |
| silk-rule-angle-90 | mask bottom, mask top |
| silk-rule-circle-1 | mask bottom, mask top |
| silk-rule-circle-5 | mask bottom, mask top |
| silk-rule-radius-0.5 | mask bottom, mask top |
| silk-rule-radius-1 | mask bottom, mask top |
| silk-rule-radius-10 | mask bottom, mask top, silkscreen top |
| silk-rule-radius-2 | mask bottom, mask top |
| silk-rule-radius-5 | mask bottom, mask top |
| silk-rule-width-0.1 | mask bottom, mask top |
| silk-rule-width-0.125 | mask bottom, mask top |
| silk-rule-width-0.15 | mask bottom, mask top |
| silk-rule-width-0.175 | mask bottom, mask top |
| silk-rule-width-0.2 | mask bottom, mask top |
| silk-rule-width-0.225 | mask bottom, mask top |
| silk-rule-width-0.25 | mask bottom, mask top |
| silk-rule-width-0.3 | mask bottom, mask top |
| silk-rule-width-0.35 | mask bottom, mask top |
| silk-rule-width-0.4 | mask bottom, mask top |
| silk-rule-width-0.5 | mask bottom, mask top |
| silk-start-mirrored | mask bottom, mask top |
| silk-start-turned | mask bottom, mask top |
| silk-start-upright | mask bottom, mask top |
| silk-step-arc-15 | mask bottom, mask top |
| silk-step-arc-20 | mask bottom, mask top |
| silk-step-join-15 | mask bottom, mask top |
| silk-step-join-20 | mask bottom, mask top |
| silk-step-line-15 | mask bottom, mask top |
| silk-step-line-20 | mask bottom, mask top |
| silk-step-text-15 | mask bottom, mask top |
| silk-step-text-20 | mask bottom, mask top |
| text-justify-probe | mask bottom, mask top |
| text-knockout | mask bottom, mask top |
| text-strings | silkscreen top |

These failures remain open. The causes and numerical deltas are retained in
the full table, including absent reference masks, copper rings/custom drills,
castellated copper, edge-touch silk, text variables, and the silk arc probes.
Circular-rim diagnostics remain separate from these layer verdicts.

### Complete 137-board layer table

Measured 137 boards; excluded 0. Layer verdicts: {'PASS': 378, 'FAIL': 126}. Boards with errors: 0.

| board | layer | reference mm² | package mm² | area diff % | Hausdorff mm | result | details |
|---|---|---|---|---|---|---|---|
| copper-rule-chord-0.001-graphic | copper top | 8.000000 | 8.002000 | 0.025000 | 0.001000 | PASS |  |
| copper-rule-chord-0.001-graphic | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.001-graphic | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.001-pad | copper top | 8.002000 | 8.002000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.001-pad | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.001-pad | mask top | 392.000000 | 391.998000 | 0.000510 | 0.001000 | PASS |  |
| copper-rule-chord-0.0029-graphic | copper top | 8.000000 | 8.005800 | 0.072500 | 0.002900 | PASS |  |
| copper-rule-chord-0.0029-graphic | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0029-graphic | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0029-pad | copper top | 8.005800 | 8.005800 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0029-pad | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0029-pad | mask top | 392.000000 | 391.994200 | 0.001480 | 0.002900 | PASS |  |
| copper-rule-chord-0.0031-graphic | copper top | 8.006200 | 8.006200 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0031-graphic | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0031-graphic | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0031-pad | copper top | 8.006200 | 8.006200 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0031-pad | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.0031-pad | mask top | 391.993800 | 391.993800 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.005-graphic | copper top | 8.010000 | 8.010000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.005-graphic | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.005-graphic | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.005-pad | copper top | 8.010000 | 8.010000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.005-pad | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-chord-0.005-pad | mask top | 391.990000 | 391.990000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-circle-offset-drill | copper bottom | 5.686707 | 5.686679 | 0.000491 | 0.000494 | PASS |  |
| copper-rule-circle-offset-drill | copper top | 5.686707 | 5.686679 | 0.000491 | 0.000494 | PASS |  |
| copper-rule-circle-offset-drill | mask bottom | 394.261707 | 394.255930 | 0.001465 | 0.015272 | FAIL | outline differs (area 0.001 %; Hausdorff 0.015271764056813176 mm) |
| copper-rule-circle-offset-drill | mask top | 394.261707 | 394.255930 | 0.001465 | 0.015272 | FAIL | outline differs (area 0.001 %; Hausdorff 0.015271764056484567 mm) |
| copper-rule-custom-offset-drill | copper bottom | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0162 vs module 0.0963 mm3) |
| copper-rule-custom-offset-drill | copper top | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0162 vs module 0.0963 mm3) |
| copper-rule-custom-offset-drill | mask bottom | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-custom-offset-drill | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.2-d0.3 | copper bottom | 1.630508 | 1.654497 | 1.471265 | 0.004007 | FAIL | outline differs (area 1.471 %; Hausdorff 0.004006999998011544 mm); thickness/volume differs (ref 0.0652 vs module 0.0662 mm3) |
| copper-rule-ring-w0.2-d0.3 | copper top | 1.630508 | 1.654497 | 1.471265 | 0.004007 | FAIL | outline differs (area 1.471 %; Hausdorff 0.004006999998011544 mm); thickness/volume differs (ref 0.0652 vs module 0.0662 mm3) |
| copper-rule-ring-w0.2-d0.3 | mask bottom | 398.320152 | 398.296664 | 0.005897 | 0.003884 | PASS |  |
| copper-rule-ring-w0.2-d0.3 | mask top | 398.320152 | 398.296664 | 0.005897 | 0.003884 | PASS |  |
| copper-rule-ring-w0.2-d0 | copper top | 1.679347 | 1.703336 | 1.428483 | 0.004007 | FAIL | outline differs (area 1.428 %; Hausdorff 0.004006999998011544 mm); thickness/volume differs (ref 0.0672 vs module 0.0681 mm3) |
| copper-rule-ring-w0.2-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-ring-w0.2-d0 | mask top | 398.320152 | 398.296664 | 0.005897 | 0.003884 | PASS |  |
| copper-rule-ring-w0.3-d0.3 | copper bottom | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0162 vs module 0.0963 mm3) |
| copper-rule-ring-w0.3-d0.3 | copper top | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0162 vs module 0.0963 mm3) |
| copper-rule-ring-w0.3-d0.3 | mask bottom | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.3-d0.3 | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.3-d0 | copper top | 0.915768 | 2.457170 | 168.317907 | 1.100482 | FAIL | outline differs (area 168.318 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0181 vs module 0.0983 mm3) |
| copper-rule-ring-w0.3-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-ring-w0.3-d0 | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.4-d0.3 | copper bottom | 1.279656 | 3.162081 | 147.104030 | 1.150475 | FAIL | outline differs (area 147.104 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0435 vs module 0.1265 mm3) |
| copper-rule-ring-w0.4-d0.3 | copper top | 1.279656 | 3.162081 | 147.104030 | 1.150475 | FAIL | outline differs (area 147.104 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0435 vs module 0.1265 mm3) |
| copper-rule-ring-w0.4-d0.3 | mask bottom | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS |  |
| copper-rule-ring-w0.4-d0.3 | mask top | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS |  |
| copper-rule-ring-w0.4-d0 | copper top | 1.328494 | 3.210920 | 141.696149 | 1.150475 | FAIL | outline differs (area 141.696 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0455 vs module 0.1284 mm3) |
| copper-rule-ring-w0.4-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-ring-w0.4-d0 | mask top | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS |  |
| copper-rule-zone-clearance-d0.3 | copper bottom | 5.673906 | 5.673915 | 0.000149 | 0.000002 | PASS |  |
| copper-rule-zone-clearance-d0.3 | copper top | 5.673906 | 5.673915 | 0.000149 | 0.000002 | PASS |  |
| copper-rule-zone-clearance-d0.3 | mask bottom | 394.277255 | 394.277247 | 0.000002 | 0.000002 | PASS |  |
| copper-rule-zone-clearance-d0.3 | mask top | 394.277255 | 394.277247 | 0.000002 | 0.000002 | PASS |  |
| copper-rule-zone-clearance-d0 | copper top | 5.722745 | 5.722753 | 0.000149 | 0.000002 | PASS |  |
| copper-rule-zone-clearance-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-zone-clearance-d0 | mask top | 394.277255 | 394.277247 | 0.000002 | 0.000002 | PASS |  |
| copper-rule-zone-solid-d0.3 | copper bottom | 5.673906 | 5.673915 | 0.000149 | 0.000002 | PASS |  |
| copper-rule-zone-solid-d0.3 | copper top | 5.673906 | 5.673915 | 0.000149 | 0.000002 | PASS |  |
| copper-rule-zone-solid-d0.3 | mask bottom | 394.277255 | 394.277247 | 0.000002 | 0.000002 | PASS |  |
| copper-rule-zone-solid-d0.3 | mask top | 394.277255 | 394.277247 | 0.000002 | 0.000002 | PASS |  |
| copper-rule-zone-solid-d0 | copper top | 5.722745 | 5.722753 | 0.000149 | 0.000002 | PASS |  |
| copper-rule-zone-solid-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-zone-solid-d0 | mask top | 394.277255 | 394.277247 | 0.000002 | 0.000002 | PASS |  |
| embedded-font-probe | mask bottom | 38400.000000 | 38400.000000 | 0.000000 | 0.000000 | PASS |  |
| embedded-font-probe | mask top | 38400.000000 | 38400.000000 | 0.000000 | 0.000000 | PASS |  |
| embedded-font-probe | silkscreen top | 446.445303 | 446.441774 | 0.000790 | 0.000611 | PASS |  |
| embedded-font | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| embedded-font | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| embedded-font | silkscreen top | 20.827262 | 20.827218 | 0.000214 | 0.000800 | PASS |  |
| empty-outline | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| empty-outline | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| four-layer-stackup | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| four-layer-stackup | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| four-layer | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| four-layer | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-all-features | copper bottom | 13.095002 | 13.124228 | 0.223180 | 0.003391 | PASS |  |
| k10-all-features | copper inner 1 | 8.154185 | 8.154181 | 0.000047 | 0.000477 | PASS |  |
| k10-all-features | copper inner 2 | 7.590041 | 7.590056 | 0.000200 | 0.000373 | PASS |  |
| k10-all-features | copper top | 877.724189 | 877.872554 | 0.016903 | 0.005441 | PASS |  |
| k10-all-features | mask bottom | 6932.078167 | 6932.067650 | 0.000152 | 0.003048 | PASS |  |
| k10-all-features | mask top | 6886.382697 | 6886.372133 | 0.000153 | 0.003048 | PASS |  |
| k10-all-features | silkscreen bottom | 8.815068 | 8.815359 | 0.003294 | 0.000489 | PASS |  |
| k10-all-features | silkscreen top | 54.876944 | 54.847124 | 0.054340 | 0.003241 | PASS |  |
| k10-castellated | copper bottom | 5.204408 | 2.602220 | 49.999688 | 0.930067 | FAIL | outline differs (area 50.000 %; Hausdorff 0.9300673955353687 mm); thickness/volume differs (ref 0.2083 vs module 0.1041 mm3) |
| k10-castellated | copper top | 5.204408 | 2.602220 | 49.999688 | 0.930067 | FAIL | outline differs (area 50.000 %; Hausdorff 0.9300673955353687 mm); thickness/volume differs (ref 0.2083 vs module 0.1041 mm3) |
| k10-castellated | mask bottom | 1495.983460 | 1495.982073 | 0.000093 | 0.003851 | PASS |  |
| k10-castellated | mask top | 1495.983460 | 1495.982073 | 0.000093 | 0.003851 | PASS |  |
| k10-copper-shapes | copper bottom | 26.770412 | 26.770467 | 0.000203 | 0.000427 | PASS |  |
| k10-copper-shapes | copper top | 151.730661 | 151.851131 | 0.079397 | 0.002402 | PASS |  |
| k10-copper-shapes | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | silkscreen bottom | 0.973151 | 0.972373 | 0.079929 | 0.003013 | PASS |  |
| k10-copper-shapes | silkscreen top | 0.894119 | 0.894208 | 0.010004 | 0.000473 | PASS |  |
| k10-dnp | copper top | 8.550000 | 8.550000 | 0.000000 | 0.000000 | PASS |  |
| k10-dnp | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-dnp | mask top | 1491.450000 | 1491.450000 | 0.000000 | 0.000000 | PASS |  |
| k10-dnp | silkscreen top | 5.335330 | 5.335713 | 0.007192 | 0.000473 | PASS |  |
| k10-empty-outline | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-empty-outline | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-feature-sweep | copper bottom | 162.070030 | 162.067154 | 0.001774 | 0.005007 | PASS |  |
| k10-feature-sweep | copper top | 59.418066 | 59.444021 | 0.043681 | 0.005241 | PASS |  |
| k10-feature-sweep | mask bottom | 2392.934541 | 2392.934540 | 0.000000 | 0.000001 | PASS |  |
| k10-feature-sweep | mask top | 2386.655502 | 2386.655488 | 0.000001 | 0.000001 | PASS |  |
| k10-feature-sweep | silkscreen bottom | 4.967214 | 4.967361 | 0.002956 | 0.000493 | PASS |  |
| k10-feature-sweep | silkscreen top | 46.857941 | 46.739506 | 0.252754 | 0.006582 | PASS |  |
| k10-footprint-zone | mask bottom | 1498.431253 | 1498.431253 | 0.000000 | 0.000001 | PASS |  |
| k10-footprint-zone | mask top | 1498.431253 | 1498.431253 | 0.000000 | 0.000001 | PASS |  |
| k10-footprint-zone | silkscreen bottom | 0.836531 | 0.836020 | 0.061097 | 0.004278 | PASS |  |
| k10-footprint-zone | silkscreen top | 0.743817 | 0.743884 | 0.008965 | 0.000473 | PASS |  |
| k10-four-layer-stackup | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer-stackup | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-holes-edge-touch | copper bottom | 5.836474 | 5.836339 | 0.002316 | 0.000493 | PASS | volume: KiCad solids overlap (not fused), double count 11.8 % |
| k10-holes-edge-touch | copper top | 5.836474 | 5.836339 | 0.002316 | 0.000493 | PASS | volume: KiCad solids overlap (not fused), double count 11.8 % |
| k10-holes-edge-touch | mask bottom | 1488.948064 | 1488.947920 | 0.000010 | 0.003098 | PASS |  |
| k10-holes-edge-touch | mask top | 1488.948064 | 1488.947920 | 0.000010 | 0.003098 | PASS |  |
| k10-holes-edge-touch | silkscreen top | 0.321953 | 0.321327 | 0.194578 | 1.018733 | FAIL | outline differs (area 0.195 %; Hausdorff 1.0187334979380063 mm) |
| k10-holes-overlap | copper bottom | 5.581657 | 5.581655 | 0.000020 | 0.000001 | PASS | volume: KiCad solids overlap (not fused), double count 42.4 % |
| k10-holes-overlap | copper top | 5.581657 | 5.581655 | 0.000020 | 0.000001 | PASS | volume: KiCad solids overlap (not fused), double count 42.4 % |
| k10-holes-overlap | mask bottom | 1490.860473 | 1490.860474 | 0.000000 | 0.000001 | PASS |  |
| k10-holes-overlap | mask top | 1490.860473 | 1490.860474 | 0.000000 | 0.000001 | PASS |  |
| k10-holes-overlap | silkscreen top | 0.680828 | 0.680865 | 0.005538 | 0.003239 | PASS |  |
| k10-holes-point-touch | copper bottom | 7.836643 | 7.836339 | 0.003883 | 0.000468 | PASS | volume: KiCad solids overlap (not fused), double count 7.5 % |
| k10-holes-point-touch | copper top | 7.836643 | 7.836339 | 0.003883 | 0.000468 | PASS | volume: KiCad solids overlap (not fused), double count 7.5 % |
| k10-holes-point-touch | mask bottom | 1486.948062 | 1486.947920 | 0.000010 | 0.003098 | PASS |  |
| k10-holes-point-touch | mask top | 1486.948062 | 1486.947920 | 0.000010 | 0.003098 | PASS |  |
| k10-holes-point-touch | silkscreen top | 0.718073 | 0.718088 | 0.002132 | 0.003239 | PASS |  |
| k10-holes-turned-overlap | copper bottom | 5.581624 | 5.581653 | 0.000528 | 0.001110 | PASS | volume: KiCad solids overlap (not fused), double count 42.4 % |
| k10-holes-turned-overlap | copper top | 5.581624 | 5.581653 | 0.000528 | 0.001110 | PASS | volume: KiCad solids overlap (not fused), double count 42.4 % |
| k10-holes-turned-overlap | mask bottom | 1490.860480 | 1490.860476 | 0.000000 | 0.000002 | PASS |  |
| k10-holes-turned-overlap | mask top | 1490.860480 | 1490.860476 | 0.000000 | 0.000002 | PASS |  |
| k10-holes-turned-overlap | silkscreen top | 0.680904 | 0.680993 | 0.013018 | 0.003238 | PASS |  |
| k10-mask-shapes | mask bottom | 1473.000000 | 1473.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-mask-shapes | mask top | 1357.311641 | 1357.181351 | 0.009599 | 0.005093 | PASS |  |
| k10-mask-shapes | silkscreen bottom | 0.893412 | 0.893502 | 0.010021 | 0.000472 | PASS |  |
| k10-model-placements | copper bottom | 4.400000 | 4.400000 | 0.000000 | 0.000000 | PASS |  |
| k10-model-placements | copper top | 4.400000 | 4.400000 | 0.000000 | 0.000000 | PASS |  |
| k10-model-placements | mask bottom | 1495.600000 | 1495.600000 | 0.000000 | 0.000000 | PASS |  |
| k10-model-placements | mask top | 1495.600000 | 1495.600000 | 0.000000 | 0.000000 | PASS |  |
| k10-model-placements | silkscreen bottom | 1.868954 | 1.869097 | 0.007655 | 0.000442 | PASS |  |
| k10-model-placements | silkscreen top | 1.912172 | 1.912356 | 0.009639 | 0.000468 | PASS |  |
| k10-one-bottom-resistor | copper bottom | 1.710000 | 1.710000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-bottom-resistor | mask bottom | 1498.290000 | 1498.290000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-bottom-resistor | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-bottom-resistor | silkscreen bottom | 1.001757 | 1.001837 | 0.007974 | 0.000442 | PASS |  |
| k10-one-resistor | copper top | 1.710000 | 1.710000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-resistor | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-resistor | mask top | 1498.290000 | 1498.290000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-resistor | silkscreen top | 1.002554 | 1.002643 | 0.008871 | 0.000473 | PASS |  |
| k10-one-thru-hole-pads | copper bottom | 3.771926 | 3.771933 | 0.000191 | 0.000373 | PASS |  |
| k10-one-thru-hole-pads | copper top | 3.771926 | 3.771933 | 0.000191 | 0.000373 | PASS |  |
| k10-one-thru-hole-pads | mask bottom | 1491.939706 | 1491.939692 | 0.000001 | 0.000002 | PASS |  |
| k10-one-thru-hole-pads | mask top | 1491.939706 | 1491.939692 | 0.000001 | 0.000002 | PASS |  |
| k10-one-thru-hole-pads | silkscreen top | 0.636667 | 0.636737 | 0.011056 | 0.000473 | PASS |  |
| k10-one-track-arc-via | copper bottom | 8.517330 | 8.517330 | 0.000001 | 0.000001 | PASS |  |
| k10-one-track-arc-via | copper top | 7.980001 | 8.014355 | 0.430502 | 0.005116 | PASS |  |
| k10-one-track-arc-via | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-track-arc-via | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-zone | copper bottom | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| k10-one-zone | copper top | 797.808257 | 797.820843 | 0.001577 | 0.005007 | PASS |  |
| k10-one-zone | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-zone | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-outline-shapes | mask bottom | 1436.489520 | 1436.498846 | 0.000649 | 0.003076 | PASS |  |
| k10-outline-shapes | mask top | 1436.489520 | 1436.498846 | 0.000649 | 0.003076 | PASS |  |
| k10-oval-drills | copper bottom | 29.416666 | 29.416679 | 0.000044 | 0.000792 | PASS |  |
| k10-oval-drills | copper top | 29.416666 | 29.416679 | 0.000044 | 0.000792 | PASS |  |
| k10-oval-drills | mask bottom | 1458.570683 | 1458.570671 | 0.000001 | 0.000792 | PASS |  |
| k10-oval-drills | mask top | 1458.570683 | 1458.570671 | 0.000001 | 0.000792 | PASS |  |
| k10-oval-drills | silkscreen bottom | 0.973151 | 0.972373 | 0.079925 | 0.003013 | PASS |  |
| k10-oval-drills | silkscreen top | 0.687169 | 0.686940 | 0.033392 | 0.003208 | PASS |  |
| k10-pad-shapes-turned | copper bottom | 25.142200 | 25.142201 | 0.000002 | 0.000001 | PASS |  |
| k10-pad-shapes-turned | copper top | 34.534395 | 34.534397 | 0.000006 | 0.000001 | PASS |  |
| k10-pad-shapes-turned | mask bottom | 1474.857800 | 1474.857799 | 0.000000 | 0.000001 | PASS |  |
| k10-pad-shapes-turned | mask top | 1465.466838 | 1465.465603 | 0.000084 | 0.005074 | PASS |  |
| k10-pad-shapes-turned | silkscreen bottom | 1.917687 | 1.917856 | 0.008791 | 0.000468 | PASS |  |
| k10-pad-shapes-turned | silkscreen top | 1.870459 | 1.870612 | 0.008169 | 0.000473 | PASS |  |
| k10-pad-shapes | copper bottom | 3.945358 | 3.945713 | 0.008993 | 0.003851 | PASS |  |
| k10-pad-shapes | copper top | 42.906359 | 42.906716 | 0.000832 | 0.003851 | PASS |  |
| k10-pad-shapes | mask bottom | 1495.613638 | 1495.613282 | 0.000024 | 0.003851 | PASS |  |
| k10-pad-shapes | mask top | 1456.652637 | 1456.652278 | 0.000025 | 0.003851 | PASS |  |
| k10-pad-shapes | silkscreen top | 0.894119 | 0.894208 | 0.010005 | 0.000473 | PASS |  |
| k10-padstack | copper bottom | 16.585324 | 16.585330 | 0.000033 | 0.000373 | PASS |  |
| k10-padstack | copper inner 1 | 11.668886 | 11.668899 | 0.000113 | 0.000373 | PASS |  |
| k10-padstack | copper inner 2 | 11.668886 | 11.668899 | 0.000113 | 0.000373 | PASS |  |
| k10-padstack | copper top | 15.039167 | 15.039180 | 0.000087 | 0.000373 | PASS |  |
| k10-padstack | mask bottom | 1481.209647 | 1481.209642 | 0.000000 | 0.000001 | PASS |  |
| k10-padstack | mask top | 1482.756171 | 1482.755792 | 0.000026 | 0.004616 | PASS |  |
| k10-padstack | silkscreen bottom | 0.879766 | 0.880234 | 0.053154 | 0.001513 | PASS |  |
| k10-padstack | silkscreen top | 0.894119 | 0.894208 | 0.010005 | 0.000473 | PASS |  |
| k10-silk-filled | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | silkscreen bottom | 26.770412 | 26.719437 | 0.190417 | 0.002868 | PASS |  |
| k10-silk-filled | silkscreen top | 151.730661 | 151.671568 | 0.038946 | 0.003397 | PASS |  |
| k10-silkscreen | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | silkscreen top | 10.610678 | 10.615360 | 0.044123 | 0.001649 | PASS |  |
| k10-text-upright | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-upright | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-upright | silkscreen bottom | 6.748674 | 6.749860 | 0.017586 | 0.000491 | PASS |  |
| k10-text-upright | silkscreen top | 10.140780 | 10.142438 | 0.016344 | 0.003069 | PASS |  |
| k10-text-vars | copper top | 3.476640 | 3.511107 | 0.991387 | 0.016887 | FAIL | outline differs (area 0.991 %; Hausdorff 0.016886657660819537 mm); thickness/volume differs (ref 0.1217 vs module 0.1229 mm3) |
| k10-text-vars | mask bottom | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-vars | mask top | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-vars | silkscreen bottom | 34.710693 | 34.706971 | 0.010722 | 0.011488 | FAIL | outline differs (area 0.011 %; Hausdorff 0.011487743078346326 mm) |
| k10-text-vars | silkscreen top | 146.945408 | 146.922156 | 0.015824 | 0.011580 | FAIL | outline differs (area 0.016 %; Hausdorff 0.01158029712713055 mm) |
| k10-via-default-open | copper bottom | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| k10-via-default-open | copper inner 1 | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| k10-via-default-open | copper inner 2 | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| k10-via-default-open | copper top | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| k10-via-default-open | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-via-default-open | mask top | 1499.498178 | 1499.498178 | 0.000000 | 0.000001 | PASS |  |
| k10-via-tenting-spans | copper bottom | 1.960283 | 1.960283 | 0.000016 | 0.000001 | PASS |  |
| k10-via-tenting-spans | copper inner 1 | 2.744396 | 2.744396 | 0.000003 | 0.000001 | PASS |  |
| k10-via-tenting-spans | copper inner 2 | 2.352339 | 2.352339 | 0.000003 | 0.000001 | PASS |  |
| k10-via-tenting-spans | copper top | 2.352339 | 2.352339 | 0.000003 | 0.000001 | PASS |  |
| k10-via-tenting-spans | mask bottom | 1498.996356 | 1498.996356 | 0.000000 | 0.000001 | PASS |  |
| k10-via-tenting-spans | mask top | 1498.996356 | 1498.996356 | 0.000000 | 0.000001 | PASS |  |
| k10-windows-stock | copper bottom | 3.120377 | 3.120387 | 0.000300 | 0.000370 | PASS |  |
| k10-windows-stock | copper top | 6.540377 | 6.540387 | 0.000149 | 0.000370 | PASS |  |
| k10-windows-stock | mask bottom | 995.463937 | 995.463928 | 0.000001 | 0.000001 | PASS |  |
| k10-windows-stock | mask top | 992.043937 | 992.043927 | 0.000001 | 0.000001 | PASS |  |
| k10-windows-stock | silkscreen top | 2.481179 | 2.481421 | 0.009766 | 0.000473 | PASS |  |
| k10-zone-cutout | copper top | 761.405450 | 761.458056 | 0.006909 | 0.005007 | PASS |  |
| k10-zone-cutout | mask bottom | 1471.684577 | 1471.731882 | 0.003214 | 0.003016 | PASS |  |
| k10-zone-cutout | mask top | 1471.684577 | 1471.731882 | 0.003214 | 0.003016 | PASS |  |
| k10-zone-thermal | copper bottom | 1.959995 | 1.960001 | 0.000264 | 0.000373 | PASS |  |
| k10-zone-thermal | copper top | 795.056708 | 795.082100 | 0.003194 | 0.005007 | PASS |  |
| k10-zone-thermal | mask bottom | 1497.991055 | 1497.991050 | 0.000000 | 0.000001 | PASS |  |
| k10-zone-thermal | mask top | 1497.991055 | 1497.991050 | 0.000000 | 0.000001 | PASS |  |
| k10-zone-thermal | silkscreen top | 0.636667 | 0.636737 | 0.011056 | 0.000473 | PASS |  |
| model-placements | copper bottom | 4.400000 | 4.400000 | 0.000000 | 0.000000 | PASS |  |
| model-placements | copper top | 4.400000 | 4.400000 | 0.000000 | 0.000000 | PASS |  |
| model-placements | mask bottom | 1495.600000 | 1495.600000 | 0.000000 | 0.000000 | PASS |  |
| model-placements | mask top | 1495.600000 | 1495.600000 | 0.000000 | 0.000000 | PASS |  |
| model-placements | silkscreen bottom | 1.768252 | 1.768452 | 0.011330 | 0.000481 | PASS |  |
| model-placements | silkscreen top | 1.805081 | 1.805273 | 0.010632 | 0.000479 | PASS |  |
| one-bottom-resistor | copper bottom | 1.710000 | 1.710000 | 0.000000 | 0.000000 | PASS |  |
| one-bottom-resistor | mask bottom | 1498.290000 | 1498.290000 | 0.000000 | 0.000000 | PASS |  |
| one-bottom-resistor | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-bottom-resistor | silkscreen bottom | 0.949630 | 0.949748 | 0.012366 | 0.000481 | PASS |  |
| one-resistor | copper top | 1.710000 | 1.710000 | 0.000000 | 0.000000 | PASS |  |
| one-resistor | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-resistor | mask top | 1498.290000 | 1498.290000 | 0.000000 | 0.000000 | PASS |  |
| one-resistor | silkscreen top | 0.950254 | 0.950371 | 0.012251 | 0.000481 | PASS |  |
| one-thru-hole-pads | copper bottom | 3.771926 | 3.771933 | 0.000191 | 0.000373 | PASS |  |
| one-thru-hole-pads | copper top | 3.771926 | 3.771933 | 0.000191 | 0.000373 | PASS |  |
| one-thru-hole-pads | mask bottom | 1491.939706 | 1491.939692 | 0.000001 | 0.000002 | PASS |  |
| one-thru-hole-pads | mask top | 1491.939706 | 1491.939692 | 0.000001 | 0.000002 | PASS |  |
| one-thru-hole-pads | silkscreen top | 0.604411 | 0.604482 | 0.011815 | 0.000478 | PASS |  |
| one-track-arc-via | copper bottom | 8.517330 | 8.517330 | 0.000001 | 0.000001 | PASS |  |
| one-track-arc-via | copper top | 7.980001 | 8.014355 | 0.430502 | 0.005116 | PASS |  |
| one-track-arc-via | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-track-arc-via | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-zone | copper bottom | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| one-zone | copper top | 797.808257 | 797.820843 | 0.001577 | 0.005007 | PASS |  |
| one-zone | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-zone | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| outline-shapes | mask bottom | 1436.489520 | 1436.498846 | 0.000649 | 0.003076 | PASS |  |
| outline-shapes | mask top | 1436.489520 | 1436.498846 | 0.000649 | 0.003076 | PASS |  |
| pad-arcs | copper bottom | 15.724920 | 15.800256 | 0.479086 | 0.005578 | PASS |  |
| pad-arcs | copper top | 21.230676 | 24.241554 | 14.181734 | 1.100482 | FAIL | outline differs (area 14.182 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.8212 vs module 0.9697 mm3) |
| pad-arcs | mask bottom | 1484.666368 | 1484.588392 | 0.005252 | 0.005579 | PASS |  |
| pad-arcs | mask top | 1475.866942 | 1475.754913 | 0.007591 | 0.005579 | PASS |  |
| pad-arcs | silkscreen bottom | 1.813883 | 1.814078 | 0.010721 | 0.000481 | PASS |  |
| pad-arcs | silkscreen top | 1.769780 | 1.769953 | 0.009805 | 0.000481 | PASS |  |
| pad-shapes-turned | copper bottom | 25.142200 | 25.142201 | 0.000002 | 0.000001 | PASS |  |
| pad-shapes-turned | copper top | 34.534395 | 34.534397 | 0.000006 | 0.000001 | PASS |  |
| pad-shapes-turned | mask bottom | 1474.857800 | 1474.857799 | 0.000000 | 0.000001 | PASS |  |
| pad-shapes-turned | mask top | 1465.466838 | 1465.465603 | 0.000084 | 0.005074 | PASS |  |
| pad-shapes-turned | silkscreen bottom | 1.813883 | 1.814078 | 0.010721 | 0.000481 | PASS |  |
| pad-shapes-turned | silkscreen top | 1.769780 | 1.769953 | 0.009805 | 0.000481 | PASS |  |
| pad-shapes | copper bottom | 3.945358 | 3.945713 | 0.008993 | 0.003851 | PASS |  |
| pad-shapes | copper top | 42.906359 | 42.906716 | 0.000832 | 0.003851 | PASS |  |
| pad-shapes | mask bottom | 1495.613638 | 1495.613282 | 0.000024 | 0.003851 | PASS |  |
| pad-shapes | mask top | 1456.652637 | 1456.652278 | 0.000025 | 0.003851 | PASS |  |
| pad-shapes | silkscreen top | 0.845987 | 0.846085 | 0.011643 | 0.000480 | PASS |  |
| rim-glyph-1-10 | mask bottom | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-1-10 | mask top | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-1-10 | silkscreen top | 0.595896 | 0.595957 | 0.010261 | 0.000428 | PASS | z range differs |
| rim-glyph-1-20 | mask bottom | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-1-20 | mask top | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-1-20 | silkscreen top | 1.189916 | 1.189961 | 0.003747 | 0.000479 | PASS | z range differs |
| rim-glyph-R-10 | mask bottom | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-R-10 | mask top | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-R-10 | silkscreen top | 0.913409 | 0.913458 | 0.005320 | 0.000428 | PASS | z range differs |
| rim-glyph-R-20 | mask bottom | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-R-20 | mask top | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-R-20 | silkscreen top | 1.785426 | 1.785449 | 0.001291 | 0.000480 | PASS | z range differs |
| rim-glyph-g-10 | mask bottom | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-g-10 | mask top | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-g-10 | silkscreen top | 0.857327 | 0.857377 | 0.005840 | 0.000420 | PASS | z range differs |
| rim-glyph-g-20 | mask bottom | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-g-20 | mask top | - | 1500.000000 | - | - | FAIL | layer extra in module (reference has none) |
| rim-glyph-g-20 | silkscreen top | 1.624680 | 1.624692 | 0.000731 | 0.000479 | PASS | z range differs |
| rims-via-no | copper bottom | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| rims-via-no | copper top | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| rims-via-no | mask bottom | 399.498178 | 399.498178 | 0.000000 | 0.000001 | PASS |  |
| rims-via-no | mask top | 399.498178 | 399.498178 | 0.000000 | 0.000001 | PASS |  |
| rims-via-yes | copper bottom | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| rims-via-yes | copper top | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| rims-via-yes | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| rims-via-yes | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| rims-zone-large | copper top | 255.515644 | 255.497114 | 0.007252 | 0.006363 | PASS |  |
| rims-zone-large | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| rims-zone-large | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| rims-zone-small | copper top | 255.784401 | 255.776334 | 0.003153 | 0.003804 | PASS |  |
| rims-zone-small | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| rims-zone-small | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| ring-fit-20 | copper top | 1.679347 | 1.703336 | 1.428483 | 0.004007 | FAIL | outline differs (area 1.428 %; Hausdorff 0.004006999998011544 mm); thickness/volume differs (ref 0.0672 vs module 0.0681 mm3) |
| ring-fit-20 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| ring-fit-20 | mask top | 1498.320152 | 1498.296664 | 0.001568 | 0.003884 | PASS |  |
| ring-fit-30 | copper top | 0.915768 | 2.457170 | 168.317907 | 1.100482 | FAIL | outline differs (area 168.318 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0181 vs module 0.0983 mm3) |
| ring-fit-30 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| ring-fit-30 | mask top | 1497.576463 | 1497.542829 | 0.002246 | 0.005579 | PASS |  |
| silk-arc-along | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-arc-along | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-arc-along | silkscreen top | 16.709932 | 16.702089 | 0.046934 | 0.010682 | FAIL | outline differs (area 0.047 %; Hausdorff 0.010681857462769987 mm); z range differs |
| silk-arc-chords | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-arc-chords | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-arc-chords | silkscreen top | 27.250859 | 27.181754 | 0.253589 | 0.050358 | FAIL | outline differs (area 0.254 %; Hausdorff 0.050358097466559705 mm); z range differs |
| silk-arc-turns | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-arc-turns | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-arc-turns | silkscreen top | 17.175970 | 17.132255 | 0.254516 | 0.018092 | FAIL | outline differs (area 0.255 %; Hausdorff 0.0180920699550029 mm); z range differs |
| silk-clip-drill | copper bottom | 1.834987 | 1.834992 | 0.000299 | 0.000370 | PASS |  |
| silk-clip-drill | copper top | 1.834987 | 1.834992 | 0.000299 | 0.000370 | PASS | z range differs |
| silk-clip-drill | mask bottom | - | 1996.860474 | - | - | FAIL | layer extra in module (reference has none) |
| silk-clip-drill | mask top | 1997.457170 | 1996.860474 | 0.029873 | 0.100494 | FAIL | outline differs (area 0.030 %; Hausdorff 0.10049352961531394 mm) |
| silk-clip-drill | silkscreen top | 0.492290 | 0.492332 | 0.008650 | 0.000478 | PASS |  |
| silk-clip-plain | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-clip-plain | mask top | 2000.000000 | 2000.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-clip-plain | silkscreen top | 0.634673 | 0.634771 | 0.015534 | 0.000480 | PASS |  |
| silk-knockout-O | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-knockout-O | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-knockout-O | silkscreen top | 4.191616 | 4.191601 | 0.000375 | 0.000026 | PASS | z range differs |
| silk-plain-O | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-plain-O | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-plain-O | silkscreen top | 0.809894 | 0.809909 | 0.001903 | 0.000026 | PASS | z range differs |
| silk-property-absent | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-property-absent | mask top | 2000.000000 | 2000.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-property-absent | silkscreen top | 6.129524 | 6.130173 | 0.010591 | 0.001219 | PASS |  |
| silk-property-present | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-property-present | mask top | 2000.000000 | 2000.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-property-present | silkscreen top | 6.129524 | 6.130173 | 0.010591 | 0.001219 | PASS |  |
| silk-rule-angle-0 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-0 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-0 | silkscreen top | 1.011930 | 1.011958 | 0.002745 | 0.000428 | PASS | z range differs |
| silk-rule-angle-15 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-15 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-15 | silkscreen top | 1.016771 | 1.011994 | 0.469855 | 0.001922 | PASS | z range differs |
| silk-rule-angle-30 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-30 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-30 | silkscreen top | 1.011926 | 1.011968 | 0.004141 | 0.000429 | PASS | z range differs |
| silk-rule-angle-45 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-45 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-45 | silkscreen top | 1.011925 | 1.011939 | 0.001369 | 0.000428 | PASS | z range differs |
| silk-rule-angle-90 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-90 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-angle-90 | silkscreen top | 1.011855 | 1.011958 | 0.010165 | 0.001921 | PASS | z range differs |
| silk-rule-circle-1 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-circle-1 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-circle-1 | silkscreen top | 1.231555 | 1.231558 | 0.000224 | 0.000001 | PASS | z range differs |
| silk-rule-circle-5 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-circle-5 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-circle-5 | silkscreen top | 6.138961 | 6.138956 | 0.000087 | 0.000001 | PASS | z range differs |
| silk-rule-radius-0.5 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-0.5 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-0.5 | silkscreen top | 0.186036 | 0.186036 | 0.000311 | 0.000001 | PASS | z range differs |
| silk-rule-radius-1 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-1 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-1 | silkscreen top | 0.339396 | 0.339396 | 0.000113 | 0.000001 | PASS | z range differs |
| silk-rule-radius-10 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-10 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-10 | silkscreen top | 3.000590 | 3.103736 | 3.437509 | 0.100000 | FAIL | outline differs (area 3.438 %; Hausdorff 0.09999999999999432 mm); z range differs |
| silk-rule-radius-2 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-2 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-2 | silkscreen top | 0.647626 | 0.647624 | 0.000195 | 0.000002 | PASS | z range differs |
| silk-rule-radius-5 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-5 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-radius-5 | silkscreen top | 1.567042 | 1.567044 | 0.000161 | 0.000001 | PASS | z range differs |
| silk-rule-width-0.1 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.1 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.1 | silkscreen top | 0.507765 | 0.507813 | 0.009465 | 0.000428 | PASS | z range differs |
| silk-rule-width-0.125 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.125 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.125 | silkscreen top | 0.637153 | 0.637211 | 0.009166 | 0.000455 | PASS | z range differs |
| silk-rule-width-0.15 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.15 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.15 | silkscreen top | 0.760318 | 0.760394 | 0.009969 | 0.000481 | PASS | z range differs |
| silk-rule-width-0.175 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.175 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.175 | silkscreen top | 0.882010 | 0.882095 | 0.009706 | 0.000488 | PASS | z range differs |
| silk-rule-width-0.2 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.2 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.2 | silkscreen top | 1.011930 | 1.011958 | 0.002745 | 0.000428 | PASS | z range differs |
| silk-rule-width-0.225 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.225 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.225 | silkscreen top | 1.142819 | 1.142915 | 0.008333 | 0.000462 | PASS | z range differs |
| silk-rule-width-0.25 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.25 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.25 | silkscreen top | 1.274700 | 1.274788 | 0.006942 | 0.000460 | PASS | z range differs |
| silk-rule-width-0.3 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.3 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.3 | silkscreen top | 1.541372 | 1.541464 | 0.006006 | 0.000489 | PASS | z range differs |
| silk-rule-width-0.35 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.35 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.35 | silkscreen top | 1.845853 | 1.845952 | 0.005379 | 0.000482 | PASS | z range differs |
| silk-rule-width-0.4 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.4 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.4 | silkscreen top | 2.125273 | 2.125325 | 0.002428 | 0.000459 | PASS | z range differs |
| silk-rule-width-0.5 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.5 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-rule-width-0.5 | silkscreen top | 2.695833 | 2.696034 | 0.007465 | 0.000494 | PASS | z range differs |
| silk-start-mirrored | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-start-mirrored | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-start-mirrored | silkscreen bottom | 20.652177 | 20.655430 | 0.015749 | 0.001219 | PASS |  |
| silk-start-turned | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-start-turned | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-start-turned | silkscreen top | 20.695594 | 20.697989 | 0.011574 | 0.002771 | PASS | z range differs |
| silk-start-upright | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-start-upright | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-start-upright | silkscreen top | 20.754075 | 20.757397 | 0.016008 | 0.001219 | PASS | z range differs |
| silk-step-arc-15 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-arc-15 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-arc-15 | silkscreen top | 1.160149 | 1.160280 | 0.011289 | 0.002032 | PASS | z range differs |
| silk-step-arc-20 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-arc-20 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-arc-20 | silkscreen top | 1.567042 | 1.567044 | 0.000161 | 0.000001 | PASS | z range differs |
| silk-step-join-15 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-join-15 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-join-15 | silkscreen top | 1.505525 | 1.502119 | 0.226253 | 0.001415 | PASS | z range differs |
| silk-step-join-20 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-join-20 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-join-20 | silkscreen top | 2.000321 | 1.990976 | 0.467142 | 0.002717 | PASS | z range differs |
| silk-step-line-15 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-line-15 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-line-15 | silkscreen top | 0.760318 | 0.760394 | 0.009969 | 0.000481 | PASS | z range differs |
| silk-step-line-20 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-line-20 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-line-20 | silkscreen top | 1.011930 | 1.011958 | 0.002745 | 0.000428 | PASS | z range differs |
| silk-step-text-15 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-text-15 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-text-15 | silkscreen top | 0.441945 | 0.441977 | 0.007229 | 0.000478 | PASS | z range differs |
| silk-step-text-20 | mask bottom | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-text-20 | mask top | - | 2000.000000 | - | - | FAIL | layer extra in module (reference has none) |
| silk-step-text-20 | silkscreen top | 0.591516 | 0.591538 | 0.003778 | 0.000479 | PASS | z range differs |
| silk-via-control | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-via-control | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-via-control | silkscreen bottom | 4.000000 | 4.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-via-control | silkscreen top | 4.000000 | 4.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-via-open | copper bottom | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| silk-via-open | copper top | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| silk-via-open | mask bottom | 399.498178 | 399.498178 | 0.000000 | 0.000001 | PASS |  |
| silk-via-open | mask top | 399.498178 | 399.498178 | 0.000000 | 0.000001 | PASS |  |
| silk-via-open | silkscreen bottom | 3.874744 | 3.874744 | 0.000002 | 0.000001 | PASS |  |
| silk-via-open | silkscreen top | 3.874744 | 3.874744 | 0.000002 | 0.000001 | PASS |  |
| silk-via-tented | copper bottom | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| silk-via-tented | copper top | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| silk-via-tented | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-via-tented | mask top | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-via-tented | silkscreen bottom | 3.874744 | 3.874744 | 0.000002 | 0.000001 | PASS |  |
| silk-via-tented | silkscreen top | 3.874744 | 3.874744 | 0.000002 | 0.000001 | PASS |  |
| silkscreen | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| silkscreen | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| silkscreen | silkscreen top | 10.610678 | 10.615360 | 0.044123 | 0.001649 | PASS |  |
| text-justify-probe | mask bottom | - | 12096.000000 | - | - | FAIL | layer extra in module (reference has none) |
| text-justify-probe | mask top | - | 12096.000000 | - | - | FAIL | layer extra in module (reference has none) |
| text-justify-probe | silkscreen top | 125.910828 | 125.913325 | 0.001983 | 0.000587 | PASS | z range differs |
| text-justify | mask bottom | 41472.000000 | 41472.000000 | 0.000000 | 0.000000 | PASS |  |
| text-justify | mask top | 41472.000000 | 41472.000000 | 0.000000 | 0.000000 | PASS |  |
| text-justify | silkscreen bottom | 78.820597 | 78.820595 | 0.000003 | 0.000113 | PASS |  |
| text-justify | silkscreen top | 224.243439 | 224.244756 | 0.000588 | 0.000548 | PASS |  |
| text-knockout | mask bottom | - | 600.000000 | - | - | FAIL | layer extra in module (reference has none) |
| text-knockout | mask top | - | 600.000000 | - | - | FAIL | layer extra in module (reference has none) |
| text-knockout | silkscreen top | 5.222813 | 5.222790 | 0.000433 | 0.000480 | PASS | z range differs |
| text-strings | mask bottom | 13824.000000 | 13824.000000 | 0.000000 | 0.000000 | PASS |  |
| text-strings | mask top | 13824.000000 | 13824.000000 | 0.000000 | 0.000000 | PASS |  |
| text-strings | silkscreen top | 61.237169 | 61.234379 | 0.004556 | 0.011344 | FAIL | outline differs (area 0.005 %; Hausdorff 0.01134352065642071 mm) |
| via-default-open | copper bottom | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| via-default-open | copper inner 1 | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| via-default-open | copper inner 2 | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| via-default-open | copper top | 0.784113 | 0.784113 | 0.000003 | 0.000001 | PASS |  |
| via-default-open | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| via-default-open | mask top | 1499.498178 | 1499.498178 | 0.000000 | 0.000001 | PASS |  |
| via-tenting-spans | copper bottom | 1.960283 | 1.960283 | 0.000016 | 0.000001 | PASS |  |
| via-tenting-spans | copper inner 1 | 2.744396 | 2.744396 | 0.000003 | 0.000001 | PASS |  |
| via-tenting-spans | copper inner 2 | 2.352339 | 2.352339 | 0.000003 | 0.000001 | PASS |  |
| via-tenting-spans | copper top | 2.352339 | 2.352339 | 0.000003 | 0.000001 | PASS |  |
| via-tenting-spans | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| via-tenting-spans | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| zone-owner-board | copper top | 100.000000 | 100.000000 | 0.000000 | 0.000000 | PASS |  |
| zone-owner-board | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| zone-owner-board | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| zone-owner-footprint | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| zone-owner-footprint | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| zone-thermal | copper bottom | 1.959995 | 1.960001 | 0.000264 | 0.000373 | PASS |  |
| zone-thermal | copper top | 795.056708 | 795.082100 | 0.003194 | 0.005007 | PASS |  |
| zone-thermal | mask bottom | 1497.991055 | 1497.991050 | 0.000000 | 0.000001 | PASS |  |
| zone-thermal | mask top | 1497.991055 | 1497.991050 | 0.000000 | 0.000001 | PASS |  |
| zone-thermal | silkscreen top | 0.604411 | 0.604482 | 0.011815 | 0.000478 | PASS |  |
