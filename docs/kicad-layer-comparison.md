# KiCad STEP layer comparison, November 30, 2026

The latest full-fixture comparison records **386 PASS / 28 FAIL over 414 layer
rows on 139 boards**, with zero comparison errors. On the original 137-board
inventory, results change from **378 PASS / 126 FAIL (504 rows)** to
**378 PASS / 28 FAIL (406 rows)**. We remove 98 erroneous package mask sheets
on disabled sides; both outputs now omit those layers, so they produce no row.
The two added Bézier fixtures contribute eight passing rows. Earlier
measurements below use smaller inventories.

We measured these layers with our layer comparison script, using KiCad only as a
command-line tool. Inputs are the existing CC0 test boards and our
synthetic comparison fixtures. No KiCad source was consulted. The comparison
uses union area, two-sided boundary distance at most 0.01 mm, net area
difference at most 0.5%, height within 0.01 mm, and volume within 0.5%.
Symmetric difference remains a diagnostic; circular-edge counts belong to a
separate workstream.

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
rim, and per-text checks retain their previous rules. P99 is the larger of
the two directional 99th percentiles, using equal arc-length samples at
0.001 mm spacing or finer. Hausdorff includes outer and hole boundaries and
uses adaptive distance bounds accurate to 0.0000001 mm on the tessellated
outlines; the reference STEP arcs retain their 0.0005 mm chord error.
Our synthetic comparison tests cover identity, a known translation, hole boundaries,
missing geometry, and the two-sided comparison.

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
No web, KiCad source, customer boards, or restricted sources were used.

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
record stroke ends, cap rounding differences, and crossing vertices confirmed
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

We now discover all **139** CC0 KiCad boards present in this revision, rather
than repeating the earlier 60-board campaign. The completed measurement below
includes the two Bézier fixtures added since the initial 137-board inventory. No fixture is excluded. The
`kicad_layers.py` runner retains a row or an explicit error for every board;
its JSON records the exporter version and its Markdown contains the full
layer table. See [the runner instructions](../tools/layer-compare/README.md#every-kicad-fixture).

| Scope | Boards | Measurement status |
|---|---:|---|
| Previously documented original suite | 60 | Historical counts above; different snapshots and rules must not be combined |
| Previously measured CC0 fixtures | 137 | 378 PASS / 126 FAIL across 504 layer rows; zero errors |
| Current discovered CC0 fixtures | 139 | 386 PASS / 28 FAIL across 414 layer rows; zero errors |
| Explicit exclusions | 0 | None |
| Committed KiCad STEP references | 0 | All 139 references are generated during comparison, not committed |

Coverage includes `k10-feature-sweep`, `k10-castellated`, and all four
`k10-holes-*` boards, plus the copper-rule, silk-rule, and other probe families.
`bezier-step` and `bezier-circle-threshold` are now discovered too. Their size
inventory uses 80 × 150 mm and 60 × 120 mm outlines, respectively, with the
default 1.51 mm substrate (1.6 mm total less two 0.035 mm copper and 0.010 mm
mask layers). `k10-text-box`, `k10-dims-tables`, `kicad-dot-strokes`, and QR
boards are absent from this revision; adding their fixture files includes them
automatically. The count difference of 79 is a scope increase relative to the
historical 60-board report, not a reconstructed list of that report's inputs.

We measured all 139 boards with KiCad 10.0.8 and unchanged comparison rules.
The full table below lists every fixture and layer, including failures. It is
an expanded-scope measurement, not evidence that the remaining 28 rows regressed: the old
60-board report does not enumerate its full input set, and its standalone
text-variable setup differs from the companion-project setup used here.
The mask correction changes only the KiCad package drawing policy.

### Disabled mask sides

All 98 extra mask rows in the initial full comparison came from **51 boards**
whose layer lists omit that mask side. Each reference command already included
`--include-soldermask`; this was a package writer error, not an export option
or a comparison limitation. The table below records the per-board audit.
Missing openings do not imply missing mask: an enabled mask side with no
openings is a full board-sized sheet.

The KiCad drawing policy now emits mask only on sides listed as solder mask
in the neutral model. The reader already retains this information. We keep
both export options and comparison rules unchanged; absent reference geometry
continues to fail when the package supplies it. The default drawing policy
continues to supply its usual coats.

| Board | Mask sides absent from the board layer list and reference |
|---|---|
| rim-glyph-1-10 | mask bottom, mask top |
| rim-glyph-1-20 | mask bottom, mask top |
| rim-glyph-R-10 | mask bottom, mask top |
| rim-glyph-R-20 | mask bottom, mask top |
| rim-glyph-g-10 | mask bottom, mask top |
| rim-glyph-g-20 | mask bottom, mask top |
| silk-arc-along | mask bottom, mask top |
| silk-arc-chords | mask bottom, mask top |
| silk-arc-turns | mask bottom, mask top |
| silk-clip-drill | mask bottom |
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
| silk-rule-radius-10 | mask bottom, mask top |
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

### Remaining failure inventory (December 4, 2026)

There are **27 failed rows on 16 boards** out of 527 rows on 175 boards
(`k10-qr-encoder` is excluded; the compact `k10-qr-small` board covers QR codes).
No export option, tolerance, classifier, or fixture exclusion changed.

| Board | Failing layers |
|---|---|
| copper-rule-circle-offset-drill | mask bottom, mask top |
| copper-rule-custom-offset-drill | copper bottom, copper top |
| copper-rule-ring-w0.2-d0 | copper top |
| copper-rule-ring-w0.2-d0.3 | copper bottom, copper top |
| copper-rule-ring-w0.3-d0 | copper top |
| copper-rule-ring-w0.3-d0.3 | copper bottom, copper top |
| copper-rule-ring-w0.4-d0 | copper top |
| copper-rule-ring-w0.4-d0.3 | copper bottom, copper top |
| k10-dims-tables | copper top, mask top |
| k10-qr-mask-probes | copper top, mask bottom, mask top |
| k10-qr-small | mask top, silkscreen top |
| k10-text-vars | copper top, silkscreen bottom, silkscreen top |
| pad-arcs | copper top |
| ring-fit-20 | copper top |
| ring-fit-30 | copper top |
| text-strings | silkscreen top |

By cause:

- **17 rows: KiCad's own reference is invalid.** KiCad's STEP has invalid solids
  or faces on these layers (custom offset drill, thick copper rings, `pad-arcs`,
  `ring-fit-30`, `k10-dims-tables`, `k10-qr-mask-probes`, `k10-qr-small`), so its
  repaired areas are diagnostic only. Against KiCad's Gerber export, 5 of them
  pass and 12 fail; see [Gerber verdicts](#gerber-verdicts-for-the-invalid-step-rows).
- **4 rows: thin copper rings** (`copper-rule-ring-w0.2-*`, `ring-fit-20`). KiCad
  draws a 0.2 mm ring as polygons rather than circles; see
  [Thin copper rings](../tools/layer-compare/README.md#thin-copper-rings).
- **4 rows: decimal dots in text** (`text-strings` silkscreen top; `k10-text-vars`
  silkscreen and copper), 0.0113 to 0.0116 mm against the 0.01 mm limit; see
  [Decimal-dot crossings](kicad-step-outline.md#decimal-dot-crossings).
- **2 rows: a drill outside its pad's mask opening** (`copper-rule-circle-offset-drill`:
  mask top and bottom), described below.

#### Gerber verdicts for the invalid-STEP rows

We measured all 175 boards again with KiCad 10.0.8 and
`kicad_layers.py --gerber-reference` (see
[the instructions](../tools/layer-compare/README.md#additional-gerber-reference-for-invalid-step-layers)).
The STEP rows match the table below: 500 PASS / 27 FAIL, no errors. Of the 27
FAIL rows, 5 pass against the Gerber. The STEP verdicts stay FAIL. Areas are in
mm², with the same limits: 0.5% net area and 0.01 mm boundary distance.

| Board | Layer | Gerber mm² | Package mm² | Area diff % | Hausdorff mm | Gerber verdict |
|---|---|---:|---:|---:|---:|---|
| copper-rule-custom-offset-drill | copper bottom | 2.348375 | 2.386775 | 1.635172 | 0.033369 | FAIL |
| copper-rule-custom-offset-drill | copper top | 2.348375 | 2.386775 | 1.635172 | 0.033369 | FAIL |
| copper-rule-ring-w0.3-d0 | copper top | 2.418596 | 2.457170 | 1.594904 | 0.005577 | FAIL |
| copper-rule-ring-w0.3-d0.3 | copper bottom | 2.348200 | 2.386775 | 1.642717 | 0.005577 | FAIL |
| copper-rule-ring-w0.3-d0.3 | copper top | 2.348200 | 2.386775 | 1.642717 | 0.005577 | FAIL |
| copper-rule-ring-w0.4-d0 | copper top | 3.171844 | 3.210920 | 1.231953 | 0.005324 | FAIL |
| copper-rule-ring-w0.4-d0.3 | copper bottom | 3.101449 | 3.140524 | 1.259915 | 0.005324 | FAIL |
| copper-rule-ring-w0.4-d0.3 | copper top | 3.101449 | 3.140524 | 1.259915 | 0.005324 | FAIL |
| k10-dims-tables | copper top | 62.611381 | 62.421207 | 0.303738 | 0.018719 | FAIL |
| k10-dims-tables | mask top | 17937.388619 | 17937.416130 | 0.000153 | 0.018660 | FAIL |
| k10-qr-mask-probes | copper top | 526.035939 | 526.035993 | 0.000010 | 0.000001 | PASS |
| k10-qr-mask-probes | mask bottom | 35507.342747 | 35507.342698 | 0.000000 | 0.000001 | PASS |
| k10-qr-mask-probes | mask top | 35507.342747 | 35507.342698 | 0.000000 | 0.000001 | PASS |
| k10-qr-small | mask top | 1061.714289 | 1061.714289 | 0.000000 | 0.000000 | PASS |
| k10-qr-small | silkscreen top | 52.408594 | 52.408594 | 0.000000 | 0.000000 | PASS |
| pad-arcs | copper top | 24.074411 | 24.241554 | 0.694275 | 0.005577 | FAIL |
| ring-fit-30 | copper top | 2.418596 | 2.457170 | 1.594904 | 0.005577 | FAIL |

- The five QR rows pass.
- The six thick-ring rows from `ring-fit-30` and `pad-arcs` fail on area only: their
  boundaries are within 0.0056 mm. KiCad's Gerber writes these pads as polygon
  macros with coarse arcs, and the package area is larger.
- Both `copper-rule-custom-offset-drill` rows fail on area and distance
  (0.0334 mm).
- Both `k10-dims-tables` rows fail on distance only (0.0187 mm), at the tops of
  text.

#### Where the Gerber FAIL rows differ

A fresh run with KiCad 10.0.8 gives the same verdicts as the table above:
500 PASS / 27 FAIL on the STEP reference, and 5 of the 17 invalid-STEP rows
pass against the Gerber. Each Gerber comparison now also writes its signed
difference polygons and the worst-point pair (`worst.source`, `worst.target`,
direction) to `gerber-differences/<kind>-<side>.geojson`, in millimeters, Y up,
in the export origin.

- **`copper-rule-custom-offset-drill` (0.033369 mm): a tangency in the board,
  not a copper error.** KiCad's drill sits at the pad position and the copper
  is moved by the offset, so the 0.3 mm drill at the pad (109.85 to 110.15) cuts
  the ring of centerline radius 1.2 mm around (111.2, 110). The drill's edge and
  the ring's outer edge (radius 1.35 mm) touch at (109.85, 110.0): the copper
  between them is a crescent whose width grows as y² × 2.96 from that point.
  Our worst point is the touching point itself, (109.85, −110.0); the Gerber's
  nearest copper is at (109.854162, −110.033109), where the crescent is 0.0033 mm
  wide. A boundary moved by about 0.003 mm, as the Gerber's polygon arcs are,
  moves the crescent's tip 0.033 mm along it. The area difference is the same
  ring difference as the ring rows below.
- **`k10-dims-tables` (0.018719 and 0.018660 mm): text in the table.** Both
  worst points have the same x as their Gerber point and differ only in y:
  copper (169.487491, −169.861100) against (169.487491, −169.879819), and mask
  (229.487491, −169.861159) against (229.487491, −169.879819). They lie in the
  table's second row of cells (x 165 to 175, y 168 to 173 on the board), away
  from its lines, where the cell text is: the top of the `2` in `R2C1`. KiCad's
  Gerber draws that top as two straight strokes with a flat middle; its own STEP
  export, and our package, draw it as a curve 0.0187 mm higher. See
  [Table text measurement](#table-text-measurement).
- **The six thick-ring rows from `ring-fit-30` and `pad-arcs` (area only): KiCad's
  polygon arcs.** KiCad 10.0.8 writes each ring pad as two outline macros: the
  0.5 mm anchor as a 16-sided polygon with its vertices on the circle, and the
  ring as one outline whose outer edge is a 40-sided polygon with its vertices
  on the circle (inside it) and whose inner edge is a 32-sided polygon with its
  sides touching the circle (the hole larger). The vertices sit at 0.25, 1.35
  and 1.0551 mm for `ring-fit-30` (ring 1.05 to 1.35 mm), and at 0.25, 1.4 and
  1.0048 mm for `copper-rule-ring-w0.4-d0` (ring 1.0 to 1.4 mm). The two
  macros' areas add up to the Gerber layer's area exactly (2.418596 and
  3.171844 mm²). The exact ring plus anchor are 2.458297 and 3.212279 mm². Our
  package is 0.0011 and 0.0014 mm² under that, from its own chords, and the
  Gerber is 0.0397 and 0.0404 mm² under it. So the macros alone account for the
  whole area difference, and our copper is the closer of the two.

#### Table text measurement

The `k10-dims-tables` worst points lie in the `R2C1` cell, whose board bounds
are (165, 168) to (175, 173), with 1 mm text and a 0.15 mm pen.
The saved cell text is literally `R2C1`, centered in both directions, with
0.5 mm margins on all four sides. Its center is board (170, 170.5);
the corresponding top-mask cell is translated by (+60, 0) mm.

We map export coordinates to board coordinates as `(x, -y)`, without an
outline-relative translation. The fixture README uses a separate frame:
coordinates relative to board (100, 100), Y down. Thus the copper witness
is board (169.487491, 169.861100), or fixture-relative
(69.487491, 69.861100); its Gerber neighbor is board
(169.487491, 169.879819). Relative to the cell center these are
(-0.512509, -0.638900) and (-0.512509, -0.620181) mm.
The mask witness is board (229.487491, 169.861159), with Gerber neighbor
(229.487491, 169.879819): offsets from its center
(-0.512509, -0.638841) and (-0.512509, -0.620181) mm.
The vertical separations are 0.018719 and 0.018660 mm, respectively.
A fresh KiCad 10.0.8 export gives the same witnesses.

**The edge is the top of the `2`.** In the Gerber, the `2` is stroked with a
0.15 mm round pen (`%ADD12C,0.150000*%` on copper, `D11` of the same size on
mask). Its top is a polyline through (169.285714, −170.002438),
(169.380952, −169.954819), (169.619047, −169.954819) and
(169.714285, −170.002438): a flat 0.238 mm middle stroke at y −169.954819,
whose pen edge is at −169.954819 + 0.075 = −169.879819, the Gerber witness
exactly. The mask layer carries the same strokes moved by 60 mm.

Our package and KiCad's STEP export both draw the same top as a curve. Near
the witness, both outlines run through (169.4049, −169.8711),
(169.4875, −169.8611) and (169.5705, −169.8665), and the two agree within
0.00006 mm along that edge; the curve's highest point is 0.0187 mm above
the Gerber's flat stroke.

So the difference lies between KiCad's two exports of the same letter: its
Gerber plots the glyph's straight strokes, its STEP a curve. We match the STEP
export and leave package geometry unchanged. The comparison keeps its 0.01 mm
limit, and these two rows stay FAIL as a known reference difference.

We measured this from one fresh export, keeping the Gerber aperture
definitions and D01/D02 records in the cell and the package, Gerber, and STEP
outlines clipped to a 1.6 × 1.1 mm window around each witness.
`tools/layer-compare/macro_measure.py` reads a Gerber's outline macros (and
KiCad's rotation parameter) and measures their vertex radii, chord sag, and area,
as used for the ring pads above.

#### A drill that pokes out of its pad's mask opening

On `copper-rule-circle-offset-drill` the drill (0.3 mm, at the pad's anchor
(110, -110)) sits 1.3 mm from the center of the 2.7 mm circular pad, so it pokes
0.1 mm out of the pad's left rim. KiCad 10.0.8's mask Gerber opens only the pad
circle. Its STEP mask film joins the pad opening to a coarser hole at the drill:
two straight edges from the pad rim at (109.987301, -110 +- 0.315151) to
(109.957688, -110 +- 0.128183), short straight edges to (109.923745, -110 +-
0.114123), and an arc of radius 0.137255 mm about the drill center. We join the
exact 0.15 mm drill circle, so our opening reaches up to 0.0153 mm further
(Hausdorff 0.015272 mm; the missing piece is 0.005767 mm², 0.001 % of the layer).
One board gives no rule for KiCad's coarser drill hole, so we keep the exact
drill. A drill set outside its pad is rare on real boards.

### Complete 175-board layer table

Measured 175 boards; excluded 1. Layer verdicts: {'PASS': 500, 'FAIL': 27}. Boards with errors: 0.

| board | layer | reference mm² | package mm² | area diff % | Hausdorff mm | result | details |
|---|---|---|---|---|---|---|---|
| bezier-circle-threshold | copper top | 87.686398 | 87.668919 | 0.019933 | 0.005967 | PASS |  |
| bezier-circle-threshold | mask bottom | 7200.000000 | 7200.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-circle-threshold | mask top | 7200.000000 | 7200.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-circle-threshold | silkscreen top | 87.686398 | 87.686398 | 0.000000 | 0.000000 | PASS |  |
| bezier-step | copper top | 30.910057 | 30.910205 | 0.000476 | 0.000480 | PASS |  |
| bezier-step | mask bottom | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-step | mask top | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-step | silkscreen top | 30.910057 | 30.910205 | 0.000476 | 0.000480 | PASS |  |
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
| copper-rule-custom-offset-drill | copper bottom | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.21 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-custom-offset-drill | copper top | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.21 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-custom-offset-drill | mask bottom | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-custom-offset-drill | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.2-d0.3 | copper bottom | 1.630508 | 1.654497 | 1.471265 | 0.004007 | FAIL | outline differs (area 1.471 %; Hausdorff 0.004006999998011544 mm); thickness/volume differs (ref 0.0652 vs module 0.0662 mm3) |
| copper-rule-ring-w0.2-d0.3 | copper top | 1.630508 | 1.654497 | 1.471265 | 0.004007 | FAIL | outline differs (area 1.471 %; Hausdorff 0.004006999998011544 mm); thickness/volume differs (ref 0.0652 vs module 0.0662 mm3) |
| copper-rule-ring-w0.2-d0.3 | mask bottom | 398.320152 | 398.296664 | 0.005897 | 0.003884 | PASS |  |
| copper-rule-ring-w0.2-d0.3 | mask top | 398.320152 | 398.296664 | 0.005897 | 0.003884 | PASS |  |
| copper-rule-ring-w0.2-d0 | copper top | 1.679347 | 1.703336 | 1.428483 | 0.004007 | FAIL | outline differs (area 1.428 %; Hausdorff 0.004006999998011544 mm); thickness/volume differs (ref 0.0672 vs module 0.0681 mm3) |
| copper-rule-ring-w0.2-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-ring-w0.2-d0 | mask top | 398.320152 | 398.296664 | 0.005897 | 0.003884 | PASS |  |
| copper-rule-ring-w0.3-d0.3 | copper bottom | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-ring-w0.3-d0.3 | copper top | 0.866930 | 2.408332 | 177.800099 | 1.100482 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 177.800 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0347 vs module 0.0963 mm3) |
| copper-rule-ring-w0.3-d0.3 | mask bottom | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.3-d0.3 | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.3-d0 | copper top | 0.915768 | 2.457170 | 168.317907 | 1.100482 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 168.318 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0366 vs module 0.0983 mm3) |
| copper-rule-ring-w0.3-d0 | mask bottom | 400.000000 | 400.000000 | 0.000000 | 0.000000 | PASS |  |
| copper-rule-ring-w0.3-d0 | mask top | 397.576463 | 397.542830 | 0.008460 | 0.005579 | PASS |  |
| copper-rule-ring-w0.4-d0.3 | copper bottom | 1.279656 | 3.162081 | 147.104030 | 1.150475 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.94 mm2; outline differs (area 147.104 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0512 vs module 0.1265 mm3) |
| copper-rule-ring-w0.4-d0.3 | copper top | 1.279656 | 3.162081 | 147.104030 | 1.150475 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.94 mm2; outline differs (area 147.104 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0512 vs module 0.1265 mm3) |
| copper-rule-ring-w0.4-d0.3 | mask bottom | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS |  |
| copper-rule-ring-w0.4-d0.3 | mask top | 396.819534 | 396.789080 | 0.007674 | 0.004838 | PASS |  |
| copper-rule-ring-w0.4-d0 | copper top | 1.328494 | 3.210920 | 141.696149 | 1.150475 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.94 mm2; outline differs (area 141.696 %; Hausdorff 1.1504746774945942 mm); thickness/volume differs (ref 0.0531 vs module 0.1284 mm3) |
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
| k10-all-features | copper bottom | 13.095002 | 13.095420 | 0.003193 | 0.001900 | PASS |  |
| k10-all-features | copper inner 1 | 8.154185 | 8.154181 | 0.000047 | 0.000477 | PASS |  |
| k10-all-features | copper inner 2 | 7.590041 | 7.590056 | 0.000200 | 0.000373 | PASS |  |
| k10-all-features | copper top | 877.724189 | 877.717600 | 0.000751 | 0.005007 | PASS |  |
| k10-all-features | mask bottom | 6932.078167 | 6932.067650 | 0.000152 | 0.003048 | PASS |  |
| k10-all-features | mask top | 6886.382697 | 6886.372133 | 0.000153 | 0.003048 | PASS |  |
| k10-all-features | silkscreen bottom | 8.815068 | 8.815359 | 0.003294 | 0.000489 | PASS |  |
| k10-all-features | silkscreen top | 54.876944 | 54.878269 | 0.002414 | 0.000482 | PASS |  |
| k10-castellated | copper bottom | 2.449086 | 2.449124 | 0.001555 | 0.000499 | PASS | copper past the board edge: both sides clipped to the board outline (reference 5.204408 -> 2.449086 mm2, ours 2.602220 -> 2.449124 mm2); rim counts are unclipped |
| k10-castellated | copper top | 2.449086 | 2.449124 | 0.001555 | 0.000499 | PASS | copper past the board edge: both sides clipped to the board outline (reference 5.204408 -> 2.449086 mm2, ours 2.602220 -> 2.449124 mm2); rim counts are unclipped |
| k10-castellated | mask bottom | 1495.983460 | 1495.982073 | 0.000093 | 0.003851 | PASS |  |
| k10-castellated | mask top | 1495.983460 | 1495.982073 | 0.000093 | 0.003851 | PASS |  |
| k10-copper-shapes | copper bottom | 26.770412 | 26.718423 | 0.194205 | 0.002943 | PASS |  |
| k10-copper-shapes | copper top | 151.730661 | 151.730661 | 0.000000 | 0.000001 | PASS |  |
| k10-copper-shapes | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | silkscreen bottom | 0.973151 | 0.972373 | 0.079929 | 0.003013 | PASS |  |
| k10-copper-shapes | silkscreen top | 0.894119 | 0.894208 | 0.010004 | 0.000473 | PASS |  |
| k10-dims-tables | copper bottom | 62.420237 | 62.421208 | 0.001556 | 0.000481 | PASS |  |
| k10-dims-tables | copper top | 62.420259 | 62.421207 | 0.001519 | 0.000481 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only |
| k10-dims-tables | mask bottom | 17937.582558 | 17937.416116 | 0.000928 | 0.001921 | PASS |  |
| k10-dims-tables | mask top | 17936.421422 | 17937.416130 | 0.005546 | 0.761905 | FAIL | KiCad reference has 1 invalid face(s) covering 17717.56 mm2; outline differs (area 0.006 %; Hausdorff 0.7619050000000129 mm) |
| k10-dims-tables | silkscreen bottom | 62.420237 | 62.421208 | 0.001555 | 0.000481 | PASS |  |
| k10-dims-tables | silkscreen top | 62.420259 | 62.421207 | 0.001520 | 0.000481 | PASS |  |
| k10-dnp | copper top | 8.550000 | 8.550000 | 0.000000 | 0.000000 | PASS |  |
| k10-dnp | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-dnp | mask top | 1491.450000 | 1491.450000 | 0.000000 | 0.000000 | PASS |  |
| k10-dnp | silkscreen top | 5.335330 | 5.335713 | 0.007192 | 0.000473 | PASS |  |
| k10-empty-outline | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-empty-outline | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-feature-sweep | copper bottom | 162.070030 | 162.067154 | 0.001774 | 0.005007 | PASS |  |
| k10-feature-sweep | copper top | 59.418066 | 59.418078 | 0.000020 | 0.000368 | PASS |  |
| k10-feature-sweep | mask bottom | 2392.934541 | 2392.934540 | 0.000000 | 0.000001 | PASS |  |
| k10-feature-sweep | mask top | 2386.655502 | 2386.655488 | 0.000001 | 0.000001 | PASS |  |
| k10-feature-sweep | silkscreen bottom | 4.967214 | 4.967361 | 0.002956 | 0.000493 | PASS |  |
| k10-feature-sweep | silkscreen top | 46.857941 | 46.790008 | 0.144977 | 0.001921 | PASS |  |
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
| k10-holes-edge-touch | silkscreen top | 0.321953 | 0.321880 | 0.022579 | 0.003239 | PASS |  |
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
| k10-one-track-arc-via | copper bottom | 8.517330 | 8.517330 | 0.000000 | 0.000001 | PASS |  |
| k10-one-track-arc-via | copper top | 7.980001 | 7.980200 | 0.002486 | 0.003421 | PASS |  |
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
| k10-qr-mask-probes | copper top | 522.804756 | 526.035993 | 0.618058 | 0.827587 | FAIL | reference contains 9 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 2 invalid face(s) covering 70.71 mm2; outline differs (area 0.618 %; Hausdorff 0.8275870000000013 mm); thickness/volume differs (ref 18.2982 vs module 18.4113 mm3) |
| k10-qr-mask-probes | mask bottom | 35502.932405 | 35507.342698 | 0.012422 | 0.809524 | FAIL | KiCad reference has 2 invalid face(s) covering 35372.78 mm2; outline differs (area 0.012 %; Hausdorff 0.8095236366958716 mm) |
| k10-qr-mask-probes | mask top | 35495.013086 | 35507.342698 | 0.034736 | 1.523810 | FAIL | KiCad reference has 2 invalid face(s) covering 35354.40 mm2; outline differs (area 0.035 %; Hausdorff 1.5238099999999972 mm) |
| k10-qr-mask-probes | silkscreen top | 33.378686 | 33.378686 | 0.000000 | 0.000000 | PASS |  |
| k10-qr-small | mask top | 1061.632656 | 1061.714289 | 0.007689 | 0.357143 | FAIL | KiCad reference has 1 invalid face(s) covering 1057.47 mm2; outline differs (area 0.008 %; Hausdorff 0.3571428269739908 mm) |
| k10-qr-small | silkscreen bottom | 18.181817 | 18.181817 | 0.000000 | 0.000000 | PASS |  |
| k10-qr-small | silkscreen top | 51.796056 | 52.408594 | 1.182596 | 0.344827 | FAIL | KiCad reference has 1 invalid face(s) covering 29.71 mm2; outline differs (area 1.183 %; Hausdorff 0.344827473834993 mm) |
| k10-silk-filled | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | silkscreen bottom | 26.770412 | 26.718423 | 0.194205 | 0.002943 | PASS |  |
| k10-silk-filled | silkscreen top | 151.730661 | 151.730661 | 0.000000 | 0.000001 | PASS |  |
| k10-silkscreen | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | silkscreen top | 10.610678 | 10.610854 | 0.001654 | 0.000479 | PASS |  |
| k10-text-box | copper top | 134.091999 | 134.091939 | 0.000044 | 0.001913 | PASS |  |
| k10-text-box | mask bottom | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-box | mask top | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-box | silkscreen top | 470.956905 | 472.256638 | 0.275977 | 0.002883 | PASS |  |
| k10-text-upright | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-upright | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-upright | silkscreen bottom | 6.748674 | 6.749860 | 0.017586 | 0.000491 | PASS |  |
| k10-text-upright | silkscreen top | 10.140780 | 10.142438 | 0.016344 | 0.003069 | PASS |  |
| k10-text-vars | copper top | 3.476640 | 3.474049 | 0.074512 | 0.011344 | FAIL | outline differs (area 0.075 %; Hausdorff 0.011343520656400617 mm) |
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
| older-k6-drawing-upgraded | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k6-drawing | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k6-footprint-upgraded | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k6-footprint-upgraded | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k6-footprint-upgraded | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k6-footprint | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k6-footprint | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k6-footprint | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k6-zone-upgraded | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
| older-k6-zone | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
| older-k7-drawing-upgraded | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k7-drawing | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k7-footprint-upgraded | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k7-footprint-upgraded | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k7-footprint-upgraded | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k7-footprint | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k7-footprint | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k7-footprint | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k7-zone-upgraded | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
| older-k7-zone | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
| older-k8-drawing-upgraded | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k8-drawing | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k8-footprint-upgraded | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k8-footprint-upgraded | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k8-footprint-upgraded | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k8-footprint | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k8-footprint | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k8-footprint | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k8-zone-upgraded | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
| older-k8-zone | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
| older-k9-drawing-upgraded | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k9-drawing | silkscreen top | 1.377995 | 1.378117 | 0.008830 | 0.000479 | PASS |  |
| older-k9-footprint-upgraded | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k9-footprint-upgraded | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k9-footprint-upgraded | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k9-footprint | copper bottom | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k9-footprint | copper top | 2.431677 | 2.431683 | 0.000261 | 0.000370 | PASS |  |
| older-k9-footprint | silkscreen top | 2.363747 | 2.364076 | 0.013907 | 0.000481 | PASS |  |
| older-k9-zone-upgraded | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
| older-k9-zone | copper top | 8.000000 | 8.000000 | 0.000000 | 0.000000 | PASS |  |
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
| one-track-arc-via | copper bottom | 8.517330 | 8.517330 | 0.000000 | 0.000001 | PASS |  |
| one-track-arc-via | copper top | 7.980001 | 7.980200 | 0.002486 | 0.003421 | PASS |  |
| one-track-arc-via | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-track-arc-via | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-zone | copper bottom | 0.392057 | 0.392056 | 0.000016 | 0.000001 | PASS |  |
| one-zone | copper top | 797.808257 | 797.820843 | 0.001577 | 0.005007 | PASS |  |
| one-zone | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| one-zone | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| outline-shapes | mask bottom | 1436.489520 | 1436.498846 | 0.000649 | 0.003076 | PASS |  |
| outline-shapes | mask top | 1436.489520 | 1436.498846 | 0.000649 | 0.003076 | PASS |  |
| pad-arcs | copper bottom | 15.333051 | 15.408063 | 0.489214 | 0.005578 | PASS | copper past the board edge: both sides clipped to the board outline (reference 15.724920 -> 15.333051 mm2, ours 15.800256 -> 15.408063 mm2); rim counts are unclipped |
| pad-arcs | copper top | 21.230676 | 24.241554 | 14.181734 | 1.100482 | FAIL | reference contains 2 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 2 invalid face(s) covering 0.84 mm2; outline differs (area 14.182 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.8492 vs module 0.9697 mm3) |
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
| rim-glyph-1-10 | silkscreen top | 0.595896 | 0.595957 | 0.010261 | 0.000428 | PASS |  |
| rim-glyph-1-20 | silkscreen top | 1.189916 | 1.189961 | 0.003747 | 0.000479 | PASS |  |
| rim-glyph-R-10 | silkscreen top | 0.913409 | 0.913458 | 0.005320 | 0.000428 | PASS |  |
| rim-glyph-R-20 | silkscreen top | 1.785426 | 1.785449 | 0.001291 | 0.000480 | PASS |  |
| rim-glyph-g-10 | silkscreen top | 0.857327 | 0.857377 | 0.005840 | 0.000420 | PASS |  |
| rim-glyph-g-20 | silkscreen top | 1.624680 | 1.624692 | 0.000731 | 0.000479 | PASS |  |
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
| ring-fit-30 | copper top | 0.915768 | 2.457170 | 168.317907 | 1.100482 | FAIL | reference contains 1 invalid solids; repaired planar areas are diagnostic only; KiCad reference has 1 invalid face(s) covering 0.26 mm2; outline differs (area 168.318 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.0366 vs module 0.0983 mm3) |
| ring-fit-30 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| ring-fit-30 | mask top | 1497.576463 | 1497.542829 | 0.002246 | 0.005579 | PASS |  |
| silk-arc-along | silkscreen top | 16.709932 | 16.709932 | 0.000000 | 0.000000 | PASS |  |
| silk-arc-chords | silkscreen top | 27.250859 | 27.250858 | 0.000001 | 0.000001 | PASS |  |
| silk-arc-turns | silkscreen top | 17.175970 | 17.175997 | 0.000155 | 0.000476 | PASS |  |
| silk-clip-drill | copper bottom | 1.834987 | 1.834992 | 0.000299 | 0.000370 | PASS |  |
| silk-clip-drill | copper top | 1.834987 | 1.834992 | 0.000299 | 0.000370 | PASS |  |
| silk-clip-drill | mask top | 1997.457170 | 1997.457165 | 0.000000 | 0.000002 | PASS |  |
| silk-clip-drill | silkscreen top | 0.492290 | 0.492332 | 0.008650 | 0.000478 | PASS |  |
| silk-clip-plain | mask top | 2000.000000 | 2000.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-clip-plain | silkscreen top | 0.634673 | 0.634771 | 0.015534 | 0.000480 | PASS |  |
| silk-knockout-O | silkscreen top | 4.191616 | 4.191601 | 0.000375 | 0.000026 | PASS |  |
| silk-plain-O | silkscreen top | 0.809894 | 0.809909 | 0.001903 | 0.000026 | PASS |  |
| silk-property-absent | mask top | 2000.000000 | 2000.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-property-absent | silkscreen top | 6.129524 | 6.130173 | 0.010591 | 0.001219 | PASS |  |
| silk-property-present | mask top | 2000.000000 | 2000.000000 | 0.000000 | 0.000000 | PASS |  |
| silk-property-present | silkscreen top | 6.129524 | 6.130173 | 0.010591 | 0.001219 | PASS |  |
| silk-rule-angle-0 | silkscreen top | 1.011930 | 1.011952 | 0.002244 | 0.000479 | PASS |  |
| silk-rule-angle-15 | silkscreen top | 1.016771 | 1.016794 | 0.002257 | 0.000482 | PASS |  |
| silk-rule-angle-30 | silkscreen top | 1.011926 | 1.011926 | 0.000005 | 0.000001 | PASS |  |
| silk-rule-angle-45 | silkscreen top | 1.011925 | 1.011925 | 0.000003 | 0.000001 | PASS |  |
| silk-rule-angle-90 | silkscreen top | 1.011855 | 1.011877 | 0.002209 | 0.000479 | PASS |  |
| silk-rule-circle-1 | silkscreen top | 1.231555 | 1.231558 | 0.000224 | 0.000001 | PASS |  |
| silk-rule-circle-5 | silkscreen top | 6.138961 | 6.138956 | 0.000087 | 0.000001 | PASS |  |
| silk-rule-radius-0.5 | silkscreen top | 0.186036 | 0.186036 | 0.000311 | 0.000001 | PASS |  |
| silk-rule-radius-1 | silkscreen top | 0.339396 | 0.339396 | 0.000113 | 0.000001 | PASS |  |
| silk-rule-radius-10 | silkscreen top | 3.000590 | 3.002012 | 0.047382 | 0.004282 | PASS |  |
| silk-rule-radius-2 | silkscreen top | 0.647626 | 0.647624 | 0.000195 | 0.000002 | PASS |  |
| silk-rule-radius-5 | silkscreen top | 1.567042 | 1.567044 | 0.000161 | 0.000001 | PASS |  |
| silk-rule-width-0.1 | silkscreen top | 0.507765 | 0.507804 | 0.007673 | 0.000428 | PASS |  |
| silk-rule-width-0.125 | silkscreen top | 0.637153 | 0.637193 | 0.006346 | 0.000456 | PASS |  |
| silk-rule-width-0.15 | silkscreen top | 0.760318 | 0.760353 | 0.004612 | 0.000478 | PASS |  |
| silk-rule-width-0.175 | silkscreen top | 0.882010 | 0.882049 | 0.004407 | 0.000487 | PASS |  |
| silk-rule-width-0.2 | silkscreen top | 1.011930 | 1.011952 | 0.002244 | 0.000479 | PASS |  |
| silk-rule-width-0.225 | silkscreen top | 1.142819 | 1.142819 | 0.000004 | 0.000000 | PASS |  |
| silk-rule-width-0.25 | silkscreen top | 1.274700 | 1.274700 | 0.000001 | 0.000001 | PASS |  |
| silk-rule-width-0.3 | silkscreen top | 1.541372 | 1.541371 | 0.000005 | 0.000001 | PASS |  |
| silk-rule-width-0.35 | silkscreen top | 1.845853 | 1.845853 | 0.000000 | 0.000001 | PASS |  |
| silk-rule-width-0.4 | silkscreen top | 2.125273 | 2.125273 | 0.000000 | 0.000001 | PASS |  |
| silk-rule-width-0.5 | silkscreen top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| silk-start-mirrored | silkscreen bottom | 20.652177 | 20.655430 | 0.015749 | 0.001219 | PASS |  |
| silk-start-turned | silkscreen top | 20.695594 | 20.697989 | 0.011574 | 0.002771 | PASS |  |
| silk-start-upright | silkscreen top | 20.754075 | 20.757397 | 0.016008 | 0.001219 | PASS |  |
| silk-step-arc-15 | silkscreen top | 1.160149 | 1.160280 | 0.011289 | 0.002032 | PASS |  |
| silk-step-arc-20 | silkscreen top | 1.567042 | 1.567044 | 0.000161 | 0.000001 | PASS |  |
| silk-step-join-15 | silkscreen top | 1.505525 | 1.505569 | 0.002923 | 0.000481 | PASS |  |
| silk-step-join-20 | silkscreen top | 2.000321 | 2.000343 | 0.001135 | 0.000479 | PASS |  |
| silk-step-line-15 | silkscreen top | 0.760318 | 0.760353 | 0.004612 | 0.000478 | PASS |  |
| silk-step-line-20 | silkscreen top | 1.011930 | 1.011952 | 0.002244 | 0.000479 | PASS |  |
| silk-step-text-15 | silkscreen top | 0.441945 | 0.441977 | 0.007229 | 0.000478 | PASS |  |
| silk-step-text-20 | silkscreen top | 0.591516 | 0.591538 | 0.003778 | 0.000479 | PASS |  |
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
| silkscreen | silkscreen top | 10.610678 | 10.610854 | 0.001654 | 0.000479 | PASS |  |
| stackup-4layer-0p8-resaved | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-0p8-resaved | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-0p8-resaved | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-0p8-resaved | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-0p8-resaved | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-4layer-0p8-resaved | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-4layer-0p8 | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-0p8 | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-0p8 | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-0p8 | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-0p8 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-4layer-0p8 | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-4layer-2p4-resaved | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-2p4-resaved | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-2p4-resaved | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-2p4-resaved | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-2p4-resaved | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-4layer-2p4-resaved | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-4layer-2p4 | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-2p4 | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-2p4 | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-4layer-2p4 | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-4layer-2p4 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-4layer-2p4 | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-0p8-resaved | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-0p8-resaved | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8-resaved | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8-resaved | copper inner 3 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8-resaved | copper inner 4 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8-resaved | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-0p8-resaved | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-0p8-resaved | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-0p8 | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-0p8 | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8 | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8 | copper inner 3 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8 | copper inner 4 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-0p8 | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-0p8 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-0p8 | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-2p4-resaved | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-2p4-resaved | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4-resaved | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4-resaved | copper inner 3 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4-resaved | copper inner 4 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4-resaved | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-2p4-resaved | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-2p4-resaved | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-2p4 | copper bottom | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-2p4 | copper inner 1 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4 | copper inner 2 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4 | copper inner 3 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4 | copper inner 4 | 2.695833 | 2.695833 | 0.000011 | 0.000001 | PASS |  |
| stackup-6layer-2p4 | copper top | 2.695833 | 2.695833 | 0.000006 | 0.000001 | PASS |  |
| stackup-6layer-2p4 | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| stackup-6layer-2p4 | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| text-justify-probe | silkscreen top | 125.910828 | 125.913325 | 0.001983 | 0.000587 | PASS |  |
| text-justify | mask bottom | 41472.000000 | 41472.000000 | 0.000000 | 0.000000 | PASS |  |
| text-justify | mask top | 41472.000000 | 41472.000000 | 0.000000 | 0.000000 | PASS |  |
| text-justify | silkscreen bottom | 78.820597 | 78.820595 | 0.000003 | 0.000113 | PASS |  |
| text-justify | silkscreen top | 224.243439 | 224.244756 | 0.000588 | 0.000548 | PASS |  |
| text-knockout | silkscreen top | 5.222813 | 5.222790 | 0.000433 | 0.000480 | PASS |  |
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
